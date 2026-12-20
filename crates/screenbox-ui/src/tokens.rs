//! Fluent design tokens: palette, radii, elevation, layout, focus, motion and breakpoints.
//!
//! The values follow the WinUI 3 / Fluent 2 resource sets the upstream app reaches through
//! theme-resource lookups, with every upstream override called out on the field it affects
//! (`Screenbox/App.xaml`, `Screenbox/Styles/*`, `Screenbox.UI/Controls/*`). The whole set is
//! [`Copy`], so a frame can resolve [`ThemeTokens`](crate::theme::ThemeTokens) without allocating,
//! and it serialises to the JSON snapshot kept in `context/ui-design.md` (checked by
//! `tests/tokens_snapshot.rs`).

use egui::Color32;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// An sRGB colour with straight (non-premultiplied) alpha.
///
/// Serialised as `"#RRGGBBAA"`, which keeps the token snapshot readable and diffable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Rgba {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel (`255` is opaque).
    pub a: u8,
}

impl Rgba {
    /// Builds a colour from straight channels.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Builds an opaque colour from `0xRRGGBB`.
    #[must_use]
    pub const fn opaque(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
            a: 0xFF,
        }
    }

    /// Builds a colour from `0xRRGGBBAA`.
    #[must_use]
    pub const fn from_hex(hex: u32) -> Self {
        Self {
            r: ((hex >> 24) & 0xFF) as u8,
            g: ((hex >> 16) & 0xFF) as u8,
            b: ((hex >> 8) & 0xFF) as u8,
            a: (hex & 0xFF) as u8,
        }
    }

    /// Converts to an egui colour (egui stores premultiplied alpha).
    #[must_use]
    pub const fn to_color32(self) -> Color32 {
        Color32::from_rgba_unmultiplied_const(self.r, self.g, self.b, self.a)
    }

    /// Alpha as a `0.0..=1.0` fraction.
    #[must_use]
    pub fn alpha_f32(self) -> f32 {
        f32::from(self.a) / 255.0
    }

    /// `"#RRGGBBAA"` text form.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
    }

    /// Source-over compositing of `self` on top of an opaque `background`.
    #[must_use]
    pub fn composite_over(self, background: Self) -> Self {
        let alpha = self.alpha_f32();
        let mix = |src: u8, dst: u8| -> u8 {
            let value = f32::from(src) * alpha + f32::from(dst) * (1.0 - alpha);
            value.round().clamp(0.0, 255.0) as u8
        };
        Self {
            r: mix(self.r, background.r),
            g: mix(self.g, background.g),
            b: mix(self.b, background.b),
            a: 0xFF,
        }
    }

    /// WCAG relative luminance of the (composited) colour.
    #[must_use]
    pub fn relative_luminance(self) -> f32 {
        fn linear(channel: u8) -> f32 {
            let value = f32::from(channel) / 255.0;
            if value <= 0.040_45 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// WCAG contrast ratio between two opaque colours (`1.0..=21.0`).
    #[must_use]
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let first = self.relative_luminance();
        let second = other.relative_luminance();
        let (lighter, darker) = if first >= second {
            (first, second)
        } else {
            (second, first)
        };
        (lighter + 0.05) / (darker + 0.05)
    }

    /// Darkens the colour by `factor` (keeps the hue, scales the channels).
    #[must_use]
    pub fn shade(self, factor: f32) -> Self {
        let scale = |channel: u8| (f32::from(channel) * factor).round().clamp(0.0, 255.0) as u8;
        Self {
            r: scale(self.r),
            g: scale(self.g),
            b: scale(self.b),
            a: self.a,
        }
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let digits = text.trim().trim_start_matches('#');
        let parse = |slice: &str| u8::from_str_radix(slice, 16).map_err(D::Error::custom);
        match digits.len() {
            6 => Ok(Self {
                r: parse(&digits[0..2])?,
                g: parse(&digits[2..4])?,
                b: parse(&digits[4..6])?,
                a: 0xFF,
            }),
            8 => Ok(Self {
                r: parse(&digits[0..2])?,
                g: parse(&digits[2..4])?,
                b: parse(&digits[4..6])?,
                a: parse(&digits[6..8])?,
            }),
            _ => Err(D::Error::custom(format!(
                "expected #RRGGBB or #RRGGBBAA, got {text:?}"
            ))),
        }
    }
}

