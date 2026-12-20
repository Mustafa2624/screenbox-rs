//! Queue session building and shuffle bookkeeping (`QueueService`).
//!
//! Upstream's `QueueService` is stateless apart from three injected collaborators: a media factory, the filesystem
//! service and the general settings (only `ShowRecent` is read). The port keeps that shape, with two adjustments
//! forced by the domain layer:
//!
//! - **Synchronous.** `screenbox-core` has no async runtime; every upstream `Task` becomes a plain return value, and
//!   cancellation is a [`CancellationToken`] checked between storage items. Folder expansion is a `readdir` on
//!   Linux, so there is nothing to await.
//! - **Generic media handle.** `MediaViewModel` lands in P5-B3, so the service is generic over `M: QueueMedia` and
//!   creates handles through [`QueueMediaFactory`]. Tests use `TestMedia`; the app will plug the real factory in.
//!
//! The shuffle helpers are pure functions over a [`QueueSession`]: `shuffle` records a [`ShuffleBackup`] and
//! permutes, `restore_from_shuffle` reverses that, and `update_shuffle_backup` mirrors queue edits into the backup
//! so a removal made while shuffled does not come back when shuffle is turned off. Randomness is injected through
//! [`QueueRandom`] so a test can pin the permutation.

use std::sync::Arc;

use crate::collections::CollectionChange;
use crate::enums::MediaPlaybackAutoRepeatMode;
use crate::helpers::CancellationToken;
use crate::helpers::files::is_supported_playlist;
use crate::media_source::{
    ExpandedMediaItem, FileMediaSource, MediaSource, MediaSourceError, is_non_file_uri, path,
};
use crate::models::{
    MediaFile, NeighboringFilesQuery, QueueOrigin, QueueSession, ShuffleBackup, StorageItem,
};
use crate::playback::{QueueMedia, media_buffer_indices_with_size};
use crate::services::files::FilesService;
use crate::view_models::QueueItemViewModel;

/// The queue cap upstream enforces while walking folders (`MaxQueueSize`).
pub const MAX_QUEUE_SIZE: usize = 10_000;

/// Creates and resolves media handles for the queue (`MediaViewModelFactory`).
///
/// The queue never constructs media sources itself: file and URI entry points resolve through the factory's
/// `MediaSourceFactory` and library lookup (`GetOrCreate`), while playlist expansion wraps each entry through
/// `Create(ExpandedMediaItem)`. Implementations must not substitute a plain file source when resolution fails.
pub trait QueueMediaFactory<M: QueueMedia> {
    /// Wraps `source` in a fresh media handle (`Create(IMediaSource)`).
    fn create(&self, source: Arc<dyn MediaSource>) -> Arc<M>;

    /// Creates a handle for an expanded playlist entry (`Create(ExpandedMediaItem)`).
    ///
    /// The entry's title and duration override the source's defaults; the handle is always fresh rather than a
    /// library lookup, mirroring upstream.
    fn create_expanded(&self, item: &ExpandedMediaItem) -> Arc<M>;

    /// Returns the canonical handle for a file (`GetOrCreate(StorageFile)`).
    ///
    /// # Errors
    ///
    /// Returns the source factory's error when the file's path cannot be made into a source.
    fn get_or_create_file(&self, file: &MediaFile) -> Result<Arc<M>, MediaSourceError>;

    /// Returns the canonical handle for a URI (`GetOrCreate(Uri)`).
    ///
    /// # Errors
    ///
    /// Returns the source factory's error when the URI cannot be made into a source.
    fn get_or_create_uri(&self, uri: &str) -> Result<Arc<M>, MediaSourceError>;
}

/// The one setting the queue reads (`GeneralSettingsContext.ShowRecent`).
pub trait QueueSettings {
    /// Whether recent media is shown and recorded (`ShowRecent`).
    fn show_recent(&self) -> bool;
}

/// A fixed [`QueueSettings`], for tests and callers without a settings context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StaticQueueSettings {
    /// The value [`QueueSettings::show_recent`] returns.
    pub show_recent: bool,
}

