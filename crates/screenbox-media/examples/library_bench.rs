//! Library scan benchmark (P5-B1 gate): 10,000 generated files, cold and warm.
//!
//! Generates a synthetic 10,000-file tree (small real audio/video files copied from the tracked fixtures, so the
//! metadata probe does real work), then measures:
//!
//! - **cold** — empty cache, every file probed;
//! - **warm** — valid cache, no changed paths (zero probes);
//! - **warm + 100 changed paths** — the watcher's incremental re-probe path;
//! - **deep** — every file re-probed against the cache.
//!
//! Reports wall time, files/s, metadata probe count and process RSS (from `/proc/self/status`). The budget is
//! "library scan 10k files warm cache ≥ 500 files/s, RSS growth bounded" (`context/performance.md` §1).
//!
//! ```text
//! cargo run --release -p screenbox-media --example library_bench
//! ```

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use screenbox_core::helpers::CancellationToken;
use screenbox_core::library::{
    LibraryFolderKind, LibraryScanRequest, LibraryScanService, LibrarySongRecord, LibraryVideoRecord,
    MusicScanSnapshot, VideoScanSnapshot,
};
use screenbox_core::services::DatabaseService;
use screenbox_core::testing::MemoryDatabase;
use screenbox_media::files::XdgDirs;
use screenbox_media::library::FsLibraryScanner;
use screenbox_media::metadata::StorageMetadataService;

const FILES: usize = 10_000;

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find(|line| line.starts_with("VmRSS:"))
                .and_then(|line| line.split_whitespace().nth(1))
                .and_then(|value| value.parse().ok())
        })
        .unwrap_or(0)
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn build_tree(root: &Path) -> Vec<String> {
    let audio = fixture_dir().join("music/track.mp3");
    let video = fixture_dir().join("video/clip.mp4");
    let audio_bytes = std::fs::read(&audio).expect("audio fixture");
    let video_bytes = std::fs::read(&video).expect("video fixture");

    for folder in 0..100 {
        let dir = root.join("music").join(format!("album-{folder:03}"));
        std::fs::create_dir_all(&dir).expect("music dir");
        for track in 0..90 {
            std::fs::write(dir.join(format!("track-{track:03}.mp3")), &audio_bytes).expect("write song");
        }
    }
    for folder in 0..20 {
        let dir = root.join("videos").join(format!("show-{folder:02}"));
        std::fs::create_dir_all(&dir).expect("video dir");
        for episode in 0..50 {
            std::fs::write(dir.join(format!("episode-{episode:03}.mp4")), &video_bytes).expect("write video");
        }
    }
    vec![
        root.join("music").to_string_lossy().into_owned(),
        root.join("videos").to_string_lossy().into_owned(),
    ]
}

struct Measurement {
    label: &'static str,
    files: usize,
    elapsed_ms: f64,
    probes: u64,
    from_cache: bool,
    rss_before_kb: u64,
    rss_after_kb: u64,
}

