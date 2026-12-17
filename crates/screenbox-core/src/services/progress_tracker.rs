//! Resume-from-position bookkeeping (`PlaybackProgressTracker`, P3-B4).
//!
//! The tracker keeps the last [`CAPACITY`] played locations and their positions in memory and mirrors them to the
//! `playback_progress` table as a whole-table replacement. It is the only writer of that table, and it never
//! consults a setting: `PersistPlaybackPosition` and `RestorePlaybackPosition` are honoured by
//! `SeekBarViewModel` (P4/P7), which decides *whether* to call [`update_progress`](PlaybackProgressTracker::update_progress)
//! and whether to seek on restore.
//!
//! | Upstream | Port |
//! |---|---|
//! | `IPlaybackProgressTracker` | [`PlaybackProgressTracker`]'s inherent methods (no separate trait: nothing swaps it) |
//! | `UpdateProgress` / `GetPosition` / `RemovePosition` / `ClearAll` | `update_progress` / `get_position` / `remove_position` / `clear_all` |
//! | `SaveToDiskAsync` / `LoadFromDiskAsync` | [`save_to_disk`](PlaybackProgressTracker::save_to_disk) / [`load_from_disk`](PlaybackProgressTracker::load_from_disk) |
//! | `IsLoaded` / `LastUpdated` | [`is_loaded`](PlaybackProgressTracker::is_loaded) / [`last_updated`](PlaybackProgressTracker::last_updated) |
//! | `Messenger.Register<SuspendingMessage>` | [`register_suspend_handler`](PlaybackProgressTracker::register_suspend_handler) |
//!
//! # The three caches, and why they exist
//!
//! `SeekBarViewModel` calls `UpdateProgress` on every position tick (up to a few times a second) and
//! `RemovePosition` whenever playback lands in the "do not remember this" window near the end. Upstream therefore
//! keeps two one-element caches:
//!
//! - `_updateCache` is the entry the previous `UpdateProgress` touched. A hit means the location is already in the
//!   list, so the linear search is skipped; the entry is also moved to the front, which is what makes the in-memory
//!   order "most recently updated first" (and the eviction at [`CAPACITY`] drop the least recently used one).
//! - `_removeCache` remembers the last location removed, so a burst of `RemovePosition` calls for the same item is
//!   one list scan instead of hundreds.
//!
//! Both caches are cleared or invalidated exactly where upstream does it; a stale cache would either duplicate an
//! entry or skip a needed removal.
//!
//! # Ordering and eviction
//!
//! A new location is inserted at index 0 and, when the list exceeds [`CAPACITY`], the entry at index `CAPACITY` is
//! removed — i.e. the 65th newest is dropped. An existing location is *updated in place* unless the update cache
//! says it is already in front, which means the list is not a strict LRU: only a location that is being updated
//! moves. That is upstream's behaviour and the tests pin it.
//!
//! # Threading
//!
//! Upstream's tracker is a UI-thread singleton, but its `SaveToDiskAsync` snapshot is taken on the calling thread
//! before the database write, and `LoadFromDiskAsync` runs from the blocking pool. The port keeps one `Mutex` around
//! the list so the tracker can live in `AppServices` (`Send + Sync`) and the suspend handler can snapshot from
//! another thread without a data race. The database call is always made with the lock released.

use std::sync::{Arc, Mutex, PoisonError};

use crate::messages::SuspendingMessage;
use crate::messaging::{CollectionRequestMessage, MessageBus, Subscription};
use crate::models::MediaPlaybackProgress;
use crate::services::DatabaseService;
use crate::time::{DateTimeOffset, TimeSpan};

/// How many locations the tracker remembers (`Capacity`).
pub const CAPACITY: usize = 64;

/// Tracks and persists the playback position of each media item.
pub struct PlaybackProgressTracker {
    database: Arc<dyn DatabaseService>,
    now: Box<dyn Fn() -> DateTimeOffset + Send + Sync>,
    state: Mutex<State>,
}

