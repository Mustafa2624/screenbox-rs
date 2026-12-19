//! Play-queue session models, ported from `Screenbox.Core/Models/{QueueOrigin,QueueSession,ShuffleBackup,
//! PlaybackNavigationResult}.cs` and `Screenbox.Core/ViewModels/QueueItemViewModel.cs`.
//!
//! Two upstream concepts are missing until later batches, and both are inverted rather than stubbed:
//!
//! - **`MediaViewModel`** (the canonical media entity, P5-B3) — the queue only ever holds it behind a handle
//!   and compares it by identity, so [`QueueSession`] is generic over the slot type and [`MediaSlot`] is the
//!   minimal slot the model layer can build on its own.
//! - **`StorageFileQueryResult`** (the WinRT folder query used for single-file next/previous, P2-B2) — the
//!   session only stores and shares it, so it is held as `Arc<dyn NeighboringFilesQuery>`; the trait keeps the
//!   three operations `FilesService` needs and the Linux implementation arrives with the filesystem layer.
//!
//! Slot identity is `Arc` pointer identity, which is the port's equivalent of upstream's reference equality
//! (`Items.IndexOf(currentItem)`, duplicate media slots in a queue). Sessions share slots with the session
//! they were copied from, exactly as upstream's copy constructors share `QueueItemViewModel` objects.

use std::sync::Arc;

use crate::enums::RecentItemKind;
use crate::models::storage::MediaFile;

/// A slot in a play queue (`QueueItemViewModel` upstream, data half).
///
/// The session needs two things from a slot: the container origin it carries, and the ability to stamp a new
/// origin onto it. Playback badges (`IsMediaActive`/`IsPlaying`) are P5-B3 state and are not part of this
/// trait; a slot type may implement both.
pub trait QueueSlot {
    /// The container origin this slot came from, or `None` for an individually tracked item.
    fn origin(&self) -> Option<&QueueOrigin>;

    /// Replaces the slot's origin.
    fn set_origin(&mut self, origin: Option<QueueOrigin>);
}

/// A folder query used to walk the files around a single opened file (`StorageFileQueryResult` upstream).
///
/// The queue session stores and shares the handle; [`FilesService`](crate::services::FilesService) drives the
/// navigation. Upstream's `StorageFileQueryResult` is a live WinRT view over a folder with `QueryOptions`; the port
/// keeps the operations the app uses and lets the implementation decide when to enumerate:
///
/// - [`index_of`](Self::index_of) is `FindStartIndexAsync` — `None` is upstream's `uint.MaxValue` "not in results".
/// - [`len`](Self::len) is the result count.
/// - [`files_in_range`](Self::files_in_range) is `GetFilesAsync(startIndex, maxNumberOfItems)`.
///
/// A query is built for one folder and one [`QueryOptions`](crate::services::QueryOptions), so the results it
/// reports already pass the extension and name filters. Implementations are shared across threads.
pub trait NeighboringFilesQuery: std::fmt::Debug + Send + Sync {
    /// The index of `file` in the results (`FindStartIndexAsync`), or `None` when it is not among them.
    fn index_of(&self, file: &MediaFile) -> Option<usize>;

    /// The number of results.
    fn len(&self) -> usize;

    /// The results in `[start, end)`, clamped to the result count (`GetFilesAsync`).
    ///
    /// The range is half-open because the callers upstream pass `(startIndex, uint.MaxValue)` and `(0, startIndex)`;
    /// returning a slice would force the query to materialise everything, which a Linux directory listing does
    /// anyway, but the contract stays range-based so a future indexed backend can page.
    fn files_in_range(&self, start: usize, end: usize) -> Vec<MediaFile>;

    /// True when the query has no results.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A play-queue session identifier (upstream `Guid`).
///
/// `Guid.Empty` is a real state — the coordinator resets the session to it when the queue is cleared and
/// mints a fresh id when playback actually starts — so [`Self::EMPTY`] is a named constant rather than a
/// missing value.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(uuid::Uuid);

impl SessionId {
    /// The all-zero id (`Guid.Empty`).
    pub const EMPTY: Self = Self(uuid::Uuid::nil());

    /// A fresh random id (`Guid.NewGuid()`).
    #[must_use]
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4())
    }

    /// True for [`Self::EMPTY`].
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0.is_nil()
    }
}

impl Default for SessionId {
    /// `Guid.NewGuid()`, matching the `QueueSession.SessionId` property initializer.
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for SessionId {
    /// The lowercase hyphenated form, which is what `Guid.ToString()` writes.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

impl std::fmt::Debug for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, f)
    }
}

impl std::str::FromStr for SessionId {
    type Err = uuid::Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        uuid::Uuid::parse_str(text).map(Self)
    }
}

