//! Video surface widget and wgpu texture wrapper.
//!
//! This module is independent of playback: it takes a [`wgpu::TextureView`]/[`egui::TextureId`] plus the source
//! dimensions and lays the picture out in an egui rectangle. `screenbox-app` owns the bridge between libvlc's
//! video output and these textures.
//!
//! The layout rules are ported from upstream's `VideoView` (P4-B5):
//!
//! * [`compute_surface_extent`] mirrors `VideoView.UpdateSize`: logical size times composition scale, rounded and
//!   clamped to `1..=16384` (`MaxTextureDimension`); non-finite or non-positive inputs are rejected.
//! * [`surface_scale_matrix`] mirrors `VideoView.UpdateScale`: the inverse composition-scale transform, so the
//!   video is drawn in logical pixels while the swap chain is allocated in physical pixels.
//! * [`layout_video`] implements the three fit modes (`Contain` letterboxes, `Cover` crops and clips, `Stretch`
//!   fills), normalized source crop, and 90°-step rotation.
//!
//! Painting always fills the container with the background colour first, so a stopped/paused surface is never
//! garbage and a Cover layout never bleeds outside its container.

use egui::epaint::Mesh;
use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, TextureId, Ui, Vec2};
use wgpu::{
    Device, Extent3d, FilterMode, Origin3d, Queue, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture,
    TextureAspect, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
    TextureViewDescriptor,
};

/// Largest texture edge upstream's `VideoView` allocates (`MaxTextureDimension`).
pub const MAX_TEXTURE_DIMENSION: u32 = 16_384;

/// How the video fits the container rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VideoFit {
    /// Preserve aspect ratio, show the whole frame (letterbox/pillarbox bars).
    #[default]
    Contain,
    /// Preserve aspect ratio, fill the container and crop the overflow.
    Cover,
    /// Stretch to the container, ignoring the source aspect ratio.
    Stretch,
}

/// Rotation applied to the decoded picture before fitting it to the container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VideoRotation {
    /// No rotation.
    #[default]
    None,
    /// 90° clockwise.
    Clockwise90,
    /// 180°.
    Clockwise180,
    /// 270° clockwise (90° counter-clockwise).
    Clockwise270,
}

impl VideoRotation {
    /// Rotation in degrees clockwise (`0`, `90`, `180` or `270`).
    #[must_use]
    pub const fn degrees(self) -> u16 {
        match self {
            Self::None => 0,
            Self::Clockwise90 => 90,
            Self::Clockwise180 => 180,
            Self::Clockwise270 => 270,
        }
    }

    /// Whether the presented frame swaps width and height (90° and 270°).
    #[must_use]
    pub const fn swaps_dimensions(self) -> bool {
        matches!(self, Self::Clockwise90 | Self::Clockwise270)
    }
}

/// Normalized source rectangle, matching upstream `NormalizedSourceRect` (`x`, `y`, `width`, `height` in
/// `0.0..=1.0`). [`VideoCrop::FULL`] is the whole frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoCrop {
    /// Left edge as a fraction of source width.
    pub x: f32,
    /// Top edge as a fraction of source height.
    pub y: f32,
    /// Width as a fraction of source width.
    pub width: f32,
    /// Height as a fraction of source height.
    pub height: f32,
}

impl VideoCrop {
    /// The full uncropped frame (`(0, 0, 1, 1)`).
    pub const FULL: Self = Self {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };

    /// Creates a normalized crop rectangle.
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    /// Clamps the rectangle to the unit square, replacing non-finite values with an empty crop.
    #[must_use]
    pub fn sanitized(self) -> Self {
        if !(self.x.is_finite() && self.y.is_finite() && self.width.is_finite() && self.height.is_finite())
            || self.width <= 0.0
            || self.height <= 0.0
        {
            return Self::new(0.0, 0.0, 0.0, 0.0);
        }
        let x = self.x.clamp(0.0, 1.0);
        let y = self.y.clamp(0.0, 1.0);
        let width = self.width.clamp(0.0, 1.0 - x);
        let height = self.height.clamp(0.0, 1.0 - y);
        Self::new(x, y, width, height)
    }

    /// The sanitized crop as an egui UV rectangle.
    #[must_use]
    pub fn uv_rect(self) -> Rect {
        let crop = self.sanitized();
        Rect::from_min_max(
            Pos2::new(crop.x, crop.y),
            Pos2::new(crop.x + crop.width, crop.y + crop.height),
        )
    }

