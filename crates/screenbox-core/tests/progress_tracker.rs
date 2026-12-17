//! `PlaybackProgressTracker` (P3-B4): the capacity-64 cache, its three caches, disk round-trip and suspend flush.
//!
//! No upstream test file covers the tracker, so the cases here are transcribed from `PlaybackProgressTracker.cs`
//! branch by branch. `LastUpdated` reads an injected clock so "was this loaded?" is deterministic; the suspend case
//! drives the real `Lifecycle::suspend` drain so the `SuspendingMessage` registration is exercised end-to-end.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use screenbox_core::dispatch::InlineDispatcher;
use screenbox_core::messages::SuspendingMessage;
use screenbox_core::messaging::MessageBus;
use screenbox_core::models::MediaPlaybackProgress;
use screenbox_core::runtime::errors::DatabaseError;
use screenbox_core::runtime::lifecycle::Lifecycle;
use screenbox_core::runtime::registry::AppServices;
use screenbox_core::services::{CAPACITY, DatabaseService, PlaybackProgressTracker};
use screenbox_core::state::SettingsStorage;
use screenbox_core::testing::{MemoryDatabase, MemorySettingsStorage};
use screenbox_core::time::{DateTimeOffset, TimeSpan};

// ---------------------------------------------------------------------------
// A database double that can fail
// ---------------------------------------------------------------------------

/// Wraps [`MemoryDatabase`] and fails the two progress methods when a flag is set.
#[derive(Default)]
struct FlakyDatabase {
    inner: MemoryDatabase,
    fail_save: AtomicUsize,
    fail_load: AtomicUsize,
    saves: AtomicUsize,
}

impl FlakyDatabase {
    fn new() -> Self {
        Self::default()
    }

    fn saved_progress(&self) -> Vec<MediaPlaybackProgress> {
        self.inner.load_playback_progress().expect("memory read")
    }

    fn seed(&self, entries: &[(&str, TimeSpan)]) {
        let rows: Vec<MediaPlaybackProgress> = entries
            .iter()
            .map(|(location, position)| MediaPlaybackProgress::new(*location, *position))
            .collect();
        self.inner
            .replace_playback_progress(&rows)
            .expect("seed progress");
    }
}

impl DatabaseService for FlakyDatabase {
    fn initialize(&self) -> Result<(), DatabaseError> {
        self.inner.initialize()
    }

    fn load_library_cache(
        &self,
        media_type: screenbox_core::enums::MediaPlaybackType,
    ) -> Result<screenbox_core::models::RawCacheLoadResultDto, DatabaseError> {
        self.inner.load_library_cache(media_type)
    }

    fn save_music_cache(
        &self,
        folder_paths: &[String],
        records: &[screenbox_core::models::MusicCacheRecordDto],
    ) -> Result<(), DatabaseError> {
        self.inner.save_music_cache(folder_paths, records)
    }

    fn save_video_cache(
        &self,
        folder_paths: &[String],
        records: &[screenbox_core::models::VideoCacheRecordDto],
    ) -> Result<(), DatabaseError> {
        self.inner.save_video_cache(folder_paths, records)
    }

    fn replace_playback_progress(&self, snapshot: &[MediaPlaybackProgress]) -> Result<(), DatabaseError> {
        if self.fail_save.load(Ordering::SeqCst) > 0 {
            return Err(DatabaseError::Query("disk full".to_string()));
        }
        self.saves.fetch_add(1, Ordering::SeqCst);
        self.inner.replace_playback_progress(snapshot)
    }

    fn load_playback_progress(&self) -> Result<Vec<MediaPlaybackProgress>, DatabaseError> {
        if self.fail_load.load(Ordering::SeqCst) > 0 {
            return Err(DatabaseError::Query("database locked".to_string()));
        }
        self.inner.load_playback_progress()
    }

    fn save_playlist(
        &self,
        playlist: &screenbox_core::models::PlaylistRecordDto,
    ) -> Result<(), DatabaseError> {
        self.inner.save_playlist(playlist)
    }

    fn load_playlist(
        &self,
        id: &str,
    ) -> Result<Option<screenbox_core::models::PlaylistRecordDto>, DatabaseError> {
        self.inner.load_playlist(id)
    }

    fn list_playlists(&self) -> Result<Vec<screenbox_core::models::PlaylistRecordDto>, DatabaseError> {
        self.inner.list_playlists()
    }

    fn delete_playlist(&self, id: &str) -> Result<(), DatabaseError> {
        self.inner.delete_playlist(id)
    }