impl QueueSettings for StaticQueueSettings {
    fn show_recent(&self) -> bool {
        self.show_recent
    }
}

/// The source of randomness [`QueueService::shuffle`] uses (`Random.Next(n)`).
pub trait QueueRandom {
    /// Returns a value in `0..upper` (`Random.Next(upper)`); `upper` is always at least `2`.
    fn next_index(&mut self, upper: usize) -> usize;
}

/// The default [`QueueRandom`]: a seeded xorshift, so shuffling does not need a `rand` dependency.
///
/// Upstream uses `new Random()`, which is seeded from the clock; this does the same and is good enough for a play
/// queue (a biased shuffle would still be a shuffle, and there is no security property to protect).
#[derive(Debug)]
pub struct DefaultQueueRandom {
    state: u64,
}

impl DefaultQueueRandom {
    /// Seeds from the clock and the process id.
    #[must_use]
    pub fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos() as u64);
        Self::seeded(nanos ^ (u64::from(std::process::id()) << 32))
    }

    /// A deterministic generator, for tests and reproducible runs.
    #[must_use]
    pub const fn seeded(seed: u64) -> Self {
        Self {
            state: if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed },
        }
    }

    fn next_u64(&mut self) -> u64 {
        // xorshift64*: tiny, deterministic, and plenty for shuffling a queue.
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

impl Default for DefaultQueueRandom {
    fn default() -> Self {
        Self::new()
    }
}

impl QueueRandom for DefaultQueueRandom {
    fn next_index(&mut self, upper: usize) -> usize {
        if upper <= 1 {
            return 0;
        }
        let upper = u64::try_from(upper).unwrap_or(u64::MAX);
        let value = self.next_u64() % upper;
        usize::try_from(value).unwrap_or(0)
    }
}

/// Builds queue sessions from media, files, folders and playlists (`QueueService`).
///
/// One instance is created by the composition root and shared with the coordinator; it holds no mutable state, so
/// `&self` is all any method needs.
pub struct QueueService<M: QueueMedia> {
    factory: Arc<dyn QueueMediaFactory<M>>,
    files: Arc<dyn FilesService>,
    settings: Option<Arc<dyn QueueSettings>>,
}

impl<M: QueueMedia> std::fmt::Debug for QueueService<M> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("QueueService")
            .field("settings", &self.settings.is_some())
            .finish_non_exhaustive()
    }
}

impl<M: QueueMedia> QueueService<M> {
    /// Creates the service (`new QueueService(mediaFactory, filesService, generalSettings)`).
    #[must_use]
    pub fn new(
        factory: Arc<dyn QueueMediaFactory<M>>,
        files: Arc<dyn FilesService>,
        settings: Option<Arc<dyn QueueSettings>>,
    ) -> Self {
        Self {
            factory,
            files,
            settings,
        }
    }

    /// The filesystem service, for callers that need to resolve a source to a file (`FilesService`).
    ///
    /// The coordinator uses it to turn the current item's source into the [`MediaFile`] neighboring navigation
    /// starts from, which is upstream's `_filesService.ResolveFileAsync(fileSource)`.
    #[must_use]
    pub fn files(&self) -> &Arc<dyn FilesService> {
        &self.files
    }

    // -----------------------------------------------------------------------
    // Queue creation & parsing
    // -----------------------------------------------------------------------

