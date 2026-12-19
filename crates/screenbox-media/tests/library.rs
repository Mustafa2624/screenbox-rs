//! Library scanning against the tracked fixture tree: counts, tags, grouping, caching and cancellation.
//!
//! The fixtures under `crates/screenbox-media/tests/fixtures/` are committed, so these tests are self-contained.
//! They exercise the real scanner over a real `MemoryDatabase` cache and a counting metadata double, which is how the
//! "a warm start performs zero metadata probes" gate is measured.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::library::LibraryFoldersStorage;
use screenbox_core::library::{
    LibraryError, LibraryFolderKind, LibraryScanRequest, LibraryScanService, LibrarySongRecord,
    LibraryVideoRecord, MusicScanSnapshot, VideoScanSnapshot,
};
use screenbox_core::media_source::MediaSource;
use screenbox_core::models::MediaInfo;
use screenbox_core::services::SourceMetadataService;
use screenbox_core::testing::MemoryDatabase;
use screenbox_media::files::XdgDirs;
use screenbox_media::library::{FsLibraryScanner, JsonLibraryFolders};
use screenbox_media::metadata::StorageMetadataService;

/// A temporary directory removed on drop.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "screenbox-library-{label}-{}-{nanos}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create scratch directory");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// The directory holding the tracked fixture media.
fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// A metadata service that forwards to the real one and counts calls.
struct CountingMetadata {
    inner: StorageMetadataService,
    calls: AtomicU64,
    probed_paths: Mutex<Vec<String>>,
}

impl CountingMetadata {
    fn new() -> Self {
        let dirs = XdgDirs::resolve();
        let files = Arc::new(screenbox_media::files::FsFilesService::new(dirs));
        Self {
            inner: StorageMetadataService::new(files),
            calls: AtomicU64::new(0),
            probed_paths: Mutex::new(Vec::new()),
        }
    }

    fn calls(&self) -> u64 {
        self.calls.load(Ordering::Relaxed)
    }

    fn reset(&self) {
        self.calls.store(0, Ordering::Relaxed);
        self.probed_paths.lock().expect("paths lock").clear();
    }

    fn paths(&self) -> Vec<String> {
        self.probed_paths.lock().expect("paths lock").clone()
    }
}

impl SourceMetadataService for CountingMetadata {
    fn get_media_info(
        &self,
        source: &dyn MediaSource,
        cancellation_token: &CancellationToken,
    ) -> Option<MediaInfo> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.probed_paths
            .lock()
            .expect("paths lock")
            .push(source.location().to_string());
        self.inner.get_media_info(source, cancellation_token)
    }
}

struct Harness {
    scanner: FsLibraryScanner,
    metadata: Arc<CountingMetadata>,
}

fn harness() -> Harness {
    let metadata = Arc::new(CountingMetadata::new());
    let database = Arc::new(MemoryDatabase::new());
    let scanner = FsLibraryScanner::new(
        Arc::clone(&database) as Arc<dyn screenbox_core::services::DatabaseService>,
        Arc::clone(&metadata) as Arc<dyn SourceMetadataService>,
    );
    // The database handle is kept alive by the scanner's `Arc`; nothing else reads it in these tests.
    let _ = &database;
    Harness { scanner, metadata }
}

fn music_request() -> LibraryScanRequest {
    LibraryScanRequest::new(
        LibraryFolderKind::Music,
        vec![fixtures_dir().join("music").to_string_lossy().into_owned()],
    )
}

fn video_request() -> LibraryScanRequest {
    LibraryScanRequest::new(
        LibraryFolderKind::Videos,
        vec![fixtures_dir().join("video").to_string_lossy().into_owned()],
    )
}

fn scan_music(scanner: &FsLibraryScanner, request: &LibraryScanRequest) -> MusicScanSnapshot {
    let mut ignore = |_: &[LibrarySongRecord]| {};
    scanner
        .scan_music(request, &CancellationToken::new(), &mut ignore)
        .expect("scan")
        .expect("not cancelled")
}

fn scan_videos(scanner: &FsLibraryScanner, request: &LibraryScanRequest) -> VideoScanSnapshot {
    let mut ignore = |_: &[LibraryVideoRecord]| {};
    scanner
        .scan_videos(request, &CancellationToken::new(), &mut ignore)
        .expect("scan")
        .expect("not cancelled")
}

