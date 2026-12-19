//! Recent-media tracking (`RecentMediaCoordinator`).
//!
//! The coordinator is the single writer of [`RecentContext`]. It persists at most [`MAX_RECENT_ITEMS`] played
//! origins through [`DatabaseService`], hydrates them on load (reusing live library/playlist instances when they
//! exist and placeholders otherwise), and records each `QueueSessionStartedMessage` using
//! [`QueueOrigin::entry_id`] as the dedupe key. A deferred origin upgrade (`replaced_entry_id`) replaces the
//! temporary `SingleMedia` entry atomically, both in the published snapshot and in SQLite.
//!
//! Upstream is async (`Task`, `SemaphoreSlim`/`Lock`); the Linux core has no async runtime and confines the
//! coordinator to the UI thread. Loading is therefore a three-step pump that the app can drive on its blocking
//! pool without any lock being held across messenger dispatch:
//!
//! 1. [`RecentMediaCoordinator::begin_load`] decides whether a load should start and returns a [`RecentLoadJob`].
//! 2. [`RecentLoadJob::run`] performs the synchronous [`DatabaseService::load_recent_entries`] call (it is
//!    `Send`, so the app may run it on a worker thread).
//! 3. [`RecentMediaCoordinator::apply_load`] hydrates the result on the UI thread if its generation is still
//!    current, atomically swaps the immutable snapshot and publishes it to [`RecentContext`].
//!
//! [`RecentMediaCoordinator::load`] is the synchronous convenience for a single call (used by tests and when the
//! caller is happy to read `<= 100` rows inline).
//!
//! # View-model seam
//!
//! The concrete recent card types (`RecentMediaItemViewModel`, `MediaCollectionViewModel`, `PlaylistViewModel`,
//! `AlbumViewModel`, `ArtistViewModel`) arrive in P5-B3. This module therefore works through [`RecentItem`],
//! [`RecentMedia`], [`RecentPlaylist`] and [`RecentItemFactory`]. The factory supplies live lookups and
//! constructors; the default methods on [`RecentItemFactory`] implement the shared resolution and hydration
//! rules.
//!
//! # Linux deviations (documented in `context/architecture.md`)
//!
//! - Windows' MRU / `FutureAccessList` tokens do not exist. The persisted `token` is the origin's token for
//!   container entries and normally `None` for `SingleMedia`; hydrating a single-media item never calls
//!   `SetTokenAsync`.
//! - `PlaylistsContext` stores shared playlist handles (`Arc<Playlist>`), and `Named::name` returns `&str`, so a
//!   playlist rename arrives as `CollectionChange::Replace` (same id). The coordinator updates the recent card to
//!   the new live handle.
//! - The coordinator is UI-thread-only; its immutable snapshots are published by swapping a fresh `Vec`, so
//!   readers never observe a partially updated list.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::collections::CollectionChange;
use crate::enums::RecentItemKind;
use crate::messages::QueueSessionStartedMessage;
use crate::messaging::{MessageBus, PropertyChangedMessage, Subscription};
use crate::models::{MusicLibrary, Named, QueueOrigin, RecentEntryDto};
use crate::runtime::errors::DatabaseError;
use crate::services::DatabaseService;
use crate::state::{GeneralSettingsContext, PlaylistsContext, RecentContext, SubscriptionId};
use crate::time::DateTimeOffset;

/// The maximum number of recent entries retained (`RecentContext.MaxRecentItems` == 100).
pub const MAX_RECENT_ITEMS: usize = 100;

/// A live media object wrapped by a single-media recent card (`MediaViewModel`).
pub trait RecentMedia: 'static {
    /// Whether full metadata/probe details have been loaded (`MediaViewModel.DetailsLoaded`).
    fn details_loaded(&self) -> bool;
}

/// A playlist entity stored in [`PlaylistsContext`] (`PlaylistViewModel`).
pub trait RecentPlaylist: Named + 'static {
    /// The playlist's stable id (`PlaylistViewModel.Id`).
    fn id(&self) -> &str;
}

