//! Fixture-matrix tests for playlist collage thumbnails and subtitle discovery (T2.4.3).
//!
//! The four collage tests are the port of `Screenbox.Core.Tests/Services/PlaylistThumbnailServiceTests.cs`; the
//! subtitle tests port `SubtitleServiceTests.cs` and add the filesystem cases those tests could not express without
//! WinRT. The pixel probes are the upstream ones: a solid-colour artwork at each slot's centre, decoded back from
//! the JPEG the service returned, so the layout, the UniformToFill crop and the encoder are all checked together.
//!
//! The fake thumbnail service stands in for `IMediaThumbnailService` exactly as upstream's
//! `FakeMediaThumbnailService` does, keyed by source location, so the collage service is tested without a decoder
//! per fixture file.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use image::{Rgb, RgbImage};
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::{FileMediaSource, MediaSource, UriMediaSource};
use screenbox_core::models::PlaylistThumbnailItem;
use screenbox_core::services::{
    MAX_SCAN_COUNT, MediaThumbnailService, PlaylistThumbnailService, Thumbnail, ThumbnailFormat,
};
use screenbox_media::playlist_thumbnails::FilePlaylistThumbnailService;

/// A temporary directory removed on drop.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "screenbox-collage-{label}-{}-{nanos}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create scratch directory");
        Self { path }
    }

    fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

// ---------------------------------------------------------------- fake thumbnail service

/// Answers `get_thumbnail` from a location → image table, recording every probed location.
struct FakeThumbnails {
    /// `location -> (width, height, rgb)`, or `None` for "this source has no artwork".
    art: HashMap<String, Option<(u32, u32, [u8; 3])>>,
    probed: std::sync::Mutex<Vec<String>>,
}

