//! Deterministic test doubles.
//!
//! The port has three pieces of ambient state that tests must control instead of waiting on: time, the UI thread's
//! work queue, and settings storage. Each has a real implementation elsewhere (a monotonic clock, the winit event
//! loop, a JSON file) and a double here.
//!
//! | Real type | Test double | What it makes deterministic |
//! |---|---|---|
//! | [`SystemClock`](crate::state::SystemClock) | [`TestClock`] | timer firing: time moves only when the test says so |
//! | [`QueueDispatcher`](crate::dispatch::QueueDispatcher) / `ThreadDispatcher` | [`TestDispatcher`] | ordering and nesting: nothing runs until the test drains |
//! | [`SettingsFile`](crate::settings::SettingsFile) (P3-B3) | [`MemorySettingsStorage`] | settings round-trips without touching disk |
//! | SQLite database (P3-B1) | [`MemoryDatabase`] | startup/shutdown and registry wiring without SQLite |
//! | Filesystem playlist reader (`screenbox-media`) | [`MemoryPlaylistReader`] | playlist expansion without disk I/O |
//!
//! The doubles are deliberately in the library rather than behind `#[cfg(test)]`: integration tests in other crates
//! (and the app's own headless tests) need them, and `cfg(test)` would hide them.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use crate::dispatch::Dispatcher;
use crate::enums::MediaPlaybackType;
use crate::media_source::PlaylistReader;
use crate::models::{
    MediaPlaybackProgress, MusicCacheRecordDto, PlaylistRecordDto, RawCacheLoadResultDto, RawMediaRecordDto,
    RecentEntryDto, VideoCacheRecordDto,
};
use crate::runtime::errors::DatabaseError;
use crate::services::DatabaseService;
use crate::state::SettingsStorage;
use crate::state::timer::{Clock, TimerQueue};
use crate::time::TimeSpan;

pub mod player;

pub use player::{TestMedia, TestMediaPlayer, TestPlaybackItem, TestPlayerService};

// ---------------------------------------------------------------------------
// TestClock
// ---------------------------------------------------------------------------

/// A clock whose time only moves when the test moves it.
///
/// It is an [`Rc`] handle to a nanosecond counter, so cloning it shares the time. [`queue`](Self::queue) builds a
/// [`TimerQueue`] driven by it; [`advance_and_poll`](Self::advance_and_poll) moves time forward and fires the timers
/// that became due, which is the whole of "let a second pass" in a test.
///
/// ```ignore
/// let clock = TestClock::new();
/// let queue = clock.queue();
/// let timer = queue.create_timer();
/// timer.start(TimeSpan::from_secs(1));
/// assert_eq!(clock.advance_and_poll(&queue, TimeSpan::from_millis(999)), 0);
/// assert_eq!(clock.advance_and_poll(&queue, TimeSpan::from_millis(1)), 1);
/// ```
#[derive(Clone, Debug, Default)]
pub struct TestClock {
    now_nanos: Rc<Cell<u128>>,
}

impl TestClock {
    /// Creates a clock at time zero.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a clock already at `now`.
    #[must_use]
    pub fn at(now: TimeSpan) -> Self {
        let clock = Self::new();
        clock.set(now);
        clock
    }

    /// The current time in nanoseconds.
    #[must_use]
    pub fn now_nanos(&self) -> u128 {
        self.now_nanos.get()
    }

    /// The current time as a [`TimeSpan`].
    #[must_use]
    pub fn now(&self) -> TimeSpan {
        TimeSpan::from_ticks(i64::try_from(self.now_nanos() / 100).unwrap_or(i64::MAX))
    }

    /// Sets the time. Going backwards is allowed (a test may want to check that a timer does not fire early).
    pub fn set(&self, now: TimeSpan) {
        self.now_nanos.set(ticks_to_nanos(now.ticks()));
    }

    /// Sets the time from raw nanoseconds.
    pub fn set_nanos(&self, nanos: u128) {
        self.now_nanos.set(nanos);
    }

    /// Moves time forward by `by`, returning the new time.
    ///
    /// Does not poll any timer queue: a test that only wants a deadline recorded should not also fire timers.
    pub fn advance(&self, by: TimeSpan) -> u128 {
        let next = self.now_nanos().saturating_add(ticks_to_nanos(by.ticks()));
        self.now_nanos.set(next);
        next
    }