/// One card in the recent list (`IRecentItem`).
///
/// The five concrete card types implement this trait; the coordinator never downcasts. `kind` is the
/// discriminator upstream obtains through runtime type checks.
pub trait RecentItem<M>: Named + 'static {
    /// The kind of recent entry this card represents.
    fn kind(&self) -> RecentItemKind;

    /// The wrapped media for single-media cards (`RecentMediaItemViewModel.Media`).
    fn media(&self) -> Option<&Arc<M>>;

    /// The current platform access/folder token, when the card carries one.
    fn token(&self) -> Option<String>;

    /// Replaces the card's token (`MediaCollectionViewModel.Token`).
    fn set_token(&self, token: Option<String>);

    /// Whether this card is the queue's active item (`RecentMediaItemViewModel.IsMediaActive`).
    ///
    /// Only the single-media card answers `true`; the containers report through their own commands.
    fn is_media_active(&self) -> bool {
        false
    }

    /// Whether this card can be played (`CanPlayItem`).
    ///
    /// A container with no items (an album whose library entry vanished, a playlist not yet loaded) is shown as a
    /// recent card but cannot be played or queued.
    fn can_play(&self) -> bool {
        true
    }

    /// Plays this card, or toggles pause when it is already the active queue (`HomePageViewModel.PlayAsync`).
    fn play_card(&self, _bus: &MessageBus) {}

    /// The card as a shared album handle, when it is an album card (`item is AlbumViewModel`).
    ///
    /// The `Arc<Self>` receiver lets a concrete card hand back its own handle through the trait object, which a
    /// plain `&self` method cannot; the home page uses it to reach the playlist/album/artist operations without
    /// the coordinator naming the view-model types.
    fn to_album(self: Arc<Self>) -> Option<Arc<crate::view_models::AlbumViewModel>> {
        let _ = self;
        None
    }

    /// The card as a shared artist handle, when it is an artist card.
    fn to_artist(self: Arc<Self>) -> Option<Arc<crate::view_models::ArtistViewModel>> {
        let _ = self;
        None
    }

    /// The card as a shared playlist handle, when it is a playlist card.
    fn to_playlist(self: Arc<Self>) -> Option<Arc<crate::view_models::PlaylistViewModel>> {
        let _ = self;
        None
    }

    /// The card as a shared collection handle, when it is a folder/playlist-file card.
    fn to_collection(self: Arc<Self>) -> Option<Arc<crate::view_models::MediaCollectionViewModel>> {
        let _ = self;
        None
    }

    /// The card as a shared single-media handle, when it is a single-media card.
    fn to_media_card(self: Arc<Self>) -> Option<Arc<crate::view_models::RecentMediaItemViewModel>> {
        let _ = self;
        None
    }

    /// Expands the card into queue slots (`HomePageViewModel.ResolveQueueItemsAsync`).
    fn queue_items(
        &self,
    ) -> Vec<Arc<crate::view_models::QueueItemViewModel<crate::view_models::MediaViewModel>>> {
        Vec::new()
    }
}

