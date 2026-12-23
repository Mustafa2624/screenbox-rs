//! Theme resolution: the `General/Theme` setting, the Linux system appearance and the resolved
//! per-frame token set.
//!
//! The shell persists `ElementTheme` (Default = follow system, Light, Dark) under `General/Theme`;
//! this module maps the integer setting onto [`Theme`] without depending on the domain crate.
//! [`Theme::System`] follows the freedesktop appearance portal
//! (`org.freedesktop.portal.Settings` keys `color-scheme`, `accent-color`, `contrast`) and falls
//! back to light when the portal is unavailable. Resolving a [`ThemeTokens`] never allocates, so it
//! is safe to call every frame.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::tokens::{
    BreakpointTokens, DESIGN_TOKENS, ElevationTokens, FocusTokens, LayoutTokens, MotionPreferences,
    MotionTokens, PaletteTokens, RadiusTokens, Rgba,
};

/// The user's theme setting (`General/Theme`, `Windows.UI.Xaml.ElementTheme`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Always light.
    Light,
    /// Always dark.
    Dark,
    /// Follow the desktop's colour scheme.
    System,
}

impl Theme {
    /// Every setting value.
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    /// Maps the integer stored under `General/Theme`: `0` Default/System, `1` Light, `2` Dark.
    #[must_use]
    pub const fn from_setting_i32(value: i32) -> Self {
        match value {
            1 => Self::Light,
            2 => Self::Dark,
            _ => Self::System,
        }
    }

    /// Maps the setting back to its stored `ElementTheme` integer.
    #[must_use]
    pub const fn to_setting_i32(self) -> i32 {
        match self {
            Self::System => 0,
            Self::Light => 1,
            Self::Dark => 2,
        }
    }

    /// Maps the settings key name (`Light`, `Dark`, `Default`/`System`).
    #[must_use]
    pub fn from_setting_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "system" | "default" | "auto" => Some(Self::System),
            _ => None,
        }
    }

    /// Resolves the theme against the current system appearance.
    #[must_use]
    pub const fn resolve(self, system: SystemAppearance) -> ResolvedTheme {
        match self {
            Self::Light => ResolvedTheme::Light,
            Self::Dark => ResolvedTheme::Dark,
            Self::System => system.color_scheme.resolved(),
        }
    }
}

/// The concrete theme after resolving [`Theme::System`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolvedTheme {
    /// Light palette.
    Light,
    /// Dark palette.
    Dark,
}

impl ResolvedTheme {
    /// The egui counterpart.
    #[must_use]
    pub const fn egui_theme(self) -> egui::Theme {
        match self {
            Self::Light => egui::Theme::Light,
            Self::Dark => egui::Theme::Dark,
        }
    }
}

/// The desktop's colour-scheme preference from `org.freedesktop.appearance color-scheme`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ColorScheme {
    /// No preference (`0`), or unknown: light is the default.
    #[default]
    NoPreference,
    /// Prefer dark (`1`).
    PreferDark,
    /// Prefer light (`2`).
    PreferLight,
}

impl ColorScheme {
    /// Parses the portal's `u32` value (`0` no preference, `1` prefer dark, `2` prefer light).
    #[must_use]
    pub const fn from_portal_value(value: u32) -> Self {
        match value {
            1 => Self::PreferDark,
            2 => Self::PreferLight,
            _ => Self::NoPreference,
        }
    }

    /// The resolved light/dark theme.
    #[must_use]
    pub const fn resolved(self) -> ResolvedTheme {
        match self {
            Self::PreferDark => ResolvedTheme::Dark,
            Self::NoPreference | Self::PreferLight => ResolvedTheme::Light,
        }
    }
}

/// The desktop's contrast preference from `org.freedesktop.appearance contrast`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Contrast {
    /// Normal contrast (`0`, or unknown).
    #[default]
    Normal,
    /// More contrast requested (`1`).
    High,
}

impl Contrast {
    /// Parses the portal's `u32` value (`0` no preference, `1` more).
    #[must_use]
    pub const fn from_portal_value(value: u32) -> Self {
        match value {
            1 => Self::High,
            _ => Self::Normal,
        }
    }
}

/// System appearance read from the desktop portal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SystemAppearance {
    /// Colour-scheme preference.
    pub color_scheme: ColorScheme,
    /// System accent colour, if the desktop exports one.
    pub accent: Option<Rgba>,
    /// Contrast preference.
    pub contrast: Contrast,
    /// Reduced-motion / animation preference.
    pub motion: MotionPreferences,
}