    /// A timer queue driven by this clock.
    #[must_use]
    pub fn queue(&self) -> TimerQueue {
        let clock = self.clone();
        TimerQueue::with_now(Box::new(move || clock.now_nanos()))
    }

    /// Moves time forward by `by` and fires the timers that became due, returning how many ran.
    pub fn advance_and_poll(&self, queue: &TimerQueue, by: TimeSpan) -> usize {
        let now = self.advance(by);
        queue.poll_until(now)
    }
}

impl Clock for TestClock {
    fn now_nanos(&self) -> u128 {
        self.now_nanos.get()
    }
}

/// 100 ns ticks to nanoseconds; a negative span contributes zero.
fn ticks_to_nanos(ticks: i64) -> u128 {
    u128::try_from(ticks.max(0)).unwrap_or(0).saturating_mul(100)
}

// ---------------------------------------------------------------------------
// TestDispatcher
// ---------------------------------------------------------------------------

/// A dispatcher that queues work until the test runs it.
///
/// Ordering, nesting and "deferred until idle" behaviour are exact: [`run_pending`](Self::run_pending) pops one
/// closure at a time and runs it, so a closure that enqueues another sees it run afterwards, in FIFO order.
///
/// [`has_thread_access`](Dispatcher::has_thread_access) is `true` by default (the test *is* the UI thread), so
/// `try_execute_or_enqueue` runs inline. Use [`detached`](Self::detached) to model a background thread, where the
/// same call enqueues.
#[derive(Clone)]
pub struct TestDispatcher {
    queue: Arc<Mutex<WorkQueue>>,
    has_thread_access: bool,
}

/// Closures waiting for [`TestDispatcher::run_pending`].
type WorkQueue = Vec<Box<dyn FnOnce() + Send + 'static>>;

impl Default for TestDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl TestDispatcher {
    /// Creates a dispatcher that considers the current thread the UI thread.
    #[must_use]
    pub fn new() -> Self {
        Self {
            queue: Arc::new(Mutex::new(Vec::new())),
            has_thread_access: true,
        }
    }

    /// Creates a dispatcher that does not consider the current thread the UI thread, so
    /// `try_execute_or_enqueue` enqueues.
    #[must_use]
    pub fn detached() -> Self {
        Self {
            queue: Arc::new(Mutex::new(Vec::new())),
            has_thread_access: false,
        }
    }

    /// The number of closures waiting to run.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        lock(&self.queue).len()
    }

    /// True when nothing is queued.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.pending_count() == 0
    }

    /// Runs every queued closure, including ones they enqueue while running; returns how many ran.
    pub fn run_pending(&self) -> usize {
        let mut ran = 0;
        loop {
            let next = {
                let mut queue = lock(&self.queue);
                if queue.is_empty() {
                    None
                } else {
                    Some(queue.remove(0))
                }
            };
            let Some(work) = next else {
                break;
            };
            work();
            ran += 1;
        }
        ran
    }

    /// Runs exactly one queued closure; returns whether there was one.
    pub fn run_next(&self) -> bool {
        let next = {
            let mut queue = lock(&self.queue);
            if queue.is_empty() {
                None
            } else {
                Some(queue.remove(0))
            }
        };
        match next {
            Some(work) => {
                work();
                true
            }
            None => false,
        }
    }

    /// Discards every queued closure without running it; returns how many were dropped.
    pub fn clear(&self) -> usize {
        let mut queue = lock(&self.queue);
        let dropped = queue.len();
        queue.clear();
        dropped
    }
}

impl Dispatcher for TestDispatcher {
    fn try_enqueue(&self, work: Box<dyn FnOnce() + Send + 'static>) -> bool {
        lock(&self.queue).push(work);
        true
    }

    fn has_thread_access(&self) -> bool {
        self.has_thread_access
    }
}

impl std::fmt::Debug for TestDispatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TestDispatcher")
            .field("pending", &self.pending_count())
            .field("has_thread_access", &self.has_thread_access)
            .finish()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---------------------------------------------------------------------------
// MemorySettingsStorage
// ---------------------------------------------------------------------------

/// Settings storage kept in memory, shared between clones (`MemorySettingsStorage` upstream).
///
/// Reads return the stored value only when it is the requested type; a missing key *or* a value stored under a
/// different type yields the caller's default. That is upstream's `value is T typedValue` rule, and it is what the
/// settings-context tests exercise.
#[derive(Clone, Default)]
pub struct MemorySettingsStorage {
    values: Arc<RwLock<HashMap<String, StoredValue>>>,
}

