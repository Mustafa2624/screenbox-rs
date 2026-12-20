//! Bundled fonts and egui font registration for the Fluent UI layer.
//!
//! Two upstream icon fonts (Screenbox Fluent Icons / MDL2 Assets), the MIT-licensed Fluent
//! System Icons fallback and the SIL OFL Inter variable UI font are embedded in the binary
//! and registered as distinct egui families so private-use-area codepoints cannot collide.

use std::sync::{Arc, OnceLock};

use egui::epaint::text::VariationCoords;
use egui::{Context, FontData, FontDefinitions, FontFamily, FontTweak};
use serde::{Deserialize, Serialize};

const INTER_BYTES: &[u8] = include_bytes!("../../../assets/fonts/InterVariable.ttf");
const FLUENT_ICONS_BYTES: &[u8] = include_bytes!("../../../assets/fonts/ScreenboxFluentIcons.ttf");
const MDL2_ASSETS_BYTES: &[u8] = include_bytes!("../../../assets/fonts/ScreenboxMDL2Assets.ttf");
const FLUENT_SYSTEM_ICONS_BYTES: &[u8] =
    include_bytes!("../../../assets/fonts/FluentSystemIcons-Regular.ttf");

/// UI font family name for regular-weight Inter.
pub const INTER_REGULAR_FAMILY: &str = "Inter Regular";
/// UI font family name for medium-weight Inter.
pub const INTER_MEDIUM_FAMILY: &str = "Inter Medium";
/// UI font family name for semibold-weight Inter.
pub const INTER_SEMIBOLD_FAMILY: &str = "Inter SemiBold";
/// UI font family name for bold-weight Inter.
pub const INTER_BOLD_FAMILY: &str = "Inter Bold";
/// egui family name for the upstream Screenbox Fluent Icons font.
pub const FLUENT_ICONS_FAMILY: &str = "Screenbox Fluent Icons";
/// egui family name for the upstream Screenbox MDL2 Assets font.
pub const MDL2_ASSETS_FAMILY: &str = "Screenbox MDL2 Assets";
/// egui family name for the Fluent System Icons fallback font.
pub const FLUENT_SYSTEM_ICONS_FAMILY: &str = "Fluent System Icons";

/// Weight of the bundled Inter variable font.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontWeight {
    /// 400: body text.
    Regular,
    /// 500: medium emphasis.
    Medium,
    /// 600: Fluent semibold headings and strong body text.
    SemiBold,
    /// 700: strong emphasis.
    Bold,
}

impl FontWeight {
    /// Every bundled weight in ascending order.
    pub const ALL: [Self; 4] = [Self::Regular, Self::Medium, Self::SemiBold, Self::Bold];

    /// OpenType `wght` axis value in design units.
    #[must_use]
    pub const fn wght(self) -> f32 {
        match self {
            Self::Regular => 400.0,
            Self::Medium => 500.0,
            Self::SemiBold => 600.0,
            Self::Bold => 700.0,
        }
    }

    /// egui named family registered for this weight.
    #[must_use]
    pub const fn family_name(self) -> &'static str {
        match self {
            Self::Regular => INTER_REGULAR_FAMILY,
            Self::Medium => INTER_MEDIUM_FAMILY,
            Self::SemiBold => INTER_SEMIBOLD_FAMILY,
            Self::Bold => INTER_BOLD_FAMILY,
        }
    }

    const fn data_name(self) -> &'static str {
        match self {
            Self::Regular => "Inter-Regular",
            Self::Medium => "Inter-Medium",
            Self::SemiBold => "Inter-SemiBold",
            Self::Bold => "Inter-Bold",
        }
    }
}

/// Bundled font that supplies an icon glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconFont {
    /// Upstream `ScreenboxFluentIcons.ttf`.
    FluentIcons,
    /// Upstream `ScreenboxMDL2Assets.ttf`.
    Mdl2Assets,
    /// MIT-licensed Fluent System Icons fallback.
    FluentSystemIcons,
}

impl IconFont {
    /// Every bundled icon font.
    pub const ALL: [Self; 3] = [Self::FluentIcons, Self::Mdl2Assets, Self::FluentSystemIcons];