    /// Creates a session from storage items, attaching `neighboring` (`TryCreateQueueAsync`).
    ///
    /// A single file becomes a single-file session that may carry a neighboring-files query; a single folder or a
    /// playlist file becomes a `MediaCollection` origin; anything else tracks a lone item individually.
    #[must_use]
    pub fn try_create_queue(
        &self,
        storage_items: &[StorageItem],
        neighboring: Option<Arc<dyn NeighboringFilesQuery>>,
        cancellation_token: &CancellationToken,
    ) -> Option<QueueSession<QueueItemViewModel<M>>> {
        if storage_items.is_empty() {
            return None;
        }

        if storage_items.len() == 1
            && let StorageItem::File(file) = &storage_items[0]
        {
            return self.create_single_file_queue(file, neighboring, cancellation_token);
        }

        let mut container_token = None;
        if storage_items.len() == 1
            && let StorageItem::Folder(folder) = &storage_items[0]
        {
            container_token = self.track_in_recent_if_enabled(&StorageItem::Folder(folder.clone()));
        }

        let mut session = self.try_parse_queue(storage_items, None, true, cancellation_token)?;

        if let Some(token) = container_token
            && let Some(origin) = session.current_item().and_then(|slot| slot.origin())
            && origin.kind == crate::enums::RecentItemKind::MediaCollection
        {
            let stamped = origin.clone().with_token(Some(token));
            session.set_origin(Some(&stamped));
        }

        session.set_neighboring_files_query(neighboring);
        Some(session)
    }

    /// Parses storage items into a session (`TryParseQueueAsync`).
    ///
    /// Folders are walked breadth-first through a pending-batch queue, playlists expand in place, and the walk stops
    /// at [`MAX_QUEUE_SIZE`]. `play_next` selects which file the session starts on (and forces its expansion);
    /// `expand_playlists == false` skips expandable files that are not the selected one, which is how neighboring
    /// folders keep `.m3u` entries as one item. A file resolution error abandons the parse and returns `None`.
    #[must_use]
    pub fn try_parse_queue(
        &self,
        storage_items: &[StorageItem],
        play_next: Option<&MediaFile>,
        expand_playlists: bool,
        cancellation_token: &CancellationToken,
    ) -> Option<QueueSession<QueueItemViewModel<M>>> {
        let mut queue: Vec<Arc<QueueItemViewModel<M>>> = Vec::new();
        let mut pending: std::collections::VecDeque<Vec<StorageItem>> = std::collections::VecDeque::new();
        pending.push_back(storage_items.to_vec());
        let mut next: Option<Arc<QueueItemViewModel<M>>> = None;

        while let Some(batch) = pending.pop_front() {
            if queue.len() >= MAX_QUEUE_SIZE {
                break;
            }
            for item in &batch {
                if queue.len() >= MAX_QUEUE_SIZE {
                    break;
                }
                if cancellation_token.is_cancelled() {
                    return None;
                }
                match item {
                    StorageItem::File(file) if file.is_supported() => {
                        let is_play_next = play_next.is_some_and(|target| target == file);
                        let target = match self.append_storage_file(
                            file,
                            &mut queue,
                            is_play_next,
                            expand_playlists,
                        ) {
                            Ok(target) => target,
                            Err(_) => return None,
                        };
                        if next.is_none() {
                            next = target;
                        }
                    }
                    StorageItem::Folder(folder) => {
                        if let Ok(items) = self.files.get_supported_items(folder)
                            && !items.is_empty()
                        {
                            pending.push_back(items);
                        }
                    }
                    StorageItem::File(_) => {}
                }
            }
        }

        if queue.is_empty() {
            return None;
        }

        let origin = resolve_storage_items_origin(storage_items, &queue);
        // Stamp the origin before cloning the current slot: `set_origin` needs unique ownership of each slot, and
        // the `start` handle below is a second reference to one of them.
        let start = next.unwrap_or_else(|| Arc::clone(&queue[0]));
        let mut session = QueueSession::from_current_item(&start, queue, None);
        drop(start);
        if let Some(origin) = origin {
            session.set_origin(Some(&origin));
        }
        Some(session)
    }

    /// Creates a session from an existing media handle, expanding it when it is a playlist (`ParseQueueAsync(media)`).
    #[must_use]
    pub fn parse_media(&self, media: &Arc<M>) -> QueueSession<QueueItemViewModel<M>> {
        if let Some(expandable) = media.source().as_expandable() {
            let items = expandable.expand(&CancellationToken::new()).unwrap_or_default();
            if !items.is_empty() {
                let slots = self.slots_for_expanded(&items);
                let title = title_for(media.source().name());
                let token = media.source().as_file().and_then(FileMediaSource::token);
                let origin = QueueOrigin::media_collection(title, Some(media.source().location()), token);
                let mut session = QueueSession::with_current_index(0, slots, None);
                session.set_origin(Some(&origin));
                return session;
            }
        }

        QueueSession::single(Arc::new(QueueItemViewModel::new(Arc::clone(media), None)), None)
    }