/// Light, dark and high-contrast colour palettes.
///
/// Light/dark values are the WinUI 3 Fluent brushes; the acrylic tint/fallback pair is taken from the
/// upstream player background (`Screenbox/Pages/PlayerPage.xaml:33-83`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaletteTokens {
    /// Page background (`SolidBackgroundFillColorBase`).
    pub background: Rgba,
    /// Mica-style window backdrop.
    pub mica: Rgba,
    /// Acrylic tint layered over the backdrop.
    pub acrylic: Rgba,
    /// Opaque acrylic fallback when compositing is unavailable.
    pub acrylic_fallback: Rgba,
    /// Card / flyout surface.
    pub card: Rgba,
    /// Secondary card surface.
    pub card_secondary: Rgba,
    /// Control fill (`ControlFillColorDefault`).
    pub control: Rgba,
    /// Secondary control fill (`ControlFillColorSecondary`).
    pub control_secondary: Rgba,
    /// Control outline (`ControlStrokeColorDefault`).
    pub stroke: Rgba,
    /// Divider / secondary outline.
    pub stroke_secondary: Rgba,
    /// Primary text.
    pub text_primary: Rgba,
    /// Secondary text.
    pub text_secondary: Rgba,
    /// Disabled text.
    pub text_disabled: Rgba,
    /// Accent fill (`AccentFillColorDefault`).
    pub accent: Rgba,
    /// Accent fill, secondary tone.
    pub accent_secondary: Rgba,
    /// Text/icons drawn on top of [`Self::accent`].
    pub on_accent: Rgba,
    /// Hyperlink text.
    pub hyperlink: Rgba,
    /// Error / critical status.
    pub error: Rgba,
    /// Warning / caution status.
    pub warning: Rgba,
    /// Success status.
    pub success: Rgba,
    /// Focus visual outline.
    pub focus_stroke: Rgba,
    /// Focus visual inner stroke.
    pub focus_inner: Rgba,
    /// Drop-shadow colour.
    pub shadow: Rgba,
}

impl PaletteTokens {
    /// Fluent light palette.
    #[must_use]
    pub const fn light() -> Self {
        Self {
            background: Rgba::opaque(0xF3_F3F3),
            mica: Rgba::opaque(0xF3_F3F3),
            acrylic: Rgba::new(0xFC, 0xFC, 0xFC, 0x26),
            acrylic_fallback: Rgba::opaque(0xF9_F9F9),
            card: Rgba::new(0xFF, 0xFF, 0xFF, 0xB3),
            card_secondary: Rgba::new(0xFF, 0xFF, 0xFF, 0x80),
            control: Rgba::new(0xFF, 0xFF, 0xFF, 0xB3),
            control_secondary: Rgba::new(0xFF, 0xFF, 0xFF, 0x80),
            stroke: Rgba::new(0x00, 0x00, 0x00, 0x0F),
            stroke_secondary: Rgba::new(0x00, 0x00, 0x00, 0x09),
            text_primary: Rgba::new(0x00, 0x00, 0x00, 0xE4),
            text_secondary: Rgba::new(0x00, 0x00, 0x00, 0x9E),
            text_disabled: Rgba::new(0x00, 0x00, 0x00, 0x5C),
            accent: Rgba::opaque(0x00_5FB8),
            accent_secondary: Rgba::opaque(0x00_67C0),
            on_accent: Rgba::opaque(0xFF_FFFF),
            hyperlink: Rgba::opaque(0x00_67C0),
            error: Rgba::opaque(0xC4_2B1C),
            warning: Rgba::opaque(0x9D_5D00),
            success: Rgba::opaque(0x0F_7B0F),
            focus_stroke: Rgba::new(0x00, 0x00, 0x00, 0xE4),
            focus_inner: Rgba::new(0xFF, 0xFF, 0xFF, 0xB3),
            shadow: Rgba::new(0x00, 0x00, 0x00, 0x26),
        }
    }

