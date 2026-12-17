//! The file-probing `SourceMetadataService` implementation (`StorageMetadataService`).
//!
//! Upstream's class is a thin wrapper over WinRT storage properties: resolve the source to a `StorageFile`, read
//! `BasicProperties`, then `GetMusicPropertiesAsync` or `GetVideoPropertiesAsync`. The port keeps that shape — the
//! same three steps, the same fallbacks — but the property store is the file itself, so the steps become `stat`,
//! [`Tags::read`] and [`read_video_properties`].
//!
//! # The resolution step still exists
//!
//! Upstream resolves through `IFilesService.ResolveFileAsync`, which consults the access token before the path. The
//! port's [`FilesService::resolve_file`] does the same thing (token path, then source path) even though Linux needs
//! no capability broker: keeping the indirection means a source whose path is stale but whose token was refreshed
//! still resolves, and it keeps this service testable with the P2-B2 fakes.
//!
//! # Title fallback
//!
//! Windows' property handler reports the file name without its extension as `Title` when a file carries no title
//! tag, so an untagged album still shows song names. [`StorageMetadataService`] reproduces that: the tag title wins,
//! otherwise the file's display name. This is why the upstream test that probes a 1 KB blob named `*.mp4` still gets
//! a usable title.
//!
//! # What is *not* filled
//!
//! `MediaInfo::artwork_uri` stays `None`: upstream only sets it from libvlc's `ArtworkURL` metadata for network
//! streams (a remote cover URL). Local artwork is delivered as a thumbnail stream instead, by
//! [`FileThumbnailService`](super::super::thumbnails::FileThumbnailService).

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::MediaSource;
use screenbox_core::models::{MediaFile, MediaInfo, MusicInfo, VideoInfo};
use screenbox_core::services::{FilesService, MediaSummary, SourceMetadataService};
use screenbox_core::time::{DateTimeOffset, TimeSpan};

use super::tags::Tags;
use super::video_props::{VideoProperties, read_video_properties};

/// Reads media metadata out of local files (`StorageMetadataService`).
///
/// Stateless apart from the files service it resolves sources through, so it is cheap to share and safe to call
/// from the blocking pool.
pub struct StorageMetadataService {
    files: Arc<dyn FilesService>,
}

impl StorageMetadataService {
    /// Creates the service over a files service.
    #[must_use]
    pub fn new(files: Arc<dyn FilesService>) -> Self {
        Self { files }
    }

    /// Resolves `source` to an existing file, or `None` when it is not file-backed or does not exist.
    fn resolve(&self, source: &dyn MediaSource) -> Option<MediaFile> {
        let file_source = source.as_file()?;
        self.files.resolve_file(file_source)
    }
}

impl SourceMetadataService for StorageMetadataService {
    fn get_media_info(
        &self,
        source: &dyn MediaSource,
        cancellation_token: &CancellationToken,
    ) -> Option<MediaInfo> {
        if cancellation_token.is_cancelled() {
            return None;
        }
        let file = self.resolve(source)?;
        if cancellation_token.is_cancelled() {
            return None;
        }
        Some(probe_file(&file, cancellation_token))
    }

    fn get_summary_properties(
        &self,
        source: &dyn MediaSource,
        cancellation_token: &CancellationToken,
    ) -> MediaSummary {
        if cancellation_token.is_cancelled() {
            return MediaSummary::EMPTY;
        }
        let Some(file) = self.resolve(source) else {
            return MediaSummary::EMPTY;
        };
        if cancellation_token.is_cancelled() {
            return MediaSummary::EMPTY;
        }

        let tags = Tags::read(Path::new(file.path()));
        if cancellation_token.is_cancelled() {
            return MediaSummary::EMPTY;
        }

        // Upstream reads the raw `System.Music.Artist` property, which exists for any file whose tags carry an
        // artist — the media type is not consulted, so a video with an artist tag reports it too.
        let artist = Some(tags.music.artist.clone()).filter(|artist| !artist.trim().is_empty());
        // `System.Media.Duration` is the container's timeline length. For video the demuxer's value is authoritative
        // (it matches `ffprobe`'s `format.duration`), while `lofty`'s audio-track length can be a few tens of
        // milliseconds longer due to codec padding; for audio the `lofty` value is the only one.
        let container = if file.media_type() == MediaPlaybackType::Video {
            read_video_properties(Path::new(file.path())).duration
        } else {
            TimeSpan::ZERO
        };
        let duration = if container.ticks() > 0 {
            container
        } else {
            tags.music.duration
        };

        MediaSummary {
            artist,
            duration: if duration.ticks() > 0 {
                duration
            } else {
                TimeSpan::ZERO
            },
        }
    }
}

