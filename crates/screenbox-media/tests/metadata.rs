//! Fixture-matrix tests for metadata probing and thumbnails (T2.3.4).
//!
//! The unit tests beside each module cover the pure helpers; this file covers the whole pipeline over the tracked
//! fixture set: every supported audio container, every video container the two readers understand, and the broken
//! files. It is the port of upstream's `StorageMetadataServiceTests`/`MediaThumbnailServiceTests` fixture coverage.
//!
//! Fixtures come from `scripts/make_media_fixtures.py` and are committed, so these tests need no network and no
//! generation step in CI.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::FileMediaSource;
use screenbox_core::services::{MediaSummary, MediaThumbnailService, SourceMetadataService, ThumbnailFormat};
use screenbox_core::time::TimeSpan;
use screenbox_media::files::{FakePicker, FakeShell, FsFilesService, XdgDirs};
use screenbox_media::metadata::{StorageMetadataService, read_video_properties};
use screenbox_media::thumbnails::{
    FfmpegFrameExtractor, FileThumbnailService, FixedFrameExtractor, VideoFrameExtractor,
};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn fixture(name: &str) -> PathBuf {
    fixtures().join(name)
}

fn files_service() -> Arc<FsFilesService> {
    let dirs = XdgDirs::resolve();
    Arc::new(FsFilesService::with_collaborators(
        dirs,
        Arc::new(FakeShell::new()),
        Arc::new(FakePicker::cancelling()),
    ))
}

fn metadata_service() -> StorageMetadataService {
    StorageMetadataService::new(files_service())
}

fn source(name: &str) -> FileMediaSource {
    FileMediaSource::new(fixture(name).to_string_lossy().into_owned())
}

fn thumbnail_service(extractor: Arc<dyn VideoFrameExtractor>) -> FileThumbnailService {
    FileThumbnailService::new(files_service()).with_extractor(extractor)
}

// ---------------------------------------------------------------- audio tags

/// Every audio container in the fixture set must report the same tag set.
#[test]
fn every_audio_container_reports_the_fixture_tags() {
    let service = metadata_service();
    let token = CancellationToken::new();

    for name in [
        "music/track.mp3",
        "music/track.flac",
        "music/track.ogg",
        "music/track.m4a",
    ] {
        let info = service
            .get_media_info(&source(name), &token)
            .unwrap_or_else(|| panic!("{name} resolves"));

        assert_eq!(info.media_type, MediaPlaybackType::Music, "{name}");
        let music = &info.music_properties;
        assert_eq!(music.title, "Fixture Song", "{name} title");
        assert_eq!(music.artist, "Screenbox Test Artist", "{name} artist");
        assert_eq!(music.album, "Test Album", "{name} album");
        assert_eq!(music.album_artist, "Screenbox Test Artist", "{name} album artist");
        assert_eq!(music.composers, "Test Composer", "{name} composer");
        assert_eq!(music.genre, "Test", "{name} genre");
        assert_eq!(music.track_number, 3, "{name} track number");
        assert_eq!(music.year, 2026, "{name} year");
        assert!(
            music.duration > TimeSpan::from_secs(4),
            "{name} duration {:?}",
            music.duration
        );
        assert!(music.bitrate > 0, "{name} bitrate");
        assert!(info.size > 0, "{name} size");
    }
}

#[test]
fn an_untagged_file_falls_back_to_the_file_name() {
    let service = metadata_service();
    let info = service
        .get_media_info(&source("music/untagged.mp3"), &CancellationToken::new())
        .expect("untagged.mp3 resolves");

    assert_eq!(info.media_type, MediaPlaybackType::Music);
    assert_eq!(info.music_properties.title, "untagged");
    assert_eq!(info.music_properties.artist, "");
    assert_eq!(info.music_properties.year, 0);
    assert!(info.music_properties.duration > TimeSpan::ZERO);
}

// --------------------------------------------------------------- video dims