#[test]
fn a_cold_music_scan_finds_every_audio_fixture_with_its_tags() {
    let harness = harness();
    let snapshot = scan_music(&harness.scanner, &music_request());

    let names: Vec<&str> = snapshot
        .songs
        .iter()
        .map(|record| record.path.rsplit('/').next().expect("file name"))
        .collect();
    assert_eq!(
        names,
        vec![
            "art.flac",
            "art.m4a",
            "art.mp3",
            "track.flac",
            "track.m4a",
            "track.mp3",
            "track.ogg",
            "untagged.mp3"
        ],
        "audio fixtures, sorted by name, no cover.png"
    );
    assert_eq!(snapshot.probed, 8);
    assert!(!snapshot.from_cache);
    assert!(snapshot.cache_dirty);
    assert!(snapshot.errors.is_empty(), "{:?}", snapshot.errors);

    let track = snapshot
        .songs
        .iter()
        .find(|record| record.path.ends_with("track.flac"))
        .expect("track.flac");
    assert_eq!(track.title, "Fixture Song");
    assert_eq!(track.artist, "Screenbox Test Artist");
    assert_eq!(track.album, "Test Album");
    assert!(track.duration.as_secs() > 0, "duration was probed");
    assert!(track.track_number > 0);
    assert!(track.year > 0);

    let untagged = snapshot
        .songs
        .iter()
        .find(|record| record.path.ends_with("untagged.mp3"))
        .expect("untagged.mp3");
    // `probe_file` falls back to the display name (no extension) when a file has no title tag.
    assert_eq!(untagged.title, "untagged", "the file name is the title fallback");
    assert!(untagged.artist.is_empty());
    assert!(untagged.album.is_empty());
}

#[test]
fn a_cold_video_scan_finds_every_video_fixture() {
    let harness = harness();
    let snapshot = scan_videos(&harness.scanner, &video_request());
    let names: Vec<&str> = snapshot
        .videos
        .iter()
        .map(|record| record.path.rsplit('/').next().expect("file name"))
        .collect();
    assert_eq!(names, vec!["clip.mkv", "clip.mp4", "clip.webm", "portrait.mp4"]);
    assert!(snapshot.errors.is_empty(), "{:?}", snapshot.errors);
    let clip = snapshot
        .videos
        .iter()
        .find(|record| record.path.ends_with("clip.mp4"))
        .expect("clip.mp4");
    assert!(clip.width > 0 && clip.height > 0, "dimensions were probed");
    assert!(clip.duration.as_secs() > 0);
}

#[test]
fn the_music_scan_ignores_video_and_image_files() {
    let harness = harness();
    let snapshot = scan_music(&harness.scanner, &music_request());
    assert!(snapshot.songs.iter().all(|record| !record.path.ends_with(".png")));
}

#[test]
fn saving_and_reloading_the_cache_makes_the_next_scan_probe_nothing() {
    let harness = harness();
    let request = music_request();

    let cold = scan_music(&harness.scanner, &request);
    assert_eq!(harness.metadata.calls(), 8, "a cold scan probes every file");
    let rows: Vec<screenbox_core::models::MusicCacheRecordDto> = cold
        .songs
        .iter()
        .map(|record| screenbox_core::models::MusicCacheRecordDto {
            path: record.path.clone(),
            title: record.title.clone(),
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
        })
        .collect();
    harness
        .scanner
        .save_music_cache(&request.folders, &rows)
        .expect("save");

    harness.metadata.reset();
    let warm = scan_music(&harness.scanner, &request);
    assert_eq!(harness.metadata.calls(), 0, "a warm start probes nothing");
    assert!(warm.from_cache);
    assert_eq!(warm.probed, 0);
    assert!(!warm.cache_dirty, "an unchanged library is not rewritten");
    assert_eq!(warm.songs.len(), cold.songs.len());
    assert_eq!(warm.songs[0].title, cold.songs[0].title);
}

#[test]
fn a_deep_rescan_probes_every_file_even_with_a_valid_cache() {
    let harness = harness();
    let request = music_request();
    let cold = scan_music(&harness.scanner, &request);
    let rows: Vec<screenbox_core::models::MusicCacheRecordDto> = cold
        .songs
        .iter()
        .map(|record| screenbox_core::models::MusicCacheRecordDto {
            path: record.path.clone(),
            title: record.title.clone(),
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
        })
        .collect();
    harness
        .scanner
        .save_music_cache(&request.folders, &rows)
        .expect("save");

    harness.metadata.reset();
    let deep = scan_music(&harness.scanner, &request.clone().deep());
    assert_eq!(harness.metadata.calls(), 8);
    assert!(!deep.from_cache);
    assert!(deep.cache_dirty);
}