    /// Fluent dark palette.
    #[must_use]
    pub const fn dark() -> Self {
        Self {
            background: Rgba::opaque(0x20_2020),
            mica: Rgba::opaque(0x20_2020),
            acrylic: Rgba::new(0x20, 0x20, 0x20, 0x80),
            acrylic_fallback: Rgba::opaque(0x2C_2C2C),
            card: Rgba::new(0xFF, 0xFF, 0xFF, 0x0D),
            card_secondary: Rgba::new(0xFF, 0xFF, 0xFF, 0x08),
            control: Rgba::new(0xFF, 0xFF, 0xFF, 0x0F),
            control_secondary: Rgba::new(0xFF, 0xFF, 0xFF, 0x1A),
            stroke: Rgba::new(0xFF, 0xFF, 0xFF, 0x12),
            stroke_secondary: Rgba::new(0xFF, 0xFF, 0xFF, 0x18),
            text_primary: Rgba::opaque(0xFF_FFFF),
            text_secondary: Rgba::new(0xFF, 0xFF, 0xFF, 0xC5),
            text_disabled: Rgba::new(0xFF, 0xFF, 0xFF, 0x5D),
            accent: Rgba::opaque(0x60_CDFF),
            accent_secondary: Rgba::opaque(0x4C_C2FF),
            on_accent: Rgba::opaque(0x00_0000),
            hyperlink: Rgba::opaque(0x99_EBFF),
            error: Rgba::opaque(0xFF_99A4),
            warning: Rgba::opaque(0xFC_E100),
            success: Rgba::opaque(0x6C_CB5F),
            focus_stroke: Rgba::opaque(0xFF_FFFF),
            focus_inner: Rgba::new(0x00, 0x00, 0x00, 0xB3),
            shadow: Rgba::new(0x00, 0x00, 0x00, 0x59),
        }
    }

    /// Fixed high-contrast palette.
    ///
    /// Opaque surfaces with full-white text/strokes and yellow focus/accent, so nothing depends on
    /// transparency or a wallpaper showing through. It deliberately ignores the user accent colour.
    #[must_use]
    pub const fn high_contrast() -> Self {
        Self {
            background: Rgba::opaque(0x00_0000),
            mica: Rgba::opaque(0x00_0000),
            acrylic: Rgba::opaque(0x00_0000),
            acrylic_fallback: Rgba::opaque(0x00_0000),
            card: Rgba::opaque(0x00_0000),
            card_secondary: Rgba::opaque(0x00_0000),
            control: Rgba::opaque(0x00_0000),
            control_secondary: Rgba::opaque(0x00_0000),
            stroke: Rgba::opaque(0xFF_FFFF),
            stroke_secondary: Rgba::opaque(0xFF_FFFF),
            text_primary: Rgba::opaque(0xFF_FFFF),
            text_secondary: Rgba::opaque(0xFF_FFFF),
            text_disabled: Rgba::opaque(0xFF_FFFF),
            accent: Rgba::opaque(0xFF_FF00),
            accent_secondary: Rgba::opaque(0xFF_FF00),
            on_accent: Rgba::opaque(0x00_0000),
            hyperlink: Rgba::opaque(0x00_FFFF),
            error: Rgba::opaque(0xFF_8080),
            warning: Rgba::opaque(0xFF_FF00),
            success: Rgba::opaque(0x00_FF00),
            focus_stroke: Rgba::opaque(0xFF_FF00),
            focus_inner: Rgba::opaque(0x00_0000),
            shadow: Rgba::opaque(0x00_0000),
        }
    }

    /// Replaces the accent family with a system accent colour.
    ///
    /// `accent_secondary` becomes a slightly darker shade and `on_accent` switches to black or white
    /// depending on the accent luminance; the hyperlink follows the accent.
    #[must_use]
    pub fn with_accent(self, accent: Rgba) -> Self {
        let opaque = Rgba { a: 0xFF, ..accent };
        let on_accent = if opaque.relative_luminance() > 0.35 {
            Rgba::opaque(0x00_0000)
        } else {
            Rgba::opaque(0xFF_FFFF)
        };
        Self {
            accent,
            accent_secondary: accent.shade(0.9),
            on_accent,
            hyperlink: accent,
            ..self
        }
    }
}

/// Corner radii, in logical points.
///
/// `medium` is the media-card radius (`Screenbox/Styles/ItemContainer.xaml:70`), `x_large` the
/// control radius (`PlaybackSpeedControl.xaml:117`), `circular` the pill radius (`App.xaml:87`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RadiusTokens {
    /// Small radius for chips and tags.
    pub small: u8,
    /// Control radius for buttons and inputs.
    pub control: u8,
    /// Media card radius.
    pub medium: u8,
    /// Dialog / flyout radius.
    pub large: u8,
    /// Large overlay radius.
    pub x_large: u8,
    /// Pill radius.
    pub circular: u8,
}

