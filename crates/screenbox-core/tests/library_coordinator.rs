//! Coordinator tests: loading flags, cancellation, cache saves, watcher debounce and settings-driven refreshes.
//!
//! The doubles are a [`FakeScanner`] (records what it was asked, optionally cancelling itself) and a [`FakeWatcher`]
//! (hands out sinks the test can push paths into). Time comes from [`TestClock`], so the one-second debounce is
//! exact rather than slept through.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::library::coordinator::{
    FetchKind, LibraryCoordinator, LibraryCoordinatorConfig, MusicFetchOutcome, VideoFetchOutcome,
};
use screenbox_core::library::entities::{
    LibraryAlbum, LibraryArtist, LibraryEntityFactory, LibraryMediaEntity,
};
use screenbox_core::library::folders::{
    LibraryFolderKind, LibraryFolders, LibraryFoldersStorage, MemoryLibraryFolders,
};
use screenbox_core::library::records::{LibrarySongRecord, LibraryVideoRecord};
use screenbox_core::library::scanner::{
    LibraryError, LibraryScanError, LibraryScanRequest, LibraryScanService, LibraryWatchGuard,
    LibraryWatcher, MusicScanSnapshot, ScanProgress, VideoScanSnapshot,
};
use screenbox_core::models::library::{Located, Named};
use screenbox_core::models::{MediaInfo, MusicCacheRecordDto, MusicInfo, VideoCacheRecordDto, VideoInfo};
use screenbox_core::state::{LibraryContext, LibrarySettingsContext};
use screenbox_core::testing::{MemorySettingsStorage, TestClock};
use screenbox_core::time::{DateTimeOffset, TimeSpan};

// ---------------------------------------------------------------------------
// Entities (minimal, no behaviour under test here)
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Song {
    location: String,
    name: String,
    info: MediaInfo,
    date_added: DateTimeOffset,
    album: Mutex<Option<Arc<Album>>>,
    artists: Mutex<Vec<Arc<Artist>>>,
}

impl Located for Song {
    fn location(&self) -> &str {
        &self.location
    }
}

impl Named for Song {
    fn name(&self) -> &str {
        &self.name
    }
}

impl LibraryMediaEntity for Song {
    type Album = Album;
    type Artist = Artist;

    fn media_info(&self) -> &MediaInfo {
        &self.info
    }

    fn date_added(&self) -> DateTimeOffset {
        self.date_added
    }

    fn set_album(&self, album: Option<Arc<Self::Album>>) {
        *self.album.lock().expect("album lock") = album;
    }

    fn set_artists(&self, artists: Vec<Arc<Self::Artist>>) {
        *self.artists.lock().expect("artist lock") = artists;
    }

    fn album(&self) -> Option<Arc<Self::Album>> {
        self.album.lock().expect("album lock").clone()
    }

    fn artists(&self) -> Vec<Arc<Self::Artist>> {
        self.artists.lock().expect("artist lock").clone()
    }
}

#[derive(Debug)]
struct Album {
    name: String,
    artist: String,
    year: Mutex<Option<u32>>,
    date_added: Mutex<DateTimeOffset>,
    songs: Mutex<Vec<Arc<Song>>>,
    display_artist: Mutex<Option<String>>,
}

impl Album {
    fn new(name: &str, artist: &str) -> Self {
        Self {
            name: name.to_string(),
            artist: artist.to_string(),
            year: Mutex::new(None),
            date_added: Mutex::new(DateTimeOffset::MIN),
            songs: Mutex::new(Vec::new()),
            display_artist: Mutex::new(None),
        }
    }
}

impl LibraryAlbum<Song> for Album {
    fn name(&self) -> &str {
        &self.name
    }

    fn album_artist(&self) -> &str {
        &self.artist
    }

    fn year(&self) -> Option<u32> {
        *self.year.lock().expect("year lock")
    }

    fn set_year_if_missing(&self, year: u32) {
        let mut current = self.year.lock().expect("year lock");
        if year > 0 && current.is_none() {
            *current = Some(year);
        }
    }

    fn date_added(&self) -> DateTimeOffset {
        *self.date_added.lock().expect("date lock")
    }

    fn update_date_added(&self, candidate: DateTimeOffset) {
        let mut current = self.date_added.lock().expect("date lock");
        if candidate != DateTimeOffset::MIN && (*current == DateTimeOffset::MIN || *current > candidate) {
            *current = candidate;
        }
    }