impl SystemAppearance {
    /// Builds an appearance from portal values.
    #[must_use]
    pub fn from_portal_values(
        color_scheme: Option<u32>,
        accent: Option<Rgba>,
        contrast: Option<u32>,
        motion: MotionPreferences,
    ) -> Self {
        Self {
            color_scheme: color_scheme
                .map(ColorScheme::from_portal_value)
                .unwrap_or_default(),
            accent,
            contrast: contrast.map(Contrast::from_portal_value).unwrap_or_default(),
            motion,
        }
    }
}

/// All design tokens resolved for one theme and system appearance.
///
/// `Copy` and heap-free: resolving it per frame costs nothing beyond a few palette copies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeTokens {
    /// Resolved light/dark theme.
    pub theme: ResolvedTheme,
    /// Contrast mode in effect (high contrast overrides the palette).
    pub contrast: Contrast,
    /// Active palette (light, dark or the fixed high-contrast one).
    pub palette: PaletteTokens,
    /// Corner radii.
    pub radii: RadiusTokens,
    /// Elevation ramp.
    pub elevation: ElevationTokens,
    /// Layout constants.
    pub layout: LayoutTokens,
    /// Focus geometry.
    pub focus: FocusTokens,
    /// Motion timings, already zeroed when motion is reduced or disabled.
    pub motion: MotionTokens,
    /// The motion preferences the tokens were resolved for (normal / reduced / disabled).
    /// Transitions use the zeroed `motion` durations, while essential progress indicators keep
    /// animating under reduced motion (at a calmer cadence) and only stop when animations are
    /// disabled.
    pub motion_preferences: MotionPreferences,
    /// Responsive breakpoints.
    pub breakpoints: BreakpointTokens,
}

impl ThemeTokens {
    /// Resolves the token set for `theme` under `appearance`.
    #[must_use]
    pub fn resolve(theme: Theme, appearance: SystemAppearance) -> Self {
        let resolved = theme.resolve(appearance);
        let (contrast, palette) = if appearance.contrast == Contrast::High {
            (Contrast::High, PaletteTokens::high_contrast())
        } else {
            let base = match resolved {
                ResolvedTheme::Light => PaletteTokens::light(),
                ResolvedTheme::Dark => PaletteTokens::dark(),
            };
            let palette = match appearance.accent {
                Some(accent) => base.with_accent(accent),
                None => base,
            };
            (Contrast::Normal, palette)
        };
        Self {
            theme: resolved,
            contrast,
            palette,
            radii: DESIGN_TOKENS.radii,
            elevation: DESIGN_TOKENS.elevation,
            layout: DESIGN_TOKENS.layout,
            focus: DESIGN_TOKENS.focus,
            motion: DESIGN_TOKENS.motion.effective(appearance.motion),
            motion_preferences: appearance.motion,
            breakpoints: DESIGN_TOKENS.breakpoints,
        }
    }

    /// `true` when the fixed high-contrast palette is active.
    #[must_use]
    pub const fn is_high_contrast(&self) -> bool {
        matches!(self.contrast, Contrast::High)
    }

    /// `true` when animations are disabled entirely (no ambient progress motion, no repaint).
    ///
    /// Reduced motion still keeps essential progress indicators moving at a slower, calmer
    /// cadence; only `animations_enabled == false` freezes them.
    #[must_use]
    pub const fn is_static(&self) -> bool {
        !self.motion_preferences.animations_enabled
    }

    /// `true` when reduced motion is requested (transitions instant, progress animation calmer).
    #[must_use]
    pub const fn is_reduced_motion(&self) -> bool {
        self.motion_preferences.reduce_motion && self.motion_preferences.animations_enabled
    }

    /// The egui `Theme` matching the resolved appearance.
    #[must_use]
    pub const fn egui_theme(&self) -> egui::Theme {
        self.theme.egui_theme()
    }
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self::resolve(Theme::System, SystemAppearance::default())
    }
}

/// Current theme setting plus the last observed system appearance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeState {
    /// The user's theme setting.
    pub theme: Theme,
    /// Latest system appearance.
    pub system: SystemAppearance,
}

impl Default for ThemeState {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            system: SystemAppearance::default(),
        }
    }
}

impl ThemeState {
    /// Builds a state.
    #[must_use]
    pub const fn new(theme: Theme, system: SystemAppearance) -> Self {
        Self { theme, system }
    }

    /// Resolves the current tokens.
    #[must_use]
    pub fn tokens(&self) -> ThemeTokens {
        ThemeTokens::resolve(self.theme, self.system)
    }

    /// Resolves a single egui `Theme` for the shell.
    #[must_use]
    pub fn egui_theme(&self) -> egui::Theme {
        self.theme.resolve(self.system).egui_theme()
    }
}

