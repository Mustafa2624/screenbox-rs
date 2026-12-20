//! P6-B1 bridge test: `General/Theme` (core settings) drives the UI theme live.
//!
//! `screenbox-ui` cannot depend on `screenbox-core`, so the mapping between the persisted
//! `ElementTheme` integer and the UI's `Theme` is verified here, in the crate that owns both.

use screenbox_core::enums::{ElementTheme, PersistedEnum};
use screenbox_core::state::GeneralSettingsContext;
use screenbox_core::testing::MemorySettingsStorage;
use screenbox_ui::theme::{Contrast, ResolvedTheme, SystemAppearance, Theme, ThemeTokens};

fn context() -> GeneralSettingsContext {
    GeneralSettingsContext::new(MemorySettingsStorage::new(), None)
}

#[test]
fn element_theme_round_trips_through_the_ui_theme() {
    for (element, ui) in [
        (ElementTheme::Default, Theme::System),
        (ElementTheme::Light, Theme::Light),
        (ElementTheme::Dark, Theme::Dark),
    ] {
        assert_eq!(Theme::from_setting_i32(element.to_i32()), ui);
        assert_eq!(ui.to_setting_i32(), element.to_i32());
    }
}

#[test]
fn stored_setting_drives_the_resolved_tokens() {
    let mut settings = context();
    assert_eq!(settings.theme(), ElementTheme::Default);
    assert_eq!(Theme::from_setting_i32(settings.theme().to_i32()), Theme::System);

    assert!(settings.set_theme(ElementTheme::Dark));
    let theme = Theme::from_setting_i32(settings.theme().to_i32());
    assert_eq!(theme, Theme::Dark);
    let tokens = ThemeTokens::resolve(theme, SystemAppearance::default());
    assert_eq!(tokens.theme, ResolvedTheme::Dark);

    assert!(settings.set_theme(ElementTheme::Light));
    let theme = Theme::from_setting_i32(settings.theme().to_i32());
    assert_eq!(theme, Theme::Light);
    let tokens = ThemeTokens::resolve(theme, SystemAppearance::default());
    assert_eq!(tokens.theme, ResolvedTheme::Light);

    assert!(settings.set_theme(ElementTheme::Default));
    let theme = Theme::from_setting_i32(settings.theme().to_i32());
    assert_eq!(theme, Theme::System);
    let dark_desktop = SystemAppearance {
        color_scheme: screenbox_ui::theme::ColorScheme::PreferDark,
        ..Default::default()
    };
    assert_eq!(
        ThemeTokens::resolve(theme, dark_desktop).theme,
        ResolvedTheme::Dark
    );
    assert_eq!(
        ThemeTokens::resolve(theme, SystemAppearance::default()).theme,
        ResolvedTheme::Light
    );
}

#[test]
fn setting_change_is_observable_by_the_shell() {
    let mut settings = context();
    let mut applied = Vec::new();
    for element in [
        ElementTheme::Dark,
        ElementTheme::Light,
        ElementTheme::Default,
        ElementTheme::Dark,
    ] {
        settings.set_theme(element);
        let theme = Theme::from_setting_i32(settings.theme().to_i32());
        applied.push(ThemeTokens::resolve(theme, SystemAppearance::default()).theme);
    }
    assert_eq!(
        applied,
        vec![
            ResolvedTheme::Dark,
            ResolvedTheme::Light,
            ResolvedTheme::Light,
            ResolvedTheme::Dark
        ]
    );
}

#[test]
fn high_contrast_overrides_the_persisted_theme() {
    let mut settings = context();
    settings.set_theme(ElementTheme::Light);
    let theme = Theme::from_setting_i32(settings.theme().to_i32());
    let appearance = SystemAppearance {
        contrast: Contrast::High,
        ..Default::default()
    };
    let tokens = ThemeTokens::resolve(theme, appearance);
    assert!(tokens.is_high_contrast());
    assert_eq!(tokens.theme, ResolvedTheme::Light);
    assert_eq!(
        tokens.palette,
        screenbox_ui::tokens::PaletteTokens::high_contrast()
    );
}