    fn load_recent_entries(
        &self,
        max_entries: usize,
    ) -> Result<Vec<screenbox_core::models::RecentEntryDto>, DatabaseError> {
        self.inner.load_recent_entries(max_entries)
    }

    fn upsert_recent_entry(
        &self,
        entry: &screenbox_core::models::RecentEntryDto,
        replace_entry_id: Option<&str>,
        max_entries: usize,
    ) -> Result<(), DatabaseError> {
        self.inner
            .upsert_recent_entry(entry, replace_entry_id, max_entries)
    }

    fn delete_recent_entry(&self, id: &str) -> Result<(), DatabaseError> {
        self.inner.delete_recent_entry(id)
    }

    fn clear_recent_entries(&self) -> Result<(), DatabaseError> {
        self.inner.clear_recent_entries()
    }

    fn checkpoint(&self) -> Result<(), DatabaseError> {
        self.inner.checkpoint()
    }
}

// ---------------------------------------------------------------------------
// A controllable clock
// ---------------------------------------------------------------------------

/// A clock whose reading only moves when the test sets it.
#[derive(Clone, Default)]
struct ManualClock {
    now: Arc<Mutex<DateTimeOffset>>,
}

impl ManualClock {
    fn at(ticks_seconds: i64) -> Self {
        Self {
            now: Arc::new(Mutex::new(
                DateTimeOffset::from_unix_seconds(ticks_seconds).expect("valid"),
            )),
        }
    }

    fn set(&self, ticks_seconds: i64) {
        *self.now.lock().expect("clock lock") =
            DateTimeOffset::from_unix_seconds(ticks_seconds).expect("valid");
    }

    fn reader(&self) -> impl Fn() -> DateTimeOffset + Send + Sync + 'static {
        let now = Arc::clone(&self.now);
        move || *now.lock().expect("clock lock")
    }
}

fn tracker_with_clock(clock: &ManualClock) -> (Arc<PlaybackProgressTracker>, Arc<FlakyDatabase>) {
    let database = Arc::new(FlakyDatabase::new());
    let tracker = Arc::new(PlaybackProgressTracker::with_clock(
        Arc::clone(&database) as Arc<dyn DatabaseService>,
        clock.reader(),
    ));
    (tracker, database)
}

// ---------------------------------------------------------------------------
// In-memory behaviour
// ---------------------------------------------------------------------------

#[test]
fn a_new_tracker_is_not_loaded_and_returns_zero() {
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);

    assert!(!tracker.is_loaded());
    assert_eq!(tracker.last_updated(), DateTimeOffset::MIN);
    assert_eq!(tracker.get_position("missing.mp3"), TimeSpan::ZERO);
}

#[test]
fn updating_sets_last_updated_from_the_clock_without_touching_disk() {
    let clock = ManualClock::at(1_000);
    let (tracker, database) = tracker_with_clock(&clock);

    tracker.update_progress("a.mp3", TimeSpan::from_secs(42));

    assert!(tracker.is_loaded());
    assert_eq!(tracker.last_updated(), clock.reader()());
    assert_eq!(tracker.get_position("a.mp3"), TimeSpan::from_secs(42));
    assert_eq!(
        database.saves.load(Ordering::SeqCst),
        0,
        "updating is in-memory only; persistence is the explicit save / suspend path"
    );

    clock.set(2_000);
    tracker.update_progress("a.mp3", TimeSpan::from_secs(43));
    assert_eq!(tracker.last_updated(), clock.reader()());
}

#[test]
fn updating_an_unknown_location_inserts_it_at_the_front() {
    let (tracker, _database) = {
        let clock = ManualClock::at(1_000);
        let (tracker, database) = tracker_with_clock(&clock);
        tracker.update_progress("first", TimeSpan::from_secs(1));
        tracker.update_progress("second", TimeSpan::from_secs(2));
        (tracker, database)
    };
    let snapshot = tracker.snapshot();
    assert_eq!(snapshot[0].location, "second");
    assert_eq!(snapshot[1].location, "first");
}

#[test]
fn updating_an_existing_location_in_place_does_not_reorder() {
    // Only the `_updateCache` hit reorders; an update by search leaves the list as it was (the port's fidelity to
    // `item = _progressList.Find(...)` then `item.Position = position`).
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(1));
    tracker.update_progress("b", TimeSpan::from_secs(2)); // list: b, a; update cache = b

    tracker.update_progress("a", TimeSpan::from_secs(10)); // cache miss → search; list stays b, a
    let snapshot = tracker.snapshot();
    assert_eq!(snapshot[0].location, "b");
    assert_eq!(snapshot[1].location, "a");
    assert_eq!(snapshot[1].position, TimeSpan::from_secs(10));
}