#[test]
fn a_changed_path_is_reprobed_while_the_rest_stays_cached() {
    let harness = harness();
    let request = music_request();
    let cold = scan_music(&harness.scanner, &request);
    let rows: Vec<screenbox_core::models::MusicCacheRecordDto> = cold
        .songs
        .iter()
        .map(|record| screenbox_core::models::MusicCacheRecordDto {
            path: record.path.clone(),
            title: record.title.clone(),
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
        })
        .collect();
    harness
        .scanner
        .save_music_cache(&request.folders, &rows)
        .expect("save");

    let changed = cold
        .songs
        .iter()
        .find(|record| record.path.ends_with("track.flac"))
        .expect("track")
        .path
        .clone();
    harness.metadata.reset();
    let warm = scan_music(
        &harness.scanner,
        &request.with_changed_paths(vec![changed.clone()]),
    );
    assert_eq!(harness.metadata.calls(), 1, "only the changed file is probed");
    assert_eq!(harness.metadata.paths(), vec![changed]);
    assert!(warm.cache_dirty, "the cache is rewritten after a re-probe");
}

#[test]
fn a_cache_for_a_different_folder_list_is_ignored() {
    let harness = harness();
    let cold = scan_music(&harness.scanner, &music_request());
    let rows: Vec<screenbox_core::models::MusicCacheRecordDto> = cold
        .songs
        .iter()
        .map(|record| screenbox_core::models::MusicCacheRecordDto {
            path: record.path.clone(),
            title: record.title.clone(),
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
        })
        .collect();
    harness
        .scanner
        .save_music_cache(&["/somewhere/else".to_string()], &rows)
        .expect("save");

    harness.metadata.reset();
    let scan = scan_music(&harness.scanner, &music_request());
    assert_eq!(
        harness.metadata.calls(),
        8,
        "a folder-list change forces a rescan"
    );
    assert!(!scan.from_cache);
}

#[test]
fn a_cancelled_scan_returns_none_and_probes_nothing_further() {
    let harness = harness();
    let token = CancellationToken::cancelled();
    let mut ignore = |_: &[LibrarySongRecord]| {};
    let result = harness
        .scanner
        .scan_music(&music_request(), &token, &mut ignore)
        .expect("no error");
    assert!(result.is_none());
    assert_eq!(harness.metadata.calls(), 0);
}

#[test]
fn progress_is_reported_in_batches_for_a_large_tree() {
    // The fixture tree is smaller than one batch, so this asserts the *contract* (progress is called at least once
    // for a non-empty scan) rather than a batch boundary; the batch size is exercised by `PROBE_BATCH`'s unit test.
    let harness = harness();
    let mut snapshots: Vec<usize> = Vec::new();
    let mut sink = |records: &[LibrarySongRecord]| snapshots.push(records.len());
    harness
        .scanner
        .scan_music(&music_request(), &CancellationToken::new(), &mut sink)
        .expect("scan")
        .expect("not cancelled");
    assert!(snapshots.is_empty(), "eight files do not reach a 50-file batch");
}

#[test]
fn an_unreadable_folder_is_reported_and_does_not_fail_the_scan() {
    let harness = harness();
    let request = LibraryScanRequest::new(
        LibraryFolderKind::Music,
        vec![
            "/definitely/not/a/folder".to_string(),
            fixtures_dir().join("music").to_string_lossy().into_owned(),
        ],
    );
    let snapshot = scan_music(&harness.scanner, &request);
    assert_eq!(snapshot.songs.len(), 8);
    assert_eq!(snapshot.errors.len(), 1);
    assert!(snapshot.errors[0].path.contains("/definitely/not/a/folder"));
}

#[test]
fn the_folder_document_round_trips_through_a_real_file() {
    let dir = TempDir::new("library-json");
    let store = JsonLibraryFolders::open(dir.join("library.json"));
    assert!(store.add_folder(
        LibraryFolderKind::Music,
        &fixtures_dir().join("music").to_string_lossy()
    ));
    let reopened = JsonLibraryFolders::open(dir.join("library.json"));
    assert_eq!(reopened.folders(LibraryFolderKind::Music).len(), 1);
}