/// Probes one existing file: filesystem facts, then tags, then container properties for video.
///
/// Never fails; a file whose tags and container cannot be read still returns its type, size and modification time,
/// which is exactly the "type-only" [`MediaInfo`] upstream returns when WinRT property reading throws.
#[must_use]
pub fn probe_file(file: &MediaFile, cancellation_token: &CancellationToken) -> MediaInfo {
    let media_type = file.media_type();
    let mut info = MediaInfo::new(media_type);
    let path = Path::new(file.path());

    if let Ok(metadata) = fs::metadata(path) {
        info.size = metadata.len();
        if let Ok(modified) = metadata.modified() {
            info.date_modified = date_modified(modified);
        }
    }
    if cancellation_token.is_cancelled() {
        return info;
    }

    let tags = Tags::read(path);
    if cancellation_token.is_cancelled() {
        return info;
    }

    match media_type {
        MediaPlaybackType::Music => info.music_properties = music_info(file, tags),
        MediaPlaybackType::Video => info.video_properties = video_info(file, &tags, path),
        // Images and playlists have no tag model upstream either.
        _ => {}
    }

    info
}

/// Builds the music tags, falling back to the file name when the title tag is missing.
fn music_info(file: &MediaFile, tags: Tags) -> MusicInfo {
    let mut music = tags.music;
    if music.title.trim().is_empty() {
        music.title = file.display_name().to_string();
    }
    music
}

/// Builds the video tags: tag strings plus the container's dimensions and duration.
fn video_info(file: &MediaFile, tags: &Tags, path: &Path) -> VideoInfo {
    let container: VideoProperties = read_video_properties(path);

    let title = if tags.music.title.trim().is_empty() {
        file.display_name().to_string()
    } else {
        tags.music.title.clone()
    };

    // Container duration is authoritative (it is the timeline libvlc will play); `lofty`'s value is a fallback for
    // containers neither reader understands, where it still parses the audio track.
    let duration = if container.duration.ticks() > 0 {
        container.duration
    } else {
        tags.music.duration
    };

    VideoInfo {
        title,
        subtitle: tags.subtitle.clone().unwrap_or_default(),
        producers: tags.producers.clone(),
        writers: tags.writers.clone(),
        duration,
        year: tags.music.year,
        width: container.width,
        height: container.height,
        bitrate: container.bitrate,
        // libvlc-only fields, filled by `VlcMetadataService` in P4-B4.
        show_name: String::new(),
        season: String::new(),
        episode: String::new(),
    }
}

