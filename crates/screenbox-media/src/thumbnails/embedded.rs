//! Embedded album art, read with `lofty` (T2.3.3, artwork half).
//!
//! Upstream got embedded art from WinRT's `ThumbnailMode.SingleItem`, exactly like every other thumbnail. The port
//! reads the picture frames straight out of the tag with `lofty`, which is where the shell handler read them too.
//!
//! # Choosing a picture
//!
//! A tag can carry several pictures (front, back, artist, ...). `SingleItem` returns the first one the provider
//! considers cover art, so the port prefers [`PictureType::CoverFront`], then [`PictureType::Other`] (the type
//! FLAC and MP4 encode "the cover" as, since those formats have no front-cover flag `lofty` maps onto a variant),
//! then whatever picture comes first. Within a kind, the first in tag order wins.
//!
//! # Resolution
//!
//! `lofty` is asked for *tags with cover art* and *no properties*: the probe only wants the image. The bytes are
//! then decoded, fitted (never enlarged) and re-encoded by [`fit_image`], which is shared with video frames and
//! plain image files.
//!
//! # Failure is not an error
//!
//! A file with no picture, a picture in an undecodable format (anything other than JPEG or PNG), or a malformed
//! image yields `None`, and the caller falls through to the next thumbnail source.

use std::path::Path;

use image::DynamicImage;
use lofty::config::ParseOptions;
use lofty::file::TaggedFileExt;
use lofty::picture::{Picture, PictureType};
use lofty::probe::Probe;

/// The encoded thumbnail size limit used when the caller passes `0`.
pub use screenbox_core::services::DEFAULT_THUMBNAIL_SIZE;

/// Reads the best embedded picture of `path`.
///
/// Returns the raw picture bytes and the declared MIME type (when the tag carries one). Decoding is the caller's
/// step so a corrupt picture costs nothing beyond the read.
#[must_use]
pub fn read_embedded_picture(path: &Path) -> Option<EmbeddedPicture> {
    let options = ParseOptions::new()
        .read_properties(false)
        .read_tags(true)
        .read_cover_art(true);
    let tagged = Probe::open(path).ok()?.options(options).read().ok()?;
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
    let picture = select_picture(tag.pictures())?;
    Some(EmbeddedPicture {
        data: picture.data().to_vec(),
        mime_type: picture.mime_type().map(|mime| format!("{mime:?}")),
        description: picture.description().map(ToString::to_string),
    })
}

/// A picture frame copied out of a tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbeddedPicture {
    /// The encoded image bytes as stored in the tag.
    pub data: Vec<u8>,
    /// The declared image format name (e.g. `"Jpeg"`), when the tag has one.
    pub mime_type: Option<String>,
    /// The tag's description, e.g. `"Album cover"`.
    pub description: Option<String>,
}

/// Builds an embedded thumbnail for `path`, fitted within `requested_size`.
#[must_use]
pub fn embedded_thumbnail(path: &Path, requested_size: u32) -> Option<screenbox_core::services::Thumbnail> {
    let picture = read_embedded_picture(path)?;
    fit_image(&picture.data, requested_size)
}

/// Picks the cover picture out of `pictures`: front cover, then unspecified, then the first one.
///
/// `lofty` maps a tag's explicit front-cover flag to [`PictureType::CoverFront`] and leaves the other types as
/// written; FLAC's `METADATA_BLOCK_PICTURE` with type 3 and MP4's `covr` atom both arrive as [`PictureType::Other`]
/// or `CoverFront` depending on the writer, so those two kinds come first.
#[must_use]
pub fn select_picture(pictures: &[Picture]) -> Option<&Picture> {
    if pictures.is_empty() {
        return None;
    }
    let by_kind = |kind: PictureType| pictures.iter().find(|picture| picture.pic_type() == kind);
    by_kind(PictureType::CoverFront)
        .or_else(|| by_kind(PictureType::Other))
        .or_else(|| pictures.first())
}

/// Fits the encoded image `data` within `requested_size` on its longest edge, never enlarging it.
///
/// Returns the decoded pixel size and encoded result: the original bytes untouched when the image already fits
/// (so album art is not re-encoded for no reason), otherwise a downscaled copy. PNG (with alpha) stays PNG; other
/// images become JPEG at quality 85, the same quality the playlist collages use.
#[must_use]
pub fn fit_image(data: &[u8], requested_size: u32) -> Option<screenbox_core::services::Thumbnail> {
    use screenbox_core::services::{Thumbnail, ThumbnailFormat};

    let requested_size = if requested_size == 0 {
        DEFAULT_THUMBNAIL_SIZE
    } else {
        requested_size
    };
    let source_format = image::guess_format(data).ok()?;
    let image = image::load_from_memory_with_format(data, source_format).ok()?;
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return None;
    }

    let longest = width.max(height);
    let format = match source_format {
        image::ImageFormat::Png => ThumbnailFormat::Png,
        image::ImageFormat::Jpeg => ThumbnailFormat::Jpeg,
        _ => ThumbnailFormat::Jpeg,
    };

    if longest <= requested_size
        && matches!(source_format, image::ImageFormat::Png | image::ImageFormat::Jpeg)
    {
        return Some(Thumbnail::new(data.to_vec(), format, width, height));
    }

    let fitted = if longest <= requested_size {
        image
    } else {
        // `resize` preserves aspect ratio and fits inside the box; the longest edge lands on `requested_size`.
        image.resize(
            requested_size,
            requested_size,
            image::imageops::FilterType::Lanczos3,
        )
    };
    let (fitted_width, fitted_height) = (fitted.width(), fitted.height());
    let (data, format) = encode(&fitted)?;
    Some(Thumbnail::new(data, format, fitted_width, fitted_height))
}

