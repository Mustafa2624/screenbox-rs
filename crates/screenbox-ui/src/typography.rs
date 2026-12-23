//! Fluent type ramp, mapped onto the bundled Inter variable font.
//!
//! The ramp is the WinUI 3 / Fluent 2 text style set (Caption, Body, BodyStrong, Subtitle, Title,
//! TitleLarge, Display). The upstream application consumes the WinUI styles directly and only
//! overrides a few sizes: `App.xaml:59` (top navigation item 18), `App.xaml:60` (title medium 32)
//! and `App.xaml:110-115` (`TitleMediumTextBlockStyle`); icon and empty-state sizes come from
//! `Styles/Icon.xaml:12-16` and `Controls/ErrorInfo.xaml:30-33`. Every role below is therefore the
//! standard Fluent value, set in Inter at the matching weight.

use egui::{Context, FontFamily, FontId, RichText, TextFormat, TextStyle as EguiTextStyle};

use crate::fonts::{FontWeight, ui_family};

/// Named text roles of the Fluent type ramp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextRole {
    /// Small labels and captions.
    Caption,
    /// Default body copy.
    Body,
    /// Emphasised body copy.
    BodyStrong,
    /// Section subtitles.
    Subtitle,
    /// Page titles.
    Title,
    /// Large page titles.
    TitleLarge,
    /// Hero / landing headings.
    Display,
}

impl TextRole {
    /// Every role, from smallest to largest.
    pub const ALL: [Self; 7] = [
        Self::Caption,
        Self::Body,
        Self::BodyStrong,
        Self::Subtitle,
        Self::Title,
        Self::TitleLarge,
        Self::Display,
    ];

    /// Metrics and weight of this role.
    #[must_use]
    pub const fn style(self) -> TextStyle {
        match self {
            Self::Caption => TextStyle::new(self, 12.0, 16.0, FontWeight::Regular),
            Self::Body => TextStyle::new(self, 14.0, 20.0, FontWeight::Regular),
            Self::BodyStrong => TextStyle::new(self, 14.0, 20.0, FontWeight::SemiBold),
            Self::Subtitle => TextStyle::new(self, 20.0, 28.0, FontWeight::SemiBold),
            Self::Title => TextStyle::new(self, 28.0, 36.0, FontWeight::SemiBold),
            Self::TitleLarge => TextStyle::new(self, 40.0, 52.0, FontWeight::SemiBold),
            Self::Display => TextStyle::new(self, 68.0, 92.0, FontWeight::SemiBold),
        }
    }
}

/// Concrete typography metrics for one role, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    /// Role this style belongs to.
    pub role: TextRole,
    /// Font size in logical pixels.
    pub size_px: f32,
    /// Recommended line height in logical pixels.
    pub line_height_px: f32,
    /// Inter weight.
    pub weight: FontWeight,
}

impl TextStyle {
    const fn new(role: TextRole, size_px: f32, line_height_px: f32, weight: FontWeight) -> Self {
        Self {
            role,
            size_px,
            line_height_px,
            weight,
        }
    }

    /// Egui font id for this style (family depends on the weight).
    #[must_use]
    pub fn font_id(&self) -> FontId {
        FontId::new(self.size_px, ui_family(self.weight))
    }

    /// Styled rich text using this style's font, size and line height.
    #[must_use]
    pub fn rich_text(&self, text: impl Into<String>) -> RichText {
        RichText::new(text)
            .font(self.font_id())
            .line_height(Some(self.line_height_px))
    }

    /// A `TextFormat` for laying out runs of text with this style.
    #[must_use]
    pub fn text_format(&self, color: egui::Color32) -> TextFormat {
        TextFormat {
            font_id: self.font_id(),
            line_height: Some(self.line_height_px),
            color,
            ..Default::default()
        }
    }

    /// The egui family for this style.
    #[must_use]
    pub fn family(&self) -> FontFamily {
        ui_family(self.weight)
    }
}