struct State {
    /// Most recently updated first; `Vec::with_capacity(CAPACITY + 1)` upstream.
    progress: Vec<MediaPlaybackProgress>,
    update_cache: Option<MediaPlaybackProgress>,
    remove_cache: Option<String>,
    last_updated: DateTimeOffset,
}

impl PlaybackProgressTracker {
    /// Creates an empty tracker over `database`, reading the wall clock for `LastUpdated`.
    #[must_use]
    pub fn new(database: Arc<dyn DatabaseService>) -> Self {
        Self::with_clock(database, DateTimeOffset::now)
    }

    /// Creates a tracker whose `LastUpdated` comes from `now`.
    ///
    /// Upstream reads `DateTimeOffset.Now`/`UtcNow` directly; the port injects the reading so the "was this loaded?"
    /// flag and the timestamp are testable without sleeping. On Linux there is no local offset, so the two upstream
    /// spellings are the same instant and one clock serves both.
    #[must_use]
    pub fn with_clock(
        database: Arc<dyn DatabaseService>,
        now: impl Fn() -> DateTimeOffset + Send + Sync + 'static,
    ) -> Self {
        Self {
            database,
            now: Box::new(now),
            state: Mutex::new(State {
                progress: Vec::with_capacity(CAPACITY + 1),
                update_cache: None,
                remove_cache: None,
                last_updated: DateTimeOffset::MIN,
            }),
        }
    }

    /// Whether progress has ever been loaded or updated (`IsLoaded`).
    ///
    /// Upstream is `LastUpdated != default`, and `default(DateTimeOffset)` is `MinValue`, so a tracker that has
    /// neither loaded nor recorded anything reports `false`.
    #[must_use]
    pub fn is_loaded(&self) -> bool {
        lock(&self.state).last_updated != DateTimeOffset::MIN
    }

    /// When progress was last updated, cleared or loaded (`LastUpdated`).
    #[must_use]
    pub fn last_updated(&self) -> DateTimeOffset {
        lock(&self.state).last_updated
    }

    /// Records or updates the position of `location` (`UpdateProgress`).
    pub fn update_progress(&self, location: &str, position: TimeSpan) {
        let mut state = lock(&self.state);
        state.last_updated = (self.now)();
        state.remove_cache = None;

        let cached_hit = state
            .update_cache
            .as_ref()
            .is_some_and(|cached| cached.location == location);

        let entry = if cached_hit {
            // The previous update touched this location: skip the search, move it to the front if it is not already
            // there, and re-cache it. Upstream mutates the cached object in place, which is also the list's object;
            // the port keeps them separate, so the list entry is updated explicitly.
            let mut cached = state.update_cache.take().expect("checked above");
            cached.position = position;
            match state
                .progress
                .iter()
                .position(|entry| entry.location == cached.location)
            {
                Some(0) => state.progress[0].position = position,
                Some(index) => {
                    state.progress.remove(index);
                    state.progress.insert(0, cached.clone());
                }
                None => state.progress.insert(0, cached.clone()),
            }
            cached
        } else if let Some(index) = state.progress.iter().position(|entry| entry.location == location) {
            // Known location: update in place. Upstream does not move it to the front here, so the list is not a
            // strict LRU — only an update-cache hit reorders.
            state.progress[index].position = position;
            state.progress[index].clone()
        } else {
            let entry = MediaPlaybackProgress::new(location, position);
            state.progress.insert(0, entry.clone());
            if state.progress.len() > CAPACITY {
                state.progress.remove(CAPACITY);
            }
            entry
        };
        state.update_cache = Some(entry);
    }

    /// The last recorded position of `location`, or [`TimeSpan::ZERO`] (`GetPosition`).
    #[must_use]
    pub fn get_position(&self, location: &str) -> TimeSpan {
        lock(&self.state)
            .progress
            .iter()
            .find(|entry| entry.location == location)
            .map_or(TimeSpan::ZERO, |entry| entry.position)
    }

    /// Forgets the position of `location` (`RemovePosition`).
    ///
    /// A repeated call for the same location is a no-op after the first, through the remove cache.
    pub fn remove_position(&self, location: &str) {
        let mut state = lock(&self.state);
        state.last_updated = (self.now)();
        if state.remove_cache.as_deref() == Some(location) {
            return;
        }
        state.progress.retain(|entry| entry.location != location);
        state.remove_cache = Some(location.to_string());
    }

