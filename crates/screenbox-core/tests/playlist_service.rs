//! `PlaylistService` (P3-B4): the three upstream `PlaylistServiceTests` plus the M3U8 export golden.
//!
//! The database is the real `MemoryDatabase` double rather than a hand-written fake: it implements the same
//! `DatabaseService` contract with the same replace/list/delete semantics, so the service is exercised against
//! behaviour rather than against a stub that only records calls. The thumbnail service is a fake because the only
//! thing under test is that `delete_playlist` deletes the collage by id.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::models::{
    MediaInfo, MediaRecordSource, PlaylistRecordDto, PlaylistThumbnailItem, RawMediaRecordDto,
};
use screenbox_core::services::{
    DatabaseService, DefaultPlaylistService, PlaylistService, PlaylistServiceError, PlaylistThumbnailService,
};
use screenbox_core::testing::MemoryDatabase;
use screenbox_core::time::{DateTimeOffset, TimeSpan};

// ---------------------------------------------------------------------------
// Fakes
// ---------------------------------------------------------------------------

/// Records the ids passed to `delete_thumbnail` (`FakeThumbnailService.DeletedIds`).
#[derive(Default)]
struct FakeThumbnailService {
    deleted: Mutex<Vec<String>>,
}

impl FakeThumbnailService {
    fn deleted(&self) -> Vec<String> {
        self.deleted.lock().expect("thumbnail lock").clone()
    }
}

impl PlaylistThumbnailService for FakeThumbnailService {
    fn read_thumbnail(&self, _playlist_id: &str) -> Option<Vec<u8>> {
        None
    }

    fn build_and_cache_thumbnail(
        &self,
        _playlist_id: &str,
        _items: &[PlaylistThumbnailItem],
        _cancellation_token: &CancellationToken,
    ) -> Option<Vec<u8>> {
        None
    }

    fn delete_thumbnail(&self, playlist_id: &str) {
        self.deleted
            .lock()
            .expect("thumbnail lock")
            .push(playlist_id.to_string());
    }
}

/// A media item, standing in for `MediaViewModel` until P5-B3 (`MediaRecordSource` is the inverted seam).
struct TestMedia {
    location: String,
    name: String,
    duration: TimeSpan,
    media_type: MediaPlaybackType,
    media_info: MediaInfo,
}

impl TestMedia {
    /// A URL-backed item with a display name, like `new MediaViewModel(new UriMediaSource(...)) { Name = ... }`.
    fn uri(location: &str, name: &str) -> Arc<Self> {
        Arc::new(Self {
            location: location.to_string(),
            name: name.to_string(),
            duration: TimeSpan::ZERO,
            media_type: MediaPlaybackType::Music,
            media_info: MediaInfo::new(MediaPlaybackType::Music),
        })
    }

    fn with_duration(self: &Arc<Self>, duration: TimeSpan) -> Arc<Self> {
        Arc::new(Self {
            location: self.location.clone(),
            name: self.name.clone(),
            duration,
            media_type: self.media_type,
            media_info: MediaInfo::with_metadata(self.media_type, &self.name, 0, duration),
        })
    }
}