    /// True when the sanitized crop covers the whole frame.
    #[must_use]
    pub fn is_full(self) -> bool {
        let crop = self.sanitized();
        crop.x == 0.0 && crop.y == 0.0 && crop.width == 1.0 && crop.height == 1.0
    }
}

impl Default for VideoCrop {
    fn default() -> Self {
        Self::FULL
    }
}

/// Result of fitting a video frame into a container.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoLayout {
    /// Where the picture is drawn in logical pixels. For `Cover` this can extend past the container; the painter
    /// clips it to the container and `clipped` is true.
    pub rect: Rect,
    /// Source UV rectangle before rotation (the sanitized crop).
    pub uv: Rect,
    /// True when [`Self::rect`] is not fully inside the container.
    pub clipped: bool,
}

impl VideoLayout {
    fn empty(uv: Rect) -> Self {
        Self {
            rect: Rect::NOTHING,
            uv,
            clipped: false,
        }
    }
}

/// Computes the physical swap-chain size for a logical surface size and composition scale.
///
/// Ported from `VideoView.CreateSwapChain`/`UpdateSize`: all four inputs must be finite and positive; the result
/// is `clamp(round(actual * scale), 1, MAX_TEXTURE_DIMENSION)` per axis.
#[must_use]
pub fn compute_surface_extent(
    actual_width: f32,
    actual_height: f32,
    scale_x: f32,
    scale_y: f32,
) -> Option<[u32; 2]> {
    let values = [actual_width, actual_height, scale_x, scale_y];
    if values.iter().any(|value| !value.is_finite() || *value <= 0.0) {
        return None;
    }
    let width = (actual_width * scale_x)
        .round()
        .clamp(1.0, MAX_TEXTURE_DIMENSION as f32);
    let height = (actual_height * scale_y)
        .round()
        .clamp(1.0, MAX_TEXTURE_DIMENSION as f32);
    Some([width as u32, height as u32])
}

/// The 2×2 inverse composition-scale matrix `[m00, m01, m10, m11]` (row-major) upstream applies to `VideoView`.
///
/// Returns `None` when either scale is non-finite or non-positive.
#[must_use]
pub fn surface_scale_matrix(scale_x: f32, scale_y: f32) -> Option<[f32; 4]> {
    if !scale_x.is_finite() || !scale_y.is_finite() || scale_x <= 0.0 || scale_y <= 0.0 {
        return None;
    }
    Some([1.0 / scale_x, 0.0, 0.0, 1.0 / scale_y])
}

/// Fits a `source_size` frame into `container`.
///
/// `rotation` swaps the source width/height for 90° and 270°. `crop` restricts the sampled source rectangle and
/// also participates in the aspect ratio. Invalid inputs (empty container, zero video dimensions, empty crop)
/// yield an empty layout (`Rect::NOTHING`).
#[must_use]
pub fn layout_video(
    container: Rect,
    source_size: [u32; 2],
    fit: VideoFit,
    rotation: VideoRotation,
    crop: VideoCrop,
) -> VideoLayout {
    let crop = crop.sanitized();
    let uv = crop.uv_rect();
    if !container.is_positive()
        || !container.min.x.is_finite()
        || !container.min.y.is_finite()
        || !container.max.x.is_finite()
        || !container.max.y.is_finite()
        || source_size[0] == 0
        || source_size[1] == 0
        || crop.width <= 0.0
        || crop.height <= 0.0
    {
        return VideoLayout::empty(uv);
    }

    let width_units = source_size[0] as f32 * crop.width;
    let height_units = source_size[1] as f32 * crop.height;
    if width_units <= 0.0 || height_units <= 0.0 {
        return VideoLayout::empty(uv);
    }
    let visible_aspect = width_units / height_units;
    let aspect = if rotation.swaps_dimensions() {
        1.0 / visible_aspect
    } else {
        visible_aspect
    };

    let container_size = container.size();
    let rect = match fit {
        VideoFit::Stretch => Rect::from_min_size(container.min, container_size),
        VideoFit::Contain => {
            let scale = (container_size.x / aspect).min(container_size.y).max(0.0);
            let size = Vec2::new(aspect * scale, scale);
            let min = container.min + (container_size - size) * 0.5;
            Rect::from_min_size(min, size)
        }
        VideoFit::Cover => {
            let scale = (container_size.x / aspect).max(container_size.y).max(0.0);
            let size = Vec2::new(aspect * scale, scale);
            let min = container.min + (container_size - size) * 0.5;
            Rect::from_min_size(min, size)
        }
    };

    let clipped = rect.min.x < container.min.x
        || rect.min.y < container.min.y
        || rect.max.x > container.max.x
        || rect.max.y > container.max.y;
    VideoLayout { rect, uv, clipped }
}