type StoredValue = Box<dyn std::any::Any + Send + Sync>;

impl MemorySettingsStorage {
    /// Creates empty storage.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of stored keys.
    #[must_use]
    pub fn len(&self) -> usize {
        read(&self.values).len()
    }

    /// True when nothing is stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether `key` is present, whatever its type.
    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        read(&self.values).contains_key(key)
    }

    /// Removes `key`; returns whether it was present.
    pub fn remove(&self, key: &str) -> bool {
        write(&self.values).remove(key).is_some()
    }

    /// Removes every key.
    pub fn clear(&self) {
        write(&self.values).clear();
    }
}

impl SettingsStorage for MemorySettingsStorage {
    fn get_stored(&self, key: &str) -> Option<StoredValue> {
        // `Any` values are not `Clone`, so the value is rebuilt from the concrete type. Only the types settings use
        // can be stored, so this is exhaustive in practice; an unknown type reads as absent.
        let values = read(&self.values);
        let stored = values.get(key)?;
        clone_stored(stored.as_ref())
    }

    fn set_stored(&self, key: &str, value: StoredValue) {
        write(&self.values).insert(key.to_string(), value);
    }
}

/// Clones a stored value by re-boxing the concrete type.
fn clone_stored(value: &(dyn std::any::Any + Send + Sync)) -> Option<StoredValue> {
    if let Some(value) = value.downcast_ref::<bool>() {
        return Some(Box::new(*value));
    }
    if let Some(value) = value.downcast_ref::<i32>() {
        return Some(Box::new(*value));
    }
    if let Some(value) = value.downcast_ref::<f64>() {
        return Some(Box::new(*value));
    }
    if let Some(value) = value.downcast_ref::<String>() {
        return Some(Box::new(value.clone()));
    }
    None
}

fn read<T>(lock: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    lock.read().unwrap_or_else(PoisonError::into_inner)
}

fn write<T>(lock: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(PoisonError::into_inner)
}

impl std::fmt::Debug for MemorySettingsStorage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemorySettingsStorage")
            .field("keys", &self.len())
            .finish()
    }
}

// ---------------------------------------------------------------------------
// MemoryDatabase
// ---------------------------------------------------------------------------

/// An in-memory [`DatabaseService`] for tests and the app's headless services check.
///
/// It reproduces the observable semantics the core relies on — cache snapshots replaced wholesale, playlists
/// newest-first, recents ordered by `last_played` and pruned to the cap — without SQLite. P3-B1's real
/// `DatabaseServiceTests` run against `screenbox-db`; this double is for wiring tests (lifecycle, coordinators).
#[derive(Default)]
pub struct MemoryDatabase {
    state: Mutex<DatabaseState>,
}

#[derive(Default)]
struct DatabaseState {
    initialized: bool,
    checkpoints: usize,
    music_folders: Vec<String>,
    music: Vec<RawMediaRecordDto>,
    video_folders: Vec<String>,
    video: Vec<RawMediaRecordDto>,
    progress: Vec<MediaPlaybackProgress>,
    playlists: HashMap<String, PlaylistRecordDto>,
    recent: Vec<RecentEntryDto>,
    recent_load_calls: usize,
    fail_recent_loads: usize,
}

impl MemoryDatabase {
    /// Creates an empty, uninitialized database.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether [`DatabaseService::initialize`] has been called.
    #[must_use]
    pub fn is_initialized(&self) -> bool {
        lock(&self.state).initialized
    }

    /// How many times [`DatabaseService::checkpoint`] has been called.
    #[must_use]
    pub fn checkpoint_count(&self) -> usize {
        lock(&self.state).checkpoints
    }

    /// The stored playlist count.
    #[must_use]
    pub fn playlist_count(&self) -> usize {
        lock(&self.state).playlists.len()
    }

    /// How many times [`DatabaseService::load_recent_entries`] has been called.
    #[must_use]
    pub fn recent_load_count(&self) -> usize {
        lock(&self.state).recent_load_calls
    }

    /// Makes the next [`DatabaseService::load_recent_entries`] call fail once.
    pub fn fail_next_recent_load(&self) {
        lock(&self.state).fail_recent_loads += 1;
    }