impl MediaRecordSource for TestMedia {
    fn location(&self) -> &str {
        &self.location
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn media_type(&self) -> MediaPlaybackType {
        self.media_type
    }

    fn date_added(&self) -> DateTimeOffset {
        DateTimeOffset::MIN
    }

    fn duration(&self) -> TimeSpan {
        self.duration
    }

    fn media_info(&self) -> &MediaInfo {
        &self.media_info
    }
}

fn as_items(items: &[Arc<TestMedia>]) -> Vec<Arc<dyn MediaRecordSource>> {
    items
        .iter()
        .map(|item| Arc::clone(item) as Arc<dyn MediaRecordSource>)
        .collect()
}

fn service() -> (
    DefaultPlaylistService,
    Arc<MemoryDatabase>,
    Arc<FakeThumbnailService>,
) {
    let database = Arc::new(MemoryDatabase::new());
    database.initialize().expect("initialize");
    let thumbnails = Arc::new(FakeThumbnailService::default());
    let service = DefaultPlaylistService::new(
        Arc::clone(&database) as Arc<dyn DatabaseService>,
        Arc::clone(&thumbnails) as Arc<dyn PlaylistThumbnailService>,
    );
    (service, database, thumbnails)
}

fn playlist(id: &str) -> PlaylistRecordDto {
    PlaylistRecordDto {
        id: id.to_string(),
        display_name: "My Playlist".to_string(),
        last_updated: DateTimeOffset::from_ymd_hms(2026, 1, 1, 0, 0, 0, 0).expect("valid date"),
        items: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Upstream PlaylistServiceTests
// ---------------------------------------------------------------------------

#[test]
#[allow(non_snake_case, reason = "upstream PlaylistServiceTests name")]
fn AddToPlaylistAsync_ValidItems_AppendsAndSaves() {
    let (service, database, _thumbnails) = service();
    database.save_playlist(&playlist("p1")).expect("seed");

    let media = TestMedia::uri("https://example.com/test.mp3", "Test Song");
    service
        .add_to_playlist("p1", &as_items(&[media]))
        .expect("append");

    let updated = service
        .load_playlist("p1")
        .expect("load")
        .expect("playlist present");
    assert_eq!(updated.items.len(), 1);
    assert_eq!(updated.items[0].title, "Test Song");
    assert_eq!(updated.items[0].path, "https://example.com/test.mp3");
    assert_eq!(updated.items[0].media_type, MediaPlaybackType::Music);
}

#[test]
#[allow(non_snake_case, reason = "upstream PlaylistServiceTests name")]
fn AddToPlaylistAsync_NonExistentPlaylist_ThrowsInvalidOperationException() {
    let (service, _database, _thumbnails) = service();
    let media = TestMedia::uri("https://example.com/test.mp3", "Test Song");

    let error = service
        .add_to_playlist("non-existent", &as_items(&[media]))
        .expect_err("missing playlist");
    assert_eq!(
        error,
        PlaylistServiceError::PlaylistNotFound("non-existent".to_string())
    );
    // The message is upstream's, so a log line reads the same on both platforms.
    assert_eq!(error.to_string(), "playlist 'non-existent' was not found");
}

#[test]
#[allow(non_snake_case, reason = "upstream PlaylistServiceTests name")]
fn DeletePlaylistAsync_RemovesFromDatabaseAndDeletesThumbnail() {
    let (service, database, thumbnails) = service();
    database.save_playlist(&playlist("p1")).expect("seed");

    service.delete_playlist("p1").expect("delete");

    assert!(service.load_playlist("p1").expect("load").is_none());
    assert_eq!(thumbnails.deleted(), vec!["p1".to_string()]);
}

// ---------------------------------------------------------------------------
// Additional contract cases
// ---------------------------------------------------------------------------

#[test]
fn a_blank_playlist_id_is_rejected_before_anything_else() {
    let (service, _database, _thumbnails) = service();
    for id in ["", "   ", "\t\n"] {
        let error = service
            .add_to_playlist(id, &as_items(&[TestMedia::uri("a.mp3", "A")]))
            .expect_err("blank id");
        assert_eq!(error, PlaylistServiceError::BlankPlaylistId);
    }
}

#[test]
fn appending_nothing_to_a_missing_playlist_is_not_an_error() {
    // Upstream returns on `items.Count == 0` before loading the playlist, so this is `Ok(())` even though "ghost"
    // does not exist. Reversing the order would have made an empty multi-select fail.
    let (service, _database, _thumbnails) = service();
    service
        .add_to_playlist("ghost", &[])
        .expect("empty append is a no-op");
}

#[test]
fn appending_preserves_existing_order_and_refreshes_last_updated() {
    let (service, database, _thumbnails) = service();
    let mut seeded = playlist("p1");
    seeded.items = vec![
        RawMediaRecordDto {
            path: "first.mp3".to_string(),
            title: "First".to_string(),
            ..RawMediaRecordDto::default()
        },
        RawMediaRecordDto {
            path: "second.mp3".to_string(),
            title: "Second".to_string(),
            ..RawMediaRecordDto::default()
        },
    ];
    database.save_playlist(&seeded).expect("seed");

    let before = DateTimeOffset::now();
    service
        .add_to_playlist("p1", &as_items(&[TestMedia::uri("third.mp3", "Third")]))
        .expect("append");
    let after = DateTimeOffset::now();

    let updated = service.load_playlist("p1").expect("load").expect("present");
    let paths: Vec<&str> = updated.items.iter().map(|item| item.path.as_str()).collect();
    assert_eq!(paths, ["first.mp3", "second.mp3", "third.mp3"]);
    assert!(
        updated.last_updated >= before && updated.last_updated <= after,
        "last_updated is refreshed to now, not left at the seeded value"
    );
}

#[test]
fn the_record_built_from_an_item_matches_from_media() {
    let (service, database, _thumbnails) = service();
    database.save_playlist(&playlist("p1")).expect("seed");
    let media = TestMedia::uri("https://example.com/a.mp3", "A");
    service
        .add_to_playlist("p1", &as_items(std::slice::from_ref(&media)))
        .expect("append");

    let updated = service.load_playlist("p1").expect("load").expect("present");
    assert_eq!(updated.items[0], RawMediaRecordDto::from_media(&*media));
}

#[test]
fn save_load_and_list_pass_through_to_the_database() {
    let (service, _database, _thumbnails) = service();
    service.save_playlist(&playlist("a")).expect("save a");
    let mut b = playlist("b");
    b.last_updated = DateTimeOffset::from_ymd_hms(2026, 6, 1, 0, 0, 0, 0).expect("valid");
    service.save_playlist(&b).expect("save b");

    let listed = service.list_playlists().expect("list");
    let ids: Vec<&str> = listed.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids, ["b", "a"], "newest last_updated first");
    assert_eq!(
        service.load_playlist("b").expect("load").map(|p| p.display_name),
        Some("My Playlist".to_string())
    );
}

// ---------------------------------------------------------------------------
// M3U8 export
// ---------------------------------------------------------------------------

#[test]
fn the_export_matches_the_upstream_format_exactly() {
    let items = [
        TestMedia::uri("https://example.com/test.mp3", "Test Song").with_duration(TimeSpan::from_secs(185)),
        TestMedia::uri(r"C:\Media\local file.flac", "Local").with_duration(TimeSpan::from_millis(2_500)),
    ];
    let text = screenbox_core::services::format_m3u8(&as_items(&items));

    assert_eq!(
        text,
        "#EXTM3U\n\
         #EXTINF:185,Test Song\n\
         https://example.com/test.mp3\n\
         #EXTINF:2,Local\n\
         file:///C:/Media/local%20file.flac\n",
        "2.5 s rounds to 2: `(int)Math.Round` is banker's rounding"
    );
}

#[test]
fn blank_and_about_blank_locations_are_skipped() {
    let items = [
        TestMedia::uri("   ", "Blank"),
        TestMedia::uri("about:blank", "Nothing"),
        TestMedia::uri("a.mp3", "Real"),
    ];
    let text = screenbox_core::services::format_m3u8(&as_items(&items));
    assert_eq!(text, "#EXTM3U\n#EXTINF:-1,Real\na.mp3\n");
    // The "Real" item has no duration, so `-1`; the skipped ones contributed nothing at all.
    assert!(!text.contains("Blank"));
    assert!(!text.contains("about:blank"));
}

#[test]
fn a_non_positive_duration_exports_minus_one() {
    for duration in [TimeSpan::ZERO, TimeSpan::from_secs(-5)] {
        let item = TestMedia::uri("a.mp3", "A").with_duration(duration);
        let text = screenbox_core::services::format_m3u8(&as_items(&[item]));
        assert_eq!(text, "#EXTM3U\n#EXTINF:-1,A\na.mp3\n");
    }
}

#[test]
fn the_duration_uses_bankers_rounding() {
    // `(int)Math.Round(TotalSeconds)`: .5 rounds to even, so 2.5 s → 2 and 3.5 s → 4 (not 3 and 4).
    let cases = [
        (TimeSpan::from_millis(2_500), "2"),
        (TimeSpan::from_millis(3_500), "4"),
        (TimeSpan::from_millis(1_499), "1"),
        (TimeSpan::from_millis(1_500), "2"),
    ];
    for (duration, expected) in cases {
        let item = TestMedia::uri("a.mp3", "A").with_duration(duration);
        let text = screenbox_core::services::format_m3u8(&as_items(&[item]));
        assert_eq!(
            text,
            format!("#EXTM3U\n#EXTINF:{expected},A\na.mp3\n"),
            "{duration:?}"
        );
    }
}

#[test]
fn a_title_containing_a_comma_is_not_escaped() {
    // Upstream writes `$"#EXTINF:{seconds},{title}"`, so the first comma is the separator and the rest belong to
    // the title. Escaping it would change the format.
    let item = TestMedia::uri("a.mp3", "Hello, World");
    let text = screenbox_core::services::format_m3u8(&as_items(&[item]));
    assert_eq!(text, "#EXTM3U\n#EXTINF:-1,Hello, World\na.mp3\n");
}

#[test]
fn an_empty_item_list_exports_only_the_header() {
    assert_eq!(
        screenbox_core::services::format_m3u8(&[]),
        "#EXTM3U\n",
        "the header is written before the loop"
    );
}

#[test]
fn an_exported_file_is_utf8_without_a_bom_and_ends_with_one_newline() {
    let directory = TempDir::new("export");
    let path = directory.join("playlist.m3u8");
    let (service, _database, _thumbnails) = service();
    let items = [TestMedia::uri("a.mp3", "♪ Unicode")];
    service
        .export_playlist_items(&as_items(&items), path.to_str().expect("utf-8 path"))
        .expect("export");

    let bytes = std::fs::read(&path).expect("read export");
    assert_ne!(
        bytes.get(..3),
        Some([0xEF, 0xBB, 0xBF].as_slice()),
        "`Encoding.UTF8.GetBytes` writes no preamble"
    );
    let text = String::from_utf8(bytes).expect("valid UTF-8");
    assert_eq!(text, "#EXTM3U\n#EXTINF:-1,♪ Unicode\na.mp3\n");
    assert!(text.ends_with('\n'));
    assert!(!text.ends_with("\n\n"));
}

#[test]
fn an_unwritable_export_path_is_reported_not_panicked() {
    let directory = TempDir::new("export-missing-dir");
    let path = directory.join("no-such-folder").join("playlist.m3u8");
    let (service, _database, _thumbnails) = service();
    let error = service
        .export_playlist_items(&[], path.to_str().expect("utf-8 path"))
        .expect_err("parent directory does not exist");
    assert!(matches!(error, PlaylistServiceError::Io(_)));
}

// ---------------------------------------------------------------------------
// Scratch directories
// ---------------------------------------------------------------------------

/// A directory removed when the test ends (there is no `tempfile` dependency in this crate).
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "screenbox-playlist-{label}-{}-{unique}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn the_export_path_is_used_verbatim() {
    // Guards against a future implementation that resolves the path against some directory: the picker already
    // produced an absolute path, and `FileIO.WriteBytesAsync` writes exactly that file.
    let directory = TempDir::new("verbatim");
    let path: PathBuf = directory.join("out.m3u8");
    assert!(Path::new(&path).is_absolute());
    let (service, _database, _thumbnails) = service();
    service
        .export_playlist_items(&[], path.to_str().expect("utf-8 path"))
        .expect("export");
    assert!(path.exists());
}