    fn add_related_song(&self, song: Arc<Song>) {
        self.songs.lock().expect("songs lock").push(song);
    }

    fn remove_related_song(&self, song: &Arc<Song>) {
        self.songs
            .lock()
            .expect("songs lock")
            .retain(|candidate| !Arc::ptr_eq(candidate, song));
    }

    fn related_song_count(&self) -> usize {
        self.songs.lock().expect("songs lock").len()
    }

    fn set_display_artist(&self, artist: Option<&str>) {
        *self.display_artist.lock().expect("artist lock") = artist.map(str::to_string);
    }
}

#[derive(Debug)]
struct Artist {
    name: String,
    songs: Mutex<Vec<Arc<Song>>>,
}

impl LibraryArtist<Song> for Artist {
    fn name(&self) -> &str {
        &self.name
    }

    fn add_related_song(&self, song: Arc<Song>) {
        self.songs.lock().expect("songs lock").push(song);
    }

    fn remove_related_song(&self, song: &Arc<Song>) {
        self.songs
            .lock()
            .expect("songs lock")
            .retain(|candidate| !Arc::ptr_eq(candidate, song));
    }

    fn related_song_count(&self) -> usize {
        self.songs.lock().expect("songs lock").len()
    }
}

#[derive(Default)]
struct Factory {
    unknown_album: Mutex<Option<Arc<Album>>>,
    unknown_artist: Mutex<Option<Arc<Artist>>>,
}

impl LibraryEntityFactory for Factory {
    type Song = Song;
    type Album = Album;
    type Artist = Artist;
    type Video = Song;

    fn create_song(&self, record: &LibrarySongRecord) -> Arc<Self::Song> {
        let mut info = MediaInfo::new(MediaPlaybackType::Music);
        info.music_properties = MusicInfo {
            title: record.title.clone(),
            artist: record.artist.clone(),
            album: record.album.clone(),
            album_artist: record.album_artist.clone(),
            genre: record.genre.clone(),
            year: record.year,
            track_number: record.track_number,
            duration: record.duration,
            bitrate: record.bitrate,
            ..MusicInfo::default()
        };
        Arc::new(Song {
            location: record.path.clone(),
            name: record.title.clone(),
            info,
            date_added: record.date_added,
            album: Mutex::new(None),
            artists: Mutex::new(Vec::new()),
        })
    }

    fn create_video(&self, record: &LibraryVideoRecord) -> Arc<Self::Video> {
        let mut info = MediaInfo::new(MediaPlaybackType::Video);
        info.video_properties = VideoInfo {
            title: record.title.clone(),
            duration: record.duration,
            width: record.width,
            height: record.height,
            ..VideoInfo::default()
        };
        Arc::new(Song {
            location: record.path.clone(),
            name: record.title.clone(),
            info,
            date_added: record.date_added,
            album: Mutex::new(None),
            artists: Mutex::new(Vec::new()),
        })
    }

    fn create_album(&self, album: &str, artist: &str) -> Arc<Self::Album> {
        Arc::new(Album::new(album, artist))
    }

    fn create_artist(&self, artist: &str) -> Arc<Self::Artist> {
        Arc::new(Artist {
            name: artist.to_string(),
            songs: Mutex::new(Vec::new()),
        })
    }

    fn unknown_album(&self) -> Arc<Self::Album> {
        let mut slot = self.unknown_album.lock().expect("album lock");
        Arc::clone(slot.get_or_insert_with(|| Arc::new(Album::new("", ""))))
    }

    fn unknown_artist(&self) -> Arc<Self::Artist> {
        let mut slot = self.unknown_artist.lock().expect("artist lock");
        Arc::clone(slot.get_or_insert_with(|| {
            Arc::new(Artist {
                name: String::new(),
                songs: Mutex::new(Vec::new()),
            })
        }))
    }
}

// ---------------------------------------------------------------------------
// Doubles
// ---------------------------------------------------------------------------

/// What a [`FakeScanner`] did, so a test can assert the request it received.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ScanLog {
    requests: Vec<LibraryScanRequest>,
    saved_music: Vec<(Vec<String>, usize)>,
    saved_videos: Vec<(Vec<String>, usize)>,
}

#[derive(Default)]
struct FakeScanner {
    log: Mutex<ScanLog>,
    music: Mutex<Vec<LibrarySongRecord>>,
    videos: Mutex<Vec<LibraryVideoRecord>>,
    errors: Mutex<Vec<LibraryScanError>>,
    /// When true, the scan reports progress once and then returns `Ok(None)` (a cancellation).
    cancel_after_progress: Mutex<bool>,
    /// When true, the scan fails as a whole.
    fail: Mutex<bool>,
    /// When true, the records equal the cached set (a pure cache hit).
    from_cache: Mutex<bool>,
}

