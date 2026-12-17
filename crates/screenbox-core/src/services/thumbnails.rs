//! The thumbnail contract implemented by `screenbox-media` (P2-B3).
//!
//! Upstream's `IMediaThumbnailService` has exactly one method — `GetThumbnailStreamAsync(source, requestedSize,
//! cancellationToken)` — because the OS thumbnail provider hides where the image came from: embedded album art for
//! an audio file, a decoded frame for a video, the file itself for an image. The port keeps the single method and
//! the same resolution order, but returns **encoded image bytes** instead of a WinRT `IRandomAccessStream`.
//!
//! # Why bytes, not a decoded image
//!
//! `BitmapImage` in the UI decodes on its own thread and can drop the source stream immediately; the port's UI
//! (egui/wgpu, P7) uploads a texture and also wants to release the bytes. Decoding here would mean two decodes (one
//! to resize, one to upload) or a domain type that leaks an imaging library into `screenbox-core`. So the service
//! hands back a [`Thumbnail`]: the bytes, the format they are in, and the pixel size, which is everything a texture
//! upload needs and nothing more.
//!
//! # Size semantics
//!
//! Upstream asks for `ThumbnailMode.SingleItem` with `ThumbnailOptions.UseCurrentScale`: the result is scaled down
//! to fit `requestedSize` **on its longest edge** but never scaled up, and the original aspect ratio is preserved.
//! That is what [`MediaThumbnailService::get_thumbnail`] implements; an image already smaller than the request is
//! returned byte-for-byte rather than re-encoded, which keeps album art crisp and avoids a pointless decode.
//!
//! # Cancellation and failure
//!
//! `None` for a non-file source, a cancelled token, an unresolvable file, or a file that has no artwork and no
//! extractable frame. Upstream also returns `null` for a thumbnail that is not an image (an icon, a document
//! preview), which cannot happen here because only image bytes are ever produced.

use crate::helpers::CancellationToken;
use crate::media_source::MediaSource;

/// The default thumbnail dimension in pixels (upstream's `requestedSize = 1280`).
///
/// The list views pass their own size; the player/properties paths take the default, which is large enough for a
/// full-window artwork background.
pub const DEFAULT_THUMBNAIL_SIZE: u32 = 1280;

/// The encoding of a [`Thumbnail`]'s bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThumbnailFormat {
    /// PNG, used when the artwork has an alpha channel that JPEG would destroy.
    Png,
    /// JPEG, the format both album art and extracted video frames normally arrive in.
    Jpeg,
}

impl ThumbnailFormat {
    /// The IANA media type, for a decoder that wants to pick by MIME type.
    #[must_use]
    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }

    /// The file extension including the dot, for a cache file name.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => ".png",
            Self::Jpeg => ".jpg",
        }
    }
}

/// An encoded thumbnail image and the facts a texture upload needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thumbnail {
    /// The encoded image bytes.
    pub data: Vec<u8>,
    /// How [`Self::data`] is encoded.
    pub format: ThumbnailFormat,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl Thumbnail {
    /// Creates a thumbnail value.
    #[must_use]
    pub fn new(data: Vec<u8>, format: ThumbnailFormat, width: u32, height: u32) -> Self {
        Self {
            data,
            format,
            width,
            height,
        }
    }

    /// The byte length of the encoded image.
    #[must_use]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// True when the image has no bytes (only constructible by hand; the service never returns one).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

/// Extracts thumbnail images from a media source (`IMediaThumbnailService`).
///
/// The Linux implementation is `MediaThumbnailService` in `screenbox-media`: embedded artwork first, then a video
/// frame for video files. It is stateless, like upstream — the UI decides whether to keep a decoded thumbnail.
pub trait MediaThumbnailService: Send + Sync + 'static {
    /// Returns a thumbnail for `source` fitted inside `requested_size` (`GetThumbnailStreamAsync`).
    ///
    /// `requested_size` is the longest-edge limit in pixels; `0` is treated as
    /// [`DEFAULT_THUMBNAIL_SIZE`] because a zero-size request cannot produce a usable image.
    fn get_thumbnail(
        &self,
        source: &dyn MediaSource,
        requested_size: u32,
        cancellation_token: &CancellationToken,
    ) -> Option<Thumbnail>;

    /// [`Self::get_thumbnail`] at the upstream default size.
    fn get_default_thumbnail(
        &self,
        source: &dyn MediaSource,
        cancellation_token: &CancellationToken,
    ) -> Option<Thumbnail> {
        self.get_thumbnail(source, DEFAULT_THUMBNAIL_SIZE, cancellation_token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_report_the_mime_type_and_extension_a_decoder_needs() {
        assert_eq!(ThumbnailFormat::Png.mime_type(), "image/png");
        assert_eq!(ThumbnailFormat::Png.extension(), ".png");
        assert_eq!(ThumbnailFormat::Jpeg.mime_type(), "image/jpeg");
        assert_eq!(ThumbnailFormat::Jpeg.extension(), ".jpg");
    }

    #[test]
    fn thumbnail_reports_its_length() {
        let thumbnail = Thumbnail::new(vec![0xFF, 0xD8], ThumbnailFormat::Jpeg, 4, 3);
        assert_eq!(thumbnail.len(), 2);
        assert!(!thumbnail.is_empty());
        assert_eq!((thumbnail.width, thumbnail.height), (4, 3));
        assert!(Thumbnail::new(Vec::new(), ThumbnailFormat::Png, 0, 0).is_empty());
    }
}