#[test]
fn every_video_container_reports_its_frame_size_and_duration() {
    let service = metadata_service();
    let token = CancellationToken::new();

    for name in ["video/clip.mp4", "video/clip.mkv", "video/clip.webm"] {
        let info = service
            .get_media_info(&source(name), &token)
            .unwrap_or_else(|| panic!("{name} resolves"));

        assert_eq!(info.media_type, MediaPlaybackType::Video, "{name}");
        let video = &info.video_properties;
        assert_eq!((video.width, video.height), (96, 64), "{name} dimensions");
        assert!(
            video.duration >= TimeSpan::from_millis(900) && video.duration <= TimeSpan::from_millis(1100),
            "{name} duration {:?}",
            video.duration
        );
        assert_eq!(
            video.title,
            Path::new(name).file_stem().unwrap().to_string_lossy(),
            "{name} title"
        );
    }
}

#[test]
fn a_rotated_video_reports_the_displayed_size() {
    let properties = read_video_properties(&fixture("video/portrait.mp4"));
    // Stored 96x64 with a 90-degree `tkhd` matrix; a player shows it 64x96.
    assert_eq!((properties.width, properties.height), (64, 96));
}

// --------------------------------------------------------------- corruption

#[test]
fn broken_files_still_produce_type_only_metadata() {
    let service = metadata_service();
    let token = CancellationToken::new();

    for name in ["broken/not-media.mp4", "broken/truncated.mp4", "broken/empty.mkv"] {
        let info = service
            .get_media_info(&source(name), &token)
            .unwrap_or_else(|| panic!("{name} resolves"));

        // The extension still classifies the file, which is what the UI needs for a placeholder.
        assert!(matches!(
            info.media_type,
            MediaPlaybackType::Video | MediaPlaybackType::Unknown
        ));
        // Size and modification time come from `stat`, not from the (unreadable) container.
        assert_eq!(info.size, std::fs::metadata(fixture(name)).unwrap().len());
        assert_eq!(
            info.video_properties.width, 0,
            "{name} has no readable dimensions"
        );
        assert_eq!(
            info.video_properties.duration,
            TimeSpan::ZERO,
            "{name} has no duration"
        );
    }
}

#[test]
fn a_directory_path_is_not_a_file() {
    let service = metadata_service();
    let source = FileMediaSource::new(fixtures().to_string_lossy().into_owned());
    assert!(
        service
            .get_media_info(&source, &CancellationToken::new())
            .is_none()
    );
}

// ------------------------------------------------------------------ summary

#[test]
fn summary_properties_match_the_full_probe() {
    let service = metadata_service();
    let token = CancellationToken::new();

    let music = service.get_summary_properties(&source("music/track.mp3"), &token);
    assert_eq!(music.artist.as_deref(), Some("Screenbox Test Artist"));
    assert!(music.duration > TimeSpan::from_secs(4));

    let video = service.get_summary_properties(&source("video/clip.mp4"), &token);
    assert_eq!(video.artist, None);
    assert!(video.duration >= TimeSpan::from_millis(900));

    let broken = service.get_summary_properties(&source("broken/not-media.mp4"), &token);
    assert_eq!(broken, MediaSummary::EMPTY);
}

#[test]
fn a_cancelled_probe_returns_nothing_for_every_fixture_kind() {
    let service = metadata_service();
    let token = CancellationToken::cancelled();
    for name in ["music/track.mp3", "video/clip.mp4", "broken/not-media.mp4"] {
        assert!(service.get_media_info(&source(name), &token).is_none(), "{name}");
        assert_eq!(
            service.get_summary_properties(&source(name), &token),
            MediaSummary::EMPTY
        );
    }
}

// --------------------------------------------------------------- thumbnails