/// Metadata describing the container or mode that created a [`QueueSession`] (`QueueOrigin` upstream).
///
/// The two behaviours later batches depend on are [`Self::track_items_individually`] (whether a recent entry
/// is recorded per track or once for the container) and [`Self::entry_id`] (the dedupe key that becomes the
/// `recent_entries.id` primary key).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QueueOrigin {
    /// What kind of recent entry this origin produces.
    pub kind: RecentItemKind,
    /// Stable identifier for the origin source: media location, folder path, playlist id, album/artist key.
    pub source_id: String,
    /// Display title for the recent entry.
    pub title: String,
    /// Optional subtitle (artist name for albums, media caption for single items).
    pub subtitle: Option<String>,
    /// Optional WinRT access-cache token; kept for schema compatibility, always `None` on Linux.
    pub token: Option<String>,
}

impl QueueOrigin {
    /// Creates an origin from its parts (`new QueueOrigin(kind, sourceId, title, subtitle, token)`).
    #[must_use]
    pub fn new(
        kind: RecentItemKind,
        source_id: impl Into<String>,
        title: impl Into<String>,
        subtitle: Option<String>,
        token: Option<String>,
    ) -> Self {
        Self {
            kind,
            source_id: source_id.into(),
            title: title.into(),
            subtitle,
            token,
        }
    }

    /// True when each track change should be recorded as its own `SingleMedia` entry.
    ///
    /// That is the case for a single opened file, and for a "loose" collection with no source path (a
    /// multi-file drop): there is no container worth remembering.
    #[must_use]
    pub fn track_items_individually(&self) -> bool {
        self.kind == RecentItemKind::SingleMedia
            || (self.kind == RecentItemKind::MediaCollection && self.source_id.is_empty())
    }

    /// The origin to stamp onto queue slots, or `None` when items are tracked individually.
    ///
    /// Upstream writes this filter three times (`QueueItemViewModel` constructor, `QueueSession.SetOrigin`,
    /// `QueueSession.WrapMediaItems`); it lives here once so the rule cannot drift.
    #[must_use]
    pub fn container_origin(&self) -> Option<Self> {
        if self.track_items_individually() {
            None
        } else {
            Some(self.clone())
        }
    }

    /// Creates an origin for a single media item (`ForSingleMedia`).
    ///
    /// Upstream reads `media.Location`, `media.Name` and `media.Caption`; the port takes the same three
    /// strings so the model layer does not depend on `MediaViewModel`.
    #[must_use]
    pub fn single_media(
        location: impl Into<String>,
        name: impl Into<String>,
        caption: impl Into<String>,
    ) -> Self {
        let caption = caption.into();
        Self {
            kind: RecentItemKind::SingleMedia,
            source_id: location.into(),
            title: name.into(),
            subtitle: if caption.is_empty() { None } else { Some(caption) },
            token: None,
        }
    }

    /// Creates an origin for a library-wide queue, which records each track individually
    /// (`ForLibraryQueue` is an alias of `ForSingleMedia` upstream).
    #[must_use]
    pub fn library_queue(
        location: impl Into<String>,
        name: impl Into<String>,
        caption: impl Into<String>,
    ) -> Self {
        Self::single_media(location, name, caption)
    }

    /// Creates an origin for a folder or playlist-file container (`ForMediaCollection`).
    ///
    /// A `None` source path is stored as `""`, which is what makes the origin
    /// [track items individually](Self::track_items_individually).
    #[must_use]
    pub fn media_collection(
        title: impl Into<String>,
        source_path: Option<&str>,
        token: Option<String>,
    ) -> Self {
        Self {
            kind: RecentItemKind::MediaCollection,
            source_id: source_path.unwrap_or_default().to_string(),
            title: title.into(),
            subtitle: None,
            token,
        }
    }

    /// Creates an origin for a durable user playlist (`ForPlaylist`).
    #[must_use]
    pub fn playlist(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind: RecentItemKind::Playlist,
            source_id: id.into(),
            title: name.into(),
            subtitle: None,
            token: None,
        }
    }

    /// Creates an origin for an album (`ForAlbum`), with the artist name as subtitle.
    #[must_use]
    pub fn album(
        album_key: impl Into<String>,
        name: impl Into<String>,
        artist_name: impl Into<String>,
    ) -> Self {
        Self {
            kind: RecentItemKind::Album,
            source_id: album_key.into(),
            title: name.into(),
            subtitle: Some(artist_name.into()),
            token: None,
        }
    }

    /// Creates an origin for an artist (`ForArtist`).
    #[must_use]
    pub fn artist(artist_key: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            kind: RecentItemKind::Artist,
            source_id: artist_key.into(),
            title: name.into(),
            subtitle: None,
            token: None,
        }
    }

    /// Returns this origin with a new access token (`origin with { Token = token }`).
    #[must_use]
    pub fn with_token(mut self, token: Option<String>) -> Self {
        self.token = token;
        self
    }

    /// True when this origin refers to the same container as `kind`/`source_id` (`Matches`).
    ///
    /// Individually tracked origins never match: there is no container to re-enter.
    #[must_use]
    pub fn matches(&self, kind: RecentItemKind, source_id: &str) -> bool {
        self.kind == kind
            && !self.track_items_individually()
            && normalize_location(&self.source_id) == normalize_location(source_id)
    }

    /// The dedupe key for this origin (`GetEntryId`).
    ///
    /// Uses [`Self::source_id`] when it is non-empty, else the title — a loose multi-file collection has no
    /// path, so its title is the only stable key.
    #[must_use]
    pub fn entry_id(&self) -> String {
        let key = if self.source_id.is_empty() {
            &self.title
        } else {
            &self.source_id
        };
        Self::entry_id_for(self.kind, key)
    }

    /// The dedupe key for an arbitrary kind and source/title key (`QueueOrigin.GetEntryId(kind, key)`).
    ///
    /// Format: `"{kind as int}|{normalized key}"`. The integer prefix is why [`RecentItemKind`]'s
    /// discriminants are pinned.
    #[must_use]
    pub fn entry_id_for(kind: RecentItemKind, source_or_title_key: &str) -> String {
        format!("{}|{}", kind.as_i32(), normalize_location(source_or_title_key))
    }
}