impl RadiusTokens {
    /// Fluent radius set.
    #[must_use]
    pub const fn fluent() -> Self {
        Self {
            small: 4,
            control: 4,
            medium: 8,
            large: 12,
            x_large: 16,
            circular: 99,
        }
    }
}

/// One drop shadow in the elevation ramp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShadowTokens {
    /// Vertical offset in logical points.
    pub offset_y: u8,
    /// Blur radius in logical points.
    pub blur: u8,
    /// Spread in logical points.
    pub spread: u8,
}

impl ShadowTokens {
    const fn new(offset_y: u8, blur: u8, spread: u8) -> Self {
        Self {
            offset_y,
            blur,
            spread,
        }
    }
}

/// Elevation ramp (`ThemeShadow` reference values; the colour lives in [`PaletteTokens::shadow`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElevationTokens {
    /// Resting card shadow.
    pub card: ShadowTokens,
    /// Flyout / menu shadow.
    pub flyout: ShadowTokens,
    /// Dialog shadow.
    pub dialog: ShadowTokens,
}

impl ElevationTokens {
    /// Fluent elevation ramp.
    #[must_use]
    pub const fn fluent() -> Self {
        Self {
            card: ShadowTokens::new(2, 8, 0),
            flyout: ShadowTokens::new(8, 16, 0),
            dialog: ShadowTokens::new(16, 32, 0),
        }
    }
}

/// Control heights, paddings, margins and fixed item sizes, in logical points.
///
/// Every field carries the upstream resource it was extracted from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutTokens {
    /// Small control height (`Button` min height).
    pub control_height_small: f32,
    /// Medium control height.
    pub control_height_medium: f32,
    /// Large control height.
    pub control_height_large: f32,
    /// Standard title bar height (`TitleBar_themeresources.xaml:70`).
    pub titlebar_standard_height: f32,
    /// Tall title bar height (`TitleBar_themeresources.xaml:71`).
    pub titlebar_tall_height: f32,
    /// Page header minimum height (`App.xaml:63`).
    pub page_header_min_height: f32,
    /// Content page horizontal padding (`App.xaml:72`).
    pub content_page_padding_x: f32,
    /// Content page horizontal padding in minimal mode (`App.xaml:73`).
    pub content_page_minimal_padding_x: f32,
    /// Media page horizontal padding (`App.xaml:75`).
    pub media_page_padding_x: f32,
    /// Media page horizontal padding in minimal mode (`App.xaml:76`).
    pub media_page_minimal_padding_x: f32,
    /// Medium top margin (`App.xaml:78`).
    pub top_medium_margin: f32,
    /// Large top margin (`App.xaml:79`).
    pub top_large_margin: f32,
    /// Medium bottom margin (`App.xaml:80`).
    pub bottom_medium_margin: f32,
    /// Large bottom margin (`App.xaml:81`).
    pub bottom_large_margin: f32,
    /// Bottom margin reserving room for the player bar (`App.xaml:84`).
    pub content_bottom_margin: f32,
    /// Scroll viewer bottom margin (`App.xaml:83`).
    pub content_scroll_bottom_margin: f32,
    /// Gap between settings cards (`SettingsPage.xaml:30`).
    pub settings_card_margin_bottom: f32,
    /// Grid item width (`App.xaml:66`).
    pub grid_item_width: f32,
    /// Grid item thumbnail height (`App.xaml:67`).
    pub grid_item_thumbnail_height: f32,
    /// Wide grid item width (`App.xaml:68`).
    pub wide_grid_item_width: f32,
    /// Wide grid item thumbnail height (`App.xaml:69`).
    pub wide_grid_item_thumbnail_height: f32,
    /// Standard icon size (`Styles/Icon.xaml:12`).
    pub icon_size: f32,
    /// Grid placeholder icon size (`Styles/Icon.xaml:13`).
    pub icon_placeholder_size: f32,
    /// Wide grid placeholder icon size (`Styles/Icon.xaml:14`).
    pub wide_icon_placeholder_size: f32,
    /// Empty-state icon size (`Styles/Icon.xaml:15`).
    pub no_content_icon_size: f32,
    /// Empty-state icon size in minimal mode (`Styles/Icon.xaml:16`).
    pub no_content_minimal_icon_size: f32,
    /// Progress bar track height (`Styles/Progress.xaml:9`).
    pub progress_track_height: f32,
}