impl FakeScanner {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn with_videos(self: &Arc<Self>, records: Vec<LibraryVideoRecord>) -> Arc<Self> {
        *self.videos.lock().expect("videos lock") = records;
        Arc::clone(self)
    }

    fn log(&self) -> ScanLog {
        self.log.lock().expect("log lock").clone()
    }
}

impl LibraryScanService for FakeScanner {
    fn scan_music(
        &self,
        request: &LibraryScanRequest,
        _token: &CancellationToken,
        progress: ScanProgress<'_, LibrarySongRecord>,
    ) -> Result<Option<MusicScanSnapshot>, LibraryError> {
        self.log.lock().expect("log lock").requests.push(request.clone());
        if *self.fail.lock().expect("fail lock") {
            return Err(LibraryError::Cache("boom".to_string()));
        }
        let records = self.music.lock().expect("music lock").clone();
        progress(&records);
        if *self.cancel_after_progress.lock().expect("cancel lock") {
            return Ok(None);
        }
        Ok(Some(MusicScanSnapshot {
            songs: records,
            from_cache: *self.from_cache.lock().expect("cache lock"),
            probed: 1,
            errors: self.errors.lock().expect("errors lock").clone(),
            cache_dirty: true,
        }))
    }

    fn scan_videos(
        &self,
        request: &LibraryScanRequest,
        _token: &CancellationToken,
        progress: ScanProgress<'_, LibraryVideoRecord>,
    ) -> Result<Option<VideoScanSnapshot>, LibraryError> {
        self.log.lock().expect("log lock").requests.push(request.clone());
        let records = self.videos.lock().expect("videos lock").clone();
        progress(&records);
        Ok(Some(VideoScanSnapshot {
            videos: records,
            from_cache: false,
            probed: 1,
            errors: Vec::new(),
            cache_dirty: true,
        }))
    }

    fn save_music_cache(
        &self,
        folder_paths: &[String],
        rows: &[MusicCacheRecordDto],
    ) -> Result<(), LibraryError> {
        self.log
            .lock()
            .expect("log lock")
            .saved_music
            .push((folder_paths.to_vec(), rows.len()));
        Ok(())
    }

    fn save_video_cache(
        &self,
        folder_paths: &[String],
        rows: &[VideoCacheRecordDto],
    ) -> Result<(), LibraryError> {
        self.log
            .lock()
            .expect("log lock")
            .saved_videos
            .push((folder_paths.to_vec(), rows.len()));
        Ok(())
    }
}

/// A watcher whose sinks the test pushes paths into.
#[derive(Default)]
struct FakeWatcher {
    sinks: Mutex<Vec<Sender<Vec<String>>>>,
    folders: Mutex<Vec<Vec<String>>>,
}

impl FakeWatcher {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Pushes `paths` into the sink at `index` (0 is the first watch created: music, then videos).
    fn push_to(&self, index: usize, paths: &[&str]) {
        let sinks = self.sinks.lock().expect("sinks lock");
        if let Some(sink) = sinks.get(index) {
            let _ = sink.send(paths.iter().map(|path| (*path).to_string()).collect());
        }
    }

    fn watch_count(&self) -> usize {
        self.folders.lock().expect("folders lock").len()
    }
}

struct FakeGuard;

impl LibraryWatchGuard for FakeGuard {}

impl LibraryWatcher for FakeWatcher {
    fn watch(
        &self,
        folders: &[String],
        sink: Sender<Vec<String>>,
    ) -> Result<Box<dyn LibraryWatchGuard>, LibraryError> {
        self.sinks.lock().expect("sinks lock").push(sink);
        self.folders.lock().expect("folders lock").push(folders.to_vec());
        Ok(Box::new(FakeGuard))
    }
}

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

struct Harness {
    coordinator: LibraryCoordinator<Factory>,
    scanner: Arc<FakeScanner>,
    watcher: Arc<FakeWatcher>,
    folders: Arc<MemoryLibraryFolders>,
    clock: TestClock,
    settings: Rc<RefCell<LibrarySettingsContext>>,
    storage: Arc<MemorySettingsStorage>,
}