    /// Creates a session from a file, expanding it when it is a playlist (`ParseQueueAsync(StorageFile)`).
    ///
    /// # Errors
    ///
    /// Returns the source factory's error when the file cannot be resolved into a media source.
    pub fn parse_file(
        &self,
        file: &MediaFile,
    ) -> Result<QueueSession<QueueItemViewModel<M>>, MediaSourceError> {
        let media = self.factory.get_or_create_file(file)?;
        Ok(self.parse_media(&media))
    }

    /// Creates a session from a URI (`ParseQueueAsync(Uri)`).
    ///
    /// File URIs resolve to their local path, so a `file:` URI naming a playlist expands like the playlist file
    /// itself. Empty and non-absolute URIs return the source factory's error instead of falling back to a file
    /// source.
    ///
    /// # Errors
    ///
    /// Returns the source factory's error when `uri` is empty, malformed or not absolute.
    pub fn parse_uri(&self, uri: &str) -> Result<QueueSession<QueueItemViewModel<M>>, MediaSourceError> {
        let media = self.factory.get_or_create_uri(uri)?;
        Ok(self.parse_media(&media))
    }

    /// Resolves a saved folder or playlist origin into a live session (`TryResolveCollectionQueueAsync`).
    ///
    /// Every failure — an empty path, an unreadable folder, a token that no longer resolves — is `None`, which is
    /// upstream's catch-all: a recent entry whose source disappeared must not stop the app from opening.
    #[must_use]
    pub fn try_resolve_collection_queue(
        &self,
        source_path: &str,
        token: Option<&str>,
        cancellation_token: &CancellationToken,
    ) -> Option<QueueSession<QueueItemViewModel<M>>> {
        if source_path.is_empty() {
            return None;
        }

        if Self::is_playlist_origin_path(source_path) {
            let file = self
                .files
                .try_get_file_from_token(token)
                .or_else(|| self.files.try_get_file_from_path(source_path));
            if let Some(file) = file {
                return self.parse_file(&file).ok();
            }
            if is_non_file_uri(source_path) {
                return self.parse_uri(source_path).ok();
            }
            return None;
        }

        let folder = self
            .files
            .try_get_folder_from_token(token)
            .or_else(|| self.files.try_get_folder_from_path(source_path))?;
        self.try_create_queue(&[StorageItem::Folder(folder)], None, cancellation_token)
    }

    /// Whether `source_path` is a playlist file or a remote URI rather than a local folder
    /// (`IsPlaylistOriginPath`).
    #[must_use]
    pub fn is_playlist_origin_path(source_path: &str) -> bool {
        if source_path.is_empty() {
            return false;
        }
        if is_non_file_uri(source_path) {
            return true;
        }
        is_supported_playlist(path::extension(source_path))
    }

    // -----------------------------------------------------------------------
    // Neighboring files
    // -----------------------------------------------------------------------

    /// Expands a single-file session into its folder (`AddNeighboringFilesAsync`).
    ///
    /// Neighboring files stay individually tracked (`Origin = None`); only an explicitly opened folder creates a
    /// `MediaCollection` origin. The current slot keeps its identity, which is what stops the player from being
    /// torn down when the queue is rebuilt around it.
    #[must_use]
    pub fn add_neighboring_files(
        &self,
        session: QueueSession<QueueItemViewModel<M>>,
        cancellation_token: &CancellationToken,
    ) -> QueueSession<QueueItemViewModel<M>> {
        let Some(query) = session.neighboring_files_query().cloned() else {
            return session;
        };

        let neighbors: Vec<StorageItem> = query
            .files_in_range(0, query.len())
            .into_iter()
            .map(StorageItem::File)
            .collect();
        let Some(result) = self.try_parse_queue(&neighbors, None, false, cancellation_token) else {
            return session;
        };
        if result.items().len() <= 1 {
            return session;
        }
        if cancellation_token.is_cancelled() {
            return session;
        }

        merge_current_item_into_neighboring_queue(session, result)
    }

