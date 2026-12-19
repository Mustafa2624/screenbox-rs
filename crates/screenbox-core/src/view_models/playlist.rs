//! A durable user playlist (`PlaylistViewModel`).
//!
//! The playlist owns its entries ([`PlaylistItemViewModel`] wrappers, so a song may appear twice), persists them
//! through [`PlaylistService`], and maintains a collage thumbnail through [`PlaylistThumbnailService`].
//!
//! # Synchronous job model
//!
//! Upstream's thumbnail and save work is `async`. The core has no async runtime, so the work is an explicit state
//! machine over a [`PlaylistThumbnailBackend`]: every step either completes (production: the service answered) or is
//! *pending*, in which case the owner calls [`PlaylistViewModel::resume_thumbnail`] later. Tests supply a backend
//! whose steps park until the test releases them, which reproduces "a read is in flight" without threads or sleeps.
//!
//! Debounces use the injected [`TimerQueue`]: a collection change arms a 50 ms save timer and, when the change can
//! affect the collage, a 50 ms refresh timer. The timers capture a weak state handle, so a dropped playlist's timers
//! are inert.
//!
//! # Thumbnail scan window
//!
//! A change only rebuilds the collage when it touches one of the first [`MAX_SCAN_COUNT`] items, because the collage
//! service never scans past them. Appending or inserting beyond that window while a thumbnail exists suppresses the
//! refresh entirely — otherwise adding the 40th track to a 35-track playlist would re-render the same collage.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use uuid::Uuid;

use crate::collections::{BulkObservableCollection, CollectionChange};
use crate::enums::{MediaPlaybackType, NotificationKind, NotificationLevel, RecentItemKind};
use crate::helpers::{CancellationToken, StableText};
use crate::library::grouping::album_key;
use crate::messages::{
    NotificationMessage, QueuePlaybackState, QueuePlaybackStateChangedMessage,
    QueuePlaybackStateRequestMessage, SetQueueMessage, TogglePlayPauseMessage,
};
use crate::messaging::{MessageBus, Subscription};
use crate::models::library::Named;
use crate::models::{
    MediaInfo, PlaylistRecordDto, PlaylistThumbnailItem, QueueOrigin, QueueSession, RawMediaRecordDto,
};
use crate::services::{
    MAX_SCAN_COUNT, MediaThumbnailService, PlaylistService, PlaylistThumbnailService, Thumbnail,
};
use crate::state::{SubscriptionId, Timer, TimerQueue};
use crate::time::{DateTimeOffset, TimeSpan};
use crate::view_models::media::MediaViewModel;
use crate::view_models::playlist_item::PlaylistItemViewModel;
use crate::view_models::queue_item::QueueItemViewModel;

use crate::factories::{AlbumViewModelFactory, ArtistViewModelFactory, MediaViewModelFactory};
use crate::helpers::messenger_extensions;

/// The save/refresh debounce (`TimeSpan.FromMilliseconds(50)` upstream).
pub const DEBOUNCE: TimeSpan = TimeSpan::from_millis(50);

/// One step's outcome: a value, or "not yet".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step<T> {
    /// The call completed.
    Ready(T),
    /// The call is still running; call [`PlaylistViewModel::resume_thumbnail`] later.
    Pending,
}

/// The service surface the thumbnail state machine drives.
///
/// The production adapter wraps [`PlaylistThumbnailService`] and always answers [`Step::Ready`]; a test double parks
/// a call and answers when the test releases it.
pub trait PlaylistThumbnailBackend {
    /// Reads the cached collage (`ReadThumbnailAsync`).
    fn read(&self, playlist_id: &str, token: &CancellationToken) -> Step<Option<Vec<u8>>>;

    /// Builds and caches the collage (`BuildAndCacheThumbnailAsync`).
    fn build(
        &self,
        playlist_id: &str,
        items: &[PlaylistThumbnailItem],
        token: &CancellationToken,
    ) -> Step<Option<Vec<u8>>>;

    /// Deletes the cached collage (`DeleteThumbnailAsync`).
    fn delete(&self, playlist_id: &str);

    /// Decodes collage bytes into a thumbnail (`TryApplyThumbnailBytesAsync`); `None` when the bytes are not an image.
    fn decode(&self, bytes: &[u8]) -> Option<Thumbnail>;
}