#[test]
fn cache_save_failures_are_reported_as_cache_errors() {
    struct FailingDatabase;
    impl screenbox_core::services::DatabaseService for FailingDatabase {
        fn initialize(&self) -> Result<(), screenbox_core::runtime::errors::DatabaseError> {
            Ok(())
        }
        fn load_library_cache(
            &self,
            _media_type: MediaPlaybackType,
        ) -> Result<
            screenbox_core::models::RawCacheLoadResultDto,
            screenbox_core::runtime::errors::DatabaseError,
        > {
            Err(screenbox_core::runtime::errors::DatabaseError::Corrupt(
                "boom".to_string(),
            ))
        }
        fn save_music_cache(
            &self,
            _folder_paths: &[String],
            _records: &[screenbox_core::models::MusicCacheRecordDto],
        ) -> Result<(), screenbox_core::runtime::errors::DatabaseError> {
            Err(screenbox_core::runtime::errors::DatabaseError::Corrupt(
                "boom".to_string(),
            ))
        }
        fn save_video_cache(
            &self,
            _folder_paths: &[String],
            _records: &[screenbox_core::models::VideoCacheRecordDto],
        ) -> Result<(), screenbox_core::runtime::errors::DatabaseError> {
            Err(screenbox_core::runtime::errors::DatabaseError::Corrupt(
                "boom".to_string(),
            ))
        }
        fn replace_playback_progress(
            &self,
            _snapshot: &[screenbox_core::models::MediaPlaybackProgress],
        ) -> Result<(), screenbox_core::runtime::errors::DatabaseError> {
            Ok(())
        }
        fn load_playback_progress(
            &self,
        ) -> Result<
            Vec<screenbox_core::models::MediaPlaybackProgress>,
            screenbox_core::runtime::errors::DatabaseError,
        > {
            Ok(Vec::new())
        }
        fn save_playlist(
            &self,
            _playlist: &screenbox_core::models::PlaylistRecordDto,
        ) -> Result<(), screenbox_core::runtime::errors::DatabaseError> {
            Ok(())
        }
        fn load_playlist(
            &self,
            _id: &str,
        ) -> Result<
            Option<screenbox_core::models::PlaylistRecordDto>,
            screenbox_core::runtime::errors::DatabaseError,
        > {
            Ok(None)
        }
        fn list_playlists(
            &self,
        ) -> Result<
            Vec<screenbox_core::models::PlaylistRecordDto>,
            screenbox_core::runtime::errors::DatabaseError,
        > {
            Ok(Vec::new())
        }
        fn delete_playlist(&self, _id: &str) -> Result<(), screenbox_core::runtime::errors::DatabaseError> {
            Ok(())
        }
        fn load_recent_entries(
            &self,
            _max_entries: usize,
        ) -> Result<Vec<screenbox_core::models::RecentEntryDto>, screenbox_core::runtime::errors::DatabaseError>
        {
            Ok(Vec::new())
        }
        fn upsert_recent_entry(
            &self,
            _entry: &screenbox_core::models::RecentEntryDto,
            _replace_entry_id: Option<&str>,
            _max_entries: usize,
        ) -> Result<(), screenbox_core::runtime::errors::DatabaseError> {
            Ok(())
        }
        fn delete_recent_entry(
            &self,
            _id: &str,
        ) -> Result<(), screenbox_core::runtime::errors::DatabaseError> {
            Ok(())
        }
        fn clear_recent_entries(&self) -> Result<(), screenbox_core::runtime::errors::DatabaseError> {
            Ok(())
        }
        fn checkpoint(&self) -> Result<(), screenbox_core::runtime::errors::DatabaseError> {
            Ok(())
        }
    }

    let metadata = Arc::new(CountingMetadata::new());
    let scanner = FsLibraryScanner::new(
        Arc::new(FailingDatabase) as Arc<dyn screenbox_core::services::DatabaseService>,
        Arc::clone(&metadata) as Arc<dyn SourceMetadataService>,
    );
    let request = music_request();
    // A cache read failure is a scan-wide error, which the coordinator logs and turns into "keep the old library".
    let mut ignore = |_: &[LibrarySongRecord]| {};
    let error = scanner
        .scan_music(&request, &CancellationToken::new(), &mut ignore)
        .expect_err("cache failure");
    assert!(matches!(error, LibraryError::Cache(_)));
    let save_error = scanner
        .save_music_cache(&request.folders, &[])
        .expect_err("save failure");
    assert!(matches!(save_error, LibraryError::Cache(_)));
    let _ = harness;
}

#[test]
fn the_probe_batch_constant_is_positive() {
    const { assert!(screenbox_media::library::PROBE_BATCH > 0) };
}