/// Encodes `image` as PNG when it has transparency, otherwise JPEG.
fn encode(image: &DynamicImage) -> Option<(Vec<u8>, screenbox_core::services::ThumbnailFormat)> {
    use screenbox_core::services::ThumbnailFormat;
    use std::io::Cursor;

    let mut bytes = Vec::new();
    if image.color().has_alpha() {
        let mut cursor = Cursor::new(&mut bytes);
        image.write_to(&mut cursor, image::ImageFormat::Png).ok()?;
        Some((bytes, ThumbnailFormat::Png))
    } else {
        let mut cursor = Cursor::new(&mut bytes);
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, 85);
        encoder.encode_image(image).ok()?;
        Some((bytes, ThumbnailFormat::Jpeg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::fixture;

    #[test]
    fn embedded_art_is_read_from_every_container_that_carries_it() {
        for name in ["music/art.mp3", "music/art.flac", "music/art.m4a"] {
            let picture = read_embedded_picture(&fixture(name))
                .unwrap_or_else(|| panic!("{name} should carry a picture"));
            assert!(
                picture.data.starts_with(&[0x89, b'P', b'N', b'G']),
                "{name}: fixture cover is a PNG"
            );
        }
    }

    #[test]
    fn files_without_art_return_none() {
        assert!(read_embedded_picture(&fixture("music/track.mp3")).is_none());
        assert!(read_embedded_picture(&fixture("video/clip.mp4")).is_none());
        assert!(read_embedded_picture(&fixture("broken/not-media.mp4")).is_none());
    }

    #[test]
    fn small_images_are_returned_untouched() {
        let data = crate::test_support::fixture_bytes("music/cover.png");
        let thumbnail = fit_image(&data, 1280).expect("cover decodes");
        assert_eq!(thumbnail.data, data);
        assert_eq!(thumbnail.format, screenbox_core::services::ThumbnailFormat::Png);
        assert_eq!((thumbnail.width, thumbnail.height), (96, 96));
    }

    #[test]
    fn oversized_images_are_downscaled_preserving_aspect_ratio() {
        let image = DynamicImage::new_rgb8(400, 200);
        let mut source = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut source), image::ImageFormat::Png)
            .unwrap();

        let thumbnail = fit_image(&source, 100).expect("png decodes");
        assert_eq!(thumbnail.format, screenbox_core::services::ThumbnailFormat::Jpeg);
        assert_eq!((thumbnail.width, thumbnail.height), (100, 50));
        let decoded = image::load_from_memory(&thumbnail.data).expect("jpeg decodes");
        assert_eq!((decoded.width(), decoded.height()), (100, 50));
    }

    #[test]
    fn transparent_images_stay_png() {
        let mut rgba = DynamicImage::new_rgba8(40, 20).to_rgba8();
        rgba.get_pixel_mut(0, 0).0 = [255, 0, 0, 0];
        let image = DynamicImage::ImageRgba8(rgba);
        let mut source = Vec::new();
        image
            .write_to(&mut std::io::Cursor::new(&mut source), image::ImageFormat::Png)
            .unwrap();

        let thumbnail = fit_image(&source, 10).expect("png decodes");
        assert_eq!(thumbnail.format, screenbox_core::services::ThumbnailFormat::Png);
        assert_eq!((thumbnail.width, thumbnail.height), (10, 5));
    }

    #[test]
    fn garbage_bytes_are_not_an_image() {
        assert!(fit_image(b"not an image", 100).is_none());
        assert!(fit_image(&[], 100).is_none());
    }

    #[test]
    fn zero_size_means_the_default() {
        let data = crate::test_support::fixture_bytes("music/cover.png");
        let thumbnail = fit_image(&data, 0).expect("cover decodes");
        assert_eq!((thumbnail.width, thumbnail.height), (96, 96));
    }

    #[test]
    fn cover_front_wins_over_other_pictures() {
        use lofty::picture::{MimeType, Picture};

        let other = Picture::unchecked(vec![1, 2, 3])
            .pic_type(PictureType::Other)
            .build();
        let front = Picture::unchecked(vec![4, 5, 6])
            .pic_type(PictureType::CoverFront)
            .mime_type(MimeType::Png)
            .build();
        assert_eq!(
            select_picture(&[other.clone(), front.clone()]).map(|p| p.data().to_vec()),
            Some(vec![4, 5, 6])
        );
        // Only `Other` pictures: the first one is the cover (MP4 `covr`).
        assert_eq!(
            select_picture(std::slice::from_ref(&other)).map(|p| p.data().to_vec()),
            Some(vec![1, 2, 3])
        );
        let back = Picture::unchecked(vec![7])
            .pic_type(PictureType::CoverBack)
            .build();
        assert_eq!(
            select_picture(std::slice::from_ref(&back)).map(|p| p.data().to_vec()),
            Some(vec![7])
        );
        assert!(select_picture(&[]).is_none());
    }
}