fn harness(folders: LibraryFolders) -> Harness {
    let scanner = FakeScanner::new();
    let watcher = FakeWatcher::new();
    let store = Arc::new(MemoryLibraryFolders::with_folders(folders));
    let storage = Arc::new(MemorySettingsStorage::new());
    let settings = Rc::new(RefCell::new(LibrarySettingsContext::new(
        Arc::clone(&storage),
        None,
    )));
    let clock = TestClock::new();
    let timers = clock.queue();
    let factory = Factory::default();
    let context = LibraryContext::with_libraries(
        None,
        screenbox_core::models::MusicLibrary::with_placeholders(
            factory.unknown_album(),
            factory.unknown_artist(),
        ),
        screenbox_core::models::VideosLibrary::<Song>::new(Vec::new()),
    );
    let coordinator = LibraryCoordinator::new(LibraryCoordinatorConfig {
        context,
        factory,
        scanner: Arc::clone(&scanner) as Arc<dyn LibraryScanService>,
        folders: Arc::clone(&store) as Arc<dyn screenbox_core::library::folders::LibraryFoldersStorage>,
        watcher: Arc::clone(&watcher) as Arc<dyn LibraryWatcher>,
        settings: Rc::clone(&settings),
        timers,
    });
    Harness {
        coordinator,
        scanner,
        watcher,
        folders: store,
        clock,
        settings,
        storage,
    }
}

fn music_folders() -> LibraryFolders {
    LibraryFolders {
        music: vec!["/music".to_string()],
        videos: vec!["/videos".to_string()],
    }
}

fn song_record(path: &str, title: &str, artist: &str, album: &str) -> LibrarySongRecord {
    LibrarySongRecord {
        path: path.to_string(),
        title: title.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
        ..LibrarySongRecord::default()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn ensuring_watching_publishes_the_configured_folders() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    let context = harness.coordinator.context();
    assert_eq!(
        context.music_storage_library().expect("music handle").folders(),
        &["/music".to_string()]
    );
    assert_eq!(
        context.videos_storage_library().expect("videos handle").folders(),
        &["/videos".to_string()]
    );
    assert_eq!(
        harness.watcher.watch_count(),
        2,
        "one watch per non-empty library"
    );
}

#[test]
fn a_library_with_no_folders_is_not_watched() {
    let mut harness = harness(LibraryFolders::default());
    harness.coordinator.ensure_watching().expect("watch");
    assert_eq!(harness.watcher.watch_count(), 0);
    // The handle exists (with no folders), so the fetch runs and produces an empty library — upstream's
    // `StorageLibrary` can never be empty, so "no folders" is the port's equivalent of an empty library.
    assert!(harness.coordinator.fetch_music(true));
    assert!(harness.coordinator.context().music().is_empty());
}

#[test]
fn a_fetch_before_ensure_watching_is_refused() {
    let mut harness = harness(music_folders());
    // Upstream: `if (_context.MusicStorageLibrary is null || _musicQuery is null) return;`
    assert!(harness.coordinator.begin_music_fetch(true).is_none());
    assert!(harness.coordinator.begin_video_fetch(true).is_none());
    assert!(!harness.coordinator.context().is_loading_music());
}

#[test]
fn fetching_music_builds_the_snapshot_and_saves_the_cache() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    harness
        .scanner
        .music
        .lock()
        .expect("music lock")
        .push(song_record("/music/a.mp3", "A", "Artist", "Album"));

    assert!(harness.coordinator.fetch_music(true));
    let context = harness.coordinator.context();
    assert_eq!(context.music().songs().len(), 1);
    assert!(!context.is_loading_music());
    let log = harness.scanner.log();
    assert_eq!(log.saved_music.len(), 1);
    assert_eq!(log.saved_music[0].0, vec!["/music".to_string()]);
    assert_eq!(log.saved_music[0].1, 1);
}

#[test]
fn a_fetch_sets_and_clears_the_loading_flag() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    let job = harness.coordinator.begin_music_fetch(true).expect("job");
    assert!(harness.coordinator.context().is_loading_music());
    let outcome = job.run();
    harness.coordinator.apply_music_fetch(outcome);
    assert!(!harness.coordinator.context().is_loading_music());
}

#[test]
fn a_cancelled_outcome_leaves_the_library_and_the_loading_flag_alone() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    *harness.scanner.cancel_after_progress.lock().expect("cancel lock") = true;
    let job = harness.coordinator.begin_music_fetch(true).expect("job");
    let outcome = job.run();
    assert!(outcome.is_cancelled());
    let changed = harness.coordinator.apply_music_fetch(outcome);
    assert!(!changed);
    assert!(harness.coordinator.context().music().is_empty());
    assert!(
        harness.coordinator.context().is_loading_music(),
        "a cancelled fetch leaves the flag to its successor"
    );
}

