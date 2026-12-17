//! Playlist collage thumbnails (`PlaylistThumbnailService`, P2-B4).
//!
//! A playlist has no artwork of its own, so upstream builds one: it scans the playlist's first
//! [`MAX_SCAN_COUNT`] items, takes the first
//! [`MAX_ARTWORK_COUNT`] distinct artworks, and composites them into a
//! 400×400 JPEG cached as `<cache>/PlaylistThumbnails/<id>.jpg`.
//!
//! | Upstream | Port |
//! |---|---|
//! | `PlaylistThumbnailService` (519 lines) | [`FilePlaylistThumbnailService`] |
//! | `GetCollageLayout` | [`collage_layout`] |
//! | `CompositeCollagePixels` | [`composite_collage`] |
//! | `DecodeSlotPixelsAsync` (WIC, UniformToFill) | [`decode_slot`] (`image`, UniformToFill) |
//! | `EncodeJpegAsync` (quality 0.85) | [`encode_jpeg`] |
//! | `WriteThumbnailAtomicallyAsync` | `FilePlaylistThumbnailService::write_atomically` |
//!
//! # Geometry, verified against the source
//!
//! With `half = 400 / 2 = 200` and `remainder = 400 - 200 = 200`:
//!
//! | Artworks | Slots `(x, y, width, height)` |
//! |---|---|
//! | 1 | `(0,0,400,400)` — full bleed |
//! | 2 | `(0,0,200,400)`, `(200,0,200,400)` — two vertical halves |
//! | 3 | `(0,0,200,400)` tall left half, `(200,0,200,200)`, `(200,200,200,200)` right squares |
//! | 4 | `(0,0,200,200)`, `(200,0,200,200)`, `(0,200,200,200)`, `(200,200,200,200)` — quadrants |
//!
//! The `remainder` exists because the upstream code is written for an odd canvas size too; at 400 both halves are
//! 200. The port keeps the split arithmetic so the geometry stays identical if the size ever changes.
//!
//! # Filling a slot
//!
//! Each artwork is scaled to **cover** its slot (`UniformToFill`): `scale = max(slot_w / w, slot_h / h)`, then the
//! overflow is cropped from the centre. A 600×200 image in a 400×400 slot therefore scales by 2 and keeps the middle
//! 400×400 of the 1200×400 result, which is what makes the four-panel collage look intentional rather than
//! letterboxed.
//!
//! # Cache behaviour
//!
//! - Read: a missing, unreadable or empty file is a miss.
//! - Write: a temp file in the same directory, then a rename — a reader never sees a half-written collage.
//! - Self-heal: an empty item list, no readable artwork, or a cancelled token **deletes** the cached collage. A
//!   playlist that lost its artwork must stop showing the old picture.
//! - Name: the id's last path component, so an id containing a separator cannot escape the cache directory.
//!
//! # Deviation: decoding
//!
//! Upstream hands a `BitmapDecoder` from WIC to `GetPixelDataAsync` and asks for Fant interpolation. The port decodes
//! with the `image` crate and resizes with [`FilterType::Triangle`], the closest available kernel to Fant; a JPEG at
//! 400×400 hides the difference. The decode result is RGBA8, and the compositor writes it into an RGB buffer (alpha
//! is ignored, as `BitmapAlphaMode.Ignore` does).

use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{DynamicImage, RgbImage};
use screenbox_core::helpers::CancellationToken;
use screenbox_core::models::PlaylistThumbnailItem;
use screenbox_core::services::{
    COLLAGE_JPEG_QUALITY, COLLAGE_SIZE, MAX_ARTWORK_COUNT, MAX_SCAN_COUNT, MediaThumbnailService,
    PlaylistThumbnailService,
};

/// One rectangle of the collage canvas (`CollageSlot`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollageSlot {
    /// Left edge in pixels.
    pub x: u32,
    /// Top edge in pixels.
    pub y: u32,
    /// Slot width in pixels.
    pub width: u32,
    /// Slot height in pixels.
    pub height: u32,
}