#[test]
fn the_update_cache_moves_a_repeatedly_updated_location_to_the_front() {
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(1));
    tracker.update_progress("b", TimeSpan::from_secs(2));
    tracker.update_progress("c", TimeSpan::from_secs(3)); // list: c, b, a

    // Not the cached one (cache = c), so the search path leaves it in place.
    tracker.update_progress("a", TimeSpan::from_secs(10));
    let order: Vec<String> = tracker
        .snapshot()
        .into_iter()
        .map(|entry| entry.location)
        .collect();
    assert_eq!(order, ["c", "b", "a"]);

    // Now `a` IS the cache: the second update finds it via the cache and moves it to the front.
    tracker.update_progress("a", TimeSpan::from_secs(11));
    let order: Vec<String> = tracker
        .snapshot()
        .into_iter()
        .map(|entry| entry.location)
        .collect();
    assert_eq!(order, ["a", "c", "b"]);
    assert_eq!(tracker.get_position("a"), TimeSpan::from_secs(11));
}

#[test]
fn updating_the_front_item_via_the_cache_keeps_one_entry() {
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(1));
    tracker.update_progress("a", TimeSpan::from_secs(2));
    tracker.update_progress("a", TimeSpan::from_secs(3));

    let snapshot = tracker.snapshot();
    assert_eq!(snapshot.len(), 1, "no duplicate entry");
    assert_eq!(snapshot[0].position, TimeSpan::from_secs(3));
}

#[test]
fn the_capacity_is_64_and_the_65th_new_location_evicts_the_oldest() {
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    assert_eq!(CAPACITY, 64);

    for index in 0..CAPACITY {
        tracker.update_progress(&format!("track-{index}"), TimeSpan::from_secs(index as i64));
    }
    assert_eq!(tracker.snapshot().len(), CAPACITY);
    // Newest first: the last inserted is at the front, the first at the back.
    let snapshot = tracker.snapshot();
    assert_eq!(snapshot[0].location, "track-63");
    assert_eq!(snapshot[CAPACITY - 1].location, "track-0");

    tracker.update_progress("track-64", TimeSpan::from_secs(64));
    let snapshot = tracker.snapshot();
    assert_eq!(snapshot.len(), CAPACITY, "never more than 64");
    assert_eq!(snapshot[0].location, "track-64");
    assert_eq!(
        tracker.get_position("track-0"),
        TimeSpan::ZERO,
        "the entry at index 64 (the oldest) was removed"
    );
    assert_eq!(tracker.get_position("track-1"), TimeSpan::from_secs(1));
}

#[test]
fn re_adding_after_remove_position_reinserts_from_the_stale_update_cache() {
    // `RemovePosition` clears `_removeCache`, not `_updateCache` (upstream only nulls the update cache in
    // `UpdateProgress` and `ClearAll`). So a position update right after a removal takes the cached branch with a
    // location that is no longer in the list: `IndexOf` misses, nothing is removed, and the entry is inserted.
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(1));
    tracker.remove_position("a");
    assert!(tracker.snapshot().is_empty());

    tracker.update_progress("a", TimeSpan::from_secs(5));
    let snapshot = tracker.snapshot();
    assert_eq!(snapshot.len(), 1);
    assert_eq!(snapshot[0].location, "a");
    assert_eq!(snapshot[0].position, TimeSpan::from_secs(5));
    assert_eq!(tracker.get_position("a"), TimeSpan::from_secs(5));
}

#[test]
fn remove_position_forgets_one_location_and_keeps_the_rest() {
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(1));
    tracker.update_progress("b", TimeSpan::from_secs(2));

    tracker.remove_position("a");
    assert_eq!(tracker.get_position("a"), TimeSpan::ZERO);
    assert_eq!(tracker.get_position("b"), TimeSpan::from_secs(2));
    assert_eq!(tracker.snapshot().len(), 1);
    assert!(tracker.is_loaded());
}