    // -----------------------------------------------------------------------
    // Shuffle & buffer management
    // -----------------------------------------------------------------------

    /// Shuffles a session, keeping `preserve_index`'s item at the front when given (`Shuffle`).
    ///
    /// The backup holds the pre-shuffle order; `preserve_index` is the *current* index, which is why the active item
    /// is moved out, the rest shuffled, and the active item put back at index `0`.
    #[must_use]
    pub fn shuffle(
        &self,
        session: &QueueSession<QueueItemViewModel<M>>,
        preserve_index: Option<i32>,
    ) -> QueueSession<QueueItemViewModel<M>> {
        let mut random = DefaultQueueRandom::new();
        self.shuffle_with_rng(session, preserve_index, &mut random)
    }

    /// [`Self::shuffle`] with an injected generator, so a test can pin the permutation.
    #[must_use]
    pub fn shuffle_with_rng(
        &self,
        session: &QueueSession<QueueItemViewModel<M>>,
        preserve_index: Option<i32>,
        random: &mut dyn QueueRandom,
    ) -> QueueSession<QueueItemViewModel<M>> {
        let backup = ShuffleBackup::new(session.items().to_vec());
        let mut shuffled = QueueSession::copy_of(session);
        shuffled.set_shuffle_mode(true);
        shuffled.set_shuffle_backup(Some(backup));

        if let Some(index) = preserve_index.and_then(|index| usize::try_from(index).ok())
            && index < shuffled.items().len()
        {
            let active = shuffled.items_mut().remove(index);
            shuffle_list(shuffled.items_mut(), random);
            shuffled.items_mut().insert(0, active);
            shuffled.set_current_index(0);
        } else {
            shuffle_list(shuffled.items_mut(), random);
        }

        shuffled
    }

    /// Restores the pre-shuffle order, dropping items removed while shuffled (`RestoreFromShuffle`).
    ///
    /// `None` when the session has no backup — upstream throws `ArgumentNullException` there, and every caller
    /// checks `CanRestoreFromShuffle` first.
    #[must_use]
    pub fn restore_from_shuffle(
        &self,
        session: &QueueSession<QueueItemViewModel<M>>,
    ) -> Option<QueueSession<QueueItemViewModel<M>>> {
        let backup = session.shuffle_backup()?;
        let mut original = backup.original_items().to_vec();
        for removal in backup.removals() {
            original.retain(|slot| !Arc::ptr_eq(slot, removal));
        }

        let mut restored = match session.current_item() {
            Some(current) => QueueSession::from_current_item(current, original, Some(session)),
            None => QueueSession::new(original, Some(session)),
        };
        restored.set_shuffle_mode(false);
        restored.set_shuffle_backup(None);
        Some(restored)
    }