/// The collage slots for `artwork_count` artworks on a `canvas_size`-square canvas (`GetCollageLayout`).
///
/// Returns an empty slice for a zero count or a zero canvas, as upstream does. Counts above four get the four-slot
/// layout, which is upstream's `_` arm — the caller never passes more than
/// [`MAX_ARTWORK_COUNT`].
#[must_use]
pub fn collage_layout(artwork_count: usize, canvas_size: u32) -> Vec<CollageSlot> {
    if artwork_count == 0 || canvas_size == 0 {
        return Vec::new();
    }
    let half = canvas_size / 2;
    let remainder = canvas_size - half;
    match artwork_count {
        1 => vec![CollageSlot {
            x: 0,
            y: 0,
            width: canvas_size,
            height: canvas_size,
        }],
        2 => vec![
            CollageSlot {
                x: 0,
                y: 0,
                width: half,
                height: canvas_size,
            },
            CollageSlot {
                x: half,
                y: 0,
                width: remainder,
                height: canvas_size,
            },
        ],
        3 => vec![
            CollageSlot {
                x: 0,
                y: 0,
                width: half,
                height: canvas_size,
            },
            CollageSlot {
                x: half,
                y: 0,
                width: remainder,
                height: half,
            },
            CollageSlot {
                x: half,
                y: half,
                width: remainder,
                height: remainder,
            },
        ],
        _ => vec![
            CollageSlot {
                x: 0,
                y: 0,
                width: half,
                height: half,
            },
            CollageSlot {
                x: half,
                y: 0,
                width: remainder,
                height: half,
            },
            CollageSlot {
                x: 0,
                y: half,
                width: half,
                height: remainder,
            },
            CollageSlot {
                x: half,
                y: half,
                width: remainder,
                height: remainder,
            },
        ],
    }
}

/// Decodes `data` and fits it to a `slot_width`×`slot_height` block with UniformToFill semantics
/// (`DecodeSlotPixelsAsync`).
///
/// Returns the pixels as an RGB image of exactly the slot size, or `None` for bytes that are not a decodable image,
/// a zero-sized image or a zero-sized slot.
#[must_use]
pub fn decode_slot(data: &[u8], slot_width: u32, slot_height: u32) -> Option<RgbImage> {
    if slot_width == 0 || slot_height == 0 {
        return None;
    }
    let image = image::load_from_memory(data).ok()?;
    fit_to_slot(&image, slot_width, slot_height)
}

/// Scales `image` to cover `slot_width`×`slot_height` and crops the overflow from the centre.
///
/// The scaled size is rounded like upstream (`Math.Round(pixel * scale)`) and clamped to at least the slot, so
/// floating-point error can never leave a one-pixel gap.
#[must_use]
pub fn fit_to_slot(image: &DynamicImage, slot_width: u32, slot_height: u32) -> Option<RgbImage> {
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 || slot_width == 0 || slot_height == 0 {
        return None;
    }
    let scale = f64::max(
        f64::from(slot_width) / f64::from(width),
        f64::from(slot_height) / f64::from(height),
    );
    let scaled_width = u32::max(slot_width, (f64::from(width) * scale).round() as u32);
    let scaled_height = u32::max(slot_height, (f64::from(height) * scale).round() as u32);
    let scaled = image.resize_exact(scaled_width, scaled_height, FilterType::Triangle);
    let offset_x = (scaled_width - slot_width) / 2;
    let offset_y = (scaled_height - slot_height) / 2;
    Some(
        scaled
            .crop_imm(offset_x, offset_y, slot_width, slot_height)
            .to_rgb8(),
    )
}

/// Composites `cells` onto a `canvas_size`-square RGB canvas (`CompositeCollagePixels`).
///
/// `cells` are `(slot, pixels)` pairs whose pixel buffers are exactly `slot.width`×`slot.height`. A cell that does
/// not match its slot is skipped rather than panicking; upstream's buffers always match because the decoder produced
/// them for that slot.
#[must_use]
pub fn composite_collage(canvas_size: u32, cells: &[(CollageSlot, RgbImage)]) -> RgbImage {
    let mut canvas = RgbImage::new(canvas_size, canvas_size);
    for (slot, pixels) in cells {
        if pixels.width() != slot.width || pixels.height() != slot.height {
            continue;
        }
        // A slot that falls outside the canvas cannot happen with `collage_layout`; clamp defensively so a hand-built
        // cell list cannot panic.
        let Some(end_x) = slot.x.checked_add(slot.width) else {
            continue;
        };
        let Some(end_y) = slot.y.checked_add(slot.height) else {
            continue;
        };
        if end_x > canvas_size || end_y > canvas_size {
            continue;
        }
        image::imageops::replace(&mut canvas, pixels, i64::from(slot.x), i64::from(slot.y));
    }
    canvas
}