#[test]
fn remove_position_is_idempotent_through_the_remove_cache_and_updates_the_clock() {
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(1));
    tracker.update_progress("a", TimeSpan::from_secs(2));

    clock.set(5_000);
    tracker.remove_position("a");
    assert_eq!(tracker.last_updated(), clock.reader()());

    // The second call for the same location returns early (`if (_removeCache == location) return;`) after
    // setting `LastUpdated`, so the clock still moves.
    clock.set(6_000);
    tracker.remove_position("a");
    assert_eq!(tracker.last_updated(), clock.reader()());
    assert!(tracker.snapshot().is_empty());

    // An update clears the remove cache (`_removeCache = null`), so a later remove runs again.
    tracker.update_progress("a", TimeSpan::from_secs(7));
    clock.set(7_000);
    tracker.remove_position("a");
    assert_eq!(tracker.last_updated(), clock.reader()());
    assert_eq!(tracker.get_position("a"), TimeSpan::ZERO);
}

#[test]
fn a_second_remove_of_another_location_does_the_work() {
    // Only a repeat of the *same* location is short-circuited; a different location replaces the cache.
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(1));
    tracker.update_progress("b", TimeSpan::from_secs(2));
    tracker.remove_position("a");
    tracker.remove_position("b");
    assert!(tracker.snapshot().is_empty());
}

#[test]
fn update_clears_the_remove_cache_so_a_later_remove_is_not_skipped() {
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(1));
    tracker.remove_position("a"); // remove cache = a
    tracker.update_progress("a", TimeSpan::from_secs(2)); // remove cache = null, update cache = a
    tracker.remove_position("a"); // must remove, not hit `_removeCache == a`
    assert!(tracker.snapshot().is_empty());
}

#[test]
fn removing_an_unknown_location_is_harmless() {
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.remove_position("never");
    assert!(tracker.snapshot().is_empty());
    assert!(tracker.is_loaded(), "LastUpdated moved");
}

#[test]
fn clear_all_empties_the_list_and_resets_both_caches() {
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(1));
    tracker.update_progress("b", TimeSpan::from_secs(2));

    clock.set(9_000);
    tracker.clear_all();

    assert!(tracker.snapshot().is_empty());
    assert_eq!(tracker.get_position("a"), TimeSpan::ZERO);
    assert_eq!(tracker.last_updated(), clock.reader()());
    assert!(tracker.is_loaded());

    // Neither cache is stale: a re-add takes a brand-new entry and removing it works on the first call.
    tracker.update_progress("a", TimeSpan::from_secs(3));
    assert_eq!(tracker.snapshot().len(), 1);
    tracker.remove_position("a");
    assert!(tracker.snapshot().is_empty());
}

// ---------------------------------------------------------------------------
// Disk round-trip
// ---------------------------------------------------------------------------

#[test]
fn save_replaces_the_whole_table_with_a_snapshot() {
    let clock = ManualClock::at(1_000);
    let (tracker, database) = tracker_with_clock(&clock);
    // Pre-existing rows that are not in the snapshot must disappear: it is a full replacement.
    database.seed(&[("stale.mp3", TimeSpan::from_secs(9))]);

    tracker.update_progress("a", TimeSpan::from_secs(11));
    tracker.update_progress("b", TimeSpan::from_secs(22));
    tracker.save_to_disk();

    let saved = database.saved_progress();
    assert_eq!(saved.len(), 2);
    let by_location: HashMap<String, TimeSpan> = saved
        .into_iter()
        .map(|entry| (entry.location, entry.position))
        .collect();
    assert_eq!(by_location.get("a"), Some(&TimeSpan::from_secs(11)));
    assert_eq!(by_location.get("b"), Some(&TimeSpan::from_secs(22)));
    assert!(!by_location.contains_key("stale.mp3"));
}

#[test]
fn clearing_and_saving_empties_the_table() {
    // `SettingsPageViewModel.ClearPlaybackPositionHistoryAsync`: `ClearAll()` then `SaveToDiskAsync()`.
    let clock = ManualClock::at(1_000);
    let (tracker, database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(11));
    tracker.save_to_disk();
    assert_eq!(database.saved_progress().len(), 1);

    tracker.clear_all();
    tracker.save_to_disk();
    assert!(database.saved_progress().is_empty());
}

#[test]
fn load_replaces_the_in_memory_list_and_sets_last_updated() {
    let clock = ManualClock::at(1_000);
    let (tracker, database) = tracker_with_clock(&clock);
    database.seed(&[
        ("a.mp3", TimeSpan::from_secs(5)),
        ("b.mp3", TimeSpan::from_secs(10)),
    ]);

    tracker.load_from_disk();

    assert!(tracker.is_loaded(), "the load marks the tracker loaded");
    assert_eq!(tracker.last_updated(), clock.reader()());
    assert_eq!(tracker.get_position("a.mp3"), TimeSpan::from_secs(5));
    assert_eq!(tracker.get_position("b.mp3"), TimeSpan::from_secs(10));
    assert_eq!(
        tracker.last_updated(),
        DateTimeOffset::from_unix_seconds(1_000).expect("valid")
    );
}