impl LayoutTokens {
    /// Fluent layout constants as used upstream.
    #[must_use]
    pub const fn fluent() -> Self {
        Self {
            control_height_small: 32.0,
            control_height_medium: 40.0,
            control_height_large: 48.0,
            titlebar_standard_height: 32.0,
            titlebar_tall_height: 48.0,
            page_header_min_height: 48.0,
            content_page_padding_x: 56.0,
            content_page_minimal_padding_x: 16.0,
            media_page_padding_x: 52.0,
            media_page_minimal_padding_x: 12.0,
            top_medium_margin: 12.0,
            top_large_margin: 16.0,
            bottom_medium_margin: 12.0,
            bottom_large_margin: 16.0,
            content_bottom_margin: 148.0,
            content_scroll_bottom_margin: 142.0,
            settings_card_margin_bottom: 4.0,
            grid_item_width: 168.0,
            grid_item_thumbnail_height: 160.0,
            wide_grid_item_width: 232.0,
            wide_grid_item_thumbnail_height: 128.0,
            icon_size: 16.0,
            icon_placeholder_size: 56.0,
            wide_icon_placeholder_size: 44.0,
            no_content_icon_size: 128.0,
            no_content_minimal_icon_size: 96.0,
            progress_track_height: 2.0,
        }
    }
}

/// Focus visual geometry (`FocusVisualPrimaryThickness` / `FocusVisualSecondaryThickness`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusTokens {
    /// Outer focus outline width.
    pub stroke_width: u8,
    /// Inner focus stroke width.
    pub secondary_width: u8,
    /// Gap between the control edge and the outline.
    pub offset: u8,
    /// Focus outline corner radius.
    pub corner_radius: u8,
}

impl FocusTokens {
    /// Fluent focus ring.
    #[must_use]
    pub const fn fluent() -> Self {
        Self {
            stroke_width: 2,
            secondary_width: 1,
            offset: 2,
            corner_radius: 4,
        }
    }
}

/// Timing curve of an animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    /// Constant speed.
    Linear,
    /// `QuadraticEase EaseIn`.
    QuadraticEaseIn,
    /// `QuadraticEase EaseOut`.
    QuadraticEaseOut,
    /// `QuadraticEase EaseInOut`.
    QuadraticEaseInOut,
}

impl Easing {
    /// Evaluates the curve at `t` in `0.0..=1.0`.
    #[must_use]
    pub fn evaluate(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::QuadraticEaseIn => t * t,
            Self::QuadraticEaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::QuadraticEaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - 2.0 * (1.0 - t) * (1.0 - t)
                }
            }
        }
    }
}

/// Animation durations (milliseconds) and curves.
///
/// Upstream sources: brush transitions 83 ms (`Styles/Button.xaml:121`, `Styles/CommandBar.xaml:101`,
/// `SplitButton_themeresources.xaml:114`), fast 167 ms (`Styles/Progress.xaml:106`,
/// `PlayerPage.xaml:658`), normal 250 ms (`ControlNormalAnimationDuration` used by
/// `Styles/CommandBar.xaml:25-52`), list item 333 ms (`MediaListViewItem.xaml:266-279`), player mode
/// 240 ms (`PlayerPage.xaml:764`), controls hide 300 ms (`PlayerPage.xaml:663`), page transition
/// 500 ms (`PlayerPage.xaml:742`), long 1000 ms (`PlayerPage.xaml:251-257`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotionTokens {
    /// Brush/fill transition.
    pub brush_ms: u16,
    /// Fast enter/exit.
    pub fast_ms: u16,
    /// Standard enter/exit.
    pub normal_ms: u16,
    /// List item reveal.
    pub item_ms: u16,
    /// Player mode change.
    pub mode_ms: u16,
    /// Controls auto-hide.
    pub controls_hide_ms: u16,
    /// Page transition.
    pub page_ms: u16,
    /// Long ambient animation.
    pub long_ms: u16,
    /// Enter curve.
    pub easing_enter: Easing,
    /// Exit curve.
    pub easing_exit: Easing,
    /// Move/resize curve.
    pub easing_move: Easing,
    /// Curve for continuous motion.
    pub easing_linear: Easing,
}