/// Creates recent cards, hydrates persisted entries, and bridges to the live library/playlist state.
///
/// The concrete implementation lives with the view models (P5-B3) or in a test double. The provided
/// [`RecentItemFactory::resolve`] and [`RecentItemFactory::hydrate`] methods port upstream's
/// `ResolveLiveItemForOrigin` and `HydrateRecentItemAsync` shared rules.
pub trait RecentItemFactory: 'static {
    /// The live media object type (`MediaViewModel`).
    type Media: RecentMedia;
    /// The music-library song entity type.
    type Song: 'static;
    /// The album entity/card type.
    type Album: RecentItem<Self::Media>;
    /// The artist entity/card type.
    type Artist: RecentItem<Self::Media>;
    /// The playlist entity/card type stored in the playlists context.
    type Playlist: RecentPlaylist + RecentItem<Self::Media>;

    /// Whether the music library is currently being fetched (`LibraryContext.IsLoadingMusic`).
    fn is_loading_music(&self) -> bool;

    /// Builds the individually tracked origin for a live media item (`QueueOrigin.ForSingleMedia`).
    fn single_media_origin(&self, media: &Arc<Self::Media>) -> QueueOrigin;

    /// Wraps a live media item in a single-media recent card (`new RecentMediaItemViewModel(media)`).
    fn wrap_media(&self, media: Arc<Self::Media>) -> Arc<dyn RecentItem<Self::Media>>;

    /// Builds a media object for a persisted single-media entry from its `source_id` (path or URI), optional
    /// platform token and optional `media_record`, applying the record's metadata and title fallback. Returns
    /// `None` when the source cannot be resolved.
    fn media_from_entry(&self, entry: &RecentEntryDto) -> Option<Arc<Self::Media>>;

    /// Finds a live music-library song by location (`MusicLibrary.FindSongByLocation`); only music songs are
    /// consulted because videos have no album/artist relational entities.
    fn find_music_song(&self, location: &str) -> Option<Arc<Self::Media>>;

    /// Creates a collection card for a folder/playlist-file/URI source (`MediaCollectionViewModel`).
    fn media_collection(
        &self,
        title: String,
        source_id: String,
        token: Option<String>,
    ) -> Arc<dyn RecentItem<Self::Media>>;

    /// Finds the live playlist with `id` in the playlists context, if any.
    fn playlist(&self, id: &str) -> Option<Arc<dyn RecentItem<Self::Media>>>;

    /// Creates a non-playable playlist placeholder carrying `title`.
    fn playlist_placeholder(&self, title: String) -> Arc<dyn RecentItem<Self::Media>>;

    /// Finds the live album with source `key`, if any.
    fn album(&self, key: &str) -> Option<Arc<dyn RecentItem<Self::Media>>>;

    /// Creates a non-playable album placeholder carrying `title` and `artist`.
    fn album_placeholder(&self, title: String, artist: String) -> Arc<dyn RecentItem<Self::Media>>;

    /// Finds the live artist with source `key`, if any.
    fn artist(&self, key: &str) -> Option<Arc<dyn RecentItem<Self::Media>>>;

    /// Creates a non-playable artist placeholder carrying `name`.
    fn artist_placeholder(&self, name: String) -> Arc<dyn RecentItem<Self::Media>>;

    /// Starts loading missing details for a single-media card (`MediaViewModel.LoadDetailsAsync`).
    ///
    /// This is fire-and-forget: production implementations must not block the UI thread.
    fn load_details(&self, media: &Arc<Self::Media>);

    /// Resolves a live card for a newly recorded origin (`ResolveLiveItemForOrigin`).
    fn resolve(
        &self,
        origin: &QueueOrigin,
        media: Option<&Arc<Self::Media>>,
    ) -> Option<Arc<dyn RecentItem<Self::Media>>> {
        match origin.kind {
            RecentItemKind::SingleMedia => media.map(|media| self.wrap_media(Arc::clone(media))),
            RecentItemKind::MediaCollection => Some(self.media_collection(
                origin.title.clone(),
                origin.source_id.clone(),
                origin.token.clone(),
            )),
            RecentItemKind::Playlist => self.playlist(&origin.source_id),
            RecentItemKind::Album => self.album(&origin.source_id).or_else(|| {
                Some(
                    self.album_placeholder(origin.title.clone(), origin.subtitle.clone().unwrap_or_default()),
                )
            }),
            RecentItemKind::Artist => self
                .artist(&origin.source_id)
                .or_else(|| Some(self.artist_placeholder(origin.title.clone()))),
        }
    }

    /// Hydrates one persisted entry, optionally reusing the card that already occupies its entry id
    /// (`HydrateRecentItemAsync`).
    fn hydrate(
        &self,
        entry: &RecentEntryDto,
        existing: Option<&Arc<dyn RecentItem<Self::Media>>>,
    ) -> Option<Arc<dyn RecentItem<Self::Media>>> {
        match entry.kind {
            RecentItemKind::SingleMedia => {
                if let Some(existing) = existing.filter(|item| item.kind() == RecentItemKind::SingleMedia) {
                    if let Some(song) = self.find_music_song(&entry.source_id) {
                        let same = existing
                            .media()
                            .is_some_and(|current| Arc::ptr_eq(current, &song));
                        if !same {
                            return Some(self.wrap_media(song));
                        }
                    }
                    return Some(Arc::clone(existing));
                }
                if entry.source_id.is_empty() {
                    return None;
                }
                let media = self.media_from_entry(entry)?;
                Some(self.wrap_media(media))
            }
            RecentItemKind::MediaCollection => {
                if entry.source_id.is_empty() {
                    return None;
                }
                if let Some(existing) = existing.filter(|item| item.kind() == RecentItemKind::MediaCollection)
                {
                    if entry.token.as_deref().is_some_and(|token| !token.is_empty()) {
                        existing.set_token(entry.token.clone());
                    }
                    return Some(Arc::clone(existing));
                }
                Some(self.media_collection(entry.title.clone(), entry.source_id.clone(), entry.token.clone()))
            }
            RecentItemKind::Playlist => self
                .playlist(&entry.source_id)
                .or_else(|| Some(self.playlist_placeholder(entry.title.clone()))),
            RecentItemKind::Album => self.album(&entry.source_id).or_else(|| {
                Some(self.album_placeholder(entry.title.clone(), entry.subtitle.clone().unwrap_or_default()))
            }),
            RecentItemKind::Artist => self
                .artist(&entry.source_id)
                .or_else(|| Some(self.artist_placeholder(entry.title.clone()))),
        }
    }
}

