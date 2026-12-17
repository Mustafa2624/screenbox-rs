//! Thumbnail extraction: embedded artwork, video frames and the `MediaThumbnailService` implementation (P2-B3).
//!
//! | Upstream | Port |
//! |---|---|
//! | `IMediaThumbnailService` | [`screenbox_core::services::MediaThumbnailService`] (contract) |
//! | `MediaThumbnailService` (WinRT `StorageItemThumbnail`) | [`FileThumbnailService`] (this module) |
//! | `StorageFile.GetThumbnailAsync(SingleItem, …)` | [`embedded`] then [`video_frame`] then the image itself |
//!
//! # Resolution order
//!
//! Upstream asks the shell for a `SingleItem` thumbnail and the shell decides: embedded album art for audio, a
//! decoded frame for video, the image itself for a picture. With no shell, [`FileThumbnailService`] makes the same
//! decision explicitly:
//!
//! 1. **Embedded artwork.** A tag picture wins for every media type — an MP3 with a cover, but also an MKV with an
//!    attached cover image.
//! 2. **Video frame.** For a video file with no artwork, [`VideoFrameExtractor`] produces one frame.
//! 3. **The file itself.** For an image, the image is the thumbnail.
//!
//! Anything else (an audio file with no art, an unreadable file) yields `None`, which is what the shell did.
//!
//! # Size
//!
//! `ThumbnailMode.SingleItem` with `ThumbnailOptions.UseCurrentScale` scales the result down to the requested
//! dimension but never up, preserving the aspect ratio. [`embedded::fit_image`] does the same for every source, so
//! one rule covers artwork, frames and images.
//!
//! # Caching
//!
//! Upstream had the shell's thumbnail cache for free. Here the cache is optional: pass `None` and every call
//! regenerates, or pass a [`ThumbnailCache`] and encoded results are reused until the file changes. The cache is
//! bounded by size and age inside [`ThumbnailCache`]; the UI decides nothing about it.
//!
//! # Threading
//!
//! Every call blocks on file I/O, image decoding and possibly an ffmpeg process, so it belongs on the blocking pool.

pub mod cache;
pub mod embedded;
pub mod video_frame;

use std::path::Path;
use std::sync::Arc;

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::MediaSource;
use screenbox_core::models::MediaFile;
use screenbox_core::services::{
    DEFAULT_THUMBNAIL_SIZE, FilesService, MediaThumbnailService, Thumbnail, ThumbnailFormat,
};

pub use cache::ThumbnailCache;
pub use embedded::{EmbeddedPicture, embedded_thumbnail, fit_image, read_embedded_picture, select_picture};
pub use video_frame::{
    DEFAULT_FRAME_TIME_MILLIS, EXTRACTION_TIMEOUT, FfmpegFrameExtractor, FixedFrameExtractor,
};
pub use video_frame::{
    VideoFrameExtractor, ffmpeg_available, input_arguments, output_arguments, scale_filter,
};

/// The production `MediaThumbnailService`: resolves a source, then tries artwork, a video frame and the image itself.
pub struct FileThumbnailService {
    files: Arc<dyn FilesService>,
    extractor: Arc<dyn VideoFrameExtractor>,
    cache: Option<Arc<ThumbnailCache>>,
}

impl FileThumbnailService {
    /// Creates the service with an ffmpeg-backed frame extractor and no cache.
    #[must_use]
    pub fn new(files: Arc<dyn FilesService>) -> Self {
        Self {
            files,
            extractor: Arc::new(FfmpegFrameExtractor::new()),
            cache: None,
        }
    }

    /// Replaces the frame extractor (a libvlc backend in P4, a fixed frame in tests).
    #[must_use]
    pub fn with_extractor(mut self, extractor: Arc<dyn VideoFrameExtractor>) -> Self {
        self.extractor = extractor;
        self
    }

    /// Enables the on-disk cache.
    #[must_use]
    pub fn with_cache(mut self, cache: Arc<ThumbnailCache>) -> Self {
        self.cache = Some(cache);
        self
    }

    /// Resolves `source` to an existing file, or `None` when it is not file-backed or does not exist.
    fn resolve(&self, source: &dyn MediaSource) -> Option<MediaFile> {
        self.files.resolve_file(source.as_file()?)
    }