#[test]
fn embedded_artwork_becomes_a_thumbnail_for_every_audio_container() {
    let service = thumbnail_service(Arc::new(FixedFrameExtractor::returning_none()));
    let token = CancellationToken::new();

    for name in ["music/art.mp3", "music/art.flac", "music/art.m4a"] {
        let thumbnail = service
            .get_thumbnail(&source(name), 1280, &token)
            .unwrap_or_else(|| panic!("{name} has a cover"));
        assert_eq!(thumbnail.format, ThumbnailFormat::Png, "{name}");
        assert_eq!((thumbnail.width, thumbnail.height), (96, 96), "{name}");
    }
}

#[test]
fn a_video_thumbnail_is_scaled_to_the_requested_size() {
    let service = thumbnail_service(Arc::new(FixedFrameExtractor::returning(jpeg(320, 240))));
    let thumbnail = service
        .get_thumbnail(&source("video/clip.mp4"), 160, &CancellationToken::new())
        .expect("frame extractor answers");

    assert_eq!(thumbnail.format, ThumbnailFormat::Jpeg);
    assert_eq!((thumbnail.width, thumbnail.height), (160, 120));
    let decoded = image::load_from_memory(&thumbnail.data).expect("jpeg decodes");
    assert_eq!((decoded.width(), decoded.height()), (160, 120));
}

#[test]
fn a_non_file_source_has_no_thumbnail() {
    let service = thumbnail_service(Arc::new(FixedFrameExtractor::returning_none()));
    let source = screenbox_core::media_source::UriMediaSource::new("https://example.com/song.mp3").unwrap();
    assert!(
        service
            .get_thumbnail(&source, 1280, &CancellationToken::new())
            .is_none()
    );
}

// ------------------------------------------------- ffmpeg-backed extraction

/// The real extractor, run once per container. Skipped when ffmpeg is not installed (CI installs it, but a
/// developer machine may not).
#[test]
fn ffmpeg_extracts_a_frame_from_every_video_container() {
    if !screenbox_media::thumbnails::video_frame::ffmpeg_available(std::ffi::OsStr::new("ffmpeg")) {
        eprintln!("ffmpeg not on PATH; skipping frame extraction");
        return;
    }
    let extractor = FfmpegFrameExtractor::new().frame_time_millis(500);
    let token = CancellationToken::new();

    for name in ["video/clip.mp4", "video/clip.mkv", "video/clip.webm"] {
        let frame = extractor
            .extract_frame(&fixture(name), 64, &token)
            .unwrap_or_else(|| panic!("{name} yields a frame"));
        assert!(frame.starts_with(&[0xFF, 0xD8]), "{name} frame is JPEG");
        let decoded = image::load_from_memory(&frame).expect("frame decodes");
        assert!(
            decoded.width() <= 64 && decoded.height() <= 64,
            "{name} frame is fitted"
        );
    }
}

#[test]
fn ffmpeg_returns_nothing_for_a_broken_file() {
    if !screenbox_media::thumbnails::video_frame::ffmpeg_available(std::ffi::OsStr::new("ffmpeg")) {
        return;
    }
    let extractor = FfmpegFrameExtractor::new();
    let token = CancellationToken::new();
    for name in ["broken/not-media.mp4", "broken/empty.mkv"] {
        assert!(
            extractor.extract_frame(&fixture(name), 64, &token).is_none(),
            "{name} has no frame"
        );
    }
}

#[test]
fn the_whole_pipeline_produces_a_video_thumbnail() {
    if !screenbox_media::thumbnails::video_frame::ffmpeg_available(std::ffi::OsStr::new("ffmpeg")) {
        return;
    }
    let service = FileThumbnailService::new(files_service());
    let thumbnail = service
        .get_thumbnail(&source("video/clip.mp4"), 96, &CancellationToken::new())
        .expect("ffmpeg produces a frame");
    assert_eq!(thumbnail.format, ThumbnailFormat::Jpeg);
    assert!(thumbnail.width <= 96 && thumbnail.height <= 96);
}

/// Builds a real JPEG of the given size.
fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let image = image::DynamicImage::new_rgb8(width, height);
    let mut bytes = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
        .expect("encode jpeg");
    bytes
}
