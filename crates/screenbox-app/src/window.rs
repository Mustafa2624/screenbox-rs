//! Window modes and sizing: the port of `Screenbox.Core/Services/WindowService.cs` as pure state.
//!
//! The controller owns the view mode (`WindowViewMode::Default` / `Compact` / `FullScreen`), remembers
//! the pre-mode window bounds in memory for the session (never persisted across launches), and
//! returns the native window commands the winit host must execute. Sizing formulas are upstream's
//! exact algorithms (`GetMaxWindowSize`, `ResizeWindow`, `TryEnterCompactLayoutAsync` call shapes).
//!
//! Upstream: `WindowService.cs:32-137`, `PlayerControlsViewModel.cs:369-401`,
//! `PlayerPageViewModel.cs:726-748`, `MainPage.xaml.cs` (no minimum window size).

use screenbox_core::enums::WindowViewMode;
use screenbox_ui::input::pointer::CursorMode;

/// The 240 pt compact-overlay base height (`PlayerControlsViewModel.cs:381-385`).
pub const COMPACT_BASE: f64 = 240.0;

/// A logical size in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    /// Width in points.
    pub width: f64,
    /// Height in points.
    pub height: f64,
}

impl Size {
    /// Builds a size.
    #[must_use]
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }

    /// Whether either dimension is non-positive (`Windows.Foundation.Size.IsEmpty`).
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }
}

/// Logical inner bounds plus outer position of the window, remembered for the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowBounds {
    /// Outer X position in physical pixels.
    pub x: i32,
    /// Outer Y position in physical pixels.
    pub y: i32,
    /// Logical inner width in points.
    pub width: u32,
    /// Logical inner height in points.
    pub height: u32,
}

/// A native-window operation requested by [`WindowModeController`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowCommand {
    /// `Window::set_fullscreen`.
    SetFullscreen(bool),
    /// `Window::set_window_level` (`AlwaysOnTop` for the compact overlay).
    SetAlwaysOnTop(bool),
    /// `Window::request_inner_size` (logical points).
    SetInnerSize(Size),
    /// `Window::set_outer_position` (physical pixels).
    SetOuterPosition {
        /// X position.
        x: i32,
        /// Y position.
        y: i32,
    },
    /// `Window::set_maximized`.
    SetMaximized(bool),
    /// `Window::set_minimized(true)`.
    Minimize,
    /// `Window::set_cursor_visible`.
    SetCursorVisible(bool),
}

/// `GetMaxWindowSize` (`WindowService.cs:90-104`): the usable window area in points.
///
/// Work area availability (UAP v8) uses the active display's work area; otherwise the raw screen
/// size is used with 48 pt reserved for the taskbar. Both subtract a 16 pt margin. `raw_screen`
/// and `work_area` are display pixels; `scale` is the display's raw-pixels-per-view-pixel factor.
#[must_use]
pub fn get_max_window_size(work_area: Option<Size>, raw_screen: Size, scale: f64) -> Size {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let mut max_width = raw_screen.width / scale;
    let mut max_height = (raw_screen.height / scale) - 48.0;
    if let Some(area) = work_area {
        max_width = area.width / scale;
        max_height = area.height / scale;
    }
    max_height -= 16.0;
    max_width -= 16.0;
    Size::new(max_width.max(0.0), max_height.max(0.0))
}

/// The result of [`resize_window`]: the new logical size and the effective scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeResult {
    /// New inner width in points.
    pub width: f64,
    /// New inner height in points.
    pub height: f64,
    /// The effective scale (`scalar = newWidth / desiredSize.Width`).
    pub scalar: f64,
}

/// `ResizeWindow(desiredSize, scalar)` (`WindowService.cs:106-137`).
///
/// - `scalar < 0` or an empty desired size is invalid (`-1` upstream → `None`).
/// - `scalar == 0` picks the largest scale fitting the max window size.
/// - The aspect ratio is preserved and the width clamped to `max.width`.
/// - `scalar` in the result is recomputed as `newWidth / desiredWidth` (what upstream returns).
#[must_use]
pub fn resize_window(desired: Size, scalar: f64, max: Size) -> Option<ResizeResult> {
    if !desired.width.is_finite()
        || !desired.height.is_finite()
        || desired.is_empty()
        || !scalar.is_finite()
        || scalar < 0.0
        || !max.width.is_finite()
        || !max.height.is_finite()
    {
        return None;
    }
    let max_width = max.width.max(0.0);
    let max_height = max.height.max(0.0);
    let mut effective = scalar;
    if scalar == 0.0 {
        effective = (max_width / desired.width).min(max_height / desired.height);
    }
    let aspect = desired.width / desired.height;
    let mut width = desired.width * effective;
    if width > max_width {
        width = max_width;
    }
    let height = width / aspect;
    let scalar = width / desired.width;
    Some(ResizeResult {
        width,
        height,
        scalar,
    })
}