/// Normalizes a location or source key for comparison (`QueueOrigin.NormalizeLocation`).
///
/// Upstream lowercases file paths but leaves absolute non-file URIs untouched, because the path part of a
/// file path is case-insensitive on Windows while a URL's is not. The Rust port reproduces the distinction
/// without a URI library:
///
/// - empty stays empty;
/// - an absolute URI with a scheme other than `file` (and not a single-letter Windows drive) is returned
///   unchanged;
/// - everything else is lowercased.
///
/// The lowercasing is Unicode-aware, like `ToLowerInvariant`, so the only divergence from .NET is in the
/// handful of characters whose invariant case folding differs from Rust's `to_lowercase`.
#[must_use]
pub fn normalize_location(location: &str) -> String {
    if location.is_empty() {
        return String::new();
    }

    if is_non_file_absolute_uri(location) {
        return location.to_string();
    }

    location.to_lowercase()
}

/// True when `text` parses as an absolute URI whose scheme is not `file`.
///
/// Windows drive paths (`C:\Folder`, `C:/Folder`, `C|/Folder`) look like URIs with a one-letter scheme, and
/// .NET classifies them as file URIs, so they are excluded explicitly.
fn is_non_file_absolute_uri(text: &str) -> bool {
    let Some(colon) = text.find(':') else {
        return false;
    };
    let scheme = &text[..colon];
    if scheme.is_empty() || scheme.len() > 64 {
        return false;
    }
    let mut chars = scheme.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
        return false;
    }

    // `file:` is a file URI; a one-letter scheme followed by a path separator is a Windows drive.
    if scheme.eq_ignore_ascii_case("file") {
        return false;
    }
    if scheme.len() == 1 {
        let rest = &text[colon + 1..];
        if rest.starts_with(['\\', '/', '|']) {
            return false;
        }
    }

    // A URI needs something after the colon; `scheme:` alone is not absolute.
    text.len() > colon + 1
}

/// The minimal queue slot: a media handle plus its container origin (`QueueItemViewModel` data half).
///
/// P5-B3 replaces this with the real view-model slot; the session logic is written against [`QueueSlot`] so
/// both work unchanged. The media entity is a generic handle because `MediaViewModel` does not exist yet —
/// callers use `Arc<MediaEntity>`.
#[derive(Debug, PartialEq, Eq)]
pub struct MediaSlot<M> {
    media: Arc<M>,
    origin: Option<QueueOrigin>,
}

impl<M> MediaSlot<M> {
    /// Wraps a media handle, keeping the origin only when it is a container origin
    /// (`QueueItemViewModel(media, origin)`).
    #[must_use]
    pub fn new(media: Arc<M>, origin: Option<QueueOrigin>) -> Self {
        Self {
            media,
            origin: origin.as_ref().and_then(QueueOrigin::container_origin),
        }
    }

    /// The media this slot plays.
    #[must_use]
    pub fn media(&self) -> &Arc<M> {
        &self.media
    }
}

impl<M> QueueSlot for MediaSlot<M> {
    fn origin(&self) -> Option<&QueueOrigin> {
        self.origin.as_ref()
    }

    fn set_origin(&mut self, origin: Option<QueueOrigin>) {
        self.origin = origin;
    }
}

/// An active play queue (`QueueSession` upstream).
///
/// Slots are shared behind [`Arc`], so a session copied from another shares its slots and therefore its slot
/// identity; `current_index` is a plain index because upstream stores it separately and lets it drift out of
/// range (it is `-1` for "nothing active" and is never clamped).
#[derive(Debug)]
pub struct QueueSession<S: QueueSlot> {
    items: Vec<Arc<S>>,
    current_index: i32,
    shuffle_mode: bool,
    session_id: SessionId,
    shuffle_backup: Option<ShuffleBackup<S>>,
    neighboring_files_query: Option<Arc<dyn NeighboringFilesQuery>>,
}