// ---------------------------------------------------------------------------
// Portal access
// ---------------------------------------------------------------------------

/// Portal constants.
pub mod portal_keys {
    /// Well-known bus name of the portal frontend.
    pub const BUS_NAME: &str = "org.freedesktop.portal.Desktop";
    /// Object path of the portal frontend.
    pub const OBJECT_PATH: &str = "/org/freedesktop/portal/desktop";
    /// Settings interface.
    pub const INTERFACE: &str = "org.freedesktop.portal.Settings";
    /// Namespace used for desktop appearance settings.
    pub const APPEARANCE_NAMESPACE: &str = "org.freedesktop.appearance";
    /// Colour-scheme key.
    pub const COLOR_SCHEME_KEY: &str = "color-scheme";
    /// Accent-colour key.
    pub const ACCENT_COLOR_KEY: &str = "accent-color";
    /// Contrast key.
    pub const CONTRAST_KEY: &str = "contrast";
}

/// Converts the portal's `(ddd)` accent-colour tuple into an opaque [`Rgba`].
#[must_use]
pub fn parse_accent_color(red: f64, green: f64, blue: f64) -> Rgba {
    fn channel(value: f64) -> u8 {
        let clamped = if value.is_nan() {
            0.0
        } else {
            value.clamp(0.0, 1.0)
        };
        (clamped * 255.0).round() as u8
    }
    Rgba::new(channel(red), channel(green), channel(blue), 0xFF)
}

fn value_as_f64(value: &zbus::zvariant::Value<'_>) -> Option<f64> {
    use zbus::zvariant::Value;
    match value {
        Value::F64(v) => Some(*v),
        Value::I32(v) => Some(f64::from(*v)),
        Value::U32(v) => Some(f64::from(*v)),
        Value::I64(v) => Some(*v as f64),
        Value::U64(v) => Some(*v as f64),
        Value::I16(v) => Some(f64::from(*v)),
        Value::U16(v) => Some(f64::from(*v)),
        Value::U8(v) => Some(f64::from(*v)),
        _ => None,
    }
}

fn value_as_u32(value: &zbus::zvariant::Value<'_>) -> Option<u32> {
    use zbus::zvariant::Value;
    match value {
        Value::U32(v) => Some(*v),
        Value::I32(v) => u32::try_from(*v).ok(),
        Value::U16(v) => Some(u32::from(*v)),
        Value::I16(v) => u32::try_from(*v).ok(),
        Value::U8(v) => Some(u32::from(*v)),
        Value::I64(v) => u32::try_from(*v).ok(),
        Value::U64(v) => u32::try_from(*v).ok(),
        _ => None,
    }
}

/// Unwraps nested D-Bus variants and parses the inner setting value.
fn unwrap_variant<'a>(mut value: &'a zbus::zvariant::Value<'a>) -> &'a zbus::zvariant::Value<'a> {
    use zbus::zvariant::Value;
    loop {
        match value {
            Value::Value(inner) => value = inner,
            _ => return value,
        }
    }
}

fn parse_portal_u32(owned: zbus::zvariant::OwnedValue) -> Option<u32> {
    let value = unwrap_variant(&owned);
    value_as_u32(value)
}

fn parse_portal_accent(owned: zbus::zvariant::OwnedValue) -> Option<Rgba> {
    use zbus::zvariant::Value;
    let value = unwrap_variant(&owned);
    match value {
        Value::Structure(structure) => {
            let fields = structure.fields();
            if fields.len() != 3 {
                return None;
            }
            let red = value_as_f64(unwrap_variant(&fields[0]))?;
            let green = value_as_f64(unwrap_variant(&fields[1]))?;
            let blue = value_as_f64(unwrap_variant(&fields[2]))?;
            Some(parse_accent_color(red, green, blue))
        }
        // Some portals/polkit backends expose the colour as a string; plain arrays are not part of
        // the spec, so only the tuple form is interpreted here.
        _ => None,
    }
}

fn read_portal_key(connection: &zbus::blocking::Connection, key: &str) -> Option<zbus::zvariant::OwnedValue> {
    let reply = connection
        .call_method(
            Some(portal_keys::BUS_NAME),
            portal_keys::OBJECT_PATH,
            Some(portal_keys::INTERFACE),
            "Read",
            &(portal_keys::APPEARANCE_NAMESPACE, key),
        )
        .ok()?;
    reply.body().deserialize::<zbus::zvariant::OwnedValue>().ok()
}

