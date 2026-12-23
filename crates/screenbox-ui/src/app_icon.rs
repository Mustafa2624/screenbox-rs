//! The Screenbox app logo from upstream `Assets/Square44x44Logo.targetsize-*_altform-unplated.png`
//! (embedded verbatim at 16/32/48/256 px).
//!
//! Upstream's titlebar shows the unplated 16 pt icon (the blue rounded square with the white play
//! triangle fills the 16×16 box; `Square44x44Logo.png` resolves to the unplated target-size asset on
//! Windows). The same image is used in light and dark themes. A DPI-appropriate embedded size is
//! picked for the titlebar texture and the 256 px image is used for the winit window icon.

use std::sync::OnceLock;

use egui::{Color32, ColorImage, Context, Id, Rect, TextureHandle, TextureId, TextureOptions};

const PNG_16: &[u8] = include_bytes!("../assets/Square44x44Logo-16.png");
const PNG_32: &[u8] = include_bytes!("../assets/Square44x44Logo-32.png");
const PNG_48: &[u8] = include_bytes!("../assets/Square44x44Logo-48.png");
const PNG_256: &[u8] = include_bytes!("../assets/Square44x44Logo-256.png");

/// Edge length of the window icon asset in pixels.
pub const WINDOW_ICON_SIZE: u32 = 256;

fn decode(png: &[u8], size: u32) -> Vec<u8> {
    image::load_from_memory(png)
        .map(|image| {
            let image = if image.width() == size && image.height() == size {
                image.to_rgba8()
            } else {
                image
                    .resize_exact(size, size, image::imageops::FilterType::Lanczos3)
                    .to_rgba8()
            };
            let raw = image.into_raw();
            if raw.len() == (size * size * 4) as usize {
                raw
            } else {
                vec![0u8; (size * size * 4) as usize]
            }
        })
        .unwrap_or_else(|_| vec![0u8; (size * size * 4) as usize])
}

/// The 256×256 RGBA pixels for the winit window icon.
#[must_use]
pub fn window_icon_rgba() -> &'static [u8] {
    static RGBA: OnceLock<Vec<u8>> = OnceLock::new();
    RGBA.get_or_init(|| decode(PNG_256, WINDOW_ICON_SIZE))
}

/// The embedded asset edge chosen for the titlebar at `pixels_per_point`.
fn asset_for(pixels_per_point: f32) -> (u32, &'static [u8], &'static OnceLock<Vec<u8>>) {
    static RGBA_16: OnceLock<Vec<u8>> = OnceLock::new();
    static RGBA_32: OnceLock<Vec<u8>> = OnceLock::new();
    static RGBA_48: OnceLock<Vec<u8>> = OnceLock::new();
    if pixels_per_point > 2.25 {
        (48, PNG_48, &RGBA_48)
    } else if pixels_per_point > 1.25 {
        (32, PNG_32, &RGBA_32)
    } else {
        (16, PNG_16, &RGBA_16)
    }
}

/// The egui texture for the app logo at the context's current DPI, loaded once per size.
pub fn texture_id(ctx: &Context) -> TextureId {
    let ppp = ctx.pixels_per_point();
    let key = Id::unique("screenbox.app_icon");
    let (size, png, cell) = asset_for(ppp);
    if let Some(handle) = ctx.data(|data| data.get_temp::<TextureHandle>(key.with(size))) {
        return handle.id();
    }
    let rgba = cell.get_or_init(|| decode(png, size));
    let image = ColorImage::from_rgba_unmultiplied([size as usize, size as usize], rgba);
    let handle: TextureHandle = ctx.load_texture(
        format!("screenbox.app-icon-{size}"),
        image,
        TextureOptions::LINEAR,
    );
    let id = handle.id();
    ctx.data_mut(|data| data.insert_temp(key.with(size), handle));
    id
}

/// Paints the app logo inside `rect`.
pub fn paint(painter: &egui::Painter, ctx: &Context, rect: Rect) {
    let id = texture_id(ctx);
    painter.image(
        id,
        rect,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_icon_is_256_rgba_and_non_empty() {
        let rgba = window_icon_rgba();
        assert_eq!(rgba.len(), (WINDOW_ICON_SIZE * WINDOW_ICON_SIZE * 4) as usize);
        assert!(
            rgba.as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] > 0 && (pixel[0] > 0 || pixel[1] > 0 || pixel[2] > 0))
        );
        assert!(!rgba.as_chunks::<4>().0.iter().all(|p| *p == [0, 0, 0, 0]));
    }

    #[test]
    fn titlebar_asset_selects_dpi_variant_for_each_embedded_png() {
        assert_eq!(asset_for(1.0).0, 16);
        assert_eq!(asset_for(1.5).0, 32);
        assert_eq!(asset_for(2.0).0, 32);
        assert_eq!(asset_for(2.5).0, 48);
        for (size, png) in [(16, PNG_16), (32, PNG_32), (48, PNG_48)] {
            let decoded = decode(png, size);
            assert_eq!(decoded.len(), (size * size * 4) as usize);
            assert!(decoded.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
        }
    }

    #[test]
    fn texture_uses_the_same_asset_in_light_and_dark_themes() {
        let ctx = Context::default();
        ctx.set_pixels_per_point(1.0);
        let light = texture_id(&ctx);
        ctx.set_visuals(egui::Visuals::dark());
        let dark = texture_id(&ctx);
        assert_eq!(light, dark);
    }
}