    /// Mirrors a queue edit into the shuffle backup (`UpdateShuffleBackup`).
    ///
    /// - `Remove` appends the removed slots to the backup's removal list, so restoring drops them too.
    /// - `Replace` swaps the old slot for the new one in the original order.
    /// - `Insert` cancels the backup when an inserted slot was not previously removed (the queue is no longer a
    ///   permutation of the original).
    /// - `Reset` cancels the backup.
    ///
    /// A session with one item or fewer drops its backup: there is nothing to shuffle.
    pub fn update_shuffle_backup(
        &self,
        session: &mut QueueSession<QueueItemViewModel<M>>,
        change: &CollectionChange<Arc<QueueItemViewModel<M>>>,
    ) {
        if session.items().len() <= 1 {
            session.set_shuffle_backup(None);
            return;
        }

        if !session.shuffle_mode() || session.shuffle_backup().is_none() {
            return;
        }

        match change {
            CollectionChange::Remove { items, .. } => {
                if let Some(backup) = session.shuffle_backup_mut() {
                    backup.removals_mut().extend(items.iter().cloned());
                }
            }
            CollectionChange::Replace { old, new, .. } => {
                if let Some(backup) = session.shuffle_backup_mut() {
                    let index = backup.index_of(old);
                    if let Some(index) = index {
                        backup.original_items_mut()[index] = Arc::clone(new);
                    }
                }
            }
            CollectionChange::Insert { items, .. } => {
                if let Some(backup) = session.shuffle_backup_mut() {
                    for item in items {
                        let position = backup
                            .removals()
                            .iter()
                            .position(|removal| Arc::ptr_eq(removal, item));
                        if position.is_none() {
                            session.set_shuffle_backup(None);
                            return;
                        }
                    }
                    for item in items {
                        backup
                            .removals_mut()
                            .retain(|removal| !Arc::ptr_eq(removal, item));
                    }
                }
            }
            CollectionChange::Move { .. } => {}
            CollectionChange::Reset => session.set_shuffle_backup(None),
        }
    }

    /// The buffer window around `current_index` (`GetMediaBufferIndices`).
    #[must_use]
    pub fn get_media_buffer_indices(
        &self,
        current_index: i32,
        queue_count: usize,
        repeat_mode: MediaPlaybackAutoRepeatMode,
        buffer_size: usize,
    ) -> Vec<usize> {
        media_buffer_indices_with_size(current_index, queue_count, repeat_mode, buffer_size)
    }

    // -----------------------------------------------------------------------
    // Internals
    // -----------------------------------------------------------------------

    fn create_single_file_queue(
        &self,
        file: &MediaFile,
        mut neighboring: Option<Arc<dyn NeighboringFilesQuery>>,
        cancellation_token: &CancellationToken,
    ) -> Option<QueueSession<QueueItemViewModel<M>>> {
        let mut session = self.parse_file(file).ok()?;
        let current_origin = session.current_item().and_then(|slot| slot.origin()).cloned();
        if session.items().len() == 1 && current_origin.is_none() {
            if neighboring.is_none() {
                neighboring = self.files.get_neighboring_files_query(file, None);
            }
        } else if let Some(origin) = current_origin
            && origin.kind == crate::enums::RecentItemKind::MediaCollection
            && let Some(token) = self.track_in_recent_if_enabled(&StorageItem::File(file.clone()))
            && !token.is_empty()
        {
            session.set_origin(Some(&origin.with_token(Some(token))));
        }
        let _ = cancellation_token;
        session.set_neighboring_files_query(neighboring);
        Some(session)
    }

    fn append_storage_file(
        &self,
        file: &MediaFile,
        queue: &mut Vec<Arc<QueueItemViewModel<M>>>,
        is_play_next: bool,
        expand_playlists: bool,
    ) -> Result<Option<Arc<QueueItemViewModel<M>>>, MediaSourceError> {
        let media = self.factory.get_or_create_file(file)?;
        let Some(expandable) = media.source().as_expandable() else {
            queue.push(Arc::new(QueueItemViewModel::new(media, None)));
            return Ok(is_play_next.then(|| Arc::clone(queue.last().expect("just pushed"))));
        };

        if !expand_playlists && !is_play_next {
            return Ok(None);
        }

        let expanded = expandable.expand(&CancellationToken::new()).unwrap_or_default();
        if expanded.is_empty() {
            let slot = Arc::new(QueueItemViewModel::new(media, None));
            queue.push(Arc::clone(&slot));
            return Ok(is_play_next.then_some(slot));
        }

        let slots = self.slots_for_expanded(&expanded);
        let first = slots.first().cloned();
        queue.extend(slots);
        Ok(is_play_next.then_some(first).flatten())
    }

    fn slots_for_expanded(&self, items: &[ExpandedMediaItem]) -> Vec<Arc<QueueItemViewModel<M>>> {
        items
            .iter()
            .map(|item| {
                let media = self.factory.create_expanded(item);
                Arc::new(QueueItemViewModel::new(media, None))
            })
            .collect()
    }