    /// Every stored recent entry, ordered the way [`DatabaseService::load_recent_entries`] returns them.
    #[must_use]
    pub fn recent_entries(&self) -> Vec<RecentEntryDto> {
        let state = lock(&self.state);
        let mut entries = state.recent.clone();
        sort_recent(&mut entries);
        entries
    }
}

impl std::fmt::Debug for MemoryDatabase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = lock(&self.state);
        f.debug_struct("MemoryDatabase")
            .field("initialized", &state.initialized)
            .field("checkpoints", &state.checkpoints)
            .field("music", &state.music.len())
            .field("video", &state.video.len())
            .field("progress", &state.progress.len())
            .field("playlists", &state.playlists.len())
            .field("recent", &state.recent.len())
            .finish()
    }
}

impl DatabaseService for MemoryDatabase {
    fn initialize(&self) -> Result<(), DatabaseError> {
        lock(&self.state).initialized = true;
        Ok(())
    }

    fn load_library_cache(
        &self,
        media_type: MediaPlaybackType,
    ) -> Result<RawCacheLoadResultDto, DatabaseError> {
        let state = lock(&self.state);
        Ok(match media_type {
            MediaPlaybackType::Music => RawCacheLoadResultDto {
                folder_paths: state.music_folders.clone(),
                records: state.music.clone(),
            },
            MediaPlaybackType::Video => RawCacheLoadResultDto {
                folder_paths: state.video_folders.clone(),
                records: state.video.clone(),
            },
            _ => RawCacheLoadResultDto::default(),
        })
    }

    fn save_music_cache(
        &self,
        folder_paths: &[String],
        records: &[MusicCacheRecordDto],
    ) -> Result<(), DatabaseError> {
        let mut state = lock(&self.state);
        state.music_folders = folder_paths.to_vec();
        state.music = records.iter().map(raw_from_music).collect();
        Ok(())
    }

    fn save_video_cache(
        &self,
        folder_paths: &[String],
        records: &[VideoCacheRecordDto],
    ) -> Result<(), DatabaseError> {
        let mut state = lock(&self.state);
        state.video_folders = folder_paths.to_vec();
        state.video = records.iter().map(raw_from_video).collect();
        Ok(())
    }

    fn replace_playback_progress(&self, snapshot: &[MediaPlaybackProgress]) -> Result<(), DatabaseError> {
        lock(&self.state).progress = snapshot.to_vec();
        Ok(())
    }

    fn load_playback_progress(&self) -> Result<Vec<MediaPlaybackProgress>, DatabaseError> {
        Ok(lock(&self.state).progress.clone())
    }

    fn save_playlist(&self, playlist: &PlaylistRecordDto) -> Result<(), DatabaseError> {
        lock(&self.state)
            .playlists
            .insert(playlist.id.clone(), playlist.clone());
        Ok(())
    }

    fn load_playlist(&self, id: &str) -> Result<Option<PlaylistRecordDto>, DatabaseError> {
        Ok(lock(&self.state).playlists.get(id).cloned())
    }

    fn list_playlists(&self) -> Result<Vec<PlaylistRecordDto>, DatabaseError> {
        let state = lock(&self.state);
        let mut playlists: Vec<PlaylistRecordDto> = state.playlists.values().cloned().collect();
        playlists.sort_by(|a, b| b.last_updated.cmp(&a.last_updated).then_with(|| a.id.cmp(&b.id)));
        Ok(playlists)
    }

    fn delete_playlist(&self, id: &str) -> Result<(), DatabaseError> {
        lock(&self.state).playlists.remove(id);
        Ok(())
    }

    fn load_recent_entries(&self, max_entries: usize) -> Result<Vec<RecentEntryDto>, DatabaseError> {
        let mut state = lock(&self.state);
        state.recent_load_calls += 1;
        if state.fail_recent_loads > 0 {
            state.fail_recent_loads -= 1;
            return Err(DatabaseError::Unavailable(
                "injected recent load failure".to_string(),
            ));
        }
        let mut entries = state.recent.clone();
        sort_recent(&mut entries);
        entries.truncate(max_entries);
        Ok(entries)
    }

    fn upsert_recent_entry(
        &self,
        entry: &RecentEntryDto,
        replace_entry_id: Option<&str>,
        max_entries: usize,
    ) -> Result<(), DatabaseError> {
        let mut state = lock(&self.state);
        state.recent.retain(|existing| {
            existing.id != entry.id && replace_entry_id.is_none_or(|replaced| existing.id != replaced)
        });
        state.recent.push(entry.clone());
        sort_recent(&mut state.recent);
        state.recent.truncate(max_entries);
        Ok(())
    }