    /// Forgets every position (`ClearAll`).
    ///
    /// `SettingsPageViewModel.ClearPlaybackPositionHistoryAsync` calls this and then
    /// [`save_to_disk`](Self::save_to_disk), so the clearing reaches the database only through the save.
    pub fn clear_all(&self) {
        let mut state = lock(&self.state);
        state.last_updated = (self.now)();
        state.progress.clear();
        state.update_cache = None;
        state.remove_cache = None;
    }

    /// A copy of the current list, most recently updated first.
    #[must_use]
    pub fn snapshot(&self) -> Vec<MediaPlaybackProgress> {
        lock(&self.state).progress.clone()
    }

    /// Persists the whole list, replacing every row (`SaveToDiskAsync`).
    ///
    /// The list is copied before the database call, so the lock is not held across I/O and the write is a consistent
    /// snapshot even if playback updates the tracker meanwhile. A failure is logged and swallowed: the app is
    /// shutting down or the user cleared history, and neither may be blocked by a disk error.
    pub fn save_to_disk(&self) {
        let snapshot = self.snapshot();
        if let Err(error) = self.database.replace_playback_progress(&snapshot) {
            tracing::error!(error = %error, "Failed to save playback progress.");
        }
    }

    /// Loads the persisted list, replacing the in-memory one (`LoadFromDiskAsync`).
    ///
    /// A failure is logged and swallowed: the app then starts with an empty list, which is a missing resume point
    /// rather than an error the user needs to see. A successful load counts as "loaded" (`LastUpdated` is set),
    /// which is what lets `SeekBarViewModel` distinguish "no saved position" from "not read yet".
    ///
    /// The loaded list is capped at [`CAPACITY`]. Upstream instead assigns `loaded.Capacity = Capacity`, which throws
    /// when the table holds more than 64 rows — and the throw lands in the `catch`, so the tracker would keep its
    /// old (empty) list and stay unloaded. Only a database written by something other than this tracker can exceed
    /// 64 rows, so the port keeps the first 64 rows the query returns (the table has no ordering; upstream's does not
    /// either) rather than losing the whole load.
    pub fn load_from_disk(&self) {
        match self.database.load_playback_progress() {
            Ok(mut loaded) => {
                loaded.truncate(CAPACITY);
                let mut state = lock(&self.state);
                let target = CAPACITY.saturating_sub(loaded.len());
                loaded.reserve(target);
                state.progress = loaded;
                state.last_updated = (self.now)();
            }
            Err(error) => {
                tracing::error!(error = %error, "Failed to load playback progress.");
            }
        }
    }

    /// Registers this tracker as a `SuspendingMessage` recipient (`Messenger.Register<SuspendingMessage>`).
    ///
    /// The handler adds one [`SuspendingTask`](crate::messages::SuspendingTask) that saves the list, so
    /// `Lifecycle::suspend` flushes progress before the WAL checkpoint. Keep the returned [`Subscription`] alive for
    /// as long as the tracker should answer; dropping it unregisters.
    ///
    /// The bus is thread-confined (`Rc`), so this is called from the UI thread during composition; the task itself
    /// captures an `Arc` and can run on any thread.
    #[must_use]
    pub fn register_suspend_handler(tracker: &Arc<Self>, bus: &std::rc::Rc<MessageBus>) -> Subscription {
        let this = Arc::clone(tracker);
        bus.subscribe(move |message: &mut SuspendingMessage| {
            let this = Arc::clone(&this);
            message.add(crate::messages::SuspendingTask::new(move || this.save_to_disk()));
        })
    }
}

impl std::fmt::Debug for PlaybackProgressTracker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = lock(&self.state);
        formatter
            .debug_struct("PlaybackProgressTracker")
            .field("entries", &state.progress.len())
            .field("loaded", &(state.last_updated != DateTimeOffset::MIN))
            .finish()
    }
}

fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}