    /// Looks in the cache for either encoding of `key` at `requested_size`.
    fn cached(&self, key: u64, requested_size: u32) -> Option<Thumbnail> {
        let cache = self.cache.as_ref()?;
        cache
            .get(key, requested_size, ThumbnailFormat::Jpeg)
            .or_else(|| cache.get(key, requested_size, ThumbnailFormat::Png))
    }
}

impl MediaThumbnailService for FileThumbnailService {
    fn get_thumbnail(
        &self,
        source: &dyn MediaSource,
        requested_size: u32,
        cancellation_token: &CancellationToken,
    ) -> Option<Thumbnail> {
        if cancellation_token.is_cancelled() {
            return None;
        }
        let file = self.resolve(source)?;
        if cancellation_token.is_cancelled() {
            return None;
        }

        let requested_size = if requested_size == 0 {
            DEFAULT_THUMBNAIL_SIZE
        } else {
            requested_size
        };
        let path = Path::new(file.path());

        let key = ThumbnailCache::key_for(path);
        if let Some(hit) = self.cached(key, requested_size) {
            return Some(hit);
        }

        let thumbnail = thumbnail_for(
            &file,
            path,
            requested_size,
            self.extractor.as_ref(),
            cancellation_token,
        )?;
        if let Some(cache) = &self.cache {
            cache.put(key, requested_size, &thumbnail);
        }
        Some(thumbnail)
    }
}