impl Measurement {
    fn files_per_second(&self) -> f64 {
        (self.files as f64) / (self.elapsed_ms / 1000.0)
    }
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

fn save_music(scanner: &FsLibraryScanner, folders: &[String], snapshot: &MusicScanSnapshot) {
    let rows: Vec<screenbox_core::models::MusicCacheRecordDto> = snapshot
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
    scanner
        .save_music_cache(folders, &rows)
        .expect("save music cache");
}

fn save_videos(scanner: &FsLibraryScanner, folders: &[String], snapshot: &VideoScanSnapshot) {
    let rows: Vec<screenbox_core::models::VideoCacheRecordDto> = snapshot
        .videos
        .iter()
        .map(|record| screenbox_core::models::VideoCacheRecordDto {
            path: record.path.clone(),
            title: record.title.clone(),
            date_added: record.date_added,
            duration: record.duration,
            year: record.year,
            subtitle: record.subtitle.clone(),
            producers: record.producers.clone(),
            writers: record.writers.clone(),
            width: record.width,
            height: record.height,
            video_bitrate: record.bitrate,
        })
        .collect();
    scanner
        .save_video_cache(folders, &rows)
        .expect("save video cache");
}

fn time(
    label: &'static str,
    folder_request: &LibraryScanRequest,
    scanner: &FsLibraryScanner,
    music: bool,
) -> (Measurement, usize) {
    let rss_before = rss_kb();
    let probes_before = scanner.probe_count();
    let start = Instant::now();
    let (files, from_cache) = if music {
        let snapshot = scan_music(scanner, folder_request);
        (snapshot.songs.len(), snapshot.from_cache)
    } else {
        let snapshot = scan_videos(scanner, folder_request);
        (snapshot.videos.len(), snapshot.from_cache)
    };
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    let probes = scanner.probe_count() - probes_before;
    let measurement = Measurement {
        label,
        files,
        elapsed_ms,
        probes,
        from_cache,
        rss_before_kb: rss_before,
        rss_after_kb: rss_kb(),
    };
    (measurement, files)
}

fn print(measurement: &Measurement) {
    println!(
        "{:<24} files={:<5} time={:>8.1} ms  {:>9.0} files/s  probes={:<5} from_cache={:<5} rss={} -> {} KB",
        measurement.label,
        measurement.files,
        measurement.elapsed_ms,
        measurement.files_per_second(),
        measurement.probes,
        measurement.from_cache,
        measurement.rss_before_kb,
        measurement.rss_after_kb,
    );
}

fn main() {
    let scratch = std::env::temp_dir().join(format!("screenbox-library-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let folders = build_tree(&scratch);

    let metadata = Arc::new(StorageMetadataService::new(Arc::new(
        screenbox_media::files::FsFilesService::new(XdgDirs::resolve()),
    )));
    let database = Arc::new(MemoryDatabase::new());
    let scanner = FsLibraryScanner::new(
        Arc::clone(&database) as Arc<dyn DatabaseService>,
        Arc::clone(&metadata) as Arc<dyn screenbox_core::services::SourceMetadataService>,
    );

    let music_folders = vec![folders[0].clone()];
    let video_folders = vec![folders[1].clone()];
    let music_cold = LibraryScanRequest::new(LibraryFolderKind::Music, music_folders.clone());
    let video_cold = LibraryScanRequest::new(LibraryFolderKind::Videos, video_folders.clone());

    println!("library scan benchmark: {FILES} files (9000 audio + 1000 video), 100 albums, 20 video folders");
    println!();

    let (cold_music, _) = time("music cold", &music_cold, &scanner, true);
    print(&cold_music);
    save_music(&scanner, &music_folders, &scan_music(&scanner, &music_cold));

    let (cold_videos, _) = time("videos cold", &video_cold, &scanner, false);
    print(&cold_videos);
    save_videos(&scanner, &video_folders, &scan_videos(&scanner, &video_cold));

    println!();
    let (warm_music, _) = time("music warm (cached)", &music_cold, &scanner, true);
    print(&warm_music);
    let (warm_videos, _) = time("videos warm (cached)", &video_cold, &scanner, false);
    print(&warm_videos);

    println!();
    // A watcher burst touches 100 prompts: 90 songs + 10 videos.
    let changed_music: Vec<String> = (0..90)
        .map(|index| {
            format!(
                "{}/music/album-{:03}/track-{:03}.mp3",
                scratch.display(),
                index % 90,
                index % 90
            )
        })
        .collect();
    let warm_changed = LibraryScanRequest::new(LibraryFolderKind::Music, music_folders.clone())
        .with_changed_paths(changed_music);
    let (incremental, _) = time("music warm + 90 changed", &warm_changed, &scanner, true);
    print(&incremental);
    save_music(&scanner, &music_folders, &scan_music(&scanner, &warm_changed));

    let (deep, _) = time("music deep rescan", &music_cold.clone().deep(), &scanner, true);
    print(&deep);

    // Warm cache after everything: must probe nothing.
    let probes_before = scanner.probe_count();
    let (warm_after, _) = time("music warm (no probes)", &music_cold, &scanner, true);
    print(&warm_after);
    assert_eq!(
        scanner.probe_count() - probes_before,
        0,
        "a warm scan must not probe"
    );
    assert_eq!(warm_after.probes, 0);

    println!();
    println!("summary:");
    println!(
        "  cold music throughput: {:.0} files/s; warm music throughput: {:.0} files/s (budget >= 500)",
        cold_music.files_per_second(),
        warm_music.files_per_second()
    );
    println!(
        "  warm probes: {} (must be 0); incremental probes: {} for {} changed paths",
        warm_music.probes, incremental.probes, 90
    );
    println!(
        "  RSS growth cold music: {} KB; total RSS after warm: {} KB",
        cold_music.rss_after_kb.saturating_sub(cold_music.rss_before_kb),
        warm_after.rss_after_kb
    );
    let _ = std::fs::remove_dir_all(&scratch);
}