impl<S: QueueSlot> Clone for QueueSession<S> {
    /// Shares the slot handles; the session-scoped state is copied.
    fn clone(&self) -> Self {
        Self {
            items: self.items.clone(),
            current_index: self.current_index,
            shuffle_mode: self.shuffle_mode,
            session_id: self.session_id,
            shuffle_backup: self.shuffle_backup.clone(),
            neighboring_files_query: self.neighboring_files_query.clone(),
        }
    }
}

impl<S: QueueSlot> QueueSession<S> {
    /// Builds a session from slots, inheriting session-scoped state from `reference`
    /// (`QueueSession(IReadOnlyList<QueueItemViewModel>, reference)`).
    ///
    /// `current_index` starts at `-1`: a list of items is not a playing queue until something is selected.
    #[must_use]
    pub fn new(items: Vec<Arc<S>>, reference: Option<&Self>) -> Self {
        Self {
            items,
            current_index: -1,
            shuffle_mode: reference.is_some_and(|r| r.shuffle_mode),
            session_id: reference.map_or_else(SessionId::new, |r| r.session_id),
            shuffle_backup: reference.and_then(|r| r.shuffle_backup.clone()),
            neighboring_files_query: reference.and_then(|r| r.neighboring_files_query.clone()),
        }
    }

    /// Builds a session with an explicit current index (`QueueSession(int, items, reference)`).
    #[must_use]
    pub fn with_current_index(index: i32, items: Vec<Arc<S>>, reference: Option<&Self>) -> Self {
        let mut session = Self::new(items, reference);
        session.current_index = index;
        session
    }

    /// Builds a single-item session whose current index is `0` (`QueueSession(currentItem, reference)`).
    #[must_use]
    pub fn single(item: Arc<S>, reference: Option<&Self>) -> Self {
        Self::with_current_index(0, vec![item], reference)
    }

    /// Builds a session and selects `current` by slot identity (`QueueSession(currentItem, items, reference)`).
    ///
    /// Identity, not equality: a queue may hold the same media twice, and the caller means one specific slot.
    /// A slot that is not in `items` leaves the index at `-1`, matching `List.IndexOf`.
    #[must_use]
    pub fn from_current_item(current: &Arc<S>, items: Vec<Arc<S>>, reference: Option<&Self>) -> Self {
        let index = items
            .iter()
            .position(|slot| Arc::ptr_eq(slot, current))
            .map_or(-1, |index| i32::try_from(index).unwrap_or(i32::MAX));
        Self::with_current_index(index, items, reference)
    }

    /// Copies a session, keeping its items and current index (`QueueSession(QueueSession reference)`).
    #[must_use]
    pub fn copy_of(reference: &Self) -> Self {
        let mut session = Self::new(reference.items.clone(), Some(reference));
        session.current_index = reference.current_index;
        session
    }

    /// The queue's slots, in play order.
    #[must_use]
    pub fn items(&self) -> &[Arc<S>] {
        &self.items
    }

    /// Mutable access to the slot list, for shuffle and enqueue/remove operations.
    ///
    /// Upstream exposes `List<QueueItemViewModel>` directly; the port keeps the field private so the index and
    /// shuffle backup invariants stay visible in one place, but the operations (`RemoveAt`, `Insert`) are
    /// identical.
    #[must_use]
    pub fn items_mut(&mut self) -> &mut Vec<Arc<S>> {
        &mut self.items
    }

    /// Replaces the slot list wholesale.
    pub fn set_items(&mut self, items: Vec<Arc<S>>) {
        self.items = items;
    }

    /// The index of the current slot, or `-1` when nothing is active.
    #[must_use]
    pub fn current_index(&self) -> i32 {
        self.current_index
    }

    /// Sets the current index without validating it, like the upstream property setter.
    pub fn set_current_index(&mut self, index: i32) {
        self.current_index = index;
    }

    /// The current slot, or `None` when the index is `-1` or out of range.
    #[must_use]
    pub fn current_item(&self) -> Option<&Arc<S>> {
        usize::try_from(self.current_index)
            .ok()
            .and_then(|index| self.items.get(index))
    }

    /// True when the queue has no slots.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Whether shuffle mode is on.
    #[must_use]
    pub fn shuffle_mode(&self) -> bool {
        self.shuffle_mode
    }

    /// Turns shuffle mode on or off.
    pub fn set_shuffle_mode(&mut self, shuffle_mode: bool) {
        self.shuffle_mode = shuffle_mode;
    }

    /// The session identifier.
    #[must_use]
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    /// Replaces the session identifier (the coordinator mints a new one when playback starts).
    pub fn set_session_id(&mut self, session_id: SessionId) {
        self.session_id = session_id;
    }

    /// True when a shuffle backup exists and the original order can be restored.
    #[must_use]
    pub fn can_restore_from_shuffle(&self) -> bool {
        self.shuffle_backup.is_some()
    }

    /// The shuffle backup, if any.
    #[must_use]
    pub fn shuffle_backup(&self) -> Option<&ShuffleBackup<S>> {
        self.shuffle_backup.as_ref()
    }