/// Encodes `canvas` as JPEG at [`COLLAGE_JPEG_QUALITY`]
/// (`EncodeJpegAsync`).
#[must_use]
pub fn encode_jpeg(canvas: &RgbImage) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, COLLAGE_JPEG_QUALITY);
    encoder.encode_image(canvas).ok()?;
    Some(bytes)
}

/// The Linux [`PlaylistThumbnailService`].
///
/// Construct with [`FilePlaylistThumbnailService::new`] (production cache directory from
/// [`XdgDirs::playlist_thumbnails`](crate::files::XdgDirs::playlist_thumbnails)) or
/// [`FilePlaylistThumbnailService::with_cache_folder`] (tests, an explicit directory).
pub struct FilePlaylistThumbnailService {
    thumbnails: std::sync::Arc<dyn MediaThumbnailService>,
    cache_folder: PathBuf,
}

impl std::fmt::Debug for FilePlaylistThumbnailService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FilePlaylistThumbnailService")
            .field("cache_folder", &self.cache_folder)
            .finish_non_exhaustive()
    }
}

impl FilePlaylistThumbnailService {
    /// Creates the service over `thumbnails`, caching into `cache_folder`.
    #[must_use]
    pub fn with_cache_folder(
        thumbnails: std::sync::Arc<dyn MediaThumbnailService>,
        cache_folder: impl Into<PathBuf>,
    ) -> Self {
        Self {
            thumbnails,
            cache_folder: cache_folder.into(),
        }
    }

    /// Creates the service over `thumbnails`, caching into [`XdgDirs`](crate::files::XdgDirs)'s playlist folder.
    #[must_use]
    pub fn new(thumbnails: std::sync::Arc<dyn MediaThumbnailService>, dirs: &crate::files::XdgDirs) -> Self {
        Self::with_cache_folder(thumbnails, dirs.playlist_thumbnails())
    }

    /// The directory collages are cached in.
    #[must_use]
    pub fn cache_folder(&self) -> &Path {
        &self.cache_folder
    }

    /// The collage file for `playlist_id` (`GetThumbnailPath`).
    ///
    /// The id's last path component is used, so an id containing `/` or `\` cannot escape the cache directory. A
    /// blank id yields `None`.
    #[must_use]
    pub fn thumbnail_path(&self, playlist_id: &str) -> Option<PathBuf> {
        // Every upstream entry point rejects a blank id before it reaches `GetThumbnailPath`; checking the trimmed
        // id here reproduces that and keeps a whitespace-only name from becoming `   .jpg`.
        let playlist_id = playlist_id.trim();
        if playlist_id.is_empty() {
            return None;
        }
        let name = screenbox_core::media_source::path::file_name(playlist_id);
        if name.is_empty() {
            return None;
        }
        Some(self.cache_folder.join(format!("{name}.jpg")))
    }