/// Maps the four screen corners (top-left, top-right, bottom-right, bottom-left) to source UV coordinates for
/// `rotation`, starting from the unrotated sanitized `crop` UV rectangle.
#[must_use]
pub fn rotated_corner_uvs(crop: VideoCrop, rotation: VideoRotation) -> [Pos2; 4] {
    let uv = crop.sanitized().uv_rect();
    let (u0, v0, u1, v1) = (uv.min.x, uv.min.y, uv.max.x, uv.max.y);
    let tl = Pos2::new(u0, v0);
    let tr = Pos2::new(u1, v0);
    let br = Pos2::new(u1, v1);
    let bl = Pos2::new(u0, v1);
    match rotation {
        VideoRotation::None => [tl, tr, br, bl],
        // Image turned 90° clockwise: what was at the bottom-left appears top-left.
        VideoRotation::Clockwise90 => [bl, tl, tr, br],
        VideoRotation::Clockwise180 => [br, bl, tl, tr],
        VideoRotation::Clockwise270 => [tr, br, bl, tl],
    }
}

/// Pixel layout of a video texture, mapped to a `wgpu` texture format suitable for egui user textures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoPixelFormat {
    /// `BGRA` on little-endian: bytes in memory are `B, G, R, X` (gamma-space BGRA).
    Bgra8Unorm,
    /// Packed red-green-blue-alpha bytes (gamma-space RGBA).
    Rgba8Unorm,
}

impl VideoPixelFormat {
    /// Maps a libvlc chroma FourCC to the matching texture format.
    ///
    /// `BGRA` is the bridge's negotiated format and maps to [`VideoPixelFormat::Bgra8Unorm`] on little-endian
    /// Linux; `RGBA` maps to [`VideoPixelFormat::Rgba8Unorm`]. Other FourCCs return `None`.
    #[must_use]
    pub const fn from_chroma(chroma: [u8; 4]) -> Option<Self> {
        if chroma[0] == b'B' && chroma[1] == b'G' && chroma[2] == b'R' && chroma[3] == b'A' {
            Some(Self::Bgra8Unorm)
        } else if chroma[0] == b'R' && chroma[1] == b'G' && chroma[2] == b'B' && chroma[3] == b'A' {
            Some(Self::Rgba8Unorm)
        } else {
            None
        }
    }

    /// The `wgpu` texture format. Both are non-sRGB because egui's renderer samples user textures as gamma-space
    /// colour values and applies the sRGB conversion when writing to the target.
    #[must_use]
    pub const fn wgpu_format(self) -> TextureFormat {
        match self {
            Self::Bgra8Unorm => TextureFormat::Bgra8Unorm,
            Self::Rgba8Unorm => TextureFormat::Rgba8Unorm,
        }
    }

    /// Bytes per pixel (`4`).
    #[must_use]
    pub const fn bytes_per_pixel(self) -> u32 {
        4
    }
}

/// Errors from creating, resizing or uploading a [`VideoTexture`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VideoTextureError {
    /// The requested size is zero or larger than [`MAX_TEXTURE_DIMENSION`].
    #[error("invalid video texture size {width}x{height} (each edge must be 1..={MAX_TEXTURE_DIMENSION})")]
    InvalidSize {
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
    },
    /// Row pitch is smaller than one row of pixels.
    #[error("row pitch {pitch} is smaller than the minimum {minimum} bytes for width {width}")]
    PitchTooSmall {
        /// Required minimum bytes per row.
        minimum: u32,
        /// Supplied pitch.
        pitch: u32,
        /// Texture width.
        width: u32,
    },
    /// The upload slice is shorter than `pitch * height`.
    #[error("frame has {actual} bytes but {needed} are required for {width}x{height} at pitch {pitch}")]
    BufferTooSmall {
        /// Required byte count.
        needed: usize,
        /// Supplied byte count.
        actual: usize,
        /// Texture width.
        width: u32,
        /// Texture height.
        height: u32,
        /// Supplied row pitch.
        pitch: u32,
    },
}