#[test]
fn a_table_larger_than_the_capacity_is_truncated_to_the_newest_rows() {
    // Only a foreign writer can exceed 64 rows (this tracker never does). Upstream's `loaded.Capacity = Capacity`
    // throws there and the `catch` leaves the tracker unloaded; the port keeps the newest rows instead of losing
    // the whole load.
    let clock = ManualClock::at(1_000);
    let (tracker, database) = tracker_with_clock(&clock);
    let rows: Vec<MediaPlaybackProgress> = (0..CAPACITY + 6)
        .map(|index| {
            MediaPlaybackProgress::new(
                format!("extra-{index}"),
                TimeSpan::from_secs(i64::try_from(index).expect("small")),
            )
        })
        .collect();
    database.inner.replace_playback_progress(&rows).expect("seed");

    tracker.load_from_disk();

    assert!(tracker.is_loaded());
    assert_eq!(tracker.snapshot().len(), CAPACITY);
}

#[test]
fn a_loaded_list_replaces_previous_in_memory_entries() {
    let clock = ManualClock::at(1_000);
    let (tracker, database) = tracker_with_clock(&clock);
    tracker.update_progress("in-memory.mp3", TimeSpan::from_secs(1));
    database.seed(&[("from-disk.mp3", TimeSpan::from_secs(2))]);

    tracker.load_from_disk();

    assert_eq!(tracker.get_position("from-disk.mp3"), TimeSpan::from_secs(2));
    assert_eq!(tracker.get_position("in-memory.mp3"), TimeSpan::ZERO);
}

#[test]
fn save_and_load_round_trip_through_a_real_write() {
    let clock = ManualClock::at(1_000);
    let (writer, database) = tracker_with_clock(&clock);
    writer.update_progress("a", TimeSpan::from_millis(123_456_789));
    writer.update_progress("b", TimeSpan::from_ticks(7));
    writer.save_to_disk();

    let reader = PlaybackProgressTracker::with_clock(
        Arc::clone(&database) as Arc<dyn DatabaseService>,
        clock.reader(),
    );
    reader.load_from_disk();
    assert_eq!(reader.get_position("a"), TimeSpan::from_millis(123_456_789));
    assert_eq!(reader.get_position("b"), TimeSpan::from_ticks(7));
}

#[test]
fn a_failed_load_is_swallowed_and_leaves_the_tracker_unloaded() {
    let clock = ManualClock::at(1_000);
    let (tracker, database) = tracker_with_clock(&clock);
    database.fail_load.store(1, Ordering::SeqCst);

    tracker.load_from_disk(); // must not panic or take the error out of the tracker

    assert!(!tracker.is_loaded(), "a failed load does not mark it loaded");
    assert_eq!(tracker.last_updated(), DateTimeOffset::MIN);
    assert!(tracker.snapshot().is_empty());
}

#[test]
fn a_failed_save_is_swallowed_and_keeps_the_in_memory_list() {
    let clock = ManualClock::at(1_000);
    let (tracker, database) = tracker_with_clock(&clock);
    tracker.update_progress("a", TimeSpan::from_secs(9));
    database.fail_save.store(1, Ordering::SeqCst);

    tracker.save_to_disk(); // must not panic

    assert_eq!(
        tracker.get_position("a"),
        TimeSpan::from_secs(9),
        "a failed persist does not drop the in-memory progress"
    );
    assert!(database.saved_progress().is_empty());
}

#[test]
fn the_tracker_never_consults_settings() {
    // `PersistPlaybackPosition`/`RestorePlaybackPosition` gate the *caller* (`SeekBarViewModel`); the tracker has no
    // settings parameter and updates regardless, which is what lets P4/P7 own that policy without touching this type.
    let clock = ManualClock::at(1_000);
    let (tracker, _database) = tracker_with_clock(&clock);
    tracker.update_progress("any.mp3", TimeSpan::from_secs(1));
    assert_eq!(tracker.get_position("any.mp3"), TimeSpan::from_secs(1));
}

