//! Small models that do not belong to a larger family, ported from
//! `Screenbox.Core/Models/{PositionChangedResult,Renderer,PlaylistThumbnailItem}.cs`.
//!
//! All three are value types in the domain sense: they carry data between layers and own no state. `Renderer` had
//! to be de-platformed (it wrapped a LibVLC `RendererItem`) and is now a plain description; `PlaylistThumbnailItem`
//! holds the core [`MediaSource`] trait object, which is the port's `IMediaSource`.

use std::sync::Arc;

use crate::media_source::MediaSource;
use crate::time::TimeSpan;

/// A width/height pair (`Windows.Foundation.Size`).
///
/// Both fields are `f64` because the only values that matter are the ones the aspect-ratio picker builds:
/// `(0, 0)` means "fit the video as-is", `(NaN, NaN)` means "fill the window", and anything else is a crop box in
/// pixels. `NaN` therefore has to survive as a real value here — [`PartialEq`] is derived, so `Size { NaN, NaN }` is
/// never *equal* to itself (as in C#), and code comparing sizes must use [`Size::is_fill`] / [`Size::is_fit`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    /// Width in pixels, or `0`/`NaN` for the two sentinel sizes.
    pub width: f64,
    /// Height in pixels, or `0`/`NaN` for the two sentinel sizes.
    pub height: f64,
}

impl Size {
    /// The "fit" sentinel, `new Size(0, 0)`.
    pub const FIT: Self = Self {
        width: 0.0,
        height: 0.0,
    };

    /// The "fill" sentinel, `new Size(double.NaN, double.NaN)`.
    pub const FILL: Self = Self {
        width: f64::NAN,
        height: f64::NAN,
    };

    /// Creates a size from its parts (`new Size(width, height)`).
    #[must_use]
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }

    /// True for [`Self::FIT`] (`width == 0 && height == 0`), which is also `Size`'s C# default value.
    #[must_use]
    pub fn is_fit(self) -> bool {
        self.width == 0.0 && self.height == 0.0
    }

    /// True when either dimension is `NaN` (`double.IsNaN(width) || double.IsNaN(height)`).
    #[must_use]
    pub fn is_fill(self) -> bool {
        self.width.is_nan() || self.height.is_nan()
    }
}

impl Default for Size {
    /// `default(Size)` is `(0, 0)`, the fit sentinel.
    fn default() -> Self {
        Self::FIT
    }
}

/// The outcome of a seek (`PositionChangedResult`, a `readonly record struct`).
///
/// `original_position` is the position the seek started from, so the caller can compute a delta after a
/// relative jump; `natural_duration` comes along so the caller does not need the player to format the result.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PositionChangedResult {
    /// The position before the seek.
    pub old_position: TimeSpan,
    /// The position after the seek.
    pub new_position: TimeSpan,
    /// The position the seek gesture started from.
    pub original_position: TimeSpan,
    /// The media's total length.
    pub natural_duration: TimeSpan,
}

impl PositionChangedResult {
    /// Creates a result from its four positions (`new PositionChangedResult(...)`).
    #[must_use]
    pub const fn new(
        old_position: TimeSpan,
        new_position: TimeSpan,
        original_position: TimeSpan,
        natural_duration: TimeSpan,
    ) -> Self {
        Self {
            old_position,
            new_position,
            original_position,
            natural_duration,
        }
    }
}

/// A cast target as described to the UI (`Renderer`).
///
/// Upstream wraps a LibVLC `RendererItem` and exposes its discovery properties plus an `IsAvailable` flag that
/// flips to `false` when the item is disposed. The port keeps the description and leaves the item in
/// `screenbox-vlc`: nothing above the FFI boundary needs the handle, only the ability to show and pick a
/// renderer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renderer {
    /// False once the renderer has gone away; an unavailable renderer is still listed but cannot be selected.
    pub is_available: bool,
    /// Renderer name, e.g. a Chromecast's friendly name.
    pub name: String,
    /// Renderer type as reported by the discoverer, e.g. `"chromecast"`.
    pub renderer_type: String,
    /// Icon location; `None` when the discoverer supplies none.
    pub icon_uri: Option<String>,
    /// Whether the renderer can show video.
    pub can_render_video: bool,
    /// Whether the renderer can play audio.
    pub can_render_audio: bool,
}

impl Renderer {
    /// Describes an available renderer (`internal Renderer(RendererItem)`).
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        renderer_type: impl Into<String>,
        icon_uri: Option<String>,
        can_render_video: bool,
        can_render_audio: bool,
    ) -> Self {
        Self {
            is_available: true,
            name: name.into(),
            renderer_type: renderer_type.into(),
            icon_uri,
            can_render_video,
            can_render_audio,
        }
    }

    /// Marks the renderer unavailable (`Renderer.Dispose`).
    ///
    /// The renderer stays in the list — upstream does the same, so the UI can show that a device went away
    /// instead of silently dropping it.
    pub fn mark_unavailable(&mut self) {
        self.is_available = false;
    }
}