/// Builds a thumbnail for an existing file: artwork, then a video frame, then the image itself.
fn thumbnail_for(
    file: &MediaFile,
    path: &Path,
    requested_size: u32,
    extractor: &dyn VideoFrameExtractor,
    cancellation_token: &CancellationToken,
) -> Option<Thumbnail> {
    // Embedded artwork first: it is the intended cover for audio and often present on video containers too.
    if let Some(thumbnail) = embedded_thumbnail(path, requested_size) {
        return Some(thumbnail);
    }
    if cancellation_token.is_cancelled() {
        return None;
    }

    match file.media_type() {
        MediaPlaybackType::Video => {
            let frame = extractor.extract_frame(path, requested_size, cancellation_token)?;
            // The extractor already fits the frame, but `fit_image` also reports the pixel size and normalizes the
            // encoding, and returns the bytes untouched when they already fit.
            fit_image(&frame, requested_size)
        }
        MediaPlaybackType::Image => {
            let data = std::fs::read(path).ok()?;
            fit_image(&data, requested_size)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{FakePicker, FakeShell, FsFilesService, XdgDirs};
    use crate::test_support::{TempDir, fixture, fixture_bytes};
    use screenbox_core::media_source::{FileMediaSource, UriMediaSource};

    fn service(extractor: Arc<dyn VideoFrameExtractor>) -> (FileThumbnailService, TempDir) {
        let dir = TempDir::new("thumbnails");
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
        (
            FileThumbnailService::new(Arc::new(files)).with_extractor(extractor),
            dir,
        )
    }

    fn source_for(path: &Path) -> FileMediaSource {
        FileMediaSource::new(path.to_string_lossy())
    }

    #[test]
    fn uri_source_has_no_thumbnail() {
        let (service, _dir) = service(Arc::new(FixedFrameExtractor::returning_none()));
        let source = UriMediaSource::new("https://example.com/song.mp3").unwrap();
        assert!(
            service
                .get_thumbnail(&source, 1280, &CancellationToken::new())
                .is_none()
        );
    }

    #[test]
    fn cancelled_token_has_no_thumbnail() {
        let (service, _dir) = service(Arc::new(FixedFrameExtractor::returning_none()));
        let source = source_for(&fixture("music/art.mp3"));
        assert!(
            service
                .get_thumbnail(&source, 1280, &CancellationToken::cancelled())
                .is_none()
        );
    }

    #[test]
    fn missing_file_has_no_thumbnail() {
        let (service, _dir) = service(Arc::new(FixedFrameExtractor::returning_none()));
        let source = FileMediaSource::new("/nonexistent/missing_file_for_thumbnail_test.mp3");
        assert!(
            service
                .get_thumbnail(&source, 1280, &CancellationToken::new())
                .is_none()
        );
    }

    #[test]
    fn embedded_artwork_is_preferred_for_audio() {
        let (service, _dir) = service(Arc::new(FixedFrameExtractor::returning_none()));
        let source = source_for(&fixture("music/art.mp3"));
        let thumbnail = service
            .get_thumbnail(&source, 1280, &CancellationToken::new())
            .expect("art.mp3 carries a cover");
        assert_eq!(thumbnail.format, ThumbnailFormat::Png);
        assert_eq!((thumbnail.width, thumbnail.height), (96, 96));
    }

    #[test]
    fn audio_without_artwork_has_no_thumbnail() {
        let (service, _dir) = service(Arc::new(FixedFrameExtractor::returning(vec![1, 2, 3])));
        let source = source_for(&fixture("music/track.mp3"));
        assert!(
            service
                .get_thumbnail(&source, 1280, &CancellationToken::new())
                .is_none()
        );
    }

    #[test]
    fn video_uses_the_extracted_frame_when_there_is_no_artwork() {
        // A real 32x24 JPEG, so `fit_image` can decode and report dimensions.
        let frame = jpeg_bytes(32, 24);
        let extractor = Arc::new(FixedFrameExtractor::returning(frame));
        let (service, _dir) = service(extractor.clone());
        let source = source_for(&fixture("video/clip.mp4"));

        let thumbnail = service
            .get_thumbnail(&source, 1280, &CancellationToken::new())
            .expect("frame extractor answers");
        assert_eq!((thumbnail.width, thumbnail.height), (32, 24));
        assert_eq!(extractor.calls(), vec![(fixture("video/clip.mp4"), 1280)]);
    }

    #[test]
    fn video_without_a_frame_has_no_thumbnail() {
        let (service, _dir) = service(Arc::new(FixedFrameExtractor::returning_none()));
        let source = source_for(&fixture("video/clip.mp4"));
        assert!(
            service
                .get_thumbnail(&source, 1280, &CancellationToken::new())
                .is_none()
        );
    }

    #[test]
    fn image_files_are_their_own_thumbnail() {
        let (service, _dir) = service(Arc::new(FixedFrameExtractor::returning_none()));
        let source = source_for(&fixture("music/cover.png"));
        let thumbnail = service
            .get_thumbnail(&source, 1280, &CancellationToken::new())
            .expect("cover.png is an image");
        assert_eq!((thumbnail.width, thumbnail.height), (96, 96));
        assert_eq!(thumbnail.data, fixture_bytes("music/cover.png"));
    }

    #[test]
    fn zero_size_means_the_default() {
        let (service, _dir) = service(Arc::new(FixedFrameExtractor::returning_none()));
        let source = source_for(&fixture("music/art.flac"));
        let thumbnail = service
            .get_thumbnail(&source, 0, &CancellationToken::new())
            .expect("art.flac carries a cover");
        assert_eq!((thumbnail.width, thumbnail.height), (96, 96));
    }

    #[test]
    fn the_cache_avoids_a_second_extraction() {
        let dir = TempDir::new("thumbnail-cache");
        let extractor = Arc::new(FixedFrameExtractor::returning(jpeg_bytes(32, 24)));
        let (service, _dir) = service(extractor.clone());
        let cache = Arc::new(ThumbnailCache::new(dir.join("Thumbnails")));
        let service = service.with_cache(cache);

        let source = source_for(&fixture("video/clip.mp4"));
        let token = CancellationToken::new();
        let first = service
            .get_thumbnail(&source, 256, &token)
            .expect("first call extracts");
        let second = service
            .get_thumbnail(&source, 256, &token)
            .expect("second call hits the cache");

        assert_eq!(first.data, second.data);
        assert_eq!(extractor.calls().len(), 1, "the frame is extracted once");
    }

    #[test]
    fn a_corrupt_file_does_not_panic() {
        let (service, _dir) = service(Arc::new(FixedFrameExtractor::returning_none()));
        for name in ["broken/not-media.mp4", "broken/truncated.mp4", "broken/empty.mkv"] {
            let source = source_for(&fixture(name));
            assert!(
                service
                    .get_thumbnail(&source, 1280, &CancellationToken::new())
                    .is_none(),
                "{name}"
            );
        }
    }

    fn jpeg_bytes(width: u32, height: u32) -> Vec<u8> {
        let image = image::DynamicImage::new_rgb8(width, height);
        let mut bytes = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Jpeg)
            .unwrap();
        bytes
    }
}