    /// Writes `bytes` to `playlist_id`'s collage through a temp file and a rename (`WriteThumbnailAtomicallyAsync`).
    fn write_atomically(&self, playlist_id: &str, bytes: &[u8]) -> std::io::Result<()> {
        let Some(final_path) = self.thumbnail_path(playlist_id) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "blank playlist id",
            ));
        };
        std::fs::create_dir_all(&self.cache_folder)?;
        // A unique temp name: the pid plus a counter, since there is no GUID generator in scope and two builds of
        // the same playlist may race (the UI cancels superseded builds, but it does not serialize them).
        let temp_name = format!(
            "{}.{}.{}.tmp",
            screenbox_core::media_source::path::file_name(playlist_id),
            std::process::id(),
            next_temp_serial(),
        );
        let temp_path = self.cache_folder.join(temp_name);
        let result =
            std::fs::write(&temp_path, bytes).and_then(|()| std::fs::rename(&temp_path, &final_path));
        if result.is_err() {
            let _ = std::fs::remove_file(&temp_path);
        }
        result
    }

    /// Scans `items` for up to [`MAX_ARTWORK_COUNT`] distinct artworks
    /// (`CollectDistinctArtworksAsync`).
    ///
    /// Deduplication is by group key, else `loc:<location>`, case-insensitively; a key is only recorded once its
    /// artwork opened successfully, so an unreadable first track does not block the next track of the same album.
    /// Locations that failed are remembered so a repeated unreadable file is probed once.
    fn collect_artworks(
        &self,
        items: &[PlaylistThumbnailItem],
        cancellation_token: &CancellationToken,
    ) -> Vec<Vec<u8>> {
        use std::collections::HashSet;

        let scan_limit = items.len().min(MAX_SCAN_COUNT);
        let mut selected_keys: HashSet<String> = HashSet::new();
        let mut failed_locations: HashSet<String> = HashSet::new();
        let mut artworks: Vec<Vec<u8>> = Vec::with_capacity(MAX_ARTWORK_COUNT);

        for item in items.iter().take(scan_limit) {
            if cancellation_token.is_cancelled() {
                return Vec::new();
            }
            let dedupe_key = dedupe_key(item);
            if dedupe_key.as_ref().is_some_and(|key| selected_keys.contains(key)) {
                continue;
            }
            let location = item.source.location();
            let location = location.trim();
            if !location.is_empty() && failed_locations.contains(&location.to_ascii_lowercase()) {
                continue;
            }

            let Some(thumbnail) =
                self.thumbnails
                    .get_thumbnail(item.source.as_ref(), COLLAGE_SIZE, cancellation_token)
            else {
                if !location.is_empty() {
                    failed_locations.insert(location.to_ascii_lowercase());
                }
                continue;
            };

            if let Some(key) = dedupe_key {
                selected_keys.insert(key);
            }
            artworks.push(thumbnail.data);
            if artworks.len() == MAX_ARTWORK_COUNT {
                break;
            }
        }
        artworks
    }

    /// Decodes and composites `artworks` into a JPEG, re-laying out the survivors if a decode fails.
    fn build_collage(&self, artworks: &[Vec<u8>], cancellation_token: &CancellationToken) -> Option<Vec<u8>> {
        let layout = collage_layout(artworks.len(), COLLAGE_SIZE);
        let mut cells: Vec<(CollageSlot, RgbImage)> = Vec::with_capacity(layout.len());
        for (artwork, slot) in artworks.iter().zip(layout.iter()) {
            if cancellation_token.is_cancelled() {
                return None;
            }
            if let Some(pixels) = decode_slot(artwork, slot.width, slot.height) {
                cells.push((*slot, pixels));
            }
        }
        if cells.is_empty() {
            return None;
        }
        if cells.len() < layout.len() {
            // A decoder failed partway: re-lay out the survivors so no slot is left blank, as upstream does.
            let fallback_layout = collage_layout(cells.len(), COLLAGE_SIZE);
            let mut refitted: Vec<(CollageSlot, RgbImage)> = Vec::with_capacity(fallback_layout.len());
            let mut surviving = 0_usize;
            for artwork in artworks {
                let Some(slot) = fallback_layout.get(surviving) else {
                    break;
                };
                if cancellation_token.is_cancelled() {
                    return None;
                }
                if let Some(pixels) = decode_slot(artwork, slot.width, slot.height) {
                    refitted.push((*slot, pixels));
                    surviving += 1;
                }
            }
            if refitted.is_empty() {
                return None;
            }
            cells = refitted;
        }
        let canvas = composite_collage(COLLAGE_SIZE, &cells);
        encode_jpeg(&canvas)
    }
}

impl PlaylistThumbnailService for FilePlaylistThumbnailService {
    fn read_thumbnail(&self, playlist_id: &str) -> Option<Vec<u8>> {
        let path = self.thumbnail_path(playlist_id)?;
        let data = std::fs::read(path).ok()?;
        (!data.is_empty()).then_some(data)
    }