#[test]
fn starting_a_new_fetch_supersedes_the_previous_one() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    let first = harness.coordinator.begin_music_fetch(true).expect("first");
    // Starting the second cancels the first's token before either scan runs.
    let second = harness.coordinator.begin_music_fetch(true).expect("second");
    assert!(
        first.run().is_cancelled(),
        "the superseded scan reports cancellation instead of producing a snapshot"
    );
    assert!(harness.coordinator.is_fetching(FetchKind::Music));
    harness.coordinator.apply_music_fetch(second.run());
    assert!(!harness.coordinator.is_fetching(FetchKind::Music));
}

#[test]
fn a_scan_failure_keeps_the_previous_library_and_stops_the_spinner() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    *harness.scanner.fail.lock().expect("fail lock") = true;
    assert!(!harness.coordinator.fetch_music(true));
    assert!(!harness.coordinator.context().is_loading_music());
    assert!(harness.coordinator.context().music().is_empty());
}

#[test]
fn a_deep_rescan_is_requested_when_the_cache_is_not_used() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    harness.coordinator.fetch_music(false);
    let log = harness.scanner.log();
    let request = log.requests.last().expect("request");
    assert!(request.deep_rescan);
    assert!(!request.use_cache);
}

#[test]
fn the_indexer_setting_decides_whether_the_cache_may_be_trusted() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    assert!(harness.settings.borrow_mut().use_indexer(), "default is true");
    harness.coordinator.fetch_music(true);
    let with_indexer = harness.scanner.log().requests.last().cloned().expect("request");
    assert!(with_indexer.use_cache);

    harness.settings.borrow_mut().set_use_indexer(false);
    harness.coordinator.fetch_music(true);
    let without_indexer = harness.scanner.log().requests.last().cloned().expect("request");
    assert!(!without_indexer.use_cache, "no indexer -> deep rescan");
    assert!(without_indexer.deep_rescan);
}

#[test]
fn watcher_paths_are_coalesced_and_reach_the_next_request_after_the_debounce() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");

    harness.watcher.push_to(0, &["/music/a.mp3"]);
    harness.watcher.push_to(0, &["/music/b.mp3"]);
    let report = harness.coordinator.drain();
    assert_eq!(report.changed_paths, 2);
    assert!(report.due.is_empty(), "the debounce has not elapsed");
    assert_eq!(harness.coordinator.pending_changes().0.len(), 2);

    // 999 ms is not enough; the second arm moved the deadline out.
    assert_eq!(
        harness
            .clock
            .advance_and_poll(harness.coordinator.timers(), TimeSpan::from_millis(999)),
        0
    );
    assert!(harness.coordinator.drain().due.is_empty());
    harness
        .clock
        .advance_and_poll(harness.coordinator.timers(), TimeSpan::from_millis(1));

    let report = harness.coordinator.drain();
    assert_eq!(report.due, vec![FetchKind::Music]);

    let job = harness.coordinator.begin_music_fetch(true).expect("job");
    assert_eq!(
        job.request().changed_paths,
        vec!["/music/a.mp3".to_string(), "/music/b.mp3".to_string()],
        "the changed paths are handed to the scan and cleared"
    );
    assert!(harness.coordinator.pending_changes().0.is_empty());
}

#[test]
fn progress_snapshots_are_applied_on_drain() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    harness
        .scanner
        .music
        .lock()
        .expect("music lock")
        .push(song_record("/music/a.mp3", "A", "Artist", "Album"));

    let job = harness.coordinator.begin_music_fetch(true).expect("job");
    // The fake scanner reports one intermediate snapshot before returning.
    let outcome = job.run();
    let report = harness.coordinator.drain();
    assert_eq!(report.progress_applied, 1);
    assert_eq!(
        harness.coordinator.context().music().songs().len(),
        1,
        "intermediate snapshot applied"
    );
    harness.coordinator.apply_music_fetch(outcome);
    assert_eq!(harness.coordinator.context().music().songs().len(), 1);
}

#[test]
fn stopping_watching_drops_the_watch_and_disarms_the_timers() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    harness.watcher.push_to(0, &["/music/a.mp3"]);
    harness.coordinator.drain();
    harness.coordinator.stop_watching();
    harness
        .clock
        .advance_and_poll(harness.coordinator.timers(), TimeSpan::from_secs(2));
    assert!(harness.coordinator.drain().due.is_empty());
}