/// The outcome of hydrating a batch of recently loaded entries.
struct RecentEntry<M: 'static> {
    item: Arc<dyn RecentItem<M>>,
    entry_id: String,
    kind: RecentItemKind,
    source_id: String,
}

/// A pending playlist collection event captured by the collection listener.
enum PendingPlaylistChange<P> {
    /// One or more playlists were removed; entries for these ids must disappear.
    Remove(Vec<String>),
    /// One playlist was replaced in place; same-id replacement is a rename/relink, different id a removal.
    Replace { old_id: String, new: Arc<P> },
}

/// What [`RecentMediaCoordinator::drain`] processed, so re-entrant callers can observe the result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentDrainReport {
    /// Playlist collection events processed.
    pub playlist_changes: usize,
    /// Recent entries removed because their playlist disappeared.
    pub removed: usize,
    /// Recent entries relinked to a replacement live playlist handle.
    pub refreshed: usize,
}

/// The result of running a [`RecentLoadJob`], handed back to [`RecentMediaCoordinator::apply_load`].
pub struct RecentLoadOutcome {
    generation: u64,
    result: Result<Vec<RecentEntryDto>, DatabaseError>,
}

impl RecentLoadOutcome {
    /// The load generation this outcome belongs to.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }
}

/// A prepared recent-entries database read that may run off the UI thread.
pub struct RecentLoadJob {
    database: Arc<dyn DatabaseService>,
    generation: u64,
    in_flight: Arc<AtomicU64>,
    armed: bool,
}

impl RecentLoadJob {
    /// The load generation this job belongs to.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Performs the database read on the calling thread (the app may run this on a blocking pool).
    #[must_use]
    pub fn run(mut self) -> RecentLoadOutcome {
        self.armed = false;
        let result = self.database.load_recent_entries(MAX_RECENT_ITEMS);
        RecentLoadOutcome {
            generation: self.generation,
            result,
        }
    }
}

impl Drop for RecentLoadJob {
    fn drop(&mut self) {
        if self.armed {
            let _ = self
                .in_flight
                .compare_exchange(self.generation, 0, Ordering::AcqRel, Ordering::Acquire);
        }
    }
}

/// Configuration for [`RecentMediaCoordinator`].
pub struct RecentMediaCoordinatorConfig<F: RecentItemFactory> {
    /// The single-writer recent state context.
    pub recent: RecentContext<dyn RecentItem<F::Media>>,
    /// General settings (`ShowRecent`).
    pub settings: Rc<RefCell<GeneralSettingsContext>>,
    /// Shared playlists whose removals/renames update recent entries.
    pub playlists: Rc<RefCell<PlaylistsContext<Arc<F::Playlist>>>>,
    /// Persistence for the `recent_entries` cache table.
    pub database: Arc<dyn DatabaseService>,
    /// Card construction and live lookups.
    pub factory: F,
    /// Deterministic clock for `LastPlayed` (defaults to [`DateTimeOffset::now`] in the app).
    pub now: Rc<dyn Fn() -> DateTimeOffset>,
}