impl MotionTokens {
    /// Fluent motion set.
    #[must_use]
    pub const fn fluent() -> Self {
        Self {
            brush_ms: 83,
            fast_ms: 167,
            normal_ms: 250,
            item_ms: 333,
            mode_ms: 240,
            controls_hide_ms: 300,
            page_ms: 500,
            long_ms: 1000,
            easing_enter: Easing::QuadraticEaseOut,
            easing_exit: Easing::QuadraticEaseIn,
            easing_move: Easing::QuadraticEaseInOut,
            easing_linear: Easing::Linear,
        }
    }

    /// Applies reduced-motion / disabled-animation preferences.
    ///
    /// When motion is reduced or animations are switched off, every duration becomes zero and every
    /// curve becomes linear, so animated widgets jump straight to their end state.
    #[must_use]
    pub const fn effective(self, preferences: MotionPreferences) -> Self {
        if preferences.reduce_motion || !preferences.animations_enabled {
            Self {
                brush_ms: 0,
                fast_ms: 0,
                normal_ms: 0,
                item_ms: 0,
                mode_ms: 0,
                controls_hide_ms: 0,
                page_ms: 0,
                long_ms: 0,
                easing_enter: Easing::Linear,
                easing_exit: Easing::Linear,
                easing_move: Easing::Linear,
                easing_linear: Easing::Linear,
            }
        } else {
            self
        }
    }
}

/// User motion preferences (the Linux counterpart of `UISettings.AnimationsEnabled`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotionPreferences {
    /// The user asked for reduced motion.
    pub reduce_motion: bool,
    /// Animations are enabled at all.
    pub animations_enabled: bool,
}

impl MotionPreferences {
    /// Motion allowed.
    pub const DEFAULT: Self = Self {
        reduce_motion: false,
        animations_enabled: true,
    };

    /// Reads the environment overrides `SCREENBOX_REDUCE_MOTION` and `SCREENBOX_DISABLE_ANIMATIONS`.
    ///
    /// There is no freedesktop portal key for reduced motion; GNOME keeps the setting in GSettings
    /// (`org.gnome.desktop.interface enable-animations`), which is not reachable over the portal, so the
    /// shell passes an explicit preference and this helper covers headless runs and user overrides.
    #[must_use]
    pub fn detect() -> Self {
        fn flag(name: &str) -> bool {
            matches!(
                std::env::var(name).ok().as_deref().map(str::trim),
                Some("1" | "true" | "TRUE" | "yes" | "on")
            )
        }
        Self {
            reduce_motion: flag("SCREENBOX_REDUCE_MOTION"),
            animations_enabled: !flag("SCREENBOX_DISABLE_ANIMATIONS"),
        }
    }
}

impl Default for MotionPreferences {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Navigation pane display mode derived from the window width.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MainPaneMode {
    /// Width below the compact threshold: pane hidden behind the hamburger button.
    Minimal,
    /// Width between the compact and expanded thresholds: icon-only pane.
    Compact,
    /// Width at or above the expanded threshold: full pane with labels.
    Expanded,
}

/// Layout of the media properties panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertiesLayout {
    /// Side-by-side layout (>= 720 px).
    Horizontal,
    /// Stacked layout (< 720 px).
    Vertical,
}

/// Responsive breakpoints, in logical points.
///
/// `MainPage.xaml:81` sets `CompactModeThresholdWidth="701"` and `:86`
/// `ExpandedModeThresholdWidth="1058"`; `Controls/PropertiesView.xaml:50` switches to the horizontal
/// properties layout at `MinWindowWidth="720"`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BreakpointTokens {
    /// Width at which the pane leaves minimal mode.
    pub main_compact_min_width: f32,
    /// Width at which the pane expands to labels.
    pub main_expanded_min_width: f32,
    /// Width at which the properties panel is horizontal.
    pub properties_horizontal_min_width: f32,
    /// Width at which the properties panel is vertical.
    pub properties_vertical_min_width: f32,
}