/// The compact-overlay size: 240×240 audio/no video, `240 * aspect × 240` for video
/// (`PlayerControlsViewModel.cs:376-387`).
#[must_use]
pub fn compact_size(has_video: bool, aspect: f64) -> Size {
    if has_video && aspect.is_finite() && aspect > 0.0 {
        Size::new(COMPACT_BASE * aspect, COMPACT_BASE)
    } else {
        Size::new(COMPACT_BASE, COMPACT_BASE)
    }
}

/// The window-mode state machine (`WindowService` + the player's GoBack handling).
#[derive(Clone, Debug)]
pub struct WindowModeController {
    mode: WindowViewMode,
    /// Window bounds saved before entering fullscreen or compact, restored on exit.
    saved_bounds: Option<WindowBounds>,
    /// Whether the cursor is currently hidden.
    cursor_hidden: bool,
    /// Optional platform note: when always-on-top cannot be negotiated (e.g. Wayland without a
    /// layer-shell), the mode still changes but the note is available for logging.
    always_on_top_supported: bool,
}

impl Default for WindowModeController {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowModeController {
    /// Creates a controller in the default window mode.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            mode: WindowViewMode::Default,
            saved_bounds: None,
            cursor_hidden: false,
            always_on_top_supported: true,
        }
    }

    /// The current view mode.
    #[must_use]
    pub const fn mode(&self) -> WindowViewMode {
        self.mode
    }

    /// The remembered windowed bounds (session only).
    #[must_use]
    pub const fn saved_bounds(&self) -> Option<WindowBounds> {
        self.saved_bounds
    }

    /// Whether the cursor is hidden.
    #[must_use]
    pub const fn cursor_hidden(&self) -> bool {
        self.cursor_hidden
    }

    /// Records whether the platform can set always-on-top (Wayland compositors may not).
    pub fn set_always_on_top_supported(&mut self, supported: bool) {
        self.always_on_top_supported = supported;
    }

    /// `TryEnterFullScreen`: ignored while in the compact overlay (the player cannot fullscreen a
    /// compact view); remembers the windowed bounds for restore.
    pub fn enter_fullscreen(&mut self, bounds: WindowBounds) -> Vec<WindowCommand> {
        if matches!(self.mode, WindowViewMode::Compact | WindowViewMode::FullScreen) {
            return Vec::new();
        }
        self.saved_bounds = Some(bounds);
        self.mode = WindowViewMode::FullScreen;
        vec![WindowCommand::SetFullscreen(true)]
    }

    /// `ExitFullScreen`: leaves fullscreen and restores the remembered windowed bounds.
    pub fn exit_fullscreen(&mut self) -> Vec<WindowCommand> {
        if self.mode != WindowViewMode::FullScreen {
            return Vec::new();
        }
        self.mode = WindowViewMode::Default;
        let mut commands = vec![WindowCommand::SetFullscreen(false)];
        if let Some(bounds) = self.saved_bounds.take() {
            commands.push(WindowCommand::SetInnerSize(Size::new(
                f64::from(bounds.width),
                f64::from(bounds.height),
            )));
            commands.push(WindowCommand::SetOuterPosition {
                x: bounds.x,
                y: bounds.y,
            });
        }
        commands
    }

    /// `TryEnterCompactLayoutAsync(size)`: remembers the windowed bounds, exits fullscreen when
    /// needed, sets always-on-top and requests the compact size.
    pub fn enter_compact(&mut self, bounds: WindowBounds, size: Size) -> Vec<WindowCommand> {
        if self.mode == WindowViewMode::Compact {
            return Vec::new();
        }
        let mut commands = Vec::new();
        if self.mode == WindowViewMode::FullScreen {
            commands.push(WindowCommand::SetFullscreen(false));
            if self.saved_bounds.is_none() {
                self.saved_bounds = Some(bounds);
            }
        } else if self.saved_bounds.is_none() {
            self.saved_bounds = Some(bounds);
        }
        self.mode = WindowViewMode::Compact;
        if self.always_on_top_supported {
            commands.push(WindowCommand::SetAlwaysOnTop(true));
        }
        commands.push(WindowCommand::SetInnerSize(size));
        commands
    }

    /// `TryExitCompactLayoutAsync`: leaves the compact overlay and restores the windowed bounds.
    pub fn exit_compact(&mut self) -> Vec<WindowCommand> {
        if self.mode != WindowViewMode::Compact {
            return Vec::new();
        }
        self.mode = WindowViewMode::Default;
        let mut commands = Vec::new();
        if self.always_on_top_supported {
            commands.push(WindowCommand::SetAlwaysOnTop(false));
        }
        if let Some(bounds) = self.saved_bounds.take() {
            commands.push(WindowCommand::SetInnerSize(Size::new(
                f64::from(bounds.width),
                f64::from(bounds.height),
            )));
            commands.push(WindowCommand::SetOuterPosition {
                x: bounds.x,
                y: bounds.y,
            });
        }
        commands
    }

    /// Toggles fullscreen (`F`/`F11`), ignored in compact mode.
    pub fn toggle_fullscreen(&mut self, bounds: WindowBounds) -> Vec<WindowCommand> {
        if self.mode == WindowViewMode::FullScreen {
            self.exit_fullscreen()
        } else {
            self.enter_fullscreen(bounds)
        }
    }

    /// Toggles the compact overlay (`Ctrl+M`), using the media's aspect ratio when it has video.
    pub fn toggle_compact(
        &mut self,
        bounds: WindowBounds,
        has_video: bool,
        aspect: f64,
    ) -> Vec<WindowCommand> {
        if self.mode == WindowViewMode::Compact {
            self.exit_compact()
        } else {
            self.enter_compact(bounds, compact_size(has_video, aspect))
        }
    }

    /// `PlayerPageViewModel.GoBack` window modes: fullscreen/compact leave the mode; default is not
    /// handled here (the shell then hides or minimises the player).
    pub fn go_back(&mut self) -> (bool, Vec<WindowCommand>) {
        match self.mode {
            WindowViewMode::FullScreen => (true, self.exit_fullscreen()),
            WindowViewMode::Compact => (true, self.exit_compact()),
            WindowViewMode::Default => (false, Vec::new()),
        }
    }

    /// `OnWindowSizeChanged`: external fullscreen loss resets the mode to Default.
    pub fn on_fullscreen_changed(&mut self, is_fullscreen: bool) -> bool {
        if self.mode == WindowViewMode::FullScreen && !is_fullscreen {
            self.mode = WindowViewMode::Default;
            self.saved_bounds = None;
            true
        } else {
            false
        }
    }

    /// Hides the cursor if it is not already hidden (returns the command once).
    pub fn hide_cursor(&mut self) -> Option<WindowCommand> {
        if self.cursor_hidden {
            return None;
        }
        self.cursor_hidden = true;
        Some(WindowCommand::SetCursorVisible(false))
    }

    /// Restores the cursor if hidden.
    pub fn show_cursor(&mut self) -> Option<WindowCommand> {
        if !self.cursor_hidden {
            return None;
        }
        self.cursor_hidden = false;
        Some(WindowCommand::SetCursorVisible(true))
    }

    /// Applies the cursor mode decision from `input::pointer::cursor_mode` and returns the command
    /// when visibility changes.
    pub fn set_cursor_mode(&mut self, mode: CursorMode) -> Option<WindowCommand> {
        match mode {
            CursorMode::Hidden => self.hide_cursor(),
            CursorMode::Default => self.show_cursor(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(w: u32, h: u32) -> WindowBounds {
        WindowBounds {
            x: 40,
            y: 40,
            width: w,
            height: h,
        }
    }

    #[test]
    fn max_window_size_uses_work_area_or_raw_screen_minus_taskbar_and_margin() {
        let raw = Size::new(1920.0, 1080.0);
        let work = Size::new(1920.0, 1040.0);
        // Work area (UAP v8): width and height are the work area in points, then -16 each axis.
        let max = get_max_window_size(Some(work), raw, 1.0);
        assert_eq!(max, Size::new(1904.0, 1024.0));
        // Fallback: raw screen with 48 pt for the taskbar, then -16.
        let max = get_max_window_size(None, raw, 1.0);
        assert_eq!(max, Size::new(1904.0, 1016.0));
        // 200% display: raw pixels divided by the scale before the margins.
        let max = get_max_window_size(Some(Size::new(2560.0, 1440.0)), raw, 2.0);
        assert_eq!(max, Size::new(1264.0, 704.0));
    }

    #[test]
    fn resize_window_matches_upstream_formula() {
        let max = Size::new(1904.0, 1024.0);
        // Invalid input -> None (-1).
        assert_eq!(resize_window(Size::new(0.0, 0.0), 1.0, max), None);
        assert_eq!(resize_window(Size::new(640.0, 360.0), -0.5, max), None);
        // 10% grow.
        let grown = resize_window(Size::new(640.0, 360.0), 1.1, max).unwrap();
        assert_eq!(grown.width, 704.0);
        assert_eq!(grown.height, 396.0);
        assert_eq!(grown.scalar, 1.1);
        // Fit (scalar 0): min(1904/640, 1024/360) = 2.844 -> limited by height.
        let fit = resize_window(Size::new(640.0, 360.0), 0.0, max).unwrap();
        assert!((fit.width - 1_820.444_444_444_444_6).abs() < 1e-6);
        assert!((fit.height - 1024.0).abs() < 1e-6);
        assert!((fit.scalar - 1_820.444_444_444_444_6 / 640.0).abs() < 1e-9);
        // A scale that overflows the width clamps the width and keeps the aspect ratio.
        let clamped = resize_window(Size::new(400.0, 300.0), 10.0, Size::new(1000.0, 2000.0)).unwrap();
        assert_eq!(clamped.width, 1000.0);
        assert_eq!(clamped.height, 750.0);
        assert_eq!(clamped.scalar, 2.5);
    }

    #[test]
    fn compact_size_is_square_for_audio_and_aspect_for_video() {
        assert_eq!(compact_size(false, 16.0 / 9.0), Size::new(240.0, 240.0));
        assert_eq!(compact_size(true, 0.0), Size::new(240.0, 240.0));
        let video = compact_size(true, 16.0 / 9.0);
        assert!((video.width - 240.0 * 16.0 / 9.0).abs() < 1e-9);
        assert_eq!(video.height, 240.0);
        assert_eq!(compact_size(true, 4.0 / 3.0), Size::new(320.0, 240.0));
    }

    #[test]
    fn fullscreen_enters_exits_and_restores_bounds() {
        let mut c = WindowModeController::new();
        assert_eq!(c.mode(), WindowViewMode::Default);
        let enter = c.enter_fullscreen(bounds(1280, 720));
        assert_eq!(enter, vec![WindowCommand::SetFullscreen(true)]);
        assert_eq!(c.mode(), WindowViewMode::FullScreen);
        assert_eq!(c.saved_bounds(), Some(bounds(1280, 720)));
        // A second enter is a no-op.
        assert!(c.enter_fullscreen(bounds(500, 500)).is_empty());
        let exit = c.exit_fullscreen();
        assert_eq!(c.mode(), WindowViewMode::Default);
        assert!(exit.contains(&WindowCommand::SetFullscreen(false)));
        assert!(exit.contains(&WindowCommand::SetInnerSize(Size::new(1280.0, 720.0))));
        assert!(exit.contains(&WindowCommand::SetOuterPosition { x: 40, y: 40 }));
        assert_eq!(c.saved_bounds(), None);
        // Exiting when already default is a no-op.
        assert!(c.exit_fullscreen().is_empty());
    }

    #[test]
    fn compact_overlay_ignores_fullscreen_and_restores_bounds() {
        let mut c = WindowModeController::new();
        let enter = c.enter_compact(bounds(1280, 720), compact_size(false, 0.0));
        assert!(enter.contains(&WindowCommand::SetAlwaysOnTop(true)));
        assert!(enter.contains(&WindowCommand::SetInnerSize(Size::new(240.0, 240.0))));
        assert_eq!(c.mode(), WindowViewMode::Compact);
        // Fullscreen toggle is ignored while compact.
        assert!(c.toggle_fullscreen(bounds(800, 600)).is_empty());
        assert_eq!(c.mode(), WindowViewMode::Compact);
        let exit = c.exit_compact();
        assert!(exit.contains(&WindowCommand::SetAlwaysOnTop(false)));
        assert!(exit.contains(&WindowCommand::SetInnerSize(Size::new(1280.0, 720.0))));
        assert_eq!(c.mode(), WindowViewMode::Default);
    }

    #[test]
    fn compact_from_fullscreen_exits_fullscreen_and_keeps_original_bounds() {
        let mut c = WindowModeController::new();
        c.enter_fullscreen(bounds(1000, 600));
        let enter = c.enter_compact(bounds(1920, 1080), Size::new(240.0, 240.0));
        assert_eq!(enter[0], WindowCommand::SetFullscreen(false));
        assert_eq!(c.mode(), WindowViewMode::Compact);
        // Returning to default restores the pre-fullscreen windowed bounds, not the fullscreen ones.
        let exit = c.exit_compact();
        assert!(exit.contains(&WindowCommand::SetInnerSize(Size::new(1000.0, 600.0))));
        assert_eq!(c.mode(), WindowViewMode::Default);
    }

    #[test]
    fn player_go_back_exits_modes_and_default_is_not_handled() {
        let mut c = WindowModeController::new();
        assert_eq!(c.go_back(), (false, Vec::new()));
        c.enter_fullscreen(bounds(1280, 720));
        let (handled, cmds) = c.go_back();
        assert!(handled);
        assert!(cmds.contains(&WindowCommand::SetFullscreen(false)));
        assert_eq!(c.mode(), WindowViewMode::Default);
        c.enter_compact(bounds(1280, 720), Size::new(240.0, 240.0));
        let (handled, _) = c.go_back();
        assert!(handled);
        assert_eq!(c.mode(), WindowViewMode::Default);
    }

    #[test]
    fn external_fullscreen_loss_resets_the_mode() {
        let mut c = WindowModeController::new();
        c.enter_fullscreen(bounds(1280, 720));
        assert!(c.on_fullscreen_changed(false));
        assert_eq!(c.mode(), WindowViewMode::Default);
        assert_eq!(
            c.saved_bounds(),
            None,
            "lost fullscreen clears stale saved bounds"
        );
        assert!(!c.on_fullscreen_changed(false));
        // Losing fullscreen while compact does nothing.
        c.enter_compact(bounds(1280, 720), Size::new(240.0, 240.0));
        assert!(!c.on_fullscreen_changed(false));
        assert_eq!(c.mode(), WindowViewMode::Compact);
    }

    #[test]
    fn resize_window_rejects_nan_infinity_negative_and_empty_sizes() {
        let max = Size::new(1904.0, 1024.0);
        assert!(resize_window(Size::new(f64::NAN, 720.0), 1.0, max).is_none());
        assert!(resize_window(Size::new(1280.0, f64::INFINITY), 1.0, max).is_none());
        assert!(resize_window(Size::new(1280.0, 720.0), f64::NAN, max).is_none());
        assert!(resize_window(Size::new(1280.0, 720.0), -1.0, max).is_none());
        assert!(resize_window(Size::new(0.0, 720.0), 1.0, max).is_none());
        assert!(resize_window(Size::new(1280.0, 720.0), 1.0, Size::new(f64::NAN, 1024.0)).is_none());
    }

    #[test]
    fn cursor_hide_show_is_idempotent_and_follows_cursor_mode() {
        let mut c = WindowModeController::new();
        assert_eq!(c.hide_cursor(), Some(WindowCommand::SetCursorVisible(false)));
        assert!(c.hide_cursor().is_none());
        assert!(c.cursor_hidden());
        assert_eq!(c.show_cursor(), Some(WindowCommand::SetCursorVisible(true)));
        assert!(c.show_cursor().is_none());
        assert!(c.set_cursor_mode(CursorMode::Hidden).is_some());
        assert!(c.set_cursor_mode(CursorMode::Hidden).is_none());
        assert!(c.set_cursor_mode(CursorMode::Default).is_some());
        assert!(c.set_cursor_mode(CursorMode::Default).is_none());
    }

    #[test]
    fn always_on_top_unsupported_skips_the_window_level_command() {
        let mut c = WindowModeController::new();
        c.set_always_on_top_supported(false);
        let enter = c.enter_compact(bounds(1280, 720), Size::new(240.0, 240.0));
        assert!(
            !enter
                .iter()
                .any(|cmd| matches!(cmd, WindowCommand::SetAlwaysOnTop(_)))
        );
        assert_eq!(c.mode(), WindowViewMode::Compact);
        let exit = c.exit_compact();
        assert!(
            !exit
                .iter()
                .any(|cmd| matches!(cmd, WindowCommand::SetAlwaysOnTop(_)))
        );
    }
}