    fn build_and_cache_thumbnail(
        &self,
        playlist_id: &str,
        items: &[PlaylistThumbnailItem],
        cancellation_token: &CancellationToken,
    ) -> Option<Vec<u8>> {
        self.thumbnail_path(playlist_id)?;
        if items.is_empty() {
            self.delete_thumbnail(playlist_id);
            return None;
        }
        if cancellation_token.is_cancelled() {
            return None;
        }

        let artworks = self.collect_artworks(items, cancellation_token);
        if cancellation_token.is_cancelled() {
            return None;
        }
        if artworks.is_empty() {
            self.delete_thumbnail(playlist_id);
            return None;
        }
        let Some(bytes) = self.build_collage(&artworks, cancellation_token) else {
            self.delete_thumbnail(playlist_id);
            return None;
        };
        if cancellation_token.is_cancelled() {
            return None;
        }
        if self.write_atomically(playlist_id, &bytes).is_err() {
            // The collage is still usable in memory even when the cache is not writable (a full disk, a read-only
            // cache directory); upstream lets the exception escape, which the view model logs and ignores.
            tracing::warn!(playlist_id, "failed to cache playlist collage");
        }
        Some(bytes)
    }

    fn delete_thumbnail(&self, playlist_id: &str) {
        let Some(path) = self.thumbnail_path(playlist_id) else {
            return;
        };
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) => {}
            Err(error) => {
                tracing::warn!(?error, path = %path.display(), "failed to delete cached playlist collage");
            }
        }
    }
}

/// The dedupe key for an item (`GetArtworkDeduplicationKey`), lower-cased for case-insensitive comparison.
///
/// The group key wins; otherwise the location is prefixed with `loc:` so a group key that happens to look like a
/// path cannot collide with a location. An empty location yields `None` — upstream treats a blank location as "no
/// artwork" and never records it.
fn dedupe_key(item: &PlaylistThumbnailItem) -> Option<String> {
    if let Some(group_key) = item
        .group_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        return Some(group_key.to_ascii_lowercase());
    }
    let location = item.source.location().trim();
    (!location.is_empty()).then(|| format!("loc:{}", location.to_ascii_lowercase()))
}