impl std::fmt::Display for Renderer {
    /// `"{Name}, {Type}"`, the format upstream's `ToString` produces for pickers and logs.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}, {}", self.name, self.renderer_type)
    }
}

/// A candidate media source for a playlist thumbnail collage (`PlaylistThumbnailItem`).
///
/// `group_key` is the artwork dedupe key (an album key, usually): once one item in a group supplies readable
/// artwork the rest are skipped, so a playlist of one album does not produce four copies of the same cover.
/// When it is `None` the source location is used instead.
///
/// The source is held as `Arc<dyn MediaSource>`, exactly as upstream holds `IMediaSource`; the collage service in
/// `screenbox-media` only needs [`MediaSource::location`], so a playlist of tracks and a playlist of files can
/// share one item type.
#[derive(Clone, Debug)]
pub struct PlaylistThumbnailItem {
    /// The media source to extract artwork from.
    pub source: Arc<dyn MediaSource>,
    /// Optional dedupe key; `None` means "use the source location".
    pub group_key: Option<String>,
}

impl PlaylistThumbnailItem {
    /// Creates a candidate with an explicit group key.
    #[must_use]
    pub fn new(source: Arc<dyn MediaSource>, group_key: Option<String>) -> Self {
        Self { source, group_key }
    }

    /// Creates a candidate that dedupes by source location.
    #[must_use]
    pub fn ungrouped(source: Arc<dyn MediaSource>) -> Self {
        Self {
            source,
            group_key: None,
        }
    }

    /// The key this item dedupes on (`GetArtworkDeduplicationKey`): the group key, else the source location.
    ///
    /// An empty location yields an empty key; upstream treats a blank location as "no artwork" separately.
    #[must_use]
    pub fn dedupe_key(&self) -> &str {
        match &self.group_key {
            Some(key) => key,
            None => self.source.location(),
        }
    }
}

impl PartialEq for PlaylistThumbnailItem {
    /// Two candidates are equal when they point at the same source object and carry the same group key
    /// (record equality upstream, where the source comparison is reference equality).
    fn eq(&self, other: &Self) -> bool {
        self.group_key == other.group_key && Arc::ptr_eq(&self.source, &other.source)
    }
}

impl Eq for PlaylistThumbnailItem {}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::media_source::FileMediaSource;

    fn source(location: &str) -> Arc<dyn MediaSource> {
        Arc::new(FileMediaSource::new(location))
    }

    #[test]
    fn position_result_keeps_all_four_positions() {
        let result = PositionChangedResult::new(
            TimeSpan::from_secs(10),
            TimeSpan::from_secs(40),
            TimeSpan::from_secs(5),
            TimeSpan::from_minutes(4),
        );
        assert_eq!(result.old_position, TimeSpan::from_secs(10));
        assert_eq!(result.new_position, TimeSpan::from_secs(40));
        assert_eq!(result.original_position, TimeSpan::from_secs(5));
        assert_eq!(result.natural_duration, TimeSpan::from_minutes(4));
        assert_eq!(
            PositionChangedResult::default(),
            PositionChangedResult::new(TimeSpan::ZERO, TimeSpan::ZERO, TimeSpan::ZERO, TimeSpan::ZERO)
        );
    }

    #[test]
    fn renderer_displays_name_and_type_and_stays_listed_when_unavailable() {
        let mut renderer = Renderer::new("Living Room TV", "chromecast", None, true, true);
        assert_eq!(renderer.to_string(), "Living Room TV, chromecast");
        assert!(renderer.is_available);
        assert!(renderer.can_render_video);
        assert_eq!(renderer.icon_uri, None);

        renderer.mark_unavailable();
        assert!(!renderer.is_available);
        // Still described, still formattable: the UI shows a stale entry rather than losing it.
        assert_eq!(renderer.to_string(), "Living Room TV, chromecast");

        let audio_only = Renderer::new("Speaker", "airplay", Some("http://icon".to_string()), false, true);
        assert!(!audio_only.can_render_video);
        assert_eq!(audio_only.icon_uri.as_deref(), Some("http://icon"));
    }

    #[test]
    fn thumbnail_dedupe_key_prefers_the_group_key_then_the_location() {
        let item = PlaylistThumbnailItem::new(source("C:\\Music\\a.flac"), Some("M83|Hurry Up".to_string()));
        assert_eq!(item.dedupe_key(), "M83|Hurry Up");

        let ungrouped = PlaylistThumbnailItem::ungrouped(source("C:\\Music\\b.flac"));
        assert_eq!(ungrouped.dedupe_key(), "C:\\Music\\b.flac");

        let empty = PlaylistThumbnailItem::ungrouped(source(""));
        assert_eq!(empty.dedupe_key(), "");
    }
}