/// Reads the desktop appearance from the freedesktop settings portal.
///
/// Never fails: an unreachable session bus or missing key yields the default appearance (light,
/// normal contrast, system accent unused). Reduced-motion comes from [`MotionPreferences::detect`]
/// because the portal has no key for it.
#[must_use]
pub fn read_portal_appearance() -> SystemAppearance {
    let motion = MotionPreferences::detect();
    let connection = match zbus::blocking::Connection::session() {
        Ok(connection) => connection,
        Err(_) => return SystemAppearance::from_portal_values(None, None, None, motion),
    };
    let color_scheme = read_portal_key(&connection, portal_keys::COLOR_SCHEME_KEY).and_then(parse_portal_u32);
    let accent = read_portal_key(&connection, portal_keys::ACCENT_COLOR_KEY).and_then(parse_portal_accent);
    let contrast = read_portal_key(&connection, portal_keys::CONTRAST_KEY).and_then(parse_portal_u32);
    SystemAppearance::from_portal_values(color_scheme, accent, contrast, motion)
}

/// Background poller for portal appearance changes.
///
/// A dedicated thread re-reads the portal every `poll_interval` and forwards changes; the UI drains
/// the channel with [`PortalAppearanceWatcher::try_latest`] once per frame. Dropping the watcher
/// stops and joins the thread.
pub struct PortalAppearanceWatcher {
    stop: Arc<AtomicBool>,
    sender: Sender<()>,
    receiver: Receiver<SystemAppearance>,
    initial: SystemAppearance,
    handle: Option<JoinHandle<()>>,
}

impl PortalAppearanceWatcher {
    /// Starts polling at the default one-second interval.
    #[must_use]
    pub fn start() -> Self {
        Self::start_with_interval(Duration::from_secs(1))
    }

    /// Starts polling at a custom interval.
    #[must_use]
    pub fn start_with_interval(poll_interval: Duration) -> Self {
        let initial = read_portal_appearance();
        let (sender, control_receiver) = mpsc::channel::<()>();
        let (event_sender, receiver) = mpsc::channel::<SystemAppearance>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let mut last = initial;
        let handle = thread::Builder::new()
            .name(String::from("portal-appearance"))
            .spawn(move || {
                loop {
                    if stop_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    match control_receiver.recv_timeout(poll_interval) {
                        Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                    if stop_flag.load(Ordering::Relaxed) {
                        break;
                    }
                    let current = read_portal_appearance();
                    if current != last {
                        last = current;
                        if event_sender.send(current).is_err() {
                            break;
                        }
                    }
                }
            })
            .ok();
        Self {
            stop,
            sender,
            receiver,
            initial,
            handle,
        }
    }

    /// The appearance read when the watcher started.
    #[must_use]
    pub const fn initial(&self) -> SystemAppearance {
        self.initial
    }

    /// Drains pending changes and returns the newest one, if any.
    pub fn try_latest(&self) -> Option<SystemAppearance> {
        let mut latest = None;
        while let Ok(appearance) = self.receiver.try_recv() {
            latest = Some(appearance);
        }
        latest
    }
}

impl Drop for PortalAppearanceWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.sender.send(());
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::Easing;

    #[test]
    fn setting_integer_matches_element_theme() {
        assert_eq!(Theme::from_setting_i32(0), Theme::System);
        assert_eq!(Theme::from_setting_i32(1), Theme::Light);
        assert_eq!(Theme::from_setting_i32(2), Theme::Dark);
        assert_eq!(Theme::from_setting_i32(99), Theme::System);
        assert_eq!(Theme::from_setting_i32(-1), Theme::System);
        for theme in Theme::ALL {
            assert_eq!(Theme::from_setting_i32(theme.to_setting_i32()), theme);
        }
        assert_eq!(Theme::from_setting_name("dark"), Some(Theme::Dark));
        assert_eq!(Theme::from_setting_name("Default"), Some(Theme::System));
        assert_eq!(Theme::from_setting_name("bogus"), None);
    }

    #[test]
    fn system_theme_follows_portal_color_scheme() {
        let dark = SystemAppearance {
            color_scheme: ColorScheme::PreferDark,
            ..Default::default()
        };
        let light = SystemAppearance {
            color_scheme: ColorScheme::PreferLight,
            ..Default::default()
        };
        let unspecified = SystemAppearance::default();
        assert_eq!(Theme::Light.resolve(dark), ResolvedTheme::Light);
        assert_eq!(Theme::Dark.resolve(light), ResolvedTheme::Dark);
        assert_eq!(Theme::System.resolve(dark), ResolvedTheme::Dark);
        assert_eq!(Theme::System.resolve(light), ResolvedTheme::Light);
        assert_eq!(Theme::System.resolve(unspecified), ResolvedTheme::Light);
    }