/// The production backend: straight through to the service, always ready.
pub struct DirectThumbnailBackend {
    service: Arc<dyn PlaylistThumbnailService>,
}

impl DirectThumbnailBackend {
    /// Wraps `service`.
    #[must_use]
    pub fn new(service: Arc<dyn PlaylistThumbnailService>) -> Self {
        Self { service }
    }
}

impl PlaylistThumbnailBackend for DirectThumbnailBackend {
    fn read(&self, playlist_id: &str, _token: &CancellationToken) -> Step<Option<Vec<u8>>> {
        Step::Ready(self.service.read_thumbnail(playlist_id))
    }

    fn build(
        &self,
        playlist_id: &str,
        items: &[PlaylistThumbnailItem],
        token: &CancellationToken,
    ) -> Step<Option<Vec<u8>>> {
        Step::Ready(self.service.build_and_cache_thumbnail(playlist_id, items, token))
    }

    fn delete(&self, playlist_id: &str) {
        self.service.delete_thumbnail(playlist_id);
    }

    fn decode(&self, bytes: &[u8]) -> Option<Thumbnail> {
        // The core does not decode images; the UI layer does. A thumbnail handle carrying the encoded bytes is enough
        // for the badge to switch from "none" to "present" and for the UI to upload a texture later.
        (!bytes.is_empty())
            .then(|| Thumbnail::new(bytes.to_vec(), crate::services::ThumbnailFormat::Jpeg, 0, 0))
    }
}

/// Which step the thumbnail state machine is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThumbnailStep {
    ReadCache,
    Build,
    ApplyBytes,
}

struct ThumbnailJob {
    version: u32,
    token: CancellationToken,
    step: ThumbnailStep,
    bytes: Option<Vec<u8>>,
}

/// Shared mutable state, so timers and the collection listener can reach it through a weak handle.
struct PlaylistState {
    id: RefCell<Uuid>,
    id_text: StableText,
    name: StableText,
    last_updated: Cell<DateTimeOffset>,
    thumbnail: RefCell<Option<Arc<Thumbnail>>>,
    items: RefCell<BulkObservableCollection<Arc<PlaylistItemViewModel>>>,
    is_loading: Cell<bool>,
    is_queue_active: Cell<bool>,
    is_playing: Cell<bool>,
    suppress_refresh: Cell<bool>,
    version: Cell<u32>,
    job: RefCell<Option<ThumbnailJob>>,
    revision: Cell<u64>,
    playlist_service: Option<Arc<dyn PlaylistService>>,
    backend: Rc<dyn PlaylistThumbnailBackend>,
    media_factory: Option<Rc<MediaViewModelFactory>>,
    save_timer: Timer,
    collage_timer: Timer,
    bus: Option<Rc<MessageBus>>,
    playback_subscription: RefCell<Option<Subscription>>,
    listener: Cell<Option<SubscriptionId>>,
}

/// A durable playlist (`PlaylistViewModel`).
#[derive(Clone)]
pub struct PlaylistViewModel {
    state: Rc<PlaylistState>,
}

impl PlaylistViewModel {
    /// Creates an empty playlist with a fresh id (`new PlaylistViewModel(...)`).
    #[must_use]
    pub fn new(
        playlist_service: Option<Arc<dyn PlaylistService>>,
        thumbnail_service: Arc<dyn PlaylistThumbnailService>,
        media_factory: Option<Rc<MediaViewModelFactory>>,
        timers: TimerQueue,
        bus: Option<Rc<MessageBus>>,
    ) -> Self {
        Self::with_backend(
            playlist_service,
            Rc::new(DirectThumbnailBackend::new(thumbnail_service)),
            media_factory,
            timers,
            bus,
        )
    }