// ---------------------------------------------------------------------------
// Suspend flush through the message bus
// ---------------------------------------------------------------------------

#[test]
fn the_suspend_handler_saves_the_progress_before_the_checkpoint() {
    let clock = ManualClock::at(1_000);
    let (tracker, database) = tracker_with_clock(&clock);
    let bus = Rc::new(MessageBus::new());
    let _subscription = PlaybackProgressTracker::register_suspend_handler(&tracker, &bus);

    let settings = Arc::new(MemorySettingsStorage::new());
    let services = AppServices::builder()
        .dispatcher(Arc::new(InlineDispatcher))
        .settings(Arc::clone(&settings) as Arc<dyn SettingsStorage + Send + Sync>)
        .database(Arc::clone(&database) as Arc<dyn DatabaseService>)
        .build()
        .expect("services");
    let mut lifecycle = Lifecycle::new(Arc::new(services), Rc::clone(&bus));
    lifecycle.start().expect("start");

    tracker.update_progress("resume.mp3", TimeSpan::from_secs(77));
    assert!(
        database.saved_progress().is_empty(),
        "nothing is persisted before suspend"
    );

    let report = lifecycle.suspend().expect("suspend");
    assert!(report.clean(), "{report:?}");
    assert_eq!(report.suspended_tasks, 1, "the tracker contributed one task");
    assert_eq!(
        database.saved_progress(),
        vec![MediaPlaybackProgress::new("resume.mp3", TimeSpan::from_secs(77))]
    );
    assert_eq!(database.inner.checkpoint_count(), 1);
}

#[test]
fn dropping_the_subscription_unregisters_the_suspend_handler() {
    let bus = Rc::new(MessageBus::new());
    {
        let clock = ManualClock::at(1_000);
        let (tracker, _database) = tracker_with_clock(&clock);
        let subscription = PlaybackProgressTracker::register_suspend_handler(&tracker, &bus);
        assert_eq!(bus.recipient_count::<SuspendingMessage>(), 1);
        drop(subscription);
    }
    assert_eq!(bus.recipient_count::<SuspendingMessage>(), 0);
    assert!(bus.send_collection(SuspendingMessage::new()).is_empty());
}

#[test]
fn a_suspend_with_a_second_tracker_contributes_one_task_each() {
    // Upstream registers `PlaybackProgressTracker` once as a singleton; the port's registration is per tracker
    // handle, and the bus collects one task per registered recipient in registration order.
    let bus = Rc::new(MessageBus::new());
    let clock_a = ManualClock::at(1_000);
    let clock_b = ManualClock::at(2_000);
    let (a, database_a) = tracker_with_clock(&clock_a);
    let (b, database_b) = tracker_with_clock(&clock_b);
    let _sub_a = PlaybackProgressTracker::register_suspend_handler(&a, &bus);
    let _sub_b = PlaybackProgressTracker::register_suspend_handler(&b, &bus);
    a.update_progress("a.mp3", TimeSpan::from_secs(1));
    b.update_progress("b.mp3", TimeSpan::from_secs(2));

    let tasks = bus.send_collection(SuspendingMessage::new());
    assert_eq!(tasks.len(), 2);
    for task in tasks {
        task.run();
    }
    assert_eq!(
        database_a.saved_progress(),
        vec![MediaPlaybackProgress::new("a.mp3", TimeSpan::from_secs(1))]
    );
    assert_eq!(
        database_b.saved_progress(),
        vec![MediaPlaybackProgress::new("b.mp3", TimeSpan::from_secs(2))]
    );
}

#[test]
fn the_suspend_task_can_run_on_another_thread() {
    // `Lifecycle::suspend` runs each `SuspendingTask` wherever the composition root drains the bus; the task holds
    // its own `Arc` and must not borrow the tracker.
    let clock = ManualClock::at(1_000);
    let (tracker, database) = tracker_with_clock(&clock);
    let bus = Rc::new(MessageBus::new());
    let _subscription = PlaybackProgressTracker::register_suspend_handler(&tracker, &bus);
    tracker.update_progress("threaded.mp3", TimeSpan::from_secs(3));

    let tasks = bus.send_collection(SuspendingMessage::new());
    assert_eq!(tasks.len(), 1);
    std::thread::spawn(move || tasks.into_iter().for_each(|task| task.run()))
        .join()
        .expect("task thread joins");

    assert_eq!(
        database.saved_progress(),
        vec![MediaPlaybackProgress::new("threaded.mp3", TimeSpan::from_secs(3))]
    );
}