    fn track_in_recent_if_enabled(&self, item: &StorageItem) -> Option<String> {
        if self
            .settings
            .as_ref()
            .is_none_or(|settings| settings.show_recent())
        {
            self.files.add_to_recent(item)
        } else {
            None
        }
    }
}

impl<M: QueueMedia> Clone for QueueService<M> {
    fn clone(&self) -> Self {
        Self {
            factory: Arc::clone(&self.factory),
            files: Arc::clone(&self.files),
            settings: self.settings.clone(),
        }
    }
}

/// The origin a freshly parsed storage-item list carries (`ResolveStorageItemsOrigin`).
fn resolve_storage_items_origin<M: QueueMedia>(
    storage_items: &[StorageItem],
    queue: &[Arc<QueueItemViewModel<M>>],
) -> Option<QueueOrigin> {
    if storage_items.len() == 1 {
        match &storage_items[0] {
            StorageItem::Folder(folder) => {
                let title = if folder.name().is_empty() {
                    folder.path()
                } else {
                    folder.name()
                };
                return Some(QueueOrigin::media_collection(title, Some(folder.path()), None));
            }
            StorageItem::File(file) if file.is_supported_playlist() => {
                let title = title_for(file.name());
                return Some(QueueOrigin::media_collection(title, Some(file.path()), None));
            }
            StorageItem::File(_) => {}
        }
    }

    // Loose multi-file drops/selections track whichever item plays individually.
    if queue.len() == 1 {
        let media = queue[0].media();
        return Some(QueueOrigin::single_media(
            media.location(),
            media.source().name(),
            "",
        ));
    }
    None
}

/// Replaces the matching neighbor with the existing current slot so queue identity survives the rebuild
/// (`MergeCurrentItemIntoNeighboringQueue`).
fn merge_current_item_into_neighboring_queue<M: QueueMedia>(
    session: QueueSession<QueueItemViewModel<M>>,
    mut neighbors: QueueSession<QueueItemViewModel<M>>,
) -> QueueSession<QueueItemViewModel<M>> {
    let Some(current) = session.current_item().cloned() else {
        return QueueSession::new(neighbors.items().to_vec(), Some(&session));
    };

    let current_location = current.media().location().to_lowercase();
    let match_index = neighbors
        .items()
        .iter()
        .position(|slot| slot.media().location().to_lowercase() == current_location);

    let Some(index) = match_index else {
        // Current item not among the neighbors: keep the session rather than lose the position.
        return session;
    };

    let items = neighbors.items_mut();
    items[index] = Arc::clone(&current);
    QueueSession::from_current_item(&current, items.clone(), Some(&session))
}

/// `Path.GetFileNameWithoutExtension(name)`, falling back to `name` when it would be empty.
fn title_for(name: &str) -> String {
    let stem = name.strip_suffix(path::extension(name)).unwrap_or(name);
    if stem.is_empty() {
        name.to_string()
    } else {
        stem.to_string()
    }
}

fn shuffle_list<M: QueueMedia>(list: &mut [Arc<QueueItemViewModel<M>>], random: &mut dyn QueueRandom) {
    let mut n = list.len();
    while n > 1 {
        n -= 1;
        let k = random.next_index(n + 1);
        list.swap(k, n);
    }
}

/// The queue slot type the coordinator and pages use.
pub type QueueSlotItem<M> = QueueItemViewModel<M>;

/// Lets [`PlaybackControlService`](crate::playback_control::PlaybackControlService) rebuild the queue when
/// single-file navigation crosses into a neighboring file.
impl<M: QueueMedia> crate::playback_control::NeighboringQueueParser<QueueItemViewModel<M>>
    for QueueService<M>
{
    fn parse_queue(&self, file: &MediaFile) -> Option<QueueSession<QueueItemViewModel<M>>> {
        let session = self.parse_file(file).ok()?;
        if session.current_item().is_some() {
            Some(session)
        } else {
            None
        }
    }
}