/// Converts a filesystem modification time to a [`DateTimeOffset`], flooring to the second.
///
/// [`DateTimeOffset`] has no sub-second `SystemTime` constructor, and the value is only compared and displayed, so
/// truncation is harmless. Times outside the representable range fall back to [`DateTimeOffset::MIN`].
fn date_modified(modified: SystemTime) -> DateTimeOffset {
    let seconds = match modified.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_secs()).unwrap_or(i64::MAX),
        Err(before) => -i64::try_from(before.duration().as_secs()).unwrap_or(i64::MAX),
    };
    DateTimeOffset::from_unix_seconds(seconds).unwrap_or(DateTimeOffset::MIN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{FakePicker, FakeShell, FsFilesService, XdgDirs};
    use crate::test_support::{TempDir, fixture};
    use screenbox_core::media_source::{FileMediaSource, UriMediaSource};

    fn service() -> (StorageMetadataService, TempDir) {
        let dir = TempDir::new("metadata");
        let dirs = XdgDirs::resolve().with_overrides(
            Some(dir.path().to_path_buf()),
            Some(dir.path().to_path_buf()),
            Some(dir.path().to_path_buf()),
        );
        let files = FsFilesService::with_collaborators(
            dirs,
            Arc::new(FakeShell::new()),
            Arc::new(FakePicker::cancelling()),
        );
        (StorageMetadataService::new(Arc::new(files)), dir)
    }

    #[test]
    fn non_file_source_has_no_metadata() {
        let (service, _dir) = service();
        let source = UriMediaSource::new("https://example.com/stream.m3u8").unwrap();
        assert!(
            service
                .get_media_info(&source, &CancellationToken::new())
                .is_none()
        );
        assert_eq!(
            service.get_summary_properties(&source, &CancellationToken::new()),
            MediaSummary::EMPTY
        );
    }

    #[test]
    fn missing_file_has_no_metadata() {
        let (service, _dir) = service();
        let source = FileMediaSource::new("/nonexistent_folder_abc123/video.mp4");
        assert!(
            service
                .get_media_info(&source, &CancellationToken::new())
                .is_none()
        );
        assert_eq!(
            service.get_summary_properties(&source, &CancellationToken::new()),
            MediaSummary::EMPTY
        );
    }

    #[test]
    fn cancelled_token_returns_nothing() {
        let (service, dir) = service();
        let path = dir.join("song.mp3");
        fs::write(&path, b"not really an mp3").unwrap();
        let source = FileMediaSource::new(path.to_string_lossy());
        let token = CancellationToken::cancelled();
        assert!(service.get_media_info(&source, &token).is_none());
        assert_eq!(
            service.get_summary_properties(&source, &token),
            MediaSummary::EMPTY
        );
    }

    #[test]
    fn existing_file_reports_size_and_modification_time() {
        let (service, dir) = service();
        let path = dir.join("clip.mp4");
        fs::write(&path, vec![0_u8; 1024]).unwrap();
        let source = FileMediaSource::new(path.to_string_lossy());

        let info = service
            .get_media_info(&source, &CancellationToken::new())
            .expect("file exists");

        assert_eq!(info.media_type, MediaPlaybackType::Video);
        assert_eq!(info.size, 1024);
        assert_ne!(info.date_modified, DateTimeOffset::MIN);
        // The blob is not a real mp4, so no dimensions, but the title still falls back to the file name.
        assert_eq!(info.video_properties.width, 0);
        assert_eq!(info.video_properties.title, "clip");
    }

    #[test]
    fn music_fixture_reports_its_tags() {
        let (service, _dir) = service();
        let source = FileMediaSource::new(fixture("music/track.mp3").to_string_lossy());
        let info = service
            .get_media_info(&source, &CancellationToken::new())
            .expect("fixture exists");

        assert_eq!(info.media_type, MediaPlaybackType::Music);
        assert_eq!(info.music_properties.title, "Fixture Song");
        assert_eq!(info.music_properties.artist, "Screenbox Test Artist");
        assert_eq!(info.music_properties.album, "Test Album");
        assert_eq!(info.music_properties.album_artist, "Screenbox Test Artist");
        assert_eq!(info.music_properties.composers, "Test Composer");
        assert_eq!(info.music_properties.genre, "Test");
        assert_eq!(info.music_properties.track_number, 3);
        assert_eq!(info.music_properties.year, 2026);
        assert!(info.music_properties.duration > TimeSpan::ZERO);
        assert!(info.music_properties.bitrate > 0);
        assert!(info.size > 0);
    }

    #[test]
    fn video_fixture_reports_dimensions_and_duration() {
        let (service, _dir) = service();
        let source = FileMediaSource::new(fixture("video/clip.mp4").to_string_lossy());
        let info = service
            .get_media_info(&source, &CancellationToken::new())
            .expect("fixture exists");

        assert_eq!(info.media_type, MediaPlaybackType::Video);
        assert_eq!(info.video_properties.width, 96);
        assert_eq!(info.video_properties.height, 64);
        assert_eq!(info.video_properties.duration, TimeSpan::from_secs(1));
        assert_eq!(info.video_properties.title, "clip");
    }

    #[test]
    fn summary_reports_artist_and_duration_for_music() {
        let (service, _dir) = service();
        let source = FileMediaSource::new(fixture("music/track.flac").to_string_lossy());
        let summary = service.get_summary_properties(&source, &CancellationToken::new());
        assert_eq!(summary.artist.as_deref(), Some("Screenbox Test Artist"));
        assert_eq!(summary.duration, TimeSpan::from_secs(5));
    }

    #[test]
    fn summary_of_video_has_no_artist_but_has_duration() {
        let (service, _dir) = service();
        let source = FileMediaSource::new(fixture("video/clip.mp4").to_string_lossy());
        let summary = service.get_summary_properties(&source, &CancellationToken::new());
        assert_eq!(summary.artist, None);
        assert_eq!(summary.duration, TimeSpan::from_secs(1));
    }

    #[test]
    fn modification_times_outside_the_range_fall_back_to_min() {
        assert_eq!(date_modified(SystemTime::UNIX_EPOCH), DateTimeOffset::UNIX_EPOCH);
        assert_eq!(
            date_modified(SystemTime::UNIX_EPOCH - std::time::Duration::from_secs(86_400)),
            DateTimeOffset::from_unix_seconds(-86_400).unwrap()
        );
    }
}