/// The recent-media coordinator (`RecentMediaCoordinator`).
pub struct RecentMediaCoordinator<F: RecentItemFactory> {
    context: RecentContext<dyn RecentItem<F::Media>>,
    settings: Rc<RefCell<GeneralSettingsContext>>,
    playlists: Rc<RefCell<PlaylistsContext<Arc<F::Playlist>>>>,
    database: Arc<dyn DatabaseService>,
    factory: F,
    now: Rc<dyn Fn() -> DateTimeOffset>,
    entries: Vec<RecentEntry<F::Media>>,
    is_loaded: bool,
    generation: u64,
    in_flight: Arc<AtomicU64>,
    pending_playlist_changes: Rc<RefCell<Vec<PendingPlaylistChange<F::Playlist>>>>,
}

impl<F: RecentItemFactory> RecentMediaCoordinator<F> {
    /// Creates the coordinator and its state.
    #[must_use]
    pub fn new(config: RecentMediaCoordinatorConfig<F>) -> Self {
        Self {
            context: config.recent,
            settings: config.settings,
            playlists: config.playlists,
            database: config.database,
            factory: config.factory,
            now: config.now,
            entries: Vec::new(),
            is_loaded: false,
            generation: 0,
            in_flight: Arc::new(AtomicU64::new(0)),
            pending_playlist_changes: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// The recent context this coordinator writes.
    #[must_use]
    pub fn context(&self) -> &RecentContext<dyn RecentItem<F::Media>> {
        &self.context
    }

    /// The recent context for registering listeners in tests and wiring code.
    #[must_use]
    pub fn context_mut(&mut self) -> &mut RecentContext<dyn RecentItem<F::Media>> {
        &mut self.context
    }

    /// Whether a successful load has populated the recent list (`_isLoaded`).
    ///
    /// A failed load leaves this unchanged (`false` on the first attempt), so a later load retries. `clear`
    /// sets it to `true` (the list is intentionally empty). Disabling `ShowRecent` while the music library
    /// updates resets it so re-enabling refreshes retained cards.
    #[must_use]
    pub const fn is_loaded(&self) -> bool {
        self.is_loaded
    }

    /// The generation of the load currently in flight, if any.
    #[must_use]
    pub fn in_flight_generation(&self) -> Option<u64> {
        let generation = self.in_flight.load(Ordering::Acquire);
        (generation != 0).then_some(generation)
    }

    fn publish(&mut self) {
        let snapshot: Vec<Arc<dyn RecentItem<F::Media>>> =
            self.entries.iter().map(|entry| Arc::clone(&entry.item)).collect();
        self.context.set_recent(snapshot);
    }

    /// Begins a load when allowed, returning the job to run off the UI thread.
    ///
    /// Returns `None` when `ShowRecent` is disabled, when `!force` and a load is already in flight or has
    /// completed, or when `ShowRecent` is off. With `force`, any previous in-flight generation is superseded:
    /// its later outcome is ignored and its dropped job will not clear the newer marker.
    pub fn begin_load(&mut self, force: bool) -> Option<RecentLoadJob> {
        if !self.settings.borrow_mut().show_recent() {
            return None;
        }
        if !force && (self.in_flight.load(Ordering::Acquire) != 0 || self.is_loaded) {
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.in_flight.store(generation, Ordering::Release);
        Some(RecentLoadJob {
            database: Arc::clone(&self.database),
            generation,
            in_flight: Arc::clone(&self.in_flight),
            armed: true,
        })
    }

    /// Applies the outcome of a load on the UI thread.
    ///
    /// Stale generations are ignored. A database error is logged and leaves the existing entries and
    /// `is_loaded` untouched. A successful outcome hydrates each row, passes the existing card occupying the
    /// same entry id (so live cards are reused), dedupes by card identity, caps at [`MAX_RECENT_ITEMS`],
    /// publishes the new immutable snapshot and marks the coordinator loaded.
    pub fn apply_load(&mut self, outcome: RecentLoadOutcome) -> bool {
        if outcome.generation != self.generation {
            return false;
        }
        let _ = self
            .in_flight
            .compare_exchange(outcome.generation, 0, Ordering::AcqRel, Ordering::Acquire);
        let rows = match outcome.result {
            Ok(rows) => rows,
            Err(error) => {
                tracing::error!(%error, "failed to load recent entries");
                return false;
            }
        };
        let mut entries = Vec::new();
        let mut seen: Vec<Arc<dyn RecentItem<F::Media>>> = Vec::new();
        for row in rows.into_iter().take(MAX_RECENT_ITEMS) {
            let existing = self
                .entries
                .iter()
                .find(|entry| entry.entry_id == row.id)
                .map(|entry| &entry.item);
            let Some(item) = self.factory.hydrate(&row, existing) else {
                continue;
            };
            if seen.iter().any(|kept| Arc::ptr_eq(kept, &item)) {
                continue;
            }
            entries.push(RecentEntry {
                item: Arc::clone(&item),
                entry_id: row.id,
                kind: row.kind,
                source_id: row.source_id,
            });
            seen.push(item);
        }
        self.entries = entries;
        self.is_loaded = true;
        self.publish();
        true
    }

    /// Loads recent entries synchronously (`LoadAsync`): begin, run and apply in one call.
    ///
    /// Returns `true` when a load ran and its outcome was applied.
    pub fn load(&mut self, force: bool) -> bool {
        let Some(job) = self.begin_load(force) else {
            return false;
        };
        let outcome = job.run();
        self.apply_load(outcome)
    }

    /// Starts loading details for every single-media recent card whose media lacks details
    /// (`LoadDetailsAsync`).
    pub fn load_details(&self) {
        for entry in &self.entries {
            self.load_details_for_item(&entry.item);
        }
    }

    fn load_details_for_item(&self, item: &Arc<dyn RecentItem<F::Media>>) {
        if item.kind() != RecentItemKind::SingleMedia {
            return;
        }
        let Some(media) = item.media() else {
            return;
        };
        if media.details_loaded() {
            return;
        }
        self.factory.load_details(media);
    }

    /// Records that a playback session started (`HandleQueueSessionStartedAsync`).
    ///
    /// Returns `true` when the recent list changed (the entry was inserted or promoted and persisted).
    pub fn record_session_started(
        &mut self,
        origin: QueueOrigin,
        media: Option<Arc<F::Media>>,
        replaced_entry_id: Option<String>,
    ) -> bool {
        if !self.settings.borrow_mut().show_recent() {
            return false;
        }
        let origin = if origin.track_items_individually() {
            let Some(live) = media.as_ref() else {
                return false;
            };
            self.factory.single_media_origin(live)
        } else {
            origin
        };
        if !self.is_loaded || self.in_flight.load(Ordering::Acquire) != 0 {
            let _ = self.load(true);
        }
        if !self.settings.borrow_mut().show_recent() {
            return false;
        }

        let entry_id = origin.entry_id();
        let replace_entry_id =
            replaced_entry_id.filter(|replaced| !replaced.is_empty() && replaced != &entry_id);

        let existing_index = self.entries.iter().position(|entry| entry.entry_id == entry_id);
        let existing_kind = existing_index.map(|index| self.entries[index].kind);
        let existing_item = existing_index.map(|index| Arc::clone(&self.entries[index].item));

        let mut replacement: Option<Arc<dyn RecentItem<F::Media>>> = None;
        let mut refresh_collection_token = false;
        if let Some(item) = &existing_item {
            if existing_kind == Some(RecentItemKind::SingleMedia) {
                if let Some(live) = media.as_ref() {
                    let needs_wrap = item.media().is_none_or(|current| !Arc::ptr_eq(current, live));
                    if needs_wrap {
                        replacement = Some(self.factory.wrap_media(Arc::clone(live)));
                    }
                }
            } else if existing_kind == Some(RecentItemKind::MediaCollection)
                && origin.token.as_deref().is_some_and(|token| !token.is_empty())
            {
                refresh_collection_token = true;
            }
        }

        let item = match replacement {
            Some(item) => item,
            None => match existing_item {
                Some(item) => item,
                None => {
                    let Some(resolved) = self.factory.resolve(&origin, media.as_ref()) else {
                        return false;
                    };
                    resolved
                }
            },
        };

        if let Some(replaced) = &replace_entry_id
            && let Some(position) = self.entries.iter().position(|entry| entry.entry_id == *replaced)
        {
            self.entries.remove(position);
        }
        if existing_index.is_some()
            && let Some(position) = self.entries.iter().position(|entry| entry.entry_id == entry_id)
        {
            self.entries.remove(position);
        }
        if refresh_collection_token {
            item.set_token(origin.token.clone());
        }
        self.entries.insert(
            0,
            RecentEntry {
                item: Arc::clone(&item),
                entry_id: entry_id.clone(),
                kind: origin.kind,
                source_id: origin.source_id.clone(),
            },
        );
        self.entries.truncate(MAX_RECENT_ITEMS);
        self.publish();

        let dto = RecentEntryDto {
            id: entry_id,
            kind: origin.kind,
            source_id: origin.source_id,
            title: origin.title,
            subtitle: origin.subtitle,
            token: origin.token,
            last_played: (self.now)(),
            media_record: None,
        };
        if let Err(error) =
            self.database
                .upsert_recent_entry(&dto, replace_entry_id.as_deref(), MAX_RECENT_ITEMS)
        {
            tracing::error!(%error, id = %dto.id, "failed to persist recent entry");
        }
        self.load_details_for_item(&item);
        true
    }

    /// Removes one recent card by identity (`RemoveAsync`), publishes and deletes its persisted entry.
    pub fn remove(&mut self, item: &Arc<dyn RecentItem<F::Media>>) -> bool {
        let Some(position) = self
            .entries
            .iter()
            .position(|entry| Arc::ptr_eq(&entry.item, item))
        else {
            return false;
        };
        let entry = self.entries.remove(position);
        self.publish();
        if let Err(error) = self.database.delete_recent_entry(&entry.entry_id) {
            tracing::error!(%error, id = %entry.entry_id, "failed to delete recent entry");
        }
        true
    }

    /// Clears the recent list, supersedes any in-flight load and empties the cache (`ClearAsync`).
    pub fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.in_flight.store(0, Ordering::Release);
        self.pending_playlist_changes.borrow_mut().clear();
        self.entries.clear();
        self.is_loaded = true;
        self.publish();
        if let Err(error) = self.database.clear_recent_entries() {
            tracing::error!(%error, "failed to clear recent entries");
        }
    }

    /// Reacts to a music library snapshot update (`PropertyChangedMessage<MusicLibrary>`).
    ///
    /// Ignores updates while the library is still loading. Disabling `ShowRecent` invalidates the loaded flag
    /// so re-enabling + loading refreshes cards; otherwise a loaded list is force-reloaded to relink
    /// placeholders and upgrade single-media wrappers.
    pub fn handle_music_library_changed(&mut self) -> bool {
        if self.factory.is_loading_music() {
            return false;
        }
        if !self.settings.borrow_mut().show_recent() {
            self.is_loaded = false;
            return false;
        }
        if !self.is_loaded {
            return false;
        }
        self.load(true)
    }

    /// Processes playlist collection events queued while the coordinator was borrowed.
    #[must_use]
    pub fn drain(&mut self) -> RecentDrainReport {
        let pending = {
            let mut queue = self.pending_playlist_changes.borrow_mut();
            std::mem::take(&mut *queue)
        };
        let mut report = RecentDrainReport {
            playlist_changes: pending.len(),
            ..RecentDrainReport::default()
        };
        for event in pending {
            let (removed, refreshed) = self.apply_playlist_change(event);
            report.removed += removed;
            report.refreshed += refreshed;
        }
        report
    }

    fn remove_playlist_entries(&mut self, ids: &[String]) -> usize {
        let mut removed_entry_ids = Vec::new();
        for index in (0..self.entries.len()).rev() {
            let matches = {
                let entry = &self.entries[index];
                entry.kind == RecentItemKind::Playlist && ids.iter().any(|id| id == &entry.source_id)
            };
            if matches {
                removed_entry_ids.push(self.entries.remove(index).entry_id);
            }
        }
        if removed_entry_ids.is_empty() {
            return 0;
        }
        self.publish();
        for entry_id in &removed_entry_ids {
            if let Err(error) = self.database.delete_recent_entry(entry_id) {
                tracing::error!(%error, id = %entry_id, "failed to delete recent playlist entry");
            }
        }
        removed_entry_ids.len()
    }

    fn apply_playlist_change(&mut self, event: PendingPlaylistChange<F::Playlist>) -> (usize, usize) {
        match event {
            PendingPlaylistChange::Remove(ids) => (self.remove_playlist_entries(&ids), 0),
            PendingPlaylistChange::Replace { old_id, new } => {
                let new_id = new.id().to_string();
                if new_id != old_id {
                    return (self.remove_playlist_entries(&[old_id]), 0);
                }
                let new_item: Arc<dyn RecentItem<F::Media>> = new;
                let mut refreshed = 0;
                for entry in &mut self.entries {
                    if entry.kind == RecentItemKind::Playlist && entry.source_id == old_id {
                        entry.item = Arc::clone(&new_item);
                        refreshed += 1;
                    }
                }
                if refreshed > 0 {
                    self.publish();
                }
                (0, refreshed)
            }
        }
    }

    /// Subscribes the coordinator to queue-session and music-library messages and to playlist collection
    /// changes.
    ///
    /// The returned guard unsubscribes everything when dropped or when [`RecentMediaCoordinatorSubscriptions::unsubscribe`]
    /// is called.
    #[must_use]
    pub fn subscribe(
        this: &Rc<RefCell<Self>>,
        bus: &Rc<MessageBus>,
    ) -> RecentMediaCoordinatorSubscriptions<F::Playlist> {
        let weak: Weak<RefCell<Self>> = Rc::downgrade(this);
        let session_subscription =
            bus.subscribe(move |message: &mut QueueSessionStartedMessage<F::Media>| {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.borrow_mut().record_session_started(
                        message.origin.clone(),
                        message.media.clone(),
                        message.replaced_entry_id.clone(),
                    );
                }
            });

        let weak: Weak<RefCell<Self>> = Rc::downgrade(this);
        let library_subscription = bus.subscribe(
            move |_message: &mut PropertyChangedMessage<MusicLibrary<F::Song, F::Album, F::Artist>>| {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.borrow_mut().handle_music_library_changed();
                }
            },
        );

        let (playlists, pending) = {
            let coordinator = this.borrow();
            (
                Rc::clone(&coordinator.playlists),
                Rc::clone(&coordinator.pending_playlist_changes),
            )
        };
        let weak: Weak<RefCell<Self>> = Rc::downgrade(this);
        let playlist_listener = playlists
            .borrow_mut()
            .playlists_mut()
            .on_collection_changed(move |change| {
                let event = match change {
                    CollectionChange::Remove { items, .. } => PendingPlaylistChange::Remove(
                        items.iter().map(|playlist| playlist.id().to_string()).collect(),
                    ),
                    CollectionChange::Replace { old, new, .. } => PendingPlaylistChange::Replace {
                        old_id: old.id().to_string(),
                        new: Arc::clone(new),
                    },
                    _ => return,
                };
                pending.borrow_mut().push(event);
                if let Some(coordinator) = weak.upgrade()
                    && let Ok(mut coordinator) = coordinator.try_borrow_mut()
                {
                    let _ = coordinator.drain();
                }
            });

        RecentMediaCoordinatorSubscriptions {
            subscriptions: vec![session_subscription, library_subscription],
            playlist_listener: Some((playlists, playlist_listener)),
        }
    }
}

type PlaylistListenerRegistration<P> = (Rc<RefCell<PlaylistsContext<Arc<P>>>>, SubscriptionId);

/// Subscription guard returned by [`RecentMediaCoordinator::subscribe`].
pub struct RecentMediaCoordinatorSubscriptions<P> {
    subscriptions: Vec<Subscription>,
    playlist_listener: Option<PlaylistListenerRegistration<P>>,
}

impl<P> RecentMediaCoordinatorSubscriptions<P> {
    /// How many message-bus subscriptions are active.
    #[must_use]
    pub fn len(&self) -> usize {
        self.subscriptions.len()
    }

    /// Whether no message-bus subscriptions are active.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.subscriptions.is_empty()
    }

    /// Unsubscribes everything now (the same cleanup also runs on drop).
    pub fn unsubscribe(mut self) {
        self.release();
    }

    fn release(&mut self) {
        for subscription in self.subscriptions.drain(..) {
            subscription.unsubscribe();
        }
        if let Some((playlists, id)) = self.playlist_listener.take() {
            playlists.borrow_mut().playlists_mut().off_collection_changed(id);
        }
    }
}

impl<P> Drop for RecentMediaCoordinatorSubscriptions<P> {
    fn drop(&mut self) {
        self.release();
    }
}