    /// egui family name for this icon font.
    #[must_use]
    pub const fn family_name(self) -> &'static str {
        match self {
            Self::FluentIcons => FLUENT_ICONS_FAMILY,
            Self::Mdl2Assets => MDL2_ASSETS_FAMILY,
            Self::FluentSystemIcons => FLUENT_SYSTEM_ICONS_FAMILY,
        }
    }

    const fn data_name(self) -> &'static str {
        match self {
            Self::FluentIcons => "ScreenboxFluentIcons",
            Self::Mdl2Assets => "ScreenboxMDL2Assets",
            Self::FluentSystemIcons => "FluentSystemIcons",
        }
    }
}

/// Build font definitions with the bundled UI and icon fonts registered.
///
/// Icon fonts each get their own family, so their private-use-area codepoints never
/// fall through into a different icon font.
#[must_use]
pub fn font_definitions() -> FontDefinitions {
    let mut definitions = FontDefinitions::default();

    for weight in FontWeight::ALL {
        let data = FontData::from_static(INTER_BYTES).tweak(FontTweak {
            coords: VariationCoords::new([(b"wght", weight.wght())]),
            ..Default::default()
        });
        definitions
            .font_data
            .insert(weight.data_name().to_owned(), Arc::new(data));

        let mut fallbacks = vec![weight.data_name().to_owned()];
        if weight != FontWeight::Regular {
            fallbacks.push(FontWeight::Regular.data_name().to_owned());
        }
        definitions
            .families
            .insert(FontFamily::Name(Arc::from(weight.family_name())), fallbacks);
    }

    if let Some(proportional) = definitions.families.get_mut(&FontFamily::Proportional) {
        proportional.insert(0, FontWeight::Regular.data_name().to_owned());
    } else {
        definitions.families.insert(
            FontFamily::Proportional,
            vec![FontWeight::Regular.data_name().to_owned()],
        );
    }

    let icon_fonts = [
        (IconFont::FluentIcons, FLUENT_ICONS_BYTES),
        (IconFont::Mdl2Assets, MDL2_ASSETS_BYTES),
        (IconFont::FluentSystemIcons, FLUENT_SYSTEM_ICONS_BYTES),
    ];
    for (font, bytes) in icon_fonts {
        definitions.font_data.insert(
            font.data_name().to_owned(),
            Arc::new(FontData::from_static(bytes)),
        );
        definitions.families.insert(
            FontFamily::Name(Arc::from(font.family_name())),
            vec![font.data_name().to_owned()],
        );
    }

    definitions
}

/// Register the bundled fonts on an egui context.
pub fn install(ctx: &Context) {
    ctx.set_fonts(font_definitions());
}

fn cached_family(cell: &'static OnceLock<FontFamily>, name: &'static str) -> FontFamily {
    cell.get_or_init(|| FontFamily::Name(Arc::from(name))).clone()
}

/// Cached egui family for the given Inter weight.
#[must_use]
pub fn ui_family(weight: FontWeight) -> FontFamily {
    static REGULAR: OnceLock<FontFamily> = OnceLock::new();
    static MEDIUM: OnceLock<FontFamily> = OnceLock::new();
    static SEMIBOLD: OnceLock<FontFamily> = OnceLock::new();
    static BOLD: OnceLock<FontFamily> = OnceLock::new();
    match weight {
        FontWeight::Regular => cached_family(&REGULAR, INTER_REGULAR_FAMILY),
        FontWeight::Medium => cached_family(&MEDIUM, INTER_MEDIUM_FAMILY),
        FontWeight::SemiBold => cached_family(&SEMIBOLD, INTER_SEMIBOLD_FAMILY),
        FontWeight::Bold => cached_family(&BOLD, INTER_BOLD_FAMILY),
    }
}

/// Cached egui family for the given icon font.
#[must_use]
pub fn icon_family(font: IconFont) -> FontFamily {
    static FLUENT: OnceLock<FontFamily> = OnceLock::new();
    static MDL2: OnceLock<FontFamily> = OnceLock::new();
    static FSI: OnceLock<FontFamily> = OnceLock::new();
    match font {
        IconFont::FluentIcons => cached_family(&FLUENT, FLUENT_ICONS_FAMILY),
        IconFont::Mdl2Assets => cached_family(&MDL2, MDL2_ASSETS_FAMILY),
        IconFont::FluentSystemIcons => cached_family(&FSI, FLUENT_SYSTEM_ICONS_FAMILY),
    }
}