/// Upstream `TitleMediumTextBlockStyle` (`App.xaml:60,110-115`): Inter SemiBold 32/40, used by
/// page headers and placeholder page titles.
#[must_use]
pub const fn page_title_style() -> TextStyle {
    TextStyle::new(TextRole::Title, 32.0, 40.0, FontWeight::SemiBold)
}

/// The complete type ramp, smallest to largest.
pub const TYPE_RAMP: [TextStyle; 7] = [
    TextRole::Caption.style(),
    TextRole::Body.style(),
    TextRole::BodyStrong.style(),
    TextRole::Subtitle.style(),
    TextRole::Title.style(),
    TextRole::TitleLarge.style(),
    TextRole::Display.style(),
];

/// Maps egui's built-in text styles onto the Fluent ramp.
///
/// `Small` becomes `Caption`, `Body` stays `Body`, `Button` uses `BodyStrong`, `Heading` uses
/// `Title`; `Monospace` is left untouched (it is the debugging/code face, not part of the UI ramp).
/// The named styles `"BodyStrong"`, `"Subtitle"`, `"TitleLarge"` and `"Display"` are registered as
/// well so widgets can request any role directly.
pub fn apply_text_styles(ctx: &Context) {
    ctx.all_styles_mut(|style| {
        let mut insert = |name: EguiTextStyle, role: TextRole| {
            style.text_styles.insert(name, role.style().font_id());
        };
        insert(EguiTextStyle::Small, TextRole::Caption);
        insert(EguiTextStyle::Body, TextRole::Body);
        insert(EguiTextStyle::Button, TextRole::BodyStrong);
        insert(EguiTextStyle::Heading, TextRole::Title);
        insert(EguiTextStyle::Name("BodyStrong".into()), TextRole::BodyStrong);
        insert(EguiTextStyle::Name("Subtitle".into()), TextRole::Subtitle);
        insert(EguiTextStyle::Name("TitleLarge".into()), TextRole::TitleLarge);
        insert(EguiTextStyle::Name("Display".into()), TextRole::Display);
        // WinUI `ToolTip` timing (plan § Design & icon contract): 400 ms before the first tooltip
        // and 100 ms grace while moving between items.
        style.interaction.tooltip_delay = 0.4;
        style.interaction.tooltip_grace_time = 0.1;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_matches_fluent_values() {
        let expected = [
            (TextRole::Caption, 12.0, 16.0, FontWeight::Regular),
            (TextRole::Body, 14.0, 20.0, FontWeight::Regular),
            (TextRole::BodyStrong, 14.0, 20.0, FontWeight::SemiBold),
            (TextRole::Subtitle, 20.0, 28.0, FontWeight::SemiBold),
            (TextRole::Title, 28.0, 36.0, FontWeight::SemiBold),
            (TextRole::TitleLarge, 40.0, 52.0, FontWeight::SemiBold),
            (TextRole::Display, 68.0, 92.0, FontWeight::SemiBold),
        ];
        assert_eq!(TYPE_RAMP.len(), expected.len());
        for (style, (role, size, line_height, weight)) in TYPE_RAMP.iter().zip(expected) {
            assert_eq!(style.role, role);
            assert_eq!(style.size_px, size);
            assert_eq!(style.line_height_px, line_height);
            assert_eq!(style.weight, weight);
        }
    }

    #[test]
    fn line_height_is_larger_than_font_size() {
        for style in TYPE_RAMP {
            assert!(style.line_height_px > style.size_px, "{style:?}");
        }
    }

    #[test]
    fn font_id_uses_the_weight_family() {
        let strong = TextRole::BodyStrong.style();
        assert_eq!(strong.font_id().size, 14.0);
        assert_eq!(strong.font_id().family, ui_family(FontWeight::SemiBold));
        assert_eq!(strong.text_format(egui::Color32::WHITE).line_height, Some(20.0));
    }
}