    /// The mutable shuffle backup, if any (`UpdateShuffleBackup` edits it in place).
    #[must_use]
    pub fn shuffle_backup_mut(&mut self) -> Option<&mut ShuffleBackup<S>> {
        self.shuffle_backup.as_mut()
    }

    /// Replaces or clears the shuffle backup.
    pub fn set_shuffle_backup(&mut self, backup: Option<ShuffleBackup<S>>) {
        self.shuffle_backup = backup;
    }

    /// The neighboring-files query used for single-file navigation, if attached.
    #[must_use]
    pub fn neighboring_files_query(&self) -> Option<&Arc<dyn NeighboringFilesQuery>> {
        self.neighboring_files_query.as_ref()
    }

    /// Attaches or detaches the neighboring-files query.
    pub fn set_neighboring_files_query(&mut self, query: Option<Arc<dyn NeighboringFilesQuery>>) {
        self.neighboring_files_query = query;
    }

    /// Stamps a container origin onto every slot (`QueueSession.SetOrigin`).
    ///
    /// An individually tracked origin clears the slots' origins instead, because those items are recorded one
    /// by one and must not look like they came from a container.
    ///
    /// A slot shared with another session keeps its current origin: upstream mutates the shared
    /// `QueueItemViewModel` in place, but the port cannot mutate a shared [`Arc`] without replacing it and
    /// breaking slot identity (which `current_item` and duplicate-slot removal rely on). Every call site
    /// stamps a freshly built session, so the two behaviours only differ in a case that does not occur.
    pub fn set_origin(&mut self, origin: Option<&QueueOrigin>) {
        let container = origin.and_then(QueueOrigin::container_origin);
        for slot in &mut self.items {
            if let Some(slot) = Arc::get_mut(slot) {
                slot.set_origin(container.clone());
            }
        }
    }
}

impl<S: QueueSlot> Default for QueueSession<S> {
    /// The empty session (`new QueueSession()`): no items, index `-1`, a fresh session id.
    fn default() -> Self {
        Self::new(Vec::new(), None)
    }
}

/// Backup data for shuffle, so the original order can be restored (`ShuffleBackup`).
///
/// `removals` records slots removed while shuffled; restoring drops them from the original order too, which
/// is how a removal made during shuffle survives turning shuffle off.
#[derive(Debug)]
pub struct ShuffleBackup<S: QueueSlot> {
    original_items: Vec<Arc<S>>,
    removals: Vec<Arc<S>>,
}

impl<S: QueueSlot> ShuffleBackup<S> {
    /// Creates a backup of `original_items` with no removals yet.
    #[must_use]
    pub fn new(original_items: Vec<Arc<S>>) -> Self {
        Self {
            original_items,
            removals: Vec::new(),
        }
    }

    /// Creates a backup with existing removals (`new ShuffleBackup(items, removals)`).
    #[must_use]
    pub fn with_removals(original_items: Vec<Arc<S>>, removals: Vec<Arc<S>>) -> Self {
        Self {
            original_items,
            removals,
        }
    }

    /// The pre-shuffle slot order.
    #[must_use]
    pub fn original_items(&self) -> &[Arc<S>] {
        &self.original_items
    }

    /// Mutable access to the pre-shuffle order (replace/insert during queue edits).
    #[must_use]
    pub fn original_items_mut(&mut self) -> &mut Vec<Arc<S>> {
        &mut self.original_items
    }

    /// Slots removed while shuffled.
    #[must_use]
    pub fn removals(&self) -> &[Arc<S>] {
        &self.removals
    }

    /// Mutable access to the removal list (`UpdateShuffleBackup` appends here).
    #[must_use]
    pub fn removals_mut(&mut self) -> &mut Vec<Arc<S>> {
        &mut self.removals
    }

    /// The position of `slot` in the pre-shuffle order, by slot identity.
    #[must_use]
    pub fn index_of(&self, slot: &Arc<S>) -> Option<usize> {
        self.original_items
            .iter()
            .position(|item| Arc::ptr_eq(item, slot))
    }
}

impl<S: QueueSlot> Clone for ShuffleBackup<S> {
    /// Clones the handles, not the slots (a session copy shares its backup contents).
    fn clone(&self) -> Self {
        Self {
            original_items: self.original_items.clone(),
            removals: self.removals.clone(),
        }
    }
}

/// Result of a next/previous navigation decision (`PlaybackNavigationResult`).
///
/// `updated_queue` is only set when navigation had to rebuild the queue (walking into a neighboring folder);
/// otherwise the caller keeps playing from the session it already has.
#[derive(Debug)]
pub struct PlaybackNavigationResult<S: QueueSlot> {
    next_item: Arc<S>,
    updated_queue: Option<QueueSession<S>>,
}

impl<S: QueueSlot> PlaybackNavigationResult<S> {
    /// A result that plays `next_item` from the current queue.
    #[must_use]
    pub fn new(next_item: Arc<S>) -> Self {
        Self {
            next_item,
            updated_queue: None,
        }
    }

