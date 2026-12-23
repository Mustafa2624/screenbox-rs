//! Shell chrome for the main window (`MainPage`): the title-bar strip, the navigation pane and its
//! adaptive expanded / compact / minimal states, the content grid and the page stack.
//!
//! Ported from `Screenbox/Pages/MainPage.xaml(.cs)` and `Screenbox.Core/ViewModels/MainPageViewModel.cs`.
//! This module is pure UI state: it decides which visual state applies for a window width, the pane
//! open/closed state and the player visibility, and it draws the client chrome with the P6-B2 widgets.
//! Business state (routes, page contents, the search service, the window service) lives in
//! `screenbox-app`, which feeds this module through the builders and outcomes here.

pub mod navigation;
pub mod page_stack;
pub mod titlebar;
pub mod transitions;

use crate::tokens::{BreakpointTokens, MainPaneMode};
use crate::widgets::command_bar::TitleBarHeight;

/// The upstream visual state of `MainPage` (`MainPage.xaml:265-456`).
///
/// Mirrors the `NavigationViewStates`, `CriticalErrorStates` and `WindowActivationStates` groups:
/// the shell picks exactly one of the pane states, or `Hidden` when the player fills the window, or
/// the critical-error state (`CriticalErrorVisible`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShellState {
    /// Expanded pane open with labels, window at or above the expanded threshold.
    Expanded,
    /// Closed pane: the compact 48 pt rail in compact mode, or the collapsed expanded pane.
    Compact,
    /// Compact mode with the pane floating open as an overlay above the content.
    CompactPaneOverlay,
    /// Minimal mode: the pane is hidden until an overlay opens.
    Minimal,
    /// Player visible: the title bar and navigation content collapse, the player overlay is raised.
    Hidden,
    /// Critical error: title bar shrinks to Standard and the navigation view is collapsed.
    CriticalError,
}

impl ShellState {
    /// Left margin of the title bar for the state (`AppTitleBar*Margin` in `MainPage.xaml:31-33`,
    /// critical-error `16,0,0,0` in `MainPage.xaml:283`).
    #[must_use]
    pub const fn titlebar_margin_left(self) -> f32 {
        match self {
            // Upstream `MainPage.xaml:31-33,62,283,295,300,305`: 48 expanded/compact-overlay,
            // 72 compact, 100 minimal, 16 critical error, 0 hidden.
            Self::Expanded | Self::CompactPaneOverlay => 48.0,
            Self::Compact => 72.0,
            Self::Minimal => 100.0,
            Self::CriticalError => 16.0,
            Self::Hidden => 0.0,
        }
    }

    /// Title-bar height mode: `Tall` (48) normally, `Standard` (32) with the critical error.
    #[must_use]
    pub const fn titlebar_height(self) -> TitleBarHeight {
        match self {
            Self::CriticalError => TitleBarHeight::Standard,
            _ => TitleBarHeight::Tall,
        }
    }

    /// Whether the title bar is painted at all (`Hidden` collapses it).
    #[must_use]
    pub const fn shows_titlebar(self) -> bool {
        !matches!(self, Self::Hidden)
    }

    /// Whether the navigation view content (pane + navigation column) is painted.
    #[must_use]
    pub const fn shows_navigation(self) -> bool {
        !matches!(self, Self::Hidden | Self::CriticalError)
    }

    /// Whether the pane is drawn as an overlay above the content (compact open pane).
    #[must_use]
    pub const fn pane_is_overlay(self) -> bool {
        matches!(self, Self::CompactPaneOverlay)
    }

    /// Whether the critical-error page replaces the content.
    #[must_use]
    pub const fn shows_critical_error(self) -> bool {
        matches!(self, Self::CriticalError)
    }

    /// Name used by E2E markers and goldens, identical to the XAML visual state name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Expanded => "Expanded",
            Self::Compact => "Compact",
            Self::CompactPaneOverlay => "CompactPaneOverlay",
            Self::Minimal => "Minimal",
            Self::Hidden => "Hidden",
            Self::CriticalError => "CriticalErrorVisible",
        }
    }
}

/// Resolves the shell visual state from the upstream inputs (`MainPage.xaml.cs:399-425`
/// `UpdateNavigationViewState`): player visible → `Hidden`, critical error → `CriticalErrorVisible`,
/// otherwise the display mode plus the pane-open flag pick the navigation state.
#[must_use]
pub const fn shell_state(
    mode: MainPaneMode,
    pane_open: bool,
    player_visible: bool,
    critical_error: bool,
) -> ShellState {
    // A critical error replaces the whole shell (upstream's `CriticalErrorVisible` state collapses
    // the navigation view and shows the error page), so it outranks the player visibility.
    if critical_error {
        return ShellState::CriticalError;
    }
    if player_visible {
        return ShellState::Hidden;
    }
    match (mode, pane_open) {
        (MainPaneMode::Minimal, _) => ShellState::Minimal,
        (MainPaneMode::Compact, true) => ShellState::CompactPaneOverlay,
        (MainPaneMode::Compact, false) => ShellState::Compact,
        (MainPaneMode::Expanded, true) => ShellState::Expanded,
        (MainPaneMode::Expanded, false) => ShellState::Compact,
    }
}

