//! The shell title bar: the P6-B2 [`crate::widgets::command_bar::TitleBar`] positioned at the
//! shell's left margin, plus the caption/drag wiring that the app maps to window commands.
//!
//! Upstream: `MainPage.xaml:59-73` (`sbuc:TitleBar x:Name="AppTitleBar"` with the expanded margin
//! `48,0,0,0`, `HeightMode="Tall"`, `TitleBarIconMargin` 0,0,16,0 and the `Square44x44Logo` icon);
//! `MainPage.xaml:283-284` changes it to margin `16,0,0,0` and `HeightMode="Standard"` for the
//! critical-error state; `MainPage.xaml.cs:99-124` refreshes the drag region when the player closes
//! and recolours the caption buttons when the window is activated.

use egui::{Rect, Ui};

use crate::theme::ThemeTokens;
use crate::widgets::command_bar::{CaptionButton, TitleBar, TitleBarHeight, TitleBarOutcome};

/// The title bar's left margin, height mode and title for a shell state.
///
/// The shell draws the bar starting at `margin_left` (upstream `AppTitleBar Margin`, so the leading
/// strip is outside the bar); the app moves the native window when
/// [`TitleBarOutcome::dragging`] is reported and toggles maximize on a double click.
#[derive(Clone, Debug)]
pub struct ShellTitleBar<'a> {
    /// Window title (upstream `ManifestResources.AppShortName`).
    pub title: &'a str,
    /// Left margin from [`crate::shell::ShellState::titlebar_margin_left`].
    pub margin_left: f32,
    /// Height mode from [`crate::shell::ShellState::titlebar_height`].
    pub height: TitleBarHeight,
    /// Whether the native window is maximized (the middle caption glyph becomes Restore).
    pub maximized: bool,
    /// Whether the caption buttons are shown.
    pub captions: bool,
    /// Whether the window is active (caption foreground tint, upstream `TitleBar` inactive colour).
    pub active: bool,
}

impl<'a> ShellTitleBar<'a> {
    /// Creates the title bar for a state.
    #[must_use]
    pub const fn new(title: &'a str, margin_left: f32, height: TitleBarHeight) -> Self {
        Self {
            title,
            margin_left,
            height,
            maximized: false,
            captions: true,
            active: true,
        }
    }

    /// Reports the maximized state.
    #[must_use]
    pub const fn maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }

    /// Shows or hides the caption buttons.
    #[must_use]
    pub const fn captions(mut self, show: bool) -> Self {
        self.captions = show;
        self
    }

    /// Sets the active-window state (caption glyph tint).
    #[must_use]
    pub const fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Paints the bar inside `rect` (the full top strip of the window) and returns its outcome.
    ///
    /// The shell titlebar only provides the transparent drag strip + caption chrome; the app
    /// mark and "Screenbox" label are the expanded navigation pane's header brand since the
    /// 2026-12-23 user correction, so no title/logo is painted here.
    pub fn show(self, ui: &mut Ui, tokens: &ThemeTokens, rect: Rect) -> TitleBarOutcome {
        let _ = self.title;
        let inset = Rect::from_min_max(egui::pos2(rect.left() + self.margin_left, rect.top()), rect.max);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inset).id_salt("shell-titlebar"));
        child.set_clip_rect(inset);
        let bar = TitleBar::new("shell-titlebar", "")
            .height(self.height)
            .captions(self.captions)
            .maximized(self.maximized)
            .active(self.active)
            .icon_leading_margin(0.0)
            .close_only(true);
        let outcome = bar.show(&mut child, tokens);
        TitleBarOutcome {
            rect: inset,
            ..outcome
        }
    }
}

/// The title-bar strip rect for a window `width` and state height.
#[must_use]
pub fn titlebar_rect(width: f32, height: TitleBarHeight) -> Rect {
    Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(width, height.height()))
}

/// The caption buttons in titlebar order with their AccessKit names (Minimize, Maximize/Restore,
/// Close; the P6-B2 TitleBar paints them in the same order on the right).
#[must_use]
pub const fn caption_order(maximized: bool) -> [(&'static str, CaptionButton); 3] {
    [
        ("Minimize", CaptionButton::Minimize),
        (
            if maximized { "Restore" } else { "Maximize" },
            CaptionButton::Maximize,
        ),
        ("Close", CaptionButton::Close),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titlebar_rect_follows_the_height_mode() {
        assert_eq!(titlebar_rect(1280.0, TitleBarHeight::Tall).height(), 48.0);
        assert_eq!(titlebar_rect(1280.0, TitleBarHeight::Tall).width(), 1280.0);
        assert_eq!(titlebar_rect(1280.0, TitleBarHeight::Standard).height(), 32.0);
        assert_eq!(titlebar_rect(800.0, TitleBarHeight::Standard).width(), 800.0);
    }

    #[test]
    fn caption_order_names_follow_the_maximized_state() {
        let normal = caption_order(false);
        assert_eq!(normal[0].0, "Minimize");
        assert_eq!(normal[1].0, "Maximize");
        assert_eq!(normal[2].0, "Close");
        assert_eq!(caption_order(true)[1].0, "Restore");
    }
}