    fn delete_recent_entry(&self, id: &str) -> Result<(), DatabaseError> {
        lock(&self.state).recent.retain(|entry| entry.id != id);
        Ok(())
    }

    fn clear_recent_entries(&self) -> Result<(), DatabaseError> {
        lock(&self.state).recent.clear();
        Ok(())
    }

    fn checkpoint(&self) -> Result<(), DatabaseError> {
        lock(&self.state).checkpoints += 1;
        Ok(())
    }
}

fn sort_recent(entries: &mut [RecentEntryDto]) {
    entries.sort_by(|a, b| b.last_played.cmp(&a.last_played).then_with(|| a.id.cmp(&b.id)));
}

fn raw_from_music(record: &MusicCacheRecordDto) -> RawMediaRecordDto {
    RawMediaRecordDto {
        path: record.path.clone(),
        title: record.title.clone(),
        media_type: MediaPlaybackType::Music,
        date_added: record.date_added,
        duration: record.duration,
        year: record.year,
        artist: record.artist.clone(),
        album: record.album.clone(),
        album_artist: record.album_artist.clone(),
        composers: record.composers.clone(),
        genre: record.genre.clone(),
        track_number: record.track_number,
        bitrate: record.bitrate,
        ..RawMediaRecordDto::default()
    }
}

fn raw_from_video(record: &VideoCacheRecordDto) -> RawMediaRecordDto {
    RawMediaRecordDto {
        path: record.path.clone(),
        title: record.title.clone(),
        media_type: MediaPlaybackType::Video,
        date_added: record.date_added,
        duration: record.duration,
        year: record.year,
        subtitle: record.subtitle.clone(),
        producers: record.producers.clone(),
        writers: record.writers.clone(),
        width: record.width,
        height: record.height,
        video_bitrate: record.video_bitrate,
        ..RawMediaRecordDto::default()
    }
}

// ---------------------------------------------------------------------------
// MemoryPlaylistReader
// ---------------------------------------------------------------------------

/// An in-memory [`PlaylistReader`] keyed by exact path string.
///
/// Playlist expansion in `screenbox-core` is I/O-free; tests (and P2-B2's filesystem layer tests before the real
/// reader is wired) point a [`DefaultMediaSourceFactory`](crate::media_source::DefaultMediaSourceFactory) at this
/// double. Paths are compared verbatim, so a test must register the same path string the playlist source carries
/// (for example `/tmp/playlists/test.m3u`), or a resolved absolute entry path.
#[derive(Clone, Debug, Default)]
pub struct MemoryPlaylistReader {
    files: Arc<RwLock<HashMap<String, Vec<u8>>>>,
}

impl MemoryPlaylistReader {
    /// Creates an empty reader; every playlist reads as missing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Builder form of [`Self::insert`].
    #[must_use]
    pub fn with_file(self, path: impl Into<String>, content: impl Into<Vec<u8>>) -> Self {
        self.insert(path, content);
        self
    }

    /// Registers (or replaces) the bytes returned for `path`.
    pub fn insert(&self, path: impl Into<String>, content: impl Into<Vec<u8>>) {
        write(&self.files).insert(path.into(), content.into());
    }

    /// Removes `path`, returning the bytes it held.
    pub fn remove(&self, path: &str) -> Option<Vec<u8>> {
        write(&self.files).remove(path)
    }

    /// Whether `path` has registered bytes.
    #[must_use]
    pub fn contains(&self, path: &str) -> bool {
        read(&self.files).contains_key(path)
    }

    /// Number of registered playlists.
    #[must_use]
    pub fn len(&self) -> usize {
        read(&self.files).len()
    }