impl BreakpointTokens {
    /// Upstream breakpoints.
    #[must_use]
    pub const fn fluent() -> Self {
        Self {
            main_compact_min_width: 701.0,
            main_expanded_min_width: 1058.0,
            properties_horizontal_min_width: 720.0,
            properties_vertical_min_width: 0.0,
        }
    }

    /// Navigation pane mode for a window width.
    #[must_use]
    pub fn main_pane_mode(self, width: f32) -> MainPaneMode {
        if width >= self.main_expanded_min_width {
            MainPaneMode::Expanded
        } else if width >= self.main_compact_min_width {
            MainPaneMode::Compact
        } else {
            MainPaneMode::Minimal
        }
    }

    /// Properties panel layout for a window width.
    #[must_use]
    pub fn properties_layout(self, width: f32) -> PropertiesLayout {
        if width >= self.properties_horizontal_min_width {
            PropertiesLayout::Horizontal
        } else {
            PropertiesLayout::Vertical
        }
    }
}

/// Every design token, in one serialisable bundle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignTokens {
    /// Fluent light palette.
    pub palette_light: PaletteTokens,
    /// Fluent dark palette.
    pub palette_dark: PaletteTokens,
    /// Fixed high-contrast palette.
    pub palette_high_contrast: PaletteTokens,
    /// Corner radii.
    pub radii: RadiusTokens,
    /// Elevation ramp.
    pub elevation: ElevationTokens,
    /// Control heights, paddings and item sizes.
    pub layout: LayoutTokens,
    /// Focus ring geometry.
    pub focus: FocusTokens,
    /// Animation durations and curves.
    pub motion: MotionTokens,
    /// Responsive breakpoints.
    pub breakpoints: BreakpointTokens,
}

impl DesignTokens {
    /// The full Fluent token set used by the port.
    #[must_use]
    pub const fn fluent() -> Self {
        Self {
            palette_light: PaletteTokens::light(),
            palette_dark: PaletteTokens::dark(),
            palette_high_contrast: PaletteTokens::high_contrast(),
            radii: RadiusTokens::fluent(),
            elevation: ElevationTokens::fluent(),
            layout: LayoutTokens::fluent(),
            focus: FocusTokens::fluent(),
            motion: MotionTokens::fluent(),
            breakpoints: BreakpointTokens::fluent(),
        }
    }
}