/// A wgpu texture holding one video frame, registered with egui's renderer as a native user texture.
///
/// Create with [`VideoTexture::new`], upload each frame with [`VideoTexture::upload`] and register once with
/// [`VideoTexture::register`]; call [`VideoTexture::register`] again after [`VideoTexture::resize`] so the egui
/// bind group points at the new view. Call [`VideoTexture::free`] before dropping while the renderer is alive.
pub struct VideoTexture {
    texture: Texture,
    view: TextureView,
    size: [u32; 2],
    format: TextureFormat,
    bytes_per_pixel: u32,
    texture_id: Option<TextureId>,
}

impl VideoTexture {
    /// Creates a texture of `size` pixels in `format`.
    ///
    /// # Errors
    ///
    /// [`VideoTextureError::InvalidSize`] when either dimension is zero or exceeds [`MAX_TEXTURE_DIMENSION`].
    pub fn new(device: &Device, format: TextureFormat, size: [u32; 2]) -> Result<Self, VideoTextureError> {
        validate_size(size)?;
        let (texture, view) = create_texture(device, format, size);
        Ok(Self {
            texture,
            view,
            size,
            format,
            bytes_per_pixel: bytes_per_pixel(format),
            texture_id: None,
        })
    }

    /// Creates a texture for `pixel_format` and `size`.
    ///
    /// # Errors
    ///
    /// [`VideoTextureError::InvalidSize`] as for [`Self::new`].
    pub fn from_pixel_format(
        device: &Device,
        pixel_format: VideoPixelFormat,
        size: [u32; 2],
    ) -> Result<Self, VideoTextureError> {
        Self::new(device, pixel_format.wgpu_format(), size)
    }

    /// Recreates the texture if `size` differs from the current size.
    ///
    /// Returns `true` when a new texture and view were created. The GPU is idle with respect to the old texture
    /// before it is dropped (wgpu tracks in-flight resources). If the texture was registered with egui, call
    /// [`Self::register`] afterwards to update the bind group.
    ///
    /// # Errors
    ///
    /// [`VideoTextureError::InvalidSize`] when the size is zero or too large.
    pub fn resize(&mut self, device: &Device, size: [u32; 2]) -> Result<bool, VideoTextureError> {
        validate_size(size)?;
        if size == self.size {
            return Ok(false);
        }
        let (texture, view) = create_texture(device, self.format, size);
        self.texture = texture;
        self.view = view;
        self.size = size;
        Ok(true)
    }

    /// Copies `data` (rows separated by `pitch` bytes) into the texture.
    ///
    /// # Errors
    ///
    /// [`VideoTextureError::PitchTooSmall`] when `pitch` cannot hold one row, or
    /// [`VideoTextureError::BufferTooSmall`] when `data` does not cover `pitch * height` bytes.
    pub fn upload(&self, queue: &Queue, data: &[u8], pitch: u32) -> Result<(), VideoTextureError> {
        let width = self.size[0];
        let height = self.size[1];
        let minimum = width.saturating_mul(self.bytes_per_pixel);
        if pitch < minimum {
            return Err(VideoTextureError::PitchTooSmall {
                minimum,
                pitch,
                width,
            });
        }
        let needed = (pitch as usize).saturating_mul(height as usize);
        if data.len() < needed {
            return Err(VideoTextureError::BufferTooSmall {
                needed,
                actual: data.len(),
                width,
                height,
                pitch,
            });
        }
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            &data[..needed],
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pitch),
                rows_per_image: Some(height),
            },
            Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        Ok(())
    }

    /// Registers the texture view with egui's wgpu renderer, returning the id to paint with.
    ///
    /// If already registered, updates the existing registration to the current view and returns the same id.
    pub fn register(
        &mut self,
        device: &Device,
        renderer: &mut egui_wgpu::Renderer,
        filter: FilterMode,
    ) -> TextureId {
        if let Some(id) = self.texture_id {
            renderer.update_egui_texture_from_wgpu_texture(device, &self.view, filter, id);
            id
        } else {
            let id = renderer.register_native_texture(device, &self.view, filter);
            self.texture_id = Some(id);
            id
        }
    }

    /// Unregisters the texture from egui's renderer (no-op when never registered).
    ///
    /// This frees the renderer's sampler/bind group but not the wgpu texture itself, which stays owned by `self`.
    pub fn free(&mut self, renderer: &mut egui_wgpu::Renderer) {
        if let Some(id) = self.texture_id.take() {
            renderer.free_texture(&id);
        }
    }

    /// Current texture size in pixels.
    #[must_use]
    pub const fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Texture format.
    #[must_use]
    pub const fn format(&self) -> TextureFormat {
        self.format
    }

    /// The wgpu texture.
    #[must_use]
    pub fn texture(&self) -> &Texture {
        &self.texture
    }

    /// The texture view registered with egui.
    #[must_use]
    pub fn view(&self) -> &TextureView {
        &self.view
    }

    /// The egui texture id, once [`Self::register`] has been called.
    #[must_use]
    pub const fn texture_id(&self) -> Option<TextureId> {
        self.texture_id
    }
}