    /// True when no playlist is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl PlaylistReader for MemoryPlaylistReader {
    fn read_playlist(&self, path: &str) -> Option<Vec<u8>> {
        read(&self.files).get(path).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::DispatcherExt;
    use crate::state::SettingsStorageExt;

    #[test]
    fn test_clock_advances_only_on_command() {
        let clock = TestClock::new();
        assert_eq!(clock.now_nanos(), 0);
        clock.advance(TimeSpan::from_millis(1500));
        assert_eq!(clock.now_nanos(), 1_500_000_000);
        assert_eq!(
            clock.now(),
            TimeSpan::from_millis(1500),
            "TimeSpan is ticks, so 1500 ms round-trips"
        );
        clock.set(TimeSpan::from_secs(2));
        assert_eq!(clock.now_nanos(), 2_000_000_000);
    }

    #[test]
    fn advance_and_poll_fires_due_timers_exactly() {
        let clock = TestClock::new();
        let queue = clock.queue();
        let timer = queue.create_timer();
        let hits = Rc::new(Cell::new(0_u32));
        timer.set_callback({
            let hits = Rc::clone(&hits);
            move || hits.set(hits.get() + 1)
        });
        timer.start(TimeSpan::from_secs(1));

        assert_eq!(clock.advance_and_poll(&queue, TimeSpan::from_millis(999)), 0);
        assert_eq!(hits.get(), 0);
        assert_eq!(clock.advance_and_poll(&queue, TimeSpan::from_millis(1)), 1);
        assert_eq!(hits.get(), 1);
    }

    #[test]
    fn test_dispatcher_queues_until_run_and_runs_nested_work_after() {
        let dispatcher = TestDispatcher::new();
        let log = Arc::new(Mutex::new(Vec::new()));

        let outer_log = Arc::clone(&log);
        let nested = dispatcher.clone();
        assert!(dispatcher.try_enqueue(Box::new(move || {
            lock(&outer_log).push("outer");
            let inner_log = Arc::clone(&outer_log);
            nested.try_enqueue(Box::new(move || lock(&inner_log).push("nested")));
        })));
        assert_eq!(dispatcher.pending_count(), 1);
        assert!(lock(&log).is_empty());

        assert_eq!(dispatcher.run_pending(), 2);
        assert_eq!(*lock(&log), ["outer", "nested"]);
        assert!(dispatcher.is_idle());
    }

    #[test]
    fn detached_dispatcher_enqueues_instead_of_running_inline() {
        let dispatcher = TestDispatcher::detached();
        let ran = Arc::new(Mutex::new(false));
        let flag = Arc::clone(&ran);
        assert!(dispatcher.try_execute_or_enqueue(move || *lock(&flag) = true));
        assert!(!*lock(&ran));
        assert_eq!(dispatcher.pending_count(), 1);
        dispatcher.run_pending();
        assert!(*lock(&ran));
    }

    #[test]
    fn attached_dispatcher_runs_inline() {
        let dispatcher = TestDispatcher::new();
        let ran = Arc::new(Mutex::new(false));
        let flag = Arc::clone(&ran);
        dispatcher.try_execute_or_enqueue(move || *lock(&flag) = true);
        assert!(*lock(&ran));
        assert!(dispatcher.is_idle());
    }

    #[test]
    fn run_next_and_clear_are_exact() {
        let dispatcher = TestDispatcher::new();
        let log = Arc::new(Mutex::new(Vec::new()));
        for label in 0..3_u8 {
            let log = Arc::clone(&log);
            dispatcher.try_enqueue(Box::new(move || lock(&log).push(label)));
        }
        assert!(dispatcher.run_next());
        assert_eq!(*lock(&log), [0]);
        assert_eq!(dispatcher.clear(), 2);
        assert!(!dispatcher.run_next());
    }

    #[test]
    fn memory_storage_returns_default_for_missing_and_mistyped_keys() {
        let storage = MemorySettingsStorage::new();
        assert_eq!(storage.get_value("missing", 7_i32), 7);

        storage.set_value("flag", true);
        assert!(storage.get_value("flag", false));
        assert_eq!(storage.get_value("flag", 0_i32), 0, "stored as bool, read as int");
        assert!(storage.contains("flag"));
        assert_eq!(storage.len(), 1);

        storage.set_value("flag", 3_i32);
        assert_eq!(storage.get_value("flag", 0_i32), 3);
        assert!(
            storage.get_value("flag", true),
            "stored as int 3, read as bool: not a bool, so the default"
        );

        assert!(storage.remove("flag"));
        assert!(!storage.remove("flag"));
        assert!(storage.is_empty());
    }

    #[test]
    fn memory_storage_is_shared_between_clones() {
        let storage = MemorySettingsStorage::new();
        let clone = storage.clone();
        storage.set_value("volume", 42_i32);
        assert_eq!(clone.get_value("volume", 0_i32), 42);
        clone.clear();
        assert!(storage.is_empty());
    }
}