/// The canonical token set.
pub const DESIGN_TOKENS: DesignTokens = DesignTokens::fluent();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_through_serde() {
        let colour = Rgba::from_hex(0x12_345678);
        let json = serde_json::to_string(&colour).expect("serialise");
        assert_eq!(json, "\"#12345678\"");
        let back: Rgba = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(back, colour);
    }

    #[test]
    fn short_hex_is_opaque() {
        let colour: Rgba = serde_json::from_str("\"#005FB8\"").expect("deserialise");
        assert_eq!(colour, Rgba::opaque(0x00_5FB8));
        assert_eq!(colour.a, 0xFF);
    }

    #[test]
    fn bad_hex_is_rejected() {
        assert!(serde_json::from_str::<Rgba>("\"#12345\"").is_err());
        assert!(serde_json::from_str::<Rgba>("\"not-a-colour\"").is_err());
    }

    #[test]
    fn light_text_meets_wcag_aa_on_background() {
        let palette = PaletteTokens::light();
        let background = palette.background;
        for text in [palette.text_primary, palette.text_secondary] {
            let composited = text.composite_over(background);
            let ratio = composited.contrast_ratio(background);
            assert!(ratio >= 4.5, "light contrast {ratio} for {text:?}");
        }
        for status in [palette.error, palette.warning, palette.success, palette.hyperlink] {
            let ratio = status.contrast_ratio(background);
            assert!(ratio >= 4.5, "light status contrast {ratio} for {status:?}");
        }
        assert!(palette.on_accent.contrast_ratio(palette.accent) >= 4.5);
    }

    #[test]
    fn dark_text_meets_wcag_aa_on_background() {
        let palette = PaletteTokens::dark();
        let background = palette.background;
        for text in [palette.text_primary, palette.text_secondary] {
            let composited = text.composite_over(background);
            let ratio = composited.contrast_ratio(background);
            assert!(ratio >= 4.5, "dark contrast {ratio} for {text:?}");
        }
        for status in [palette.error, palette.warning, palette.success, palette.hyperlink] {
            let ratio = status.contrast_ratio(background);
            assert!(ratio >= 4.5, "dark status contrast {ratio} for {status:?}");
        }
        assert!(palette.on_accent.contrast_ratio(palette.accent) >= 4.5);
    }

    #[test]
    fn high_contrast_meets_wcag_aaa() {
        let palette = PaletteTokens::high_contrast();
        let background = palette.background;
        for text in [
            palette.text_primary,
            palette.text_secondary,
            palette.hyperlink,
            palette.error,
            palette.success,
            palette.warning,
            palette.accent,
        ] {
            let ratio = text.contrast_ratio(background);
            assert!(ratio >= 7.0, "high-contrast ratio {ratio} for {text:?}");
        }
        assert!(palette.on_accent.contrast_ratio(palette.accent) >= 7.0);
        assert!(palette.stroke.contrast_ratio(background) >= 7.0);
        assert_eq!(palette.background.a, 0xFF, "high contrast must be opaque");
    }

    #[test]
    fn accent_override_derives_matching_family() {
        let palette = PaletteTokens::dark().with_accent(Rgba::opaque(0x00_5FB8));
        assert_eq!(palette.accent, Rgba::opaque(0x00_5FB8));
        assert_eq!(palette.hyperlink, palette.accent);
        assert!(palette.on_accent.contrast_ratio(palette.accent) >= 4.5);
        assert!(palette.accent_secondary.r < palette.accent.r || palette.accent.r == 0);
    }

    #[test]
    fn motion_is_zeroed_when_reduced_or_disabled() {
        let motion = MotionTokens::fluent();
        let reduced = motion.effective(MotionPreferences {
            reduce_motion: true,
            animations_enabled: true,
        });
        assert_eq!(reduced.normal_ms, 0);
        assert_eq!(reduced.easing_enter, Easing::Linear);

        let disabled = motion.effective(MotionPreferences {
            reduce_motion: false,
            animations_enabled: false,
        });
        assert_eq!(disabled.page_ms, 0);
        assert_eq!(disabled.easing_move, Easing::Linear);

        assert_eq!(motion.effective(MotionPreferences::default()), motion);
    }

    #[test]
    fn easing_hits_its_endpoints() {
        for easing in [
            Easing::Linear,
            Easing::QuadraticEaseIn,
            Easing::QuadraticEaseOut,
            Easing::QuadraticEaseInOut,
        ] {
            assert!((easing.evaluate(0.0) - 0.0).abs() < f32::EPSILON);
            assert!((easing.evaluate(1.0) - 1.0).abs() < f32::EPSILON);
        }
        assert!((Easing::Linear.evaluate(0.5) - 0.5).abs() < 1e-6);
        assert!((Easing::QuadraticEaseInOut.evaluate(0.5) - 0.5).abs() < 1e-6);
        assert!((Easing::QuadraticEaseIn.evaluate(0.5) - 0.25).abs() < 1e-6);
        assert!((Easing::QuadraticEaseOut.evaluate(0.5) - 0.75).abs() < 1e-6);
        // Clamping keeps out-of-range inputs inside the curve.
        assert!((Easing::QuadraticEaseIn.evaluate(-1.0) - 0.0).abs() < f32::EPSILON);
        assert!((Easing::QuadraticEaseOut.evaluate(2.0) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn breakpoints_classify_widths() {
        let breakpoints = BreakpointTokens::fluent();
        assert_eq!(breakpoints.main_pane_mode(700.0), MainPaneMode::Minimal);
        assert_eq!(breakpoints.main_pane_mode(701.0), MainPaneMode::Compact);
        assert_eq!(breakpoints.main_pane_mode(1057.9), MainPaneMode::Compact);
        assert_eq!(breakpoints.main_pane_mode(1058.0), MainPaneMode::Expanded);
        assert_eq!(breakpoints.properties_layout(719.0), PropertiesLayout::Vertical);
        assert_eq!(breakpoints.properties_layout(720.0), PropertiesLayout::Horizontal);
    }

    #[test]
    fn design_tokens_round_trip_through_json() {
        let json = serde_json::to_string(&DESIGN_TOKENS).expect("serialise");
        let back: DesignTokens = serde_json::from_str(&json).expect("deserialise");
        assert_eq!(back, DESIGN_TOKENS);
    }
}