impl FakeThumbnails {
    fn new(art: HashMap<String, Option<(u32, u32, [u8; 3])>>) -> Self {
        Self {
            art,
            probed: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn probed(&self) -> Vec<String> {
        self.probed.lock().expect("probe log").clone()
    }
}

impl MediaThumbnailService for FakeThumbnails {
    fn get_thumbnail(
        &self,
        source: &dyn MediaSource,
        _requested_size: u32,
        _cancellation_token: &CancellationToken,
    ) -> Option<Thumbnail> {
        self.probed
            .lock()
            .expect("probe log")
            .push(source.location().to_string());
        let (width, height, color) = (*self.art.get(source.location())?)?;
        let image = RgbImage::from_pixel(width, height, Rgb(color));
        let mut png = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .ok()?;
        Some(Thumbnail::new(png, ThumbnailFormat::Png, width, height))
    }
}

fn item(location: &str, group_key: Option<&str>) -> PlaylistThumbnailItem {
    let source: Arc<dyn MediaSource> = Arc::new(UriMediaSource::new(location).expect("valid uri"));
    PlaylistThumbnailItem::new(source, group_key.map(str::to_string))
}

fn service(
    art: HashMap<String, Option<(u32, u32, [u8; 3])>>,
    cache: &TempDir,
) -> (FilePlaylistThumbnailService, Arc<FakeThumbnails>) {
    let fake = Arc::new(FakeThumbnails::new(art));
    (
        FilePlaylistThumbnailService::with_cache_folder(fake.clone(), cache.path()),
        fake,
    )
}

/// Decodes the returned JPEG back to RGB pixels.
fn decode(bytes: &[u8]) -> RgbImage {
    image::load_from_memory(bytes).expect("collage decodes").to_rgb8()
}

/// Asserts a pixel is within `tolerance` of the expected colour, per channel (JPEG is lossy).
fn assert_near(actual: Rgb<u8>, expected: [u8; 3], what: &str) {
    const TOLERANCE: i16 = 15;
    for (channel, (got, want)) in actual.0.iter().zip(expected).enumerate() {
        assert!(
            (i16::from(*got) - i16::from(want)).abs() <= TOLERANCE,
            "{what}: channel {channel} is {got}, expected ~{want} (pixel {actual:?})"
        );
    }
}

const RED: [u8; 3] = [220, 40, 40];
const GREEN: [u8; 3] = [40, 200, 60];
const BLUE: [u8; 3] = [40, 80, 220];
const YELLOW: [u8; 3] = [230, 210, 40];

// ---------------------------------------------------------------- upstream tests

/// `BuildAndCacheThumbnailAsync_OneToFourArtworks_ProducesExpectedFullBleedJpegLayouts`.
#[test]
fn one_to_four_artworks_produce_the_expected_full_bleed_layouts() {
    let cache = TempDir::new("layout");
    let v1 = item("https://example.com/v1.mp4", None);
    let v2 = item("https://example.com/v2.mp4", None);
    let v3 = item("https://example.com/v3.mp4", None);
    let v4 = item("https://example.com/v4.mp4", None);

    let art = HashMap::from([
        ("https://example.com/v1.mp4".to_string(), Some((600, 200, RED))),
        ("https://example.com/v2.mp4".to_string(), Some((200, 200, GREEN))),
        ("https://example.com/v3.mp4".to_string(), Some((200, 200, BLUE))),
        ("https://example.com/v4.mp4".to_string(), Some((200, 200, YELLOW))),
    ]);
    let (service, _fake) = service(art, &cache);

    // 1 artwork: full bleed, every probe is red.
    let one = service
        .build_and_cache_thumbnail("pl-1", std::slice::from_ref(&v1), &CancellationToken::new())
        .expect("one artwork builds");
    let decoded = decode(&one);
    assert_eq!((decoded.width(), decoded.height()), (400, 400));
    for (x, y) in [(100, 100), (300, 100), (100, 300), (300, 300)] {
        assert_near(*decoded.get_pixel(x, y), RED, "1 artwork");
    }

    // 2 artworks: vertical halves.
    let two = service
        .build_and_cache_thumbnail("pl-2", &[v1.clone(), v2.clone()], &CancellationToken::new())
        .expect("two artworks build");
    let decoded = decode(&two);
    assert_eq!((decoded.width(), decoded.height()), (400, 400));
    assert_near(*decoded.get_pixel(100, 200), RED, "2 artworks left");
    assert_near(*decoded.get_pixel(300, 200), GREEN, "2 artworks right");

    // 3 artworks: tall left half, two right squares.
    let three = service
        .build_and_cache_thumbnail(
            "pl-3",
            &[v1.clone(), v2.clone(), v3.clone()],
            &CancellationToken::new(),
        )
        .expect("three artworks build");
    let decoded = decode(&three);
    assert_eq!((decoded.width(), decoded.height()), (400, 400));
    assert_near(*decoded.get_pixel(100, 100), RED, "3 artworks top-left");
    assert_near(*decoded.get_pixel(100, 300), RED, "3 artworks bottom-left");
    assert_near(*decoded.get_pixel(300, 100), GREEN, "3 artworks top-right");
    assert_near(*decoded.get_pixel(300, 300), BLUE, "3 artworks bottom-right");

    // 4 artworks: quadrants.
    let four = service
        .build_and_cache_thumbnail("pl-4", &[v1, v2, v3, v4], &CancellationToken::new())
        .expect("four artworks build");
    let decoded = decode(&four);
    assert_eq!((decoded.width(), decoded.height()), (400, 400));
    assert_near(*decoded.get_pixel(100, 100), RED, "4 artworks top-left");
    assert_near(*decoded.get_pixel(300, 100), GREEN, "4 artworks top-right");
    assert_near(*decoded.get_pixel(100, 300), BLUE, "4 artworks bottom-left");
    assert_near(*decoded.get_pixel(300, 300), YELLOW, "4 artworks bottom-right");
}

/// `BuildAndCacheThumbnailAsync_UnreadableFirstGroupItem_FallsBackToLaterItemAndDeduplicatesGroupsAndLocations`.
#[test]
fn an_unreadable_first_item_falls_back_and_groups_dedupe_only_after_success() {
    let cache = TempDir::new("dedupe");
    let album_a1 = item("https://example.com/a1.mp3", Some("album:a"));
    let album_a1_dup = item("https://example.com/a1.mp3", Some("album:a"));
    let album_a2 = item("https://example.com/a2.mp3", Some("album:a"));
    let album_a3 = item("https://example.com/a3.mp3", Some("album:a"));
    let video1 = item("https://example.com/v1.mp4", None);
    let video1_dup = item("https://example.com/v1.mp4", None);

    let art = HashMap::from([
        // The first album track has no artwork; the album must still contribute one.
        ("https://example.com/a1.mp3".to_string(), None),
        ("https://example.com/a2.mp3".to_string(), Some((200, 200, RED))),
        ("https://example.com/a3.mp3".to_string(), Some((200, 200, GREEN))),
        ("https://example.com/v1.mp4".to_string(), Some((200, 200, BLUE))),
    ]);
    let (service, fake) = service(art, &cache);

    let bytes = service
        .build_and_cache_thumbnail(
            "pl-dedupe",
            &[album_a1, album_a1_dup, album_a2, album_a3, video1, video1_dup],
            &CancellationToken::new(),
        )
        .expect("collage builds");

    // Three probes: the failed a1 (recorded as failed), then a2 (album art found), then v1.
    let probed = fake.probed();
    assert_eq!(
        probed,
        [
            "https://example.com/a1.mp3",
            "https://example.com/a2.mp3",
            "https://example.com/v1.mp4"
        ]
    );

    // a2 and v1 survive: two artworks, so the layout is the vertical split.
    let decoded = decode(&bytes);
    assert_near(*decoded.get_pixel(100, 200), RED, "dedupe left");
    assert_near(*decoded.get_pixel(300, 200), BLUE, "dedupe right");
}

/// `BuildAndCacheThumbnailAsync_RespectsMaxScanCount`.
#[test]
fn the_scan_stops_at_max_scan_count() {
    let cache = TempDir::new("scan");
    let items = (0..35)
        .map(|index| item(&format!("https://example.com/v{index}.mp4"), None))
        .collect::<Vec<_>>();

    // Only item 32 has artwork, and the scan never reaches it.
    let art = HashMap::from([("https://example.com/v32.mp4".to_string(), Some((200, 200, RED)))]);
    let (service, fake) = service(art, &cache);

    let bytes = service.build_and_cache_thumbnail("pl-scan", &items, &CancellationToken::new());
    assert!(bytes.is_none());
    assert_eq!(fake.probed().len(), MAX_SCAN_COUNT);
    assert!(service.read_thumbnail("pl-scan").is_none());
}

/// `CacheOperations_WriteReadOverwriteEmptyAndDelete_WorkAtomicallyWithoutTempLeak`.
#[test]
fn cache_read_write_overwrite_empty_and_delete_leave_no_temp_files() {
    let cache = TempDir::new("cache");
    let red_video = item("https://example.com/red.mp4", None);
    let blue_video = item("https://example.com/blue.mp4", None);
    let art = HashMap::from([
        ("https://example.com/red.mp4".to_string(), Some((200, 200, RED))),
        ("https://example.com/blue.mp4".to_string(), Some((200, 200, BLUE))),
    ]);
    let (service, _fake) = service(art, &cache);
    let playlist_id = "6f1a1a8e-0000-4000-8000-000000000001";

    assert!(service.read_thumbnail(playlist_id).is_none());

    let first = service
        .build_and_cache_thumbnail(playlist_id, &[red_video], &CancellationToken::new())
        .expect("first build");
    assert_eq!(temp_files(cache.path()), Vec::<String>::new());

    let read_first = service.read_thumbnail(playlist_id).expect("cached");
    assert_eq!(read_first, first);

    let updated = service
        .build_and_cache_thumbnail(playlist_id, &[blue_video], &CancellationToken::new())
        .expect("overwrite build");
    assert_eq!(temp_files(cache.path()), Vec::<String>::new());

    let read_updated = service.read_thumbnail(playlist_id).expect("cached again");
    assert_eq!(read_updated, updated);
    let decoded = decode(&read_updated);
    assert_near(*decoded.get_pixel(200, 200), BLUE, "overwritten collage");

    // An empty item list deletes the cache and returns nothing.
    let empty = service.build_and_cache_thumbnail(playlist_id, &[], &CancellationToken::new());
    assert!(empty.is_none());
    assert!(service.read_thumbnail(playlist_id).is_none());

    // Deleting again is a no-op.
    service.delete_thumbnail(playlist_id);
    assert!(service.read_thumbnail(playlist_id).is_none());
}

/// The temp files left in the cache directory (`Directory.GetFiles(path, "*.tmp")`).
fn temp_files(directory: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(directory)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.ends_with(".tmp"))
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------- port-specific cases

#[test]
fn a_blank_or_path_like_playlist_id_is_contained() {
    let cache = TempDir::new("ids");
    let video = item("https://example.com/v1.mp4", None);
    let art = HashMap::from([("https://example.com/v1.mp4".to_string(), Some((200, 200, RED)))]);
    let (service, _fake) = service(art, &cache);

    assert!(service.thumbnail_path("").is_none());
    assert!(service.thumbnail_path("   ").is_none());
    assert!(
        service
            .build_and_cache_thumbnail("", std::slice::from_ref(&video), &CancellationToken::new())
            .is_none()
    );

    // A separator cannot escape the cache directory: the last component is the file name.
    let nested = service
        .build_and_cache_thumbnail("../../etc/evil", &[video], &CancellationToken::new())
        .expect("builds");
    assert!(!nested.is_empty());
    assert_eq!(
        service.thumbnail_path("../../etc/evil").expect("path"),
        cache.path().join("evil.jpg")
    );
    assert!(cache.path().join("evil.jpg").is_file());
}

#[test]
fn a_cancelled_build_writes_nothing() {
    let cache = TempDir::new("cancel");
    let video = item("https://example.com/v1.mp4", None);
    let art = HashMap::from([("https://example.com/v1.mp4".to_string(), Some((200, 200, RED)))]);
    let (service, fake) = service(art, &cache);

    assert!(
        service
            .build_and_cache_thumbnail("pl-cancel", &[video], &CancellationToken::cancelled())
            .is_none()
    );
    assert!(fake.probed().is_empty(), "a cancelled build probes nothing");
    assert!(service.read_thumbnail("pl-cancel").is_none());
}

#[test]
fn unreadable_artwork_bytes_delete_the_previous_collage() {
    let cache = TempDir::new("corrupt");
    let video = item("https://example.com/v1.mp4", None);

    // First build with a good image.
    let good = HashMap::from([("https://example.com/v1.mp4".to_string(), Some((200, 200, RED)))]);
    let (good_service, _) = service(good, &cache);
    assert!(
        good_service
            .build_and_cache_thumbnail(
                "pl-corrupt",
                std::slice::from_ref(&video),
                &CancellationToken::new()
            )
            .is_some()
    );
    assert!(good_service.read_thumbnail("pl-corrupt").is_some());

    // Then a service whose thumbnail is a PNG header with no pixels: decoding fails, so the collage is dropped.
    struct CorruptThumbnails;
    impl MediaThumbnailService for CorruptThumbnails {
        fn get_thumbnail(
            &self,
            _source: &dyn MediaSource,
            _requested_size: u32,
            _cancellation_token: &CancellationToken,
        ) -> Option<Thumbnail> {
            Some(Thumbnail::new(
                vec![0x89, b'P', b'N', b'G'],
                ThumbnailFormat::Png,
                200,
                200,
            ))
        }
    }
    let corrupt = FilePlaylistThumbnailService::with_cache_folder(Arc::new(CorruptThumbnails), cache.path());
    assert!(
        corrupt
            .build_and_cache_thumbnail("pl-corrupt", &[video], &CancellationToken::new())
            .is_none()
    );
    assert!(
        corrupt.read_thumbnail("pl-corrupt").is_none(),
        "a failed rebuild must not leave the old collage visible"
    );
}

#[test]
fn a_missing_cache_folder_is_created_on_the_first_write() {
    let root = TempDir::new("mkdir");
    let nested = root.path().join("a/b/PlaylistThumbnails");
    let video = item("https://example.com/v1.mp4", None);
    let art = HashMap::from([("https://example.com/v1.mp4".to_string(), Some((200, 200, RED)))]);
    let fake = Arc::new(FakeThumbnails::new(art));
    let service = FilePlaylistThumbnailService::with_cache_folder(fake, &nested);

    assert!(service.read_thumbnail("pl-nested").is_none());
    assert!(
        service
            .build_and_cache_thumbnail("pl-nested", &[video], &CancellationToken::new())
            .is_some()
    );
    assert!(nested.join("pl-nested.jpg").is_file());
}

#[test]
fn a_real_file_source_can_supply_artwork_through_the_real_thumbnail_service() {
    // End-to-end over the tracked fixture: `music/art.mp3` carries a 96x96 PNG cover, and `FileThumbnailService`
    // reads it. This is the only test that exercises the collage pipeline over a real decoder rather than a fake.
    use screenbox_media::files::{FakePicker, FakeShell, FsFilesService, XdgDirs};
    use screenbox_media::thumbnails::{FileThumbnailService, FixedFrameExtractor};

    let cache = TempDir::new("real");
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let dirs = XdgDirs::resolve().with_overrides(
        Some(cache.path().to_path_buf()),
        Some(cache.path().to_path_buf()),
        Some(cache.path().to_path_buf()),
    );
    let files = Arc::new(FsFilesService::with_collaborators(
        dirs,
        Arc::new(FakeShell::new()),
        Arc::new(FakePicker::cancelling()),
    ));
    let thumbnails = Arc::new(
        FileThumbnailService::new(files).with_extractor(Arc::new(FixedFrameExtractor::returning_none())),
    );
    let service = FilePlaylistThumbnailService::with_cache_folder(thumbnails, cache.path());

    let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(
        fixtures.join("music/art.mp3").to_string_lossy(),
    ));
    let bytes = service
        .build_and_cache_thumbnail(
            "pl-real",
            &[PlaylistThumbnailItem::ungrouped(source)],
            &CancellationToken::new(),
        )
        .expect("the fixture cover builds a collage");
    let decoded = decode(&bytes);
    assert_eq!((decoded.width(), decoded.height()), (400, 400));
    // The cover is red (`cover.png` is `color=c=red`), so the full-bleed collage is red.
    assert_near(*decoded.get_pixel(200, 200), [255, 0, 0], "fixture cover");
    assert_eq!(service.read_thumbnail("pl-real"), Some(bytes));
}