    /// [`Self::new`] with an explicit thumbnail backend, for the deterministic job tests.
    #[must_use]
    pub fn with_backend(
        playlist_service: Option<Arc<dyn PlaylistService>>,
        backend: Rc<dyn PlaylistThumbnailBackend>,
        media_factory: Option<Rc<MediaViewModelFactory>>,
        timers: TimerQueue,
        bus: Option<Rc<MessageBus>>,
    ) -> Self {
        let save_timer = timers.create_timer();
        let collage_timer = timers.create_timer();
        let bus_for_listener = bus.clone();
        let fresh_id = Uuid::new_v4();
        let state = Rc::new(PlaylistState {
            id: RefCell::new(fresh_id),
            id_text: StableText::new(fresh_id.to_string()),
            name: StableText::default(),
            last_updated: Cell::new(DateTimeOffset::now()),
            thumbnail: RefCell::new(None),
            items: RefCell::new(BulkObservableCollection::new()),
            is_loading: Cell::new(false),
            is_queue_active: Cell::new(false),
            is_playing: Cell::new(false),
            suppress_refresh: Cell::new(false),
            version: Cell::new(0),
            job: RefCell::new(None),
            revision: Cell::new(0),
            playlist_service,
            backend,
            media_factory,
            save_timer,
            collage_timer,
            bus,
            playback_subscription: RefCell::new(None),
            listener: Cell::new(None),
        });

        // The collection listener only sees `&CollectionChange`; it captures a weak state handle so a dropped
        // playlist does not keep itself alive through its own collection.
        let weak = Rc::downgrade(&state);
        let listener = state.items.borrow_mut().on_collection_changed(move |change| {
            if let Some(state) = weak.upgrade() {
                PlaylistState::on_items_changed(&state, change);
            }
        });
        state.listener.set(Some(listener));

        if let Some(bus) = &bus_for_listener {
            let weak = Rc::downgrade(&state);
            let subscription = bus.subscribe(
                move |message: &mut QueuePlaybackStateChangedMessage<MediaViewModel>| {
                    if let Some(state) = weak.upgrade() {
                        state.apply_playback_state(&message.state);
                    }
                },
            );
            *state.playback_subscription.borrow_mut() = Some(subscription);
            if let Some(current) = bus.send_request(QueuePlaybackStateRequestMessage::<MediaViewModel>::new())
            {
                state.apply_playback_state(&current);
            }
        }

        Self { state }
    }

    // -----------------------------------------------------------------------
    // Identity & state
    // -----------------------------------------------------------------------

    /// The playlist id (`Id`), a GUID string.
    #[must_use]
    pub fn id(&self) -> String {
        self.state.id_text.to_text()
    }

    /// The playlist id as a borrow, for the `RecentPlaylist` seam.
    #[must_use]
    pub fn id_ref(&self) -> &str {
        self.state.id_text.as_str()
    }

    fn set_id(&self, id: Uuid) {
        *self.state.id.borrow_mut() = id;
        self.state.id_text.set(id.to_string());
    }