fn validate_size(size: [u32; 2]) -> Result<(), VideoTextureError> {
    if size[0] == 0 || size[1] == 0 || size[0] > MAX_TEXTURE_DIMENSION || size[1] > MAX_TEXTURE_DIMENSION {
        return Err(VideoTextureError::InvalidSize {
            width: size[0],
            height: size[1],
        });
    }
    Ok(())
}

fn bytes_per_pixel(format: TextureFormat) -> u32 {
    match format {
        TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm => 4,
        _ => 4,
    }
}

fn create_texture(device: &Device, format: TextureFormat, size: [u32; 2]) -> (Texture, TextureView) {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("screenbox-video-texture"),
        size: Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&TextureViewDescriptor::default());
    (texture, view)
}

/// An egui widget that paints a video texture with fit, rotation, crop and background colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoSurface {
    /// How the frame fits the container.
    pub fit: VideoFit,
    /// Rotation applied to the frame.
    pub rotation: VideoRotation,
    /// Normalized source rectangle.
    pub crop: VideoCrop,
    /// Colour painted behind the frame (letterbox bars, stopped/hidden state).
    pub background: Color32,
}

impl Default for VideoSurface {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoSurface {
    /// A black surface with `Contain` fit, no rotation and no crop.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            fit: VideoFit::Contain,
            rotation: VideoRotation::None,
            crop: VideoCrop::FULL,
            background: Color32::BLACK,
        }
    }

    /// Sets the fit mode.
    #[must_use]
    pub const fn with_fit(mut self, fit: VideoFit) -> Self {
        self.fit = fit;
        self
    }

    /// Sets the rotation.
    #[must_use]
    pub const fn with_rotation(mut self, rotation: VideoRotation) -> Self {
        self.rotation = rotation;
        self
    }

    /// Sets the normalized crop rectangle.
    #[must_use]
    pub const fn with_crop(mut self, crop: VideoCrop) -> Self {
        self.crop = crop;
        self
    }

    /// Sets the background colour.
    #[must_use]
    pub const fn with_background(mut self, background: Color32) -> Self {
        self.background = background;
        self
    }

    /// Computes the layout for a container and source size.
    #[must_use]
    pub fn layout(&self, container: Rect, source_size: [u32; 2]) -> VideoLayout {
        layout_video(container, source_size, self.fit, self.rotation, self.crop)
    }

    /// Paints only the background fill (the stopped/hidden state).
    pub fn paint_background(&self, painter: &Painter, container: Rect) {
        if container.is_positive() {
            painter.rect_filled(container, CornerRadius::ZERO, self.background);
        }
    }

    /// Paints the background and, when `texture` is `Some((id, size))`, the video frame clipped to `container`.
    ///
    /// The texture is not sampled when `None`; this is how a stopped or hidden surface renders its background.
    pub fn paint(
        &self,
        painter: &Painter,
        container: Rect,
        texture: Option<(TextureId, [u32; 2])>,
    ) -> VideoLayout {
        self.paint_background(painter, container);
        let uv = self.crop.uv_rect();
        let Some((texture_id, source_size)) = texture else {
            return VideoLayout::empty(uv);
        };
        let layout = layout_video(container, source_size, self.fit, self.rotation, self.crop);
        if !layout.rect.is_positive() {
            return layout;
        }
        let clip = container.intersect(painter.clip_rect());
        if !clip.is_positive() {
            return layout;
        }

        let [tl, tr, br, bl] = rotated_corner_uvs(self.crop, self.rotation);
        let rect = layout.rect;
        let mut mesh = Mesh::with_texture(texture_id);
        mesh.vertices.reserve(4);
        mesh.indices.reserve(6);
        let color = Color32::WHITE;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.left_top(),
            uv: tl,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.right_top(),
            uv: tr,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.right_bottom(),
            uv: br,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.left_bottom(),
            uv: bl,
            color,
        });
        mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        let clipped_painter = painter.with_clip_rect(clip);
        clipped_painter.add(egui::Shape::mesh(mesh));
        layout
    }

    /// Allocates `size`, paints the surface and returns the egui response.
    pub fn show(&self, ui: &mut Ui, size: Vec2, texture: Option<(TextureId, [u32; 2])>) -> Response {
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        self.paint(ui.painter(), rect, texture);
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Pos2;

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 0.001,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn surface_extent_matches_video_view_rounding_and_clamping() {
        assert_eq!(compute_surface_extent(1280.0, 720.0, 1.0, 1.0), Some([1280, 720]));
        assert_eq!(
            compute_surface_extent(1280.0, 720.0, 1.25, 1.5),
            Some([1600, 1080])
        );
        // Rounding (C# Math.Round default is banker's, but upstream clamps a rounded float; 0.5 rounds up here).
        assert_eq!(compute_surface_extent(10.4, 10.6, 1.0, 1.0), Some([10, 11]));
        // Tiny logical sizes still produce at least one pixel.
        assert_eq!(compute_surface_extent(0.1, 0.1, 0.1, 0.1), Some([1, 1]));
        // Oversized outputs clamp to MaxTextureDimension (16384).
        assert_eq!(
            compute_surface_extent(20_000.0, 9000.0, 2.0, 2.0),
            Some([MAX_TEXTURE_DIMENSION, MAX_TEXTURE_DIMENSION])
        );
    }

    #[test]
    fn surface_extent_rejects_invalid_inputs() {
        assert_eq!(compute_surface_extent(0.0, 720.0, 1.0, 1.0), None);
        assert_eq!(compute_surface_extent(1280.0, 0.0, 1.0, 1.0), None);
        assert_eq!(compute_surface_extent(1280.0, 720.0, 0.0, 1.0), None);
        assert_eq!(compute_surface_extent(1280.0, 720.0, 1.0, -1.0), None);
        assert_eq!(compute_surface_extent(f32::NAN, 720.0, 1.0, 1.0), None);
        assert_eq!(compute_surface_extent(1280.0, f32::INFINITY, 1.0, 1.0), None);
        assert_eq!(compute_surface_extent(1280.0, 720.0, f32::NAN, 1.0), None);
    }

    #[test]
    fn scale_matrix_is_the_inverse_composition_scale() {
        assert_eq!(surface_scale_matrix(1.0, 1.0), Some([1.0, 0.0, 0.0, 1.0]));
        let [m00, m01, m10, m11] = surface_scale_matrix(2.0, 4.0).unwrap();
        assert_close(m00, 0.5);
        assert_eq!(m01, 0.0);
        assert_eq!(m10, 0.0);
        assert_close(m11, 0.25);
        assert_eq!(surface_scale_matrix(0.0, 1.0), None);
        assert_eq!(surface_scale_matrix(1.0, f32::INFINITY), None);
        assert_eq!(surface_scale_matrix(-2.0, 1.0), None);
    }

    #[test]
    fn contain_letterboxes_a_four_by_three_frame() {
        let container = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let layout = layout_video(
            container,
            [640, 480],
            VideoFit::Contain,
            VideoRotation::None,
            VideoCrop::FULL,
        );
        assert_close(layout.rect.width(), 960.0);
        assert_close(layout.rect.height(), 720.0);
        assert_close(layout.rect.min.x, 160.0);
        assert_close(layout.rect.min.y, 0.0);
        assert!(!layout.clipped);
        assert_eq!(layout.uv, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
    }

    #[test]
    fn contain_pillarboxes_a_widescreen_frame() {
        let container = Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 720.0));
        let layout = layout_video(
            container,
            [1920, 1080],
            VideoFit::Contain,
            VideoRotation::None,
            VideoCrop::FULL,
        );
        assert_close(layout.rect.width(), 720.0);
        assert_close(layout.rect.height(), 405.0);
        assert_close(layout.rect.min.x, 0.0);
        assert_close(layout.rect.min.y, 157.5);
        assert!(!layout.clipped);
    }

    #[test]
    fn cover_fills_the_container_and_clips() {
        let container = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let layout = layout_video(
            container,
            [640, 480],
            VideoFit::Cover,
            VideoRotation::None,
            VideoCrop::FULL,
        );
        assert_close(layout.rect.width(), 1280.0);
        assert_close(layout.rect.height(), 960.0);
        assert_close(layout.rect.min.x, 0.0);
        assert_close(layout.rect.min.y, -120.0);
        assert!(layout.clipped);
        // Equal aspect ratio cover fills exactly without clipping.
        let exact = layout_video(
            container,
            [1280, 720],
            VideoFit::Cover,
            VideoRotation::None,
            VideoCrop::FULL,
        );
        assert_close(exact.rect.width(), 1280.0);
        assert_close(exact.rect.height(), 720.0);
        assert!(!exact.clipped);
    }

    #[test]
    fn stretch_fills_the_container_ignoring_aspect() {
        let container = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(800.0, 600.0));
        let layout = layout_video(
            container,
            [1920, 1080],
            VideoFit::Stretch,
            VideoRotation::None,
            VideoCrop::FULL,
        );
        assert_eq!(layout.rect, container);
        assert!(!layout.clipped);
    }

    #[test]
    fn rotation_swaps_the_aspect_for_ninety_and_two_seventy() {
        let container = Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 1280.0));
        let layout = layout_video(
            container,
            [640, 480],
            VideoFit::Contain,
            VideoRotation::Clockwise90,
            VideoCrop::FULL,
        );
        // 640x480 turned 90 degrees is 480x360 (portrait aspect 3:4); fitted into 720x1280 gives 720x960.
        assert_close(layout.rect.width(), 720.0);
        assert_close(layout.rect.height(), 960.0);
        assert_close(layout.rect.min.x, 0.0);
        assert_close(layout.rect.min.y, 160.0);
        let same = layout_video(
            container,
            [640, 480],
            VideoFit::Contain,
            VideoRotation::Clockwise270,
            VideoCrop::FULL,
        );
        assert_close(same.rect.width(), layout.rect.width());
        assert_close(same.rect.height(), layout.rect.height());
        let straight = layout_video(
            container,
            [640, 480],
            VideoFit::Contain,
            VideoRotation::None,
            VideoCrop::FULL,
        );
        assert_close(straight.rect.width(), 720.0);
        assert_close(straight.rect.height(), 540.0);
    }

    #[test]
    fn rotation_corner_uvs_follow_clockwise_turns() {
        let full = VideoCrop::FULL;
        assert_eq!(
            rotated_corner_uvs(full, VideoRotation::None),
            [
                Pos2::new(0.0, 0.0),
                Pos2::new(1.0, 0.0),
                Pos2::new(1.0, 1.0),
                Pos2::new(0.0, 1.0),
            ]
        );
        assert_eq!(
            rotated_corner_uvs(full, VideoRotation::Clockwise90),
            [
                Pos2::new(0.0, 1.0),
                Pos2::new(0.0, 0.0),
                Pos2::new(1.0, 0.0),
                Pos2::new(1.0, 1.0),
            ]
        );
        assert_eq!(
            rotated_corner_uvs(full, VideoRotation::Clockwise180),
            [
                Pos2::new(1.0, 1.0),
                Pos2::new(0.0, 1.0),
                Pos2::new(0.0, 0.0),
                Pos2::new(1.0, 0.0),
            ]
        );
        assert_eq!(
            rotated_corner_uvs(full, VideoRotation::Clockwise270),
            [
                Pos2::new(1.0, 0.0),
                Pos2::new(1.0, 1.0),
                Pos2::new(0.0, 1.0),
                Pos2::new(0.0, 0.0),
            ]
        );
    }

    #[test]
    fn crop_restricts_uv_and_changes_the_aspect() {
        let crop = VideoCrop::new(0.0, 0.0, 0.5, 1.0);
        assert_eq!(
            crop.uv_rect(),
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(0.5, 1.0))
        );
        let container = Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 900.0));
        let layout = layout_video(
            container,
            [1600, 900],
            VideoFit::Contain,
            VideoRotation::None,
            crop,
        );
        // Cropping to the left half of 16:9 gives 8:9, which fits 900x900 at 800x900 centred at x=50.
        assert_close(layout.rect.width(), 800.0);
        assert_close(layout.rect.height(), 900.0);
        assert_close(layout.rect.min.x, 50.0);
        assert_eq!(layout.uv, crop.uv_rect());
    }

    #[test]
    fn crop_sanitization_clamps_and_rejects_empty_or_nan() {
        let crop = VideoCrop::new(-0.5, 0.8, 2.0, 0.5).sanitized();
        assert_close(crop.x, 0.0);
        assert_close(crop.y, 0.8);
        assert_close(crop.width, 1.0);
        assert_close(crop.height, 0.2);
        let empty = VideoCrop::new(0.0, 0.0, 0.0, 1.0);
        assert!(!empty.sanitized().uv_rect().is_positive());
        let nan = VideoCrop::new(f32::NAN, 0.0, 1.0, 1.0).sanitized();
        assert_eq!(nan.width, 0.0);
        assert!(VideoCrop::FULL.is_full());
        assert!(!VideoCrop::new(0.1, 0.0, 1.0, 1.0).is_full());
    }

    #[test]
    fn invalid_sizes_yield_an_empty_layout_but_keep_the_uv() {
        let container = Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 360.0));
        let layout = layout_video(
            container,
            [0, 480],
            VideoFit::Contain,
            VideoRotation::None,
            VideoCrop::FULL,
        );
        assert_eq!(layout.rect, Rect::NOTHING);
        assert!(!layout.clipped);
        assert_eq!(layout.uv, VideoCrop::FULL.uv_rect());

        let empty_container = Rect::from_min_size(Pos2::ZERO, Vec2::ZERO);
        let layout = layout_video(
            empty_container,
            [640, 480],
            VideoFit::Contain,
            VideoRotation::None,
            VideoCrop::FULL,
        );
        assert_eq!(layout.rect, Rect::NOTHING);
    }

    #[test]
    fn chroma_maps_to_wgpu_formats() {
        assert_eq!(
            VideoPixelFormat::from_chroma(*b"BGRA"),
            Some(VideoPixelFormat::Bgra8Unorm)
        );
        assert_eq!(
            VideoPixelFormat::from_chroma(*b"RGBA"),
            Some(VideoPixelFormat::Rgba8Unorm)
        );
        assert_eq!(VideoPixelFormat::from_chroma(*b"NV12"), None);
        assert_eq!(
            VideoPixelFormat::Bgra8Unorm.wgpu_format(),
            TextureFormat::Bgra8Unorm
        );
        assert_eq!(
            VideoPixelFormat::Rgba8Unorm.wgpu_format(),
            TextureFormat::Rgba8Unorm
        );
        assert_eq!(VideoPixelFormat::Bgra8Unorm.bytes_per_pixel(), 4);
    }

    #[test]
    fn size_validation_matches_the_texture_limit() {
        assert!(validate_size([1, 1]).is_ok());
        assert!(validate_size([MAX_TEXTURE_DIMENSION, MAX_TEXTURE_DIMENSION]).is_ok());
        assert_eq!(
            validate_size([0, 10]),
            Err(VideoTextureError::InvalidSize { width: 0, height: 10 })
        );
        assert_eq!(
            validate_size([MAX_TEXTURE_DIMENSION + 1, 10]),
            Err(VideoTextureError::InvalidSize {
                width: MAX_TEXTURE_DIMENSION + 1,
                height: 10
            })
        );
    }

    #[test]
    fn surface_builders_are_chainable() {
        let surface = VideoSurface::new()
            .with_fit(VideoFit::Cover)
            .with_rotation(VideoRotation::Clockwise90)
            .with_crop(VideoCrop::new(0.25, 0.25, 0.5, 0.5))
            .with_background(Color32::from_rgb(1, 2, 3));
        assert_eq!(surface.fit, VideoFit::Cover);
        assert_eq!(surface.rotation.degrees(), 90);
        assert!(surface.rotation.swaps_dimensions());
        assert_eq!(surface.crop, VideoCrop::new(0.25, 0.25, 0.5, 0.5));
        assert_eq!(surface.background, Color32::from_rgb(1, 2, 3));
    }
}