    #[test]
    fn portal_values_map_to_preferences() {
        assert_eq!(ColorScheme::from_portal_value(0), ColorScheme::NoPreference);
        assert_eq!(ColorScheme::from_portal_value(1), ColorScheme::PreferDark);
        assert_eq!(ColorScheme::from_portal_value(2), ColorScheme::PreferLight);
        assert_eq!(ColorScheme::from_portal_value(7), ColorScheme::NoPreference);
        assert_eq!(Contrast::from_portal_value(0), Contrast::Normal);
        assert_eq!(Contrast::from_portal_value(1), Contrast::High);
        assert_eq!(Contrast::from_portal_value(9), Contrast::Normal);
        assert_eq!(parse_accent_color(0.0, 0.5, 1.0), Rgba::new(0, 128, 255, 255));
        assert_eq!(parse_accent_color(-1.0, 2.0, f64::NAN), Rgba::new(0, 255, 0, 255));
    }

    #[test]
    fn tokens_switch_palette_with_theme() {
        let light = ThemeTokens::resolve(Theme::Light, SystemAppearance::default());
        let dark = ThemeTokens::resolve(Theme::Dark, SystemAppearance::default());
        assert_eq!(light.palette, PaletteTokens::light());
        assert_eq!(dark.palette, PaletteTokens::dark());
        assert_ne!(light.palette.background, dark.palette.background);
        assert_eq!(light.egui_theme(), egui::Theme::Light);
        assert_eq!(dark.egui_theme(), egui::Theme::Dark);
        assert_eq!(light.motion, MotionTokens::fluent());
    }

    #[test]
    fn accent_colour_overrides_theme_accents() {
        let accent = Some(Rgba::opaque(0xFF_5500));
        let appearance = SystemAppearance {
            accent,
            ..Default::default()
        };
        let tokens = ThemeTokens::resolve(Theme::Light, appearance);
        assert_eq!(tokens.palette.accent, Rgba::opaque(0xFF_5500));
        assert_eq!(tokens.palette.hyperlink, Rgba::opaque(0xFF_5500));
    }

    #[test]
    fn high_contrast_palette_ignores_theme_and_accent() {
        let appearance = SystemAppearance {
            color_scheme: ColorScheme::PreferLight,
            accent: Some(Rgba::opaque(0xFF_0000)),
            contrast: Contrast::High,
            motion: MotionPreferences::default(),
        };
        let tokens = ThemeTokens::resolve(Theme::System, appearance);
        assert!(tokens.is_high_contrast());
        assert_eq!(tokens.palette, PaletteTokens::high_contrast());
        assert_eq!(tokens.palette.background, Rgba::opaque(0x00_0000));
    }

    #[test]
    fn reduced_motion_zeroes_motion_in_resolved_tokens() {
        let appearance = SystemAppearance {
            motion: MotionPreferences {
                reduce_motion: true,
                animations_enabled: true,
            },
            ..Default::default()
        };
        let tokens = ThemeTokens::resolve(Theme::Light, appearance);
        assert!(!tokens.is_static(), "reduced motion is not fully static");
        assert!(tokens.is_reduced_motion());
        assert_eq!(tokens.motion.page_ms, 0);
        assert_eq!(tokens.motion.easing_enter, Easing::Linear);

        let disabled = SystemAppearance {
            motion: MotionPreferences {
                reduce_motion: false,
                animations_enabled: false,
            },
            ..Default::default()
        };
        assert!(ThemeTokens::resolve(Theme::Light, disabled).is_static());
        assert!(!ThemeTokens::default().is_static());
    }

    #[test]
    fn theme_state_resolves_consistently() {
        let state = ThemeState::new(
            Theme::System,
            SystemAppearance {
                color_scheme: ColorScheme::PreferDark,
                ..Default::default()
            },
        );
        let tokens = state.tokens();
        assert_eq!(tokens.theme, ResolvedTheme::Dark);
        assert_eq!(state.egui_theme(), egui::Theme::Dark);
    }

    #[test]
    fn portal_read_never_panics() {
        // Runs in environments without a session bus; must yield a default appearance.
        let appearance = read_portal_appearance();
        let _ = appearance.accent;
        let tokens = ThemeTokens::resolve(Theme::System, appearance);
        assert!(matches!(tokens.theme, ResolvedTheme::Light | ResolvedTheme::Dark));
    }

    #[test]
    fn watcher_starts_and_stops() {
        let watcher = PortalAppearanceWatcher::start_with_interval(Duration::from_millis(20));
        let _ = watcher.initial();
        thread::sleep(Duration::from_millis(40));
        let _ = watcher.try_latest();
        drop(watcher);
    }
}