/// A process-wide counter for temp file names, so two builds in one process never collide.
fn next_temp_serial() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    SERIAL.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn solid(width: u32, height: u32, color: [u8; 3]) -> RgbImage {
        RgbImage::from_pixel(width, height, Rgb(color))
    }

    #[test]
    fn the_layout_matches_the_upstream_geometry() {
        assert_eq!(
            collage_layout(1, 400),
            [CollageSlot {
                x: 0,
                y: 0,
                width: 400,
                height: 400
            }]
        );
        assert_eq!(
            collage_layout(2, 400),
            [
                CollageSlot {
                    x: 0,
                    y: 0,
                    width: 200,
                    height: 400
                },
                CollageSlot {
                    x: 200,
                    y: 0,
                    width: 200,
                    height: 400
                }
            ]
        );
        assert_eq!(
            collage_layout(3, 400),
            [
                CollageSlot {
                    x: 0,
                    y: 0,
                    width: 200,
                    height: 400
                },
                CollageSlot {
                    x: 200,
                    y: 0,
                    width: 200,
                    height: 200
                },
                CollageSlot {
                    x: 200,
                    y: 200,
                    width: 200,
                    height: 200
                }
            ]
        );
        assert_eq!(
            collage_layout(4, 400),
            [
                CollageSlot {
                    x: 0,
                    y: 0,
                    width: 200,
                    height: 200
                },
                CollageSlot {
                    x: 200,
                    y: 0,
                    width: 200,
                    height: 200
                },
                CollageSlot {
                    x: 0,
                    y: 200,
                    width: 200,
                    height: 200
                },
                CollageSlot {
                    x: 200,
                    y: 200,
                    width: 200,
                    height: 200
                }
            ]
        );
        // More than four gets the four-slot layout (upstream's `_` arm).
        assert_eq!(collage_layout(5, 400), collage_layout(4, 400));
        assert!(collage_layout(0, 400).is_empty());
        assert!(collage_layout(2, 0).is_empty());
        // An odd canvas keeps the remainder in the second half, like upstream's `canvasSize - half`.
        assert_eq!(collage_layout(2, 401)[1].width, 201);
    }

    #[test]
    fn a_wide_image_is_scaled_to_cover_and_cropped_from_the_centre() {
        // 600x200 in a 400x400 slot: scale 2 -> 1200x400, crop the middle 400 columns.
        let image = DynamicImage::ImageRgb8(solid(600, 200, [10, 20, 30]));
        let fitted = fit_to_slot(&image, 400, 400).expect("fits");
        assert_eq!((fitted.width(), fitted.height()), (400, 400));
        assert_eq!(fitted.get_pixel(0, 0), &Rgb([10, 20, 30]));
    }

    #[test]
    fn a_small_image_is_scaled_up_to_fill_the_slot() {
        let image = DynamicImage::ImageRgb8(solid(50, 50, [200, 0, 0]));
        let fitted = fit_to_slot(&image, 400, 400).expect("fits");
        assert_eq!((fitted.width(), fitted.height()), (400, 400));
    }

    #[test]
    fn an_image_with_an_odd_aspect_ratio_keeps_the_centre_band() {
        // 200x600 in a 400x200 slot: scale 2 -> 400x1200, keep the middle 200 rows. Colour the middle band only.
        let mut image = RgbImage::from_pixel(200, 600, Rgb([0, 0, 0]));
        for y in 250..350 {
            for x in 0..200 {
                image.put_pixel(x, y, Rgb([0, 255, 0]));
            }
        }
        let fitted = fit_to_slot(&DynamicImage::ImageRgb8(image), 400, 200).expect("fits");
        assert_eq!((fitted.width(), fitted.height()), (400, 200));
        // The middle band maps to rows 100..300 of the 1200-row scaled image, i.e. rows 0..200 of the crop.
        assert_eq!(fitted.get_pixel(200, 100), &Rgb([0, 255, 0]));
    }

    #[test]
    fn zero_sizes_never_produce_pixels() {
        let image = DynamicImage::ImageRgb8(solid(10, 10, [1, 2, 3]));
        assert!(fit_to_slot(&image, 0, 10).is_none());
        assert!(fit_to_slot(&image, 10, 0).is_none());
        assert!(decode_slot(b"not an image", 10, 10).is_none());
        assert!(decode_slot(&[], 10, 10).is_none());
    }

    #[test]
    fn compositing_places_each_cell_at_its_slot() {
        let layout = collage_layout(4, 400);
        let cells = [
            (layout[0], solid(200, 200, [255, 0, 0])),
            (layout[1], solid(200, 200, [0, 255, 0])),
            (layout[2], solid(200, 200, [0, 0, 255])),
            (layout[3], solid(200, 200, [255, 255, 0])),
        ];
        let canvas = composite_collage(400, &cells);
        assert_eq!(canvas.get_pixel(100, 100), &Rgb([255, 0, 0]));
        assert_eq!(canvas.get_pixel(300, 100), &Rgb([0, 255, 0]));
        assert_eq!(canvas.get_pixel(100, 300), &Rgb([0, 0, 255]));
        assert_eq!(canvas.get_pixel(300, 300), &Rgb([255, 255, 0]));
    }

    #[test]
    fn mismatched_or_out_of_bounds_cells_are_skipped() {
        let canvas = composite_collage(
            400,
            &[
                // Wrong size for its slot.
                (
                    CollageSlot {
                        x: 0,
                        y: 0,
                        width: 200,
                        height: 200,
                    },
                    solid(100, 100, [255, 0, 0]),
                ),
                // Slot extends past the canvas.
                (
                    CollageSlot {
                        x: 300,
                        y: 300,
                        width: 200,
                        height: 200,
                    },
                    solid(200, 200, [0, 255, 0]),
                ),
            ],
        );
        assert_eq!(canvas.get_pixel(0, 0), &Rgb([0, 0, 0]));
    }

    #[test]
    fn a_jpeg_can_be_decoded_back_to_the_canvas_size() {
        let canvas = solid(400, 400, [220, 40, 40]);
        let bytes = encode_jpeg(&canvas).expect("encodes");
        assert_eq!(&bytes[..2], &[0xFF, 0xD8], "JPEG SOI marker");
        let decoded = decode_slot(&bytes, 400, 400).expect("decodes");
        let pixel = decoded.get_pixel(200, 200);
        assert!((i16::from(pixel[0]) - 220).abs() <= 15);
        assert!((i16::from(pixel[1]) - 40).abs() <= 15);
        assert!((i16::from(pixel[2]) - 40).abs() <= 15);
    }
}