    /// The playlist name (`Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        self.state.name.as_str()
    }

    /// Renames the playlist without saving (`Name = value`).
    pub fn set_name(&self, value: impl Into<String>) {
        self.state.name.set(value);
    }

    /// When the playlist last changed (`LastUpdated`).
    #[must_use]
    pub fn last_updated(&self) -> DateTimeOffset {
        self.state.last_updated.get()
    }

    /// Sets `LastUpdated`.
    pub fn set_last_updated(&self, value: DateTimeOffset) {
        self.state.last_updated.set(value);
    }

    /// The collage (`Thumbnail`), when one is loaded.
    #[must_use]
    pub fn thumbnail(&self) -> Option<Arc<Thumbnail>> {
        self.state.thumbnail.borrow().clone()
    }

    /// Sets the collage (`Thumbnail = value`).
    pub fn set_thumbnail(&self, value: Option<Arc<Thumbnail>>) {
        *self.state.thumbnail.borrow_mut() = value;
    }

    /// Whether the playlist has entries (`HasItems`).
    #[must_use]
    pub fn has_items(&self) -> bool {
        !self.state.items.borrow().is_empty()
    }

    /// The number of entries (`ItemsCount`).
    #[must_use]
    pub fn items_count(&self) -> usize {
        self.state.items.borrow().len()
    }

    /// A snapshot of the entries (`Items`), for iteration and indexing.
    #[must_use]
    pub fn items(&self) -> Vec<Arc<PlaylistItemViewModel>> {
        self.state.items.borrow().as_slice().to_vec()
    }

    /// The entry at `index`.
    #[must_use]
    pub fn item_at(&self, index: usize) -> Option<Arc<PlaylistItemViewModel>> {
        self.state.items.borrow().get(index).cloned()
    }

    /// A counter bumped on every entry change, so a UI can re-evaluate command availability.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.state.revision.get()
    }

    /// Whether the playlist's queue is active (`IsQueueActive`).
    #[must_use]
    pub fn is_queue_active(&self) -> bool {
        self.state.is_queue_active.get()
    }

    /// Whether the playlist is playing (`IsPlaying`).
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.state.is_playing.get()
    }

    // -----------------------------------------------------------------------
    // Entries
    // -----------------------------------------------------------------------

    /// Appends entries and sends the "items added" notification (`AddItemsAsync`).
    ///
    /// Saving is left to the collection listener's debounce, exactly as upstream's commented-out `SaveAsync`.
    pub fn add_items(&self, items: &[Arc<MediaViewModel>]) {
        if items.is_empty() {
            return;
        }
        let suppress =
            self.state.thumbnail.borrow().is_some() && self.state.items.borrow().len() >= MAX_SCAN_COUNT;
        self.state.suppress_refresh.set(suppress);
        {
            let mut collection = self.state.items.borrow_mut();
            collection.add_range(
                items
                    .iter()
                    .map(|item| Arc::new(PlaylistItemViewModel::new(Arc::clone(item)))),
            );
        }
        self.state.suppress_refresh.set(false);

        self.send_items_added(items.len());
    }

    /// Inserts entries at `insert_index` (append when negative or past the end) (`AddItemsAtIndexAsync`).
    pub fn add_items_at(&self, items: &[Arc<MediaViewModel>], insert_index: i32) {
        if items.is_empty() {
            return;
        }
        let count = self.state.items.borrow().len();
        let effective_start =
            if insert_index < 0 || usize::try_from(insert_index).map_or(true, |index| index >= count) {
                count
            } else {
                usize::try_from(insert_index).unwrap_or(count)
            };
        let suppress = self.state.thumbnail.borrow().is_some() && effective_start >= MAX_SCAN_COUNT;
        self.state.suppress_refresh.set(suppress);
        {
            let mut collection = self.state.items.borrow_mut();
            if items.len() > 1 {
                // One reset for the whole insert (`DeferNotifications`).
                let mut deferred = collection.defer_notifications();
                let mut index = insert_index;
                for item in items {
                    let entry = Arc::new(PlaylistItemViewModel::new(Arc::clone(item)));
                    let len = deferred.len();
                    if index < 0 || usize::try_from(index).map_or(true, |i| i >= len) {
                        deferred.add(entry);
                    } else {
                        deferred.insert(usize::try_from(index).unwrap_or(len), entry);
                        index += 1;
                    }
                }
            } else if let Some(item) = items.first() {
                let entry = Arc::new(PlaylistItemViewModel::new(Arc::clone(item)));
                let len = collection.len();
                if insert_index < 0 || usize::try_from(insert_index).map_or(true, |i| i >= len) {
                    collection.add(entry);
                } else {
                    collection.insert(usize::try_from(insert_index).unwrap_or(len), entry);
                }
            }
        }
        self.state.suppress_refresh.set(false);

        self.send_items_added(items.len());
    }

    /// Removes `entry` by wrapper identity (`Items.Remove(item)`).
    ///
    /// Returns whether the entry was found.
    pub fn remove(&self, entry: &Arc<PlaylistItemViewModel>) -> bool {
        let mut collection = self.state.items.borrow_mut();
        let Some(index) = collection
            .as_slice()
            .iter()
            .position(|candidate| candidate.entry_id() == entry.entry_id())
        else {
            return false;
        };
        collection.remove_at(index).is_some()
    }

    /// Removes the entry at `index`.
    pub fn remove_at(&self, index: usize) -> Option<Arc<PlaylistItemViewModel>> {
        self.state.items.borrow_mut().remove_at(index)
    }

    /// Moves the entry at `from` to `to` (`Items.Move`).
    pub fn move_item(&self, from: usize, to: usize) -> bool {
        self.state.items.borrow_mut().move_item(from, to)
    }

    /// Replaces the entry at `index` (`Items[index] = value`).
    pub fn replace_item(&self, index: usize, entry: Arc<PlaylistItemViewModel>) -> bool {
        self.state.items.borrow_mut().replace(index, entry).is_some()
    }

    /// Replaces every entry without arming the save timer (`Load`'s `ReplaceAll`).
    pub fn replace_all(&self, entries: Vec<Arc<PlaylistItemViewModel>>) {
        let was_loading = self.state.is_loading.replace(true);
        self.state.items.borrow_mut().replace_all(entries);
        self.state.is_loading.set(was_loading);
    }

    // -----------------------------------------------------------------------
    // Loading & persistence
    // -----------------------------------------------------------------------

    /// Sets the identity and name of a placeholder without touching entries or persistence (`LoadPlaceholder`).
    pub fn load_placeholder(&self, id: &str, display_name: &str) {
        let Ok(parsed) = Uuid::parse_str(id) else {
            return;
        };
        self.set_id(parsed);
        self.state.name.set(display_name);
        self.refresh_playback_state_now();
    }

    /// Loads a persisted playlist (`Load`).
    ///
    /// Entries whose path is not an absolute URI become unavailable placeholder media (`about:blank`), which is how a
    /// playlist entry that no longer resolves still shows its title. Malformed records are skipped.
    pub fn load(&self, record: &PlaylistRecordDto) {
        let Ok(parsed) = Uuid::parse_str(&record.id) else {
            return;
        };
        self.set_id(parsed);
        self.state.name.set(record.display_name.clone());
        self.state.last_updated.set(record.last_updated);
        self.state.is_loading.set(true);
        self.refresh_playback_state_now();

        let mut album_factory = AlbumViewModelFactory::new();
        let mut artist_factory = ArtistViewModelFactory::new();
        let mut loaded = Vec::with_capacity(record.items.len());
        for item in &record.items {
            if let Some(media) = self.to_media_view_model(item, &mut album_factory, &mut artist_factory) {
                loaded.push(Arc::new(PlaylistItemViewModel::new(media)));
            }
        }

        self.state.items.borrow_mut().replace_all(loaded);
        self.state.is_loading.set(false);
    }

    /// Saves the playlist (`SaveAsync`), updating `LastUpdated` first.
    pub fn save(&self) -> Result<(), crate::services::PlaylistServiceError> {
        let Some(service) = self.state.playlist_service.clone() else {
            return Ok(());
        };
        self.state.last_updated.set(DateTimeOffset::now());
        service.save_playlist(&self.to_record())
    }

    /// Renames and saves (`RenameAsync`).
    pub fn rename(
        &self,
        display_name: impl Into<String>,
    ) -> Result<(), crate::services::PlaylistServiceError> {
        self.state.name.set(display_name);
        self.save()
    }

    /// The persisted record (`ToPersistentPlaylist`).
    #[must_use]
    pub fn to_record(&self) -> PlaylistRecordDto {
        PlaylistRecordDto {
            id: self.id(),
            display_name: self.name().to_string(),
            last_updated: self.last_updated(),
            items: self
                .items()
                .iter()
                .map(|entry| RawMediaRecordDto::from_media(entry.media().as_ref()))
                .collect(),
        }
    }

    // -----------------------------------------------------------------------
    // Playback
    // -----------------------------------------------------------------------

    /// The origin a queue started from this playlist carries (`QueueOrigin.ForPlaylist`).
    #[must_use]
    pub fn queue_origin(&self) -> QueueOrigin {
        QueueOrigin::playlist(self.id(), self.name())
    }

    /// A session over the entries stamped with the playlist origin (`ToQueueSession`).
    #[must_use]
    pub fn to_queue_session(&self) -> QueueSession<QueueItemViewModel<MediaViewModel>> {
        let origin = self.queue_origin();
        let slots = self
            .items()
            .iter()
            .map(|entry| {
                Arc::new(QueueItemViewModel::new(
                    Arc::clone(entry.media()),
                    Some(origin.clone()),
                ))
            })
            .collect();
        QueueSession::with_current_index(0, slots, None)
    }

    /// Plays the playlist, or toggles pause when it is active (`Play`).
    pub fn play(&self, bus: &MessageBus) {
        if !self.has_items() {
            return;
        }
        if self.is_queue_active() {
            bus.broadcast(TogglePlayPauseMessage::new(false));
            return;
        }
        bus.broadcast(SetQueueMessage::new(self.to_queue_session(), true));
    }

    /// Queues the playlist after the current item (`PlayNext`).
    pub fn play_next(&self, bus: &MessageBus) {
        let media: Vec<_> = self
            .items()
            .iter()
            .map(|entry| Arc::clone(entry.media()))
            .collect();
        messenger_extensions::send_play_next_media_list(bus, &media, Some(self.queue_origin()));
    }

    /// Appends the playlist to the queue (`AddToQueue`).
    pub fn add_to_queue(&self, bus: &MessageBus) {
        let media: Vec<_> = self
            .items()
            .iter()
            .map(|entry| Arc::clone(entry.media()))
            .collect();
        messenger_extensions::send_add_to_queue_media(bus, &media, Some(self.queue_origin()));
    }

    /// Applies a queue playback state (`UpdatePlaybackState`).
    pub fn apply_playback_state(&self, state: &QueuePlaybackState<MediaViewModel>) {
        self.state.apply_playback_state(state);
    }

    // -----------------------------------------------------------------------
    // Thumbnails
    // -----------------------------------------------------------------------

    /// Loads the collage from cache, generating it when the cache is empty (`LoadThumbnailAsync`).
    ///
    /// A load that is already in flight is joined rather than restarted: the existing job keeps running and this call
    /// does nothing, which is upstream's dedupe of concurrent loads.
    pub fn load_thumbnail(&self) {
        if self.thumbnail().is_some() {
            return;
        }
        if self.state.job.borrow().is_some() {
            return;
        }
        let version = self.begin_thumbnail_operation();
        *self.state.job.borrow_mut() = Some(ThumbnailJob {
            version,
            token: CancellationToken::new(),
            step: ThumbnailStep::ReadCache,
            bytes: None,
        });
        self.drive_thumbnail();
    }

    /// Rebuilds the collage (`RefreshThumbnailAsync`), always starting a new operation.
    pub fn refresh_thumbnail(&self) {
        let version = self.begin_thumbnail_operation();
        if self.state.items.borrow().is_empty() {
            *self.state.thumbnail.borrow_mut() = None;
            self.state.backend.delete(&self.id());
            return;
        }
        *self.state.job.borrow_mut() = Some(ThumbnailJob {
            version,
            token: CancellationToken::new(),
            step: ThumbnailStep::Build,
            bytes: None,
        });
        self.drive_thumbnail();
    }

    /// Continues a pending thumbnail job; returns whether the job finished.
    pub fn resume_thumbnail(&self) -> bool {
        self.drive_thumbnail()
    }

    /// Whether a thumbnail job is still pending.
    #[must_use]
    pub fn thumbnail_pending(&self) -> bool {
        self.state.job.borrow().is_some()
    }

    fn begin_thumbnail_operation(&self) -> u32 {
        if let Some(previous) = self.state.job.borrow_mut().take() {
            previous.token.cancel();
        }
        let version = self.state.version.get().wrapping_add(1);
        self.state.version.set(version);
        version
    }

    fn drive_thumbnail(&self) -> bool {
        loop {
            let Some(job) = self.state.job.borrow_mut().take() else {
                return true;
            };
            let version = job.version;
            let token = job.token.clone();
            let step = job.step;
            let bytes = job.bytes.clone();

            if version != self.state.version.get() || token.is_cancelled() {
                return true;
            }

            match step {
                ThumbnailStep::ReadCache => {
                    match self.state.backend.read(&self.id(), &token) {
                        Step::Pending => {
                            self.state.job.borrow_mut().replace(job);
                            return false;
                        }
                        Step::Ready(cached) => {
                            let Some(cached) = cached else {
                                // No cache: generate from the entries unless the playlist is empty.
                                if self.state.items.borrow().is_empty() {
                                    return true;
                                }
                                self.state.job.borrow_mut().replace(ThumbnailJob {
                                    version,
                                    token,
                                    step: ThumbnailStep::Build,
                                    bytes: None,
                                });
                                continue;
                            };
                            if version != self.state.version.get() || token.is_cancelled() {
                                return true;
                            }
                            self.state.job.borrow_mut().replace(ThumbnailJob {
                                version,
                                token,
                                step: ThumbnailStep::ApplyBytes,
                                bytes: Some(cached),
                            });
                            continue;
                        }
                    }
                }
                ThumbnailStep::ApplyBytes => {
                    let Some(bytes) = bytes else {
                        return true;
                    };
                    if version != self.state.version.get() || token.is_cancelled() {
                        return true;
                    }
                    match self.state.backend.decode(&bytes) {
                        Some(thumbnail) => {
                            if version != self.state.version.get() || token.is_cancelled() {
                                return true;
                            }
                            *self.state.thumbnail.borrow_mut() = Some(Arc::new(thumbnail));
                            return true;
                        }
                        None => {
                            // Corrupt cache: delete it once and fall through to regeneration.
                            if version != self.state.version.get() || token.is_cancelled() {
                                return true;
                            }
                            self.state.backend.delete(&self.id());
                            if self.state.items.borrow().is_empty() {
                                return true;
                            }
                            self.state.job.borrow_mut().replace(ThumbnailJob {
                                version,
                                token,
                                step: ThumbnailStep::Build,
                                bytes: None,
                            });
                            continue;
                        }
                    }
                }
                ThumbnailStep::Build => {
                    let items = self.thumbnail_items();
                    match self.state.backend.build(&self.id(), &items, &token) {
                        Step::Pending => {
                            self.state.job.borrow_mut().replace(job);
                            return false;
                        }
                        Step::Ready(encoded) => {
                            if version != self.state.version.get() || token.is_cancelled() {
                                return true;
                            }
                            match encoded {
                                None => {
                                    *self.state.thumbnail.borrow_mut() = None;
                                    return true;
                                }
                                Some(encoded) => {
                                    self.state.job.borrow_mut().replace(ThumbnailJob {
                                        version,
                                        token,
                                        step: ThumbnailStep::ApplyBytes,
                                        bytes: Some(encoded),
                                    });
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn thumbnail_items(&self) -> Vec<PlaylistThumbnailItem> {
        self.items()
            .iter()
            .take(MAX_SCAN_COUNT)
            .map(|entry| to_thumbnail_item(entry.media()))
            .collect()
    }

    // -----------------------------------------------------------------------
    // Internals
    // -----------------------------------------------------------------------

    fn refresh_playback_state_now(&self) {
        if let Some(bus) = &self.state.bus
            && let Some(state) = bus.send_request(QueuePlaybackStateRequestMessage::<MediaViewModel>::new())
        {
            self.state.apply_playback_state(&state);
        }
    }

    fn send_items_added(&self, count: usize) {
        if let Some(bus) = &self.state.bus {
            bus.broadcast(
                NotificationMessage::new(NotificationLevel::Success, NotificationKind::PlaylistItemsAdded)
                    .title(self.name())
                    .numeric_value(count as f64),
            );
        }
    }

    fn to_media_view_model(
        &self,
        record: &RawMediaRecordDto,
        album_factory: &mut AlbumViewModelFactory,
        artist_factory: &mut ArtistViewModelFactory,
    ) -> Option<Arc<MediaViewModel>> {
        let Some(factory) = &self.state.media_factory else {
            return None;
        };
        let absolute = crate::media_source::is_non_file_uri(&record.path)
            || crate::media_source::path::is_absolute_path(&record.path);
        let (media, existing) = if absolute {
            match factory.try_get_or_create_location(&record.path) {
                Ok(pair) => pair,
                Err(_) => {
                    let placeholder = factory.create_about_blank();
                    placeholder.set_is_available(false);
                    (placeholder, false)
                }
            }
        } else {
            let placeholder = factory.create_about_blank();
            placeholder.set_is_available(false);
            (placeholder, false)
        };

        if !existing {
            if !record.title.is_empty() {
                media.set_name(record.title.clone());
            }
            let info: MediaInfo = record.to_media_info();
            media.set_media_info(info);

            if media.media_type() == MediaPlaybackType::Music {
                album_factory.add_song(&media);
                artist_factory.add_song(&media);
                if let Some(album) = album_factory.album_of(&media) {
                    media.set_album_handle(Some(Arc::clone(&album)));
                    album.update_properties();
                }
                media.set_artist_handles(artist_factory.artists_of(&media));
            }

            if record.date_added != DateTimeOffset::MIN {
                media.set_date_added(record.date_added);
            }
        }

        Some(media)
    }
}

impl PlaylistState {
    fn on_items_changed(state: &Rc<Self>, change: &CollectionChange<Arc<PlaylistItemViewModel>>) {
        state.revision.set(state.revision.get().wrapping_add(1));

        if state.is_loading.get() {
            return;
        }

        let weak = Rc::downgrade(state);
        state.save_timer.debounce(
            move || {
                if let Some(state) = weak.upgrade() {
                    let view = PlaylistViewModel { state };
                    let _ = view.save();
                }
            },
            DEBOUNCE,
            true,
        );

        if !state.suppress_refresh.get() && should_refresh_thumbnail(state, change) {
            let weak = Rc::downgrade(state);
            state.collage_timer.debounce(
                move || {
                    if let Some(state) = weak.upgrade() {
                        PlaylistViewModel { state }.refresh_thumbnail();
                    }
                },
                DEBOUNCE,
                true,
            );
        }
    }

    fn apply_playback_state(&self, state: &QueuePlaybackState<MediaViewModel>) {
        let id = self.id_text.to_text();
        let is_active = !state.session_id.is_empty()
            && state.current_item.is_some()
            && state
                .origin
                .as_ref()
                .is_some_and(|origin| origin.matches(RecentItemKind::Playlist, &id));
        self.is_queue_active.set(is_active);
        self.is_playing.set(is_active && state.is_playing);
    }
}

/// Whether a collection change can affect the collage (`ShouldRefreshThumbnail`).
fn should_refresh_thumbnail(
    state: &PlaylistState,
    change: &CollectionChange<Arc<PlaylistItemViewModel>>,
) -> bool {
    // The listener runs inside the collection's own mutation, so the item list is mutably borrowed and cannot
    // be read here. Falling back to "not empty" is safe: a change that empties the list has an index below the
    // scan window whenever the list had entries beyond it, so the refresh rule below still fires.
    if state.items.try_borrow().is_ok_and(|items| items.is_empty()) {
        return true;
    }
    if state.thumbnail.borrow().is_none() && matches!(change, CollectionChange::Insert { .. }) {
        return true;
    }
    match change {
        CollectionChange::Insert { index, .. } => *index < MAX_SCAN_COUNT,
        CollectionChange::Remove { index, .. } => *index < MAX_SCAN_COUNT,
        CollectionChange::Replace { index, .. } => *index < MAX_SCAN_COUNT,
        CollectionChange::Move { from, to } => *from < MAX_SCAN_COUNT || *to < MAX_SCAN_COUNT,
        CollectionChange::Reset => true,
    }
}

/// Builds a collage candidate for `media` (`ToThumbnailItem`).
fn to_thumbnail_item(media: &Arc<MediaViewModel>) -> PlaylistThumbnailItem {
    let mut group_key = None;
    if media.media_type() == MediaPlaybackType::Music {
        if let Some(album) = media.album().filter(|album| !album.name().trim().is_empty()) {
            group_key = Some(format!("album:{}", album.album_key()));
        } else {
            let music = &media.media_info().music_properties;
            if !music.album.trim().is_empty() {
                group_key = Some(format!("album:{}", album_key(&music.album, &music.album_artist)));
            }
        }
    }
    PlaylistThumbnailItem::new(Arc::clone(media.source()), group_key)
}

impl std::fmt::Debug for PlaylistViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PlaylistViewModel")
            .field("id", &self.id())
            .field("name", &self.name())
            .field("items", &self.items_count())
            .finish_non_exhaustive()
    }
}

impl Named for PlaylistViewModel {
    fn name(&self) -> &str {
        self.name()
    }
}

impl crate::coordinators::RecentPlaylist for PlaylistViewModel {
    fn id(&self) -> &str {
        // The id is stored as a UUID; the coordinator needs a stable string. Leaking would be wrong here, so the
        // card keeps its formatted id and the accessor borrows it.
        self.id_ref()
    }
}

impl crate::coordinators::RecentItem<MediaViewModel> for PlaylistViewModel {
    fn kind(&self) -> RecentItemKind {
        RecentItemKind::Playlist
    }

    fn media(&self) -> Option<&Arc<MediaViewModel>> {
        None
    }

    fn token(&self) -> Option<String> {
        None
    }

    fn set_token(&self, _token: Option<String>) {}

    fn can_play(&self) -> bool {
        self.has_items()
    }

    fn play_card(&self, bus: &MessageBus) {
        self.play(bus);
    }

    fn to_playlist(self: Arc<Self>) -> Option<Arc<PlaylistViewModel>> {
        Some(self)
    }

    fn queue_items(&self) -> Vec<Arc<QueueItemViewModel<MediaViewModel>>> {
        self.to_queue_session().items().to_vec()
    }
}

/// Keeps the thumbnail backend usable from [`AlbumViewModel::load_album_art`] call sites that hold a
/// [`MediaThumbnailService`] rather than a playlist backend.
#[allow(dead_code)]
fn _assert_media_thumbnail_service(_: &dyn MediaThumbnailService) {}