/// The pane display mode a window width resolves to; the breakpoints are the upstream
/// `CompactModeThresholdWidth="701"` / `ExpandedModeThresholdWidth="1058"`.
#[must_use]
pub fn display_mode(width: f32) -> MainPaneMode {
    BreakpointTokens::fluent().main_pane_mode(width)
}

/// Whether the pane overlay in minimal mode spans the full window width. Upstream SplitView
/// `Overlay` uses `OpenPaneLength=320` with a light-dismiss dim layer over the rest (not full width).
#[must_use]
pub const fn minimal_overlay_full_width() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_mode_switch_at_the_upstream_breakpoints() {
        assert_eq!(display_mode(700.0), MainPaneMode::Minimal);
        assert_eq!(display_mode(701.0), MainPaneMode::Compact);
        assert_eq!(display_mode(800.0), MainPaneMode::Compact);
        assert_eq!(display_mode(1057.9), MainPaneMode::Compact);
        assert_eq!(display_mode(1058.0), MainPaneMode::Expanded);
        assert_eq!(display_mode(1920.0), MainPaneMode::Expanded);
    }

    #[test]
    fn states_match_update_navigation_view_state() {
        use MainPaneMode::{Compact, Expanded, Minimal};
        assert_eq!(shell_state(Expanded, true, false, false), ShellState::Expanded);
        assert_eq!(shell_state(Expanded, false, false, false), ShellState::Compact);
        assert_eq!(
            shell_state(Compact, true, false, false),
            ShellState::CompactPaneOverlay
        );
        assert_eq!(shell_state(Compact, false, false, false), ShellState::Compact);
        assert_eq!(shell_state(Minimal, true, false, false), ShellState::Minimal);
        assert_eq!(shell_state(Minimal, false, false, false), ShellState::Minimal);
        assert_eq!(shell_state(Expanded, true, true, false), ShellState::Hidden);
        assert_eq!(shell_state(Compact, true, true, false), ShellState::Hidden);
        assert_eq!(shell_state(Minimal, false, true, false), ShellState::Hidden);
        assert_eq!(
            shell_state(Expanded, true, false, true),
            ShellState::CriticalError
        );
        assert_eq!(shell_state(Expanded, true, true, true), ShellState::CriticalError);
    }

    #[test]
    fn titlebar_margins_heights_and_visibility_follow_main_page_xaml() {
        assert_eq!(ShellState::Expanded.titlebar_margin_left(), 48.0);
        assert_eq!(ShellState::CompactPaneOverlay.titlebar_margin_left(), 48.0);
        assert_eq!(ShellState::Compact.titlebar_margin_left(), 72.0);
        assert_eq!(ShellState::Minimal.titlebar_margin_left(), 100.0);
        assert_eq!(ShellState::CriticalError.titlebar_margin_left(), 16.0);
        assert_eq!(
            ShellState::CriticalError.titlebar_height(),
            TitleBarHeight::Standard
        );
        assert_eq!(ShellState::Expanded.titlebar_height(), TitleBarHeight::Tall);
        assert!(!ShellState::Hidden.shows_titlebar());
        assert!(!ShellState::Hidden.shows_navigation());
        assert!(!ShellState::CriticalError.shows_navigation());
        assert!(ShellState::CriticalError.shows_critical_error());
        assert!(ShellState::CriticalError.shows_titlebar());
        assert!(ShellState::CompactPaneOverlay.pane_is_overlay());
        assert!(!ShellState::Expanded.pane_is_overlay());
        assert_eq!(ShellState::CompactPaneOverlay.name(), "CompactPaneOverlay");
    }

    #[test]
    fn every_state_has_the_upstream_name_margin_height_and_chrome_flags() {
        let cases = [
            (
                ShellState::Expanded,
                "Expanded",
                48.0,
                48.0,
                true,
                true,
                false,
                false,
            ),
            (
                ShellState::Compact,
                "Compact",
                72.0,
                48.0,
                true,
                true,
                false,
                false,
            ),
            (
                ShellState::CompactPaneOverlay,
                "CompactPaneOverlay",
                48.0,
                48.0,
                true,
                true,
                true,
                false,
            ),
            (
                ShellState::Minimal,
                "Minimal",
                100.0,
                48.0,
                true,
                true,
                false,
                false,
            ),
            (
                ShellState::Hidden,
                "Hidden",
                0.0,
                48.0,
                false,
                false,
                false,
                false,
            ),
            (
                ShellState::CriticalError,
                "CriticalErrorVisible",
                16.0,
                32.0,
                true,
                false,
                false,
                true,
            ),
        ];
        for (state, name, margin, height, shows_titlebar, shows_navigation, overlay, critical) in cases {
            assert_eq!(state.name(), name);
            assert_eq!(state.titlebar_margin_left(), margin, "{name}");
            assert_eq!(state.titlebar_height().height(), height, "{name}");
            assert_eq!(state.shows_titlebar(), shows_titlebar, "{name}");
            assert_eq!(state.shows_navigation(), shows_navigation, "{name}");
            assert_eq!(state.pane_is_overlay(), overlay, "{name}");
            assert_eq!(state.shows_critical_error(), critical, "{name}");
        }
        assert!(!minimal_overlay_full_width());
    }
}