    /// A result that also replaces the queue (`new PlaybackNavigationResult(updatedQueue, nextItem)`).
    #[must_use]
    pub fn with_queue(updated_queue: QueueSession<S>, next_item: Arc<S>) -> Self {
        Self {
            next_item,
            updated_queue: Some(updated_queue),
        }
    }

    /// The slot to play next.
    #[must_use]
    pub fn next_item(&self) -> &Arc<S> {
        &self.next_item
    }

    /// The rebuilt queue, when navigation crossed a folder boundary.
    #[must_use]
    pub fn updated_queue(&self) -> Option<&QueueSession<S>> {
        self.updated_queue.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(name: &str) -> Arc<MediaSlot<String>> {
        Arc::new(MediaSlot::new(Arc::new(name.to_string()), None))
    }

    #[test]
    fn default_session_is_empty_with_a_fresh_id() {
        let session = QueueSession::<MediaSlot<String>>::default();
        assert!(session.is_empty());
        assert_eq!(session.current_index(), -1);
        assert!(session.current_item().is_none());
        assert!(!session.session_id().is_empty());
        assert!(!session.shuffle_mode());
        assert!(!session.can_restore_from_shuffle());
        assert!(session.neighboring_files_query().is_none());

        // Two default sessions are distinct, like two `Guid.NewGuid()` calls.
        assert_ne!(
            session.session_id(),
            QueueSession::<MediaSlot<String>>::default().session_id()
        );
    }

    #[test]
    fn single_item_constructor_selects_index_zero() {
        let item = slot("song1");
        let session = QueueSession::single(Arc::clone(&item), None);
        assert_eq!(session.items().len(), 1);
        assert_eq!(session.current_index(), 0);
        assert!(Arc::ptr_eq(session.current_item().expect("current"), &item));
        assert!(!session.is_empty());
    }

    #[test]
    fn item_list_constructor_leaves_nothing_selected() {
        let session = QueueSession::new(vec![slot("song1"), slot("song2")], None);
        assert_eq!(session.items().len(), 2);
        assert_eq!(session.current_index(), -1);
        assert!(session.current_item().is_none());
    }

    #[test]
    fn current_item_constructor_matches_by_slot_identity_not_equality() {
        // Two slots holding the same media: the caller means the second one.
        let media = Arc::new("song1".to_string());
        let first = Arc::new(MediaSlot::new(Arc::clone(&media), None));
        let second = Arc::new(MediaSlot::new(Arc::clone(&media), None));
        let session = QueueSession::from_current_item(&second, vec![first, Arc::clone(&second)], None);

        assert_eq!(session.current_index(), 1);
        assert!(Arc::ptr_eq(session.current_item().expect("current"), &second));

        // A slot that is not in the list leaves the index at -1, like List.IndexOf.
        let stray = slot("song9");
        let missing = QueueSession::from_current_item(&stray, vec![slot("song1")], None);
        assert_eq!(missing.current_index(), -1);
    }

    #[test]
    fn copy_inherits_session_state_and_shares_slots() {
        let origin = QueueOrigin::media_collection("FolderA", Some("C:\\FolderA"), None);
        let first = Arc::new(MediaSlot::new(
            Arc::new("song1".to_string()),
            Some(origin.clone()),
        ));
        let second = Arc::new(MediaSlot::new(
            Arc::new("song2".to_string()),
            Some(origin.clone()),
        ));
        let mut original =
            QueueSession::with_current_index(0, vec![Arc::clone(&first), Arc::clone(&second)], None);
        original.set_shuffle_mode(true);

        let copy = QueueSession::copy_of(&original);
        assert_eq!(copy.session_id(), original.session_id());
        assert_eq!(copy.current_index(), 0);
        assert!(copy.shuffle_mode());
        // Slots are shared, so identity survives the copy.
        assert!(Arc::ptr_eq(&copy.items()[0], &first));
        assert!(Arc::ptr_eq(&copy.items()[1], &second));
        assert_eq!(copy.items()[0].origin(), Some(&origin));

        // A list copy without the reference keeps a new session id but still shares slots.
        let detached = QueueSession::with_current_index(1, original.items().to_vec(), None);
        assert_ne!(detached.session_id(), original.session_id());
        assert!(Arc::ptr_eq(&detached.items()[0], &first));
    }

    #[test]
    fn set_origin_stamps_only_container_origins() {
        let folder = QueueOrigin::media_collection("FolderA", Some("C:\\FolderA"), None);
        let mut session = QueueSession::new(vec![slot("song1"), slot("song2")], None);
        session.set_origin(Some(&folder));
        assert_eq!(session.items()[0].origin(), Some(&folder));
        assert_eq!(session.items()[1].origin(), Some(&folder));

        // An individually tracked origin clears the slots instead.
        let single = QueueOrigin::single_media("C:\\a.mp3", "a", "");
        session.set_origin(Some(&single));
        assert_eq!(session.items()[0].origin(), None);
        assert_eq!(session.items()[1].origin(), None);

        // And so does no origin at all.
        session.set_origin(Some(&folder));
        session.set_origin(None);
        assert_eq!(session.items()[0].origin(), None);
    }

    #[test]
    fn media_slot_drops_individually_tracked_origins() {
        let single = QueueOrigin::single_media("C:\\a.mp3", "a", "");
        let media = Arc::new("a".to_string());
        let slot = MediaSlot::new(Arc::clone(&media), Some(single));
        assert_eq!(
            slot.origin(),
            None,
            "single-media origins are not container origins"
        );
        assert!(Arc::ptr_eq(slot.media(), &media));

        let loose = QueueOrigin::media_collection("Loose", None, None);
        assert_eq!(
            MediaSlot::new(Arc::new("b".to_string()), Some(loose)).origin(),
            None
        );
    }

    #[test]
    fn shuffle_backup_tracks_original_order_and_removals() {
        let first = slot("song1");
        let second = slot("song2");
        let mut backup = ShuffleBackup::new(vec![Arc::clone(&first), Arc::clone(&second)]);
        assert_eq!(backup.index_of(&second), Some(1));
        assert_eq!(backup.index_of(&slot("song3")), None);
        assert!(backup.removals().is_empty());

        backup.removals_mut().push(Arc::clone(&first));
        backup.original_items_mut().remove(0);
        assert_eq!(backup.removals().len(), 1);
        assert_eq!(backup.index_of(&second), Some(0));

        let cloned = backup.clone();
        assert_eq!(cloned.original_items().len(), 1);
        assert!(Arc::ptr_eq(&cloned.original_items()[0], &second));
    }

    #[test]
    fn navigation_result_carries_an_optional_queue() {
        let item = slot("song1");
        let plain = PlaybackNavigationResult::new(Arc::clone(&item));
        assert!(Arc::ptr_eq(plain.next_item(), &item));
        assert!(plain.updated_queue().is_none());

        let queue = QueueSession::single(Arc::clone(&item), None);
        let rebuilt = PlaybackNavigationResult::with_queue(queue, Arc::clone(&item));
        assert_eq!(rebuilt.updated_queue().expect("queue").items().len(), 1);
    }

    #[test]
    fn entry_id_matches_insensitively_for_paths_and_ordinal_for_non_file_uris() {
        let folder = QueueOrigin::entry_id_for(RecentItemKind::MediaCollection, r"C:\Folder");
        let same_case = QueueOrigin::entry_id_for(RecentItemKind::MediaCollection, r"c:\folder");
        let other_folder = QueueOrigin::entry_id_for(RecentItemKind::MediaCollection, r"C:\OtherFolder");
        let other_kind = QueueOrigin::entry_id_for(RecentItemKind::Playlist, r"C:\Folder");
        assert_eq!(folder, "1|c:\\folder");
        assert_eq!(folder, same_case);
        assert_ne!(folder, other_folder);
        assert_ne!(folder, other_kind);

        // A URL keeps its case: the path part of an HTTP URI is case-sensitive.
        let url = QueueOrigin::entry_id_for(RecentItemKind::SingleMedia, "https://example.com/Track.mp3");
        let lower_url =
            QueueOrigin::entry_id_for(RecentItemKind::SingleMedia, "https://example.com/track.mp3");
        assert_eq!(url, "0|https://example.com/Track.mp3");
        assert_ne!(url, lower_url);

        // `file:` URIs are paths in disguise and are still lowercased.
        assert_eq!(
            QueueOrigin::entry_id_for(RecentItemKind::SingleMedia, "file:///Music/Track.flac"),
            "0|file:///music/track.flac"
        );
        // Empty stays empty; no trailing separator is appended.
        assert_eq!(
            QueueOrigin::entry_id_for(RecentItemKind::MediaCollection, ""),
            "1|"
        );
    }

    #[test]
    fn normalize_location_leaves_absolute_non_file_uris_untouched() {
        assert_eq!(normalize_location(""), "");
        assert_eq!(normalize_location(r"C:\Music\Track.flac"), r"c:\music\track.flac");
        assert_eq!(normalize_location(r"c:/Music/Track.flac"), r"c:/music/track.flac");
        assert_eq!(normalize_location(r"C|/Music/Track.flac"), r"c|/music/track.flac");
        assert_eq!(
            normalize_location(r"\\server\share\Track.flac"),
            r"\\server\share\track.flac"
        );
        assert_eq!(
            normalize_location("https://Example.COM/Path"),
            "https://Example.COM/Path"
        );
        assert_eq!(normalize_location("ftp://User@Host/File"), "ftp://User@Host/File");
        assert_eq!(
            normalize_location("file:///Music/Track.flac"),
            "file:///music/track.flac"
        );
        assert_eq!(
            normalize_location("FILE:///Music/Track.flac"),
            "file:///music/track.flac"
        );
        // Not a scheme: relative names, bare words and a colon without a URI body are lowercased or kept.
        assert_eq!(normalize_location("Midnight City"), "midnight city");
        assert_eq!(normalize_location("https:"), "https:");
    }

    #[test]
    fn track_items_individually_holds_for_single_media_and_loose_collections() {
        let loose = QueueOrigin::media_collection("Loose", None, None);
        let folder = QueueOrigin::media_collection("FolderA", Some(r"C:\FolderA"), None);
        let single = QueueOrigin::single_media(r"C:\a.mp3", "a", "");
        assert!(loose.track_items_individually());
        assert!(!folder.track_items_individually());
        assert!(single.track_items_individually());

        // A library queue is a single-media origin, so it is tracked per track too.
        assert!(QueueOrigin::library_queue(r"C:\a.mp3", "a", "Artist").track_items_individually());
        assert!(!QueueOrigin::playlist("id", "Name").track_items_individually());
        assert!(!QueueOrigin::album("key", "Album", "Artist").track_items_individually());
        assert!(!QueueOrigin::artist("key", "Artist").track_items_individually());
    }

    #[test]
    fn entry_id_uses_source_id_unless_empty_then_title() {
        let single = QueueOrigin::single_media(r"C:\Music\a.mp3", "Song A", "");
        assert_eq!(single.entry_id(), "0|c:\\music\\a.mp3");
        assert_eq!(single.subtitle, None, "an empty caption is no subtitle");
        assert_eq!(single.title, "Song A");

        let with_caption = QueueOrigin::single_media(r"C:\Music\a.mp3", "Song A", "00:04:00");
        assert_eq!(with_caption.subtitle.as_deref(), Some("00:04:00"));

        let loose = QueueOrigin::media_collection("Dropped Files", None, None);
        assert_eq!(
            loose.entry_id(),
            "1|dropped files",
            "no source path falls back to the title"
        );

        let album = QueueOrigin::album("M83|Hurry Up", "Hurry Up", "M83");
        assert_eq!(album.entry_id(), "3|m83|hurry up");
        assert_eq!(album.subtitle.as_deref(), Some("M83"));

        // `entry_id` is `entry_id_for` with the origin's own kind and key.
        let folder = QueueOrigin::media_collection("Folder", Some(r"C:\Folder"), None);
        assert_eq!(
            folder.entry_id(),
            QueueOrigin::entry_id_for(RecentItemKind::MediaCollection, r"C:\Folder")
        );
        assert_eq!(folder.subtitle, None);
        assert_eq!(folder.token, None);
    }

    #[test]
    fn matches_requires_the_same_container_kind_and_normalized_source() {
        let folder = QueueOrigin::media_collection("Folder", Some(r"C:\Folder"), None);
        assert!(folder.matches(RecentItemKind::MediaCollection, r"c:\folder"));
        assert!(!folder.matches(RecentItemKind::MediaCollection, r"C:\Other"));
        assert!(!folder.matches(RecentItemKind::Playlist, r"C:\Folder"));

        // Individually tracked origins never match, even with the same source.
        let single = QueueOrigin::single_media(r"C:\Folder", "Folder", "");
        assert!(!single.matches(RecentItemKind::SingleMedia, r"C:\Folder"));
        let loose = QueueOrigin::media_collection("Loose", None, None);
        assert!(!loose.matches(RecentItemKind::MediaCollection, ""));

        // URLs compare verbatim, paths ignore case: a collection origin whose source is a URL only
        // matches the exact same spelling.
        let playlist = QueueOrigin::playlist("https://example.com/List", "List");
        assert!(playlist.matches(RecentItemKind::Playlist, "https://example.com/List"));
        assert!(!playlist.matches(RecentItemKind::Playlist, "https://example.com/list"));
    }

    #[test]
    fn constructors_set_the_fields_upstream_sets() {
        let folder = QueueOrigin::media_collection("Holiday", Some(r"C:\Photos"), Some("token".to_string()));
        assert_eq!(folder.kind, RecentItemKind::MediaCollection);
        assert_eq!(folder.source_id, r"C:\Photos");
        assert_eq!(folder.token.as_deref(), Some("token"));

        let playlist = QueueOrigin::playlist("pl_1", "Road Trip");
        assert_eq!(
            (playlist.kind, playlist.source_id.as_str()),
            (RecentItemKind::Playlist, "pl_1")
        );
        assert_eq!(playlist.subtitle, None);

        let artist = QueueOrigin::artist("M83", "M83");
        assert_eq!(
            (artist.kind, artist.source_id.as_str()),
            (RecentItemKind::Artist, "M83")
        );
    }

    #[test]
    fn session_ids_format_like_guids() {
        let id = SessionId::new();
        let text = id.to_string();
        assert_eq!(text.len(), 36);
        assert_eq!(text.parse::<SessionId>().unwrap(), id);
        assert_eq!(
            SessionId::EMPTY.to_string(),
            "00000000-0000-0000-0000-000000000000"
        );
        assert!(SessionId::EMPTY.is_empty());
        assert_eq!(
            "00000000-0000-0000-0000-000000000000"
                .parse::<SessionId>()
                .unwrap(),
            SessionId::EMPTY
        );
        assert!("not-a-guid".parse::<SessionId>().is_err());
    }
}