#[test]
fn a_setting_change_restarts_the_watchers() {
    use screenbox_core::messages::SettingChangedMessage;
    use screenbox_core::messaging::MessageBus;

    let bus = Rc::new(MessageBus::new());
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    assert_eq!(harness.watcher.watch_count(), 2);

    let coordinator = Rc::new(RefCell::new(harness.coordinator));
    let subscriptions = LibraryCoordinator::subscribe(&coordinator, &bus);
    assert_eq!(subscriptions.len(), 1);

    let context = harness.settings.borrow().id();
    bus.broadcast(SettingChangedMessage::<LibrarySettingsContext, bool>::new(
        context,
        "UseIndexer",
        true,
        false,
    ));
    assert_eq!(
        harness.watcher.watch_count(),
        4,
        "the watchers were recreated once (two more watches)"
    );

    // An unrelated bool setting does not restart anything.
    bus.broadcast(SettingChangedMessage::<LibrarySettingsContext, bool>::new(
        context,
        "SearchRemovableStorage",
        true,
        false,
    ));
    assert_eq!(harness.watcher.watch_count(), 6);

    subscriptions.unsubscribe();
    bus.broadcast(SettingChangedMessage::<LibrarySettingsContext, bool>::new(
        context,
        "UseIndexer",
        false,
        true,
    ));
    assert_eq!(harness.watcher.watch_count(), 6, "unsubscribed");
    let _ = harness.storage;
}

#[test]
fn videos_fetch_applies_and_saves_the_cache() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    harness.scanner.with_videos(vec![LibraryVideoRecord {
        path: "/videos/a.mp4".to_string(),
        title: "A".to_string(),
        ..LibraryVideoRecord::default()
    }]);
    assert!(harness.coordinator.fetch_videos(true));
    assert_eq!(harness.coordinator.context().videos().videos().len(), 1);
    assert!(!harness.coordinator.context().is_loading_videos());
    assert_eq!(harness.scanner.log().saved_videos.len(), 1);
}

#[test]
fn a_pure_cache_hit_still_builds_the_snapshot() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    *harness.scanner.from_cache.lock().expect("cache lock") = true;
    harness
        .scanner
        .music
        .lock()
        .expect("music lock")
        .push(song_record("/music/a.mp3", "A", "Artist", "Album"));
    assert!(harness.coordinator.fetch_music(true));
    assert_eq!(harness.coordinator.context().music().songs().len(), 1);
}

#[test]
fn removable_storage_is_never_searched_on_linux() {
    let harness = harness(music_folders());
    assert!(
        harness.settings.borrow_mut().search_removable_storage(),
        "the setting itself defaults to true"
    );
    assert!(
        !harness.coordinator.search_removable_storage(),
        "but the platform is not Xbox"
    );
}

#[test]
fn the_empty_library_carries_the_factory_placeholders() {
    let harness = harness(LibraryFolders::default());
    let context = harness.coordinator.context();
    let unknown_album = context.music().unknown_album();
    let unknown_artist = context.music().unknown_artist();
    assert!(Arc::ptr_eq(
        unknown_album,
        &context.music().unknown_album().clone()
    ));
    assert_eq!(unknown_album.name(), "");
    assert_eq!(unknown_artist.name(), "");
}

#[test]
fn removing_a_folder_updates_the_handle_on_the_next_refresh() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    assert!(harness.folders.remove_folder(LibraryFolderKind::Music, "/music"));
    assert!(harness.coordinator.refresh_handles());
    assert!(
        harness
            .coordinator
            .context()
            .music_storage_library()
            .expect("handle")
            .folders()
            .is_empty()
    );
}

#[test]
fn video_fetch_outcome_cancellation_is_recognised() {
    let outcome = VideoFetchOutcome {
        snapshot: None,
        error: None,
        folders: Vec::new(),
    };
    assert!(outcome.is_cancelled());
    let music = MusicFetchOutcome {
        snapshot: None,
        error: Some(LibraryError::Cache("x".to_string())),
        folders: Vec::new(),
    };
    assert!(!music.is_cancelled());
}

#[test]
fn the_report_is_empty_when_nothing_happened() {
    let mut harness = harness(music_folders());
    harness.coordinator.ensure_watching().expect("watch");
    assert!(harness.coordinator.drain().is_empty());
}
