//! The Screenbox shell: `MainPage` chrome, navigation, page content and shell state transitions.
//!
//! Ports `Screenbox/Pages/MainPage.xaml(.cs)` and `MainPageViewModel.cs` on top of the P6-B2
//! widgets and the P6-B3 input registry. The winit host feeds raw window events in through
//! [`Shell::on_window_event`] before egui sees them; dispatched actions drive the shell state and
//! window commands; [`Shell::ui`] renders one frame with the P6-B2 widgets.
//!
//! Real in P6-B4: window chrome/titlebar, the NavigationView shell and its items/icons/keys,
//! shell search (suggestions, selection, submit, clear, Escape), route table + placeholder pages,
//! back stack and selection sync, adaptive pane modes and overlay, window modes (fullscreen,
//! compact overlay, mini-player visibility) and critical error state. Placeholders: every page
//! not yet built in P7 (except the shell itself), and the player surface/controls (P7-B10/B11);
//! deferred actions are recorded and reported but never faked (no fake playback/OSD).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Align2, CornerRadius, Id, Pos2, Rect, Role, Sense, Ui, Vec2, WidgetInfo};
use screenbox_core::enums::{PlayerVisibilityState, SearchSuggestionType, WindowViewMode};
use screenbox_core::models::library::Named;
use screenbox_ui::input::actions::{InputAction, InputContext, InputDevice, InputEvent};
use screenbox_ui::input::gestures::GestureSettings;
use screenbox_ui::input::keyboard::{KeyCode, KeyModifiers};
use screenbox_ui::input::pointer::{
    self, DndContext, DndItemKind, DndTarget, WheelEvent, WheelOutcome, WheelSurface,
};
use screenbox_ui::shell;
use screenbox_ui::shell::navigation::{ShellNavItem, ShellNavModel};
use screenbox_ui::shell::titlebar::{ShellTitleBar, titlebar_rect};
use screenbox_ui::theme::{PortalAppearanceWatcher, SystemAppearance, Theme, ThemeState, ThemeTokens};
use screenbox_ui::tokens::{MainPaneMode, MotionPreferences};
use screenbox_ui::typography::{self, TextRole};
use screenbox_ui::widgets::button::Button;
use screenbox_ui::widgets::input::Suggestion;
use screenbox_ui::widgets::navigation::{COMPACT_PANE_WIDTH, NavigationView, OPEN_PANE_WIDTH};
use screenbox_ui::widgets::style;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode as WinitKeyCode, ModifiersState, PhysicalKey};

use screenbox_app::input_bindings::{InputBindings, InputTarget};
use screenbox_app::manifest;
use screenbox_app::page_stack::ContentFrame;
use screenbox_app::routes::{self, RouteId, RouteParam};
use screenbox_app::search_binding::{self, SuggestionTarget};
use screenbox_app::window::{self, Size, WindowBounds, WindowCommand, WindowModeController};

use crate::cli::Args;
use crate::e2e;

/// A request to the winit host produced by the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum HostCommand {
    /// A window-mode / geometry command from [`WindowModeController`].
    Window(WindowCommand),
    /// Start an interactive window move (titlebar drag).
    DragWindow,
    /// Close the application window (quit marker reason set by the shell).
    Close,
}

/// Test-only switches derived from `--test-mode` environment hooks.
#[derive(Clone, Debug, Default)]
pub struct ShellOptions {
    /// `--test-mode`: emit `SBX_E2E` markers.
    pub test_mode: bool,
    /// `--test-fast-animations`: reduce/disable motion for deterministic goldens.
    pub fast_animations: bool,
    /// `SCREENBOX_E2E_CRITICAL_ERROR` (test mode only): show the critical error state.
    pub critical_error: Option<String>,
    /// `SCREENBOX_E2E_MEDIA=1` (test mode only) or an opened file: placeholder player session with
    /// an active media item so the full input matrix dispatches.
    pub media_session: bool,
    /// `--exit-after` in milliseconds.
    pub exit_after_ms: Option<u64>,
    /// `SCREENBOX_E2E_THEME=light|dark` (test mode only): deterministic goldens.
    pub test_theme: Option<Theme>,
    /// `SCREENBOX_E2E_SEARCH_FIXTURE=1` (test mode only): deterministic library for search E2E.
    pub search_fixture: bool,
    /// `SCREENBOX_E2E_GAMEPAD=GamepadX,GamepadB` (test mode only): inject gamepad keys once.
    pub gamepad_keys: Vec<String>,
    /// `SCREENBOX_E2E_DROP=path1,path2` (test mode only): simulate a file drop once.
    pub drop_paths: Vec<String>,
}

impl ShellOptions {
    /// Reads the test-mode environment hooks for `args`.
    #[must_use]
    pub fn from_args(args: &Args) -> Self {
        let test_mode = args.test_mode;
        let env = |key: &str| std::env::var(key).ok();
        let critical_error = if test_mode {
            env("SCREENBOX_E2E_CRITICAL_ERROR").and_then(|value| {
                if value == "1" || value.eq_ignore_ascii_case("true") {
                    Some("Screenbox ran into an unexpected error.".to_owned())
                } else if value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false") {
                    None
                } else {
                    Some(value)
                }
            })
        } else {
            None
        };
        let media_session =
            !args.open.is_empty() || (test_mode && env("SCREENBOX_E2E_MEDIA").is_some_and(|v| v == "1"));
        let test_theme = if test_mode {
            env("SCREENBOX_E2E_THEME")
                .as_deref()
                .and_then(Theme::from_setting_name)
        } else {
            None
        };
        let search_fixture = test_mode && env("SCREENBOX_E2E_SEARCH_FIXTURE").is_some_and(|v| v == "1");
        let list = |key: &str| {
            env(key)
                .map(|v| {
                    v.split(',')
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        };
        Self {
            test_mode,
            fast_animations: args.test_fast_animations,
            critical_error,
            media_session,
            exit_after_ms: args.exit_after_ms,
            test_theme,
            search_fixture,
            gamepad_keys: if test_mode {
                list("SCREENBOX_E2E_GAMEPAD")
            } else {
                Vec::new()
            },
            drop_paths: if test_mode {
                list("SCREENBOX_E2E_DROP")
            } else {
                Vec::new()
            },
        }
    }
}

/// One named library item used by the placeholder shell search.
#[derive(Clone, Debug)]
struct LibraryItem {
    name: String,
}

impl Named for LibraryItem {
    fn name(&self) -> &str {
        &self.name
    }
}

/// The library snapshot searched by the shell. P7-B1 replaces the empty snapshot with the real
/// fetched library; `--test-mode` + `SCREENBOX_E2E_SEARCH_FIXTURE=1` seeds a deterministic one.
#[derive(Default)]
struct SearchLibrary {
    songs: Vec<Arc<LibraryItem>>,
    videos: Vec<Arc<LibraryItem>>,
    artists: BTreeMap<String, Arc<LibraryItem>>,
    albums: BTreeMap<String, Arc<LibraryItem>>,
    playlists: Vec<Arc<LibraryItem>>,
}

impl SearchLibrary {
    fn fixture() -> Self {
        let item = |name: &str| {
            Arc::new(LibraryItem {
                name: name.to_owned(),
            })
        };
        let mut artists = BTreeMap::new();
        for name in ["Sintel Orchestra", "Beethoven"] {
            artists.insert(name.to_owned(), item(name));
        }
        let mut albums = BTreeMap::new();
        for name in ["Sintel OST", "Beethoven 9"] {
            albums.insert(name.to_owned(), item(name));
        }
        Self {
            songs: vec![item("Sintel Theme"), item("Beethoven Symphony")],
            videos: vec![item("Sintel"), item("Big Buck Bunny")],
            artists,
            albums,
            playlists: vec![item("Sintel Favourites")],
        }
    }

    fn suggestions(
        &self,
        query: &str,
    ) -> Vec<screenbox_core::models::SearchSuggestion<LibraryItem, LibraryItem, LibraryItem, LibraryItem>>
    {
        screenbox_media::search::get_suggestions(
            query,
            &self.songs,
            &self.videos,
            &self.artists,
            &self.albums,
            &self.playlists,
        )
    }

    fn result_total(&self, query: &str) -> usize {
        let result = screenbox_media::search::search_local_library(
            query,
            &self.songs,
            &self.videos,
            &self.artists,
            &self.albums,
            &self.playlists,
        );
        result.songs.len()
            + result.videos.len()
            + result.artists.len()
            + result.albums.len()
            + result.playlists.len()
    }
}

const QR_PATH: &str = r#"M16,18 H44 M48,18 H56 M60,18 H68 M80,18 H100 M104,18 H132 M16,22 H20 M40,22 H44 M48,22 H56 M80,22 H84 M88,22 H92 M104,22 H108 M128,22 H132 M16,26 H20 M24,26 H36 M40,26 H44 M52,26 H76 M92,26 H96 M104,26 H108 M112,26 H124 M128,26 H132 M16,30 H20 M24,30 H36 M40,30 H44 M48,30 H52 M68,30 H80 M84,30 H88 M92,30 H100 M104,30 H108 M112,30 H124 M128,30 H132 M16,34 H20 M24,34 H36 M40,34 H44 M56,34 H60 M68,34 H84 M92,34 H96 M104,34 H108 M112,34 H124 M128,34 H132 M16,38 H20 M40,38 H44 M52,38 H56 M64,38 H68 M72,38 H76 M80,38 H84 M92,38 H100 M104,38 H108 M128,38 H132 M16,42 H44 M48,42 H52 M56,42 H60 M64,42 H68 M72,42 H76 M80,42 H84 M88,42 H92 M96,42 H100 M104,42 H132 M48,46 H52 M60,46 H64 M72,46 H80 M84,46 H88 M16,50 H20 M24,50 H32 M36,50 H48 M60,50 H68 M72,50 H76 M84,50 H100 M104,50 H108 M116,50 H120 M124,50 H132 M16,54 H20 M28,54 H36 M48,54 H56 M80,54 H84 M92,54 H100 M104,54 H116 M128,54 H132 M20,58 H24 M32,58 H44 M48,58 H56 M64,58 H76 M80,58 H84 M96,58 H104 M108,58 H112 M120,58 H128 M16,62 H20 M24,62 H40 M56,62 H72 M76,62 H84 M88,62 H96 M100,62 H108 M112,62 H116 M128,62 H132 M36,66 H44 M48,66 H64 M68,66 H80 M84,66 H88 M92,66 H96 M116,66 H124 M20,70 H24 M28,70 H40 M44,70 H48 M52,70 H64 M68,70 H84 M92,70 H96 M104,70 H108 M120,70 H132 M16,74 H24 M32,74 H36 M40,74 H44 M52,74 H56 M60,74 H68 M72,74 H76 M84,74 H100 M104,74 H108 M120,74 H132 M28,78 H32 M36,78 H40 M44,78 H68 M72,78 H76 M92,78 H116 M124,78 H128 M28,82 H44 M48,82 H52 M68,82 H72 M80,82 H84 M88,82 H100 M112,82 H120 M124,82 H128 M20,86 H24 M28,86 H32 M48,86 H56 M72,86 H76 M84,86 H88 M108,86 H112 M116,86 H128 M16,90 H20 M28,90 H32 M40,90 H48 M52,90 H56 M76,90 H88 M96,90 H100 M104,90 H116 M120,90 H124 M36,94 H40 M44,94 H48 M60,94 H68 M72,94 H88 M104,94 H116 M120,94 H124 M20,98 H52 M64,98 H72 M76,98 H92 M96,98 H124 M48,102 H56 M60,102 H64 M68,102 H72 M96,102 H100 M112,102 H132 M16,106 H44 M48,106 H56 M64,106 H72 M80,106 H100 M104,106 H108 M112,106 H120 M124,106 H128 M16,110 H20 M40,110 H44 M48,110 H52 M56,110 H64 M76,110 H80 M96,110 H100 M112,110 H120 M124,110 H132 M16,114 H20 M24,114 H36 M40,114 H44 M52,114 H68 M72,114 H80 M84,114 H88 M96,114 H116 M120,114 H132 M16,118 H20 M24,118 H36 M40,118 H44 M48,118 H52 M64,118 H96 M100,118 H104 M108,118 H120 M128,118 H132 M16,122 H20 M24,122 H36 M40,122 H44 M48,122 H72 M80,122 H84 M88,122 H92 M96,122 H100 M108,122 H112 M120,122 H124 M128,122 H132 M16,126 H20 M40,126 H44 M60,126 H64 M68,126 H76 M80,126 H84 M96,126 H104 M108,126 H112 M116,126 H120 M124,126 H128 M16,130 H44 M48,130 H56 M72,130 H80 M88,130 H108 M124,130 H128"#;

/// The shell application state.
pub struct Shell {
    title: String,
    options: ShellOptions,
    library: SearchLibrary,
    frame: ContentFrame,
    selected_nav: Option<ShellNavItem>,
    pane_open: bool,
    player_visibility: PlayerVisibilityState,
    queue_nonempty: bool,
    media_session: bool,
    media_has_video: bool,
    media_aspect: f64,
    critical_error: Option<String>,
    search_query: String,
    ui_suggestions: Vec<Suggestion>,
    suggestion_kinds: Vec<SearchSuggestionType>,
    suggestion_texts: Vec<String>,
    search_focus: bool,
    search_open: bool,
    search_highlight: Option<usize>,
    window: WindowModeController,
    bounds: WindowBounds,
    window_size: (f32, f32),
    max_size: Size,
    maximized: bool,
    focused: bool,
    window_origin: (i32, i32),
    ppp: f32,
    bindings: InputBindings,
    input_target: InputTarget,
    modifiers: ModifiersState,
    ime_composing: bool,
    focused_text_input: bool,
    hold_key_down: bool,
    hold_rate: f32,
    controls_hidden: bool,
    repaint_requested: bool,
    force_closed: bool,
    last_layout_mode: Option<MainPaneMode>,
    key_tips_active: bool,
    key_tip_prefix: Option<char>,
    last_shell_state: Option<&'static str>,
    transition_from: Option<&'static str>,
    transition_start: Option<Instant>,
    pointer_pos: Option<Pos2>,
    left_down: bool,
    drag_start: Option<Pos2>,
    drag_last: Option<Pos2>,
    hovered_items: Vec<DndItemKind>,
    pending_gamepad: Vec<String>,
    pending_drop: Vec<String>,
    theme: Theme,
    system: SystemAppearance,
    watcher: Option<PortalAppearanceWatcher>,
    frame_count: u64,
    first_frame_logged: bool,
    last_heartbeat: Instant,
    frame_times: Vec<f32>,
    last_frame_at: Option<Instant>,
    exit_after: Option<Duration>,
    exit_reason: Option<&'static str>,
    host_commands: Vec<HostCommand>,
    last_state: Option<StateSnapshot>,
    reported_controls: HashMap<String, (i32, i32, i32, i32)>,
    drag_active: bool,
    emitted_critical: bool,
    emitted_player: Option<PlayerVisibilityState>,
    emitted_window_mode: Option<WindowViewMode>,
    initial_pane_resolved: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct StateSnapshot {
    state: &'static str,
    mode: &'static str,
    width: i32,
    pane_open: bool,
    route: RouteId,
    title: String,
    selected: Option<&'static str>,
    back: bool,
    player: &'static str,
    view_mode: u8,
}

fn mode_name(mode: MainPaneMode) -> &'static str {
    match mode {
        MainPaneMode::Minimal => "minimal",
        MainPaneMode::Compact => "compact",
        MainPaneMode::Expanded => "expanded",
    }
}

fn player_name(state: PlayerVisibilityState) -> &'static str {
    match state {
        PlayerVisibilityState::Hidden => "hidden",
        PlayerVisibilityState::Minimal => "minimal",
        PlayerVisibilityState::Visible => "visible",
    }
}

fn window_mode_name(mode: WindowViewMode) -> &'static str {
    match mode {
        WindowViewMode::Default => "Default",
        WindowViewMode::Compact => "Compact",
        WindowViewMode::FullScreen => "FullScreen",
    }
}

fn fmt1(value: f32) -> String {
    format!("{value:.1}")
}

fn now_ms() -> u64 {
    e2e::elapsed_ms().max(0.0) as u64
}

/// Maps a winit physical key to the registry's layout-independent key code.
fn key_from_winit(physical: PhysicalKey) -> Option<KeyCode> {
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    Some(match code {
        WinitKeyCode::KeyA => KeyCode::Letter('A'),
        WinitKeyCode::KeyB => KeyCode::Letter('B'),
        WinitKeyCode::KeyC => KeyCode::Letter('C'),
        WinitKeyCode::KeyD => KeyCode::Letter('D'),
        WinitKeyCode::KeyE => KeyCode::Letter('E'),
        WinitKeyCode::KeyF => KeyCode::Letter('F'),
        WinitKeyCode::KeyG => KeyCode::Letter('G'),
        WinitKeyCode::KeyH => KeyCode::Letter('H'),
        WinitKeyCode::KeyI => KeyCode::Letter('I'),
        WinitKeyCode::KeyJ => KeyCode::Letter('J'),
        WinitKeyCode::KeyK => KeyCode::Letter('K'),
        WinitKeyCode::KeyL => KeyCode::Letter('L'),
        WinitKeyCode::KeyM => KeyCode::Letter('M'),
        WinitKeyCode::KeyN => KeyCode::Letter('N'),
        WinitKeyCode::KeyO => KeyCode::Letter('O'),
        WinitKeyCode::KeyP => KeyCode::Letter('P'),
        WinitKeyCode::KeyQ => KeyCode::Letter('Q'),
        WinitKeyCode::KeyR => KeyCode::Letter('R'),
        WinitKeyCode::KeyS => KeyCode::Letter('S'),
        WinitKeyCode::KeyT => KeyCode::Letter('T'),
        WinitKeyCode::KeyU => KeyCode::Letter('U'),
        WinitKeyCode::KeyV => KeyCode::Letter('V'),
        WinitKeyCode::KeyW => KeyCode::Letter('W'),
        WinitKeyCode::KeyX => KeyCode::Letter('X'),
        WinitKeyCode::KeyY => KeyCode::Letter('Y'),
        WinitKeyCode::KeyZ => KeyCode::Letter('Z'),
        WinitKeyCode::Digit0 => KeyCode::Digit(0),
        WinitKeyCode::Digit1 => KeyCode::Digit(1),
        WinitKeyCode::Digit2 => KeyCode::Digit(2),
        WinitKeyCode::Digit3 => KeyCode::Digit(3),
        WinitKeyCode::Digit4 => KeyCode::Digit(4),
        WinitKeyCode::Digit5 => KeyCode::Digit(5),
        WinitKeyCode::Digit6 => KeyCode::Digit(6),
        WinitKeyCode::Digit7 => KeyCode::Digit(7),
        WinitKeyCode::Digit8 => KeyCode::Digit(8),
        WinitKeyCode::Digit9 => KeyCode::Digit(9),
        WinitKeyCode::Numpad0 => KeyCode::Numpad(0),
        WinitKeyCode::Numpad1 => KeyCode::Numpad(1),
        WinitKeyCode::Numpad2 => KeyCode::Numpad(2),
        WinitKeyCode::Numpad3 => KeyCode::Numpad(3),
        WinitKeyCode::Numpad4 => KeyCode::Numpad(4),
        WinitKeyCode::Numpad5 => KeyCode::Numpad(5),
        WinitKeyCode::Numpad6 => KeyCode::Numpad(6),
        WinitKeyCode::Numpad7 => KeyCode::Numpad(7),
        WinitKeyCode::Numpad8 => KeyCode::Numpad(8),
        WinitKeyCode::Numpad9 => KeyCode::Numpad(9),
        WinitKeyCode::Equal => KeyCode::OemPlus,
        WinitKeyCode::Minus => KeyCode::OemMinus,
        WinitKeyCode::Comma => KeyCode::OemComma,
        WinitKeyCode::Period => KeyCode::OemPeriod,
        WinitKeyCode::NumpadAdd => KeyCode::Add,
        WinitKeyCode::NumpadSubtract => KeyCode::Subtract,
        WinitKeyCode::F1 => KeyCode::Function(1),
        WinitKeyCode::F2 => KeyCode::Function(2),
        WinitKeyCode::F3 => KeyCode::Function(3),
        WinitKeyCode::F4 => KeyCode::Function(4),
        WinitKeyCode::F5 => KeyCode::Function(5),
        WinitKeyCode::F6 => KeyCode::Function(6),
        WinitKeyCode::F7 => KeyCode::Function(7),
        WinitKeyCode::F8 => KeyCode::Function(8),
        WinitKeyCode::F9 => KeyCode::Function(9),
        WinitKeyCode::F10 => KeyCode::Function(10),
        WinitKeyCode::F11 => KeyCode::Function(11),
        WinitKeyCode::F12 => KeyCode::Function(12),
        WinitKeyCode::ArrowLeft => KeyCode::Left,
        WinitKeyCode::ArrowRight => KeyCode::Right,
        WinitKeyCode::ArrowUp => KeyCode::Up,
        WinitKeyCode::ArrowDown => KeyCode::Down,
        WinitKeyCode::Home => KeyCode::Home,
        WinitKeyCode::End => KeyCode::End,
        WinitKeyCode::PageUp => KeyCode::PageUp,
        WinitKeyCode::PageDown => KeyCode::PageDown,
        WinitKeyCode::Space => KeyCode::Space,
        WinitKeyCode::Enter => KeyCode::Enter,
        WinitKeyCode::Escape => KeyCode::Escape,
        WinitKeyCode::Tab => KeyCode::Tab,
        WinitKeyCode::Delete => KeyCode::Delete,
        _ => return None,
    })
}

fn gamepad_key(name: &str) -> Option<KeyCode> {
    Some(match name {
        "GamepadX" => KeyCode::GamepadX,
        "GamepadY" => KeyCode::GamepadY,
        "GamepadB" => KeyCode::GamepadB,
        "GamepadView" => KeyCode::GamepadView,
        "GamepadMenu" => KeyCode::GamepadMenu,
        "GamepadLeftShoulder" => KeyCode::GamepadLeftShoulder,
        "GamepadRightShoulder" => KeyCode::GamepadRightShoulder,
        "GamepadLeftTrigger" => KeyCode::GamepadLeftTrigger,
        "GamepadRightTrigger" => KeyCode::GamepadRightTrigger,
        "GamepadRightThumbstickLeft" => KeyCode::GamepadRightThumbstickLeft,
        "GamepadRightThumbstickRight" => KeyCode::GamepadRightThumbstickRight,
        "GamepadRightThumbstickUp" => KeyCode::GamepadRightThumbstickUp,
        "GamepadRightThumbstickDown" => KeyCode::GamepadRightThumbstickDown,
        _ => return None,
    })
}

fn dnd_kind(path: &str) -> DndItemKind {
    if path.contains("://") {
        return DndItemKind::Uri;
    }
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".srt")
        || lower.ends_with(".vtt")
        || lower.ends_with(".ass")
        || lower.ends_with(".ssa")
        || lower.ends_with(".sub")
    {
        return DndItemKind::SubtitleFile;
    }
    let path = std::path::Path::new(path);
    if path.is_dir() {
        return DndItemKind::Folder;
    }
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let ext = ext.to_ascii_lowercase();
        if manifest::associations().any(|association| {
            association
                .file_types
                .iter()
                .any(|(extension, _)| extension.trim_start_matches('.').eq_ignore_ascii_case(&ext))
        }) {
            return DndItemKind::MediaFile;
        }
    }
    DndItemKind::Unsupported
}

fn dnd_action_name(action: pointer::DndAction) -> &'static str {
    match action {
        pointer::DndAction::Reject => "Reject",
        pointer::DndAction::PlayUri => "PlayUri",
        pointer::DndAction::PlayFiles { .. } => "PlayFiles",
        pointer::DndAction::AddExternalSubtitle => "AddExternalSubtitle",
        pointer::DndAction::AppendQueue => "AppendQueue",
        pointer::DndAction::AddPlaylist => "AddPlaylist",
    }
}

impl Shell {
    /// Creates the shell from the CLI/test options.
    #[must_use]
    pub fn new(options: ShellOptions) -> Self {
        let title = manifest::window_title();
        let library = if options.search_fixture {
            SearchLibrary::fixture()
        } else {
            SearchLibrary::default()
        };
        let (watcher, system) = if options.test_mode {
            (None, SystemAppearance::default())
        } else {
            let watcher = PortalAppearanceWatcher::start();
            let system = watcher.initial();
            (Some(watcher), system)
        };
        let theme = options.test_theme.unwrap_or(Theme::System);
        let player_visibility = if options.media_session {
            PlayerVisibilityState::Visible
        } else {
            PlayerVisibilityState::Hidden
        };
        let media_session = options.media_session;
        let pending_gamepad = options.gamepad_keys.clone();
        let pending_drop = options.drop_paths.clone();
        if let Some(message) = &options.critical_error {
            let message = message.clone();
            let _ = &message;
        }
        let critical_error = options.critical_error.clone();
        let exit_after = options.exit_after_ms.map(Duration::from_millis);
        Self {
            title,
            options,
            library,
            frame: ContentFrame::new(RouteId::Home),
            selected_nav: Some(ShellNavItem::Home),
            pane_open: true,
            player_visibility,
            queue_nonempty: media_session,
            media_session,
            media_has_video: false,
            media_aspect: 1.0,
            critical_error,
            search_query: String::new(),
            ui_suggestions: Vec::new(),
            suggestion_kinds: Vec::new(),
            suggestion_texts: Vec::new(),
            search_focus: false,
            search_open: false,
            search_highlight: None,
            window: WindowModeController::new(),
            bounds: WindowBounds {
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
            },
            window_size: (1280.0, 720.0),
            max_size: Size::new(1904.0, 1024.0),
            maximized: false,
            focused: true,
            window_origin: (0, 0),
            ppp: 1.0,
            bindings: InputBindings::new(GestureSettings::desktop()),
            input_target: InputTarget::default(),
            modifiers: ModifiersState::empty(),
            ime_composing: false,
            focused_text_input: false,
            hold_key_down: false,
            hold_rate: 1.0,
            controls_hidden: false,
            repaint_requested: false,
            force_closed: false,
            last_layout_mode: None,
            key_tips_active: false,
            key_tip_prefix: None,
            last_shell_state: None,
            transition_from: None,
            transition_start: None,
            pointer_pos: None,
            left_down: false,
            drag_start: None,
            drag_last: None,
            hovered_items: Vec::new(),
            pending_gamepad,
            pending_drop,
            theme,
            system,
            watcher,
            frame_count: 0,
            first_frame_logged: false,
            last_heartbeat: Instant::now(),
            frame_times: Vec::with_capacity(600),
            last_frame_at: None,
            exit_after,
            exit_reason: None,
            host_commands: Vec::new(),
            last_state: None,
            reported_controls: HashMap::new(),
            drag_active: false,
            emitted_critical: false,
            emitted_player: None,
            emitted_window_mode: None,
            initial_pane_resolved: false,
        }
    }

    // -----------------------------------------------------------------------
    // Host-facing API
    // -----------------------------------------------------------------------

    /// The reason the shell asked to close, if any.
    #[must_use]
    pub fn exit_reason(&self) -> Option<&'static str> {
        self.exit_reason
    }

    /// Takes the queued host commands (window ops, drag, close).
    pub fn take_host_commands(&mut self) -> Vec<HostCommand> {
        std::mem::take(&mut self.host_commands)
    }

    /// Marks the shell as closing with `reason`.
    pub fn request_close(&mut self, reason: &'static str) {
        if self.exit_reason.is_none() {
            self.exit_reason = Some(reason);
        }
    }

    /// Updates the window bounds (in-session restore memory).
    pub fn set_bounds(&mut self, bounds: WindowBounds) {
        self.bounds = bounds;
    }

    /// Updates the window's maximized/focused flags from winit events.
    pub fn set_window_state(&mut self, maximized: bool, focused: bool) {
        self.maximized = maximized;
        self.focused = focused;
    }

    /// Records whether the platform negotiates always-on-top (Wayland compositors may not).
    pub fn set_always_on_top_supported(&mut self, supported: bool) {
        self.window.set_always_on_top_supported(supported);
    }

    /// External fullscreen loss from the host: resets the window-mode state.
    pub fn on_host_fullscreen_changed(&mut self, is_fullscreen: bool) -> bool {
        let changed = self.window.on_fullscreen_changed(is_fullscreen);
        if changed {
            self.emit_action("fullscreen", &[("on", "0"), ("external", "1")]);
            self.emit_window_mode_if_changed();
            self.request_repaint();
        }
        changed
    }

    #[cfg(test)]
    /// Whether the player's controls are currently hidden by Escape (Default mode).
    #[must_use]
    pub const fn controls_hidden(&self) -> bool {
        self.controls_hidden
    }

    /// Updates the window metrics for control markers (`sx`/`sy`) and hit-testing.
    pub fn set_window_metrics(&mut self, origin: (i32, i32), ppp: f32) {
        self.window_origin = origin;
        self.ppp = ppp.max(0.1);
    }

    /// Updates the logical inner size from a resize event.
    pub fn set_window_size(&mut self, width: f32, height: f32) {
        if width > 0.0 && height > 0.0 {
            self.window_size = (width, height);
        }
    }

    /// Updates the maximum window size from the output's work area.
    pub fn set_max_window_size(&mut self, size: Size) {
        if size.width > 0.0 && size.height > 0.0 {
            self.max_size = size;
        }
    }

    #[cfg(test)]
    /// Sets the critical error message (real app start-up failure path; also the test hook).
    pub fn set_critical_error(&mut self, message: String) {
        self.critical_error = Some(message);
    }

    /// Injects a gamepad key press (test hook / future gamepad backend).
    pub fn inject_gamepad(&mut self, key: KeyCode) {
        let event = InputEvent {
            key,
            modifiers: KeyModifiers::NONE,
            pressed: true,
            repeat: false,
            device: InputDevice::Gamepad,
        };
        self.dispatch_input_event(event);
    }

    #[cfg(test)]
    /// Current player visibility state (for tests).
    #[must_use]
    pub const fn player_visibility(&self) -> PlayerVisibilityState {
        self.player_visibility
    }

    #[cfg(test)]
    /// Current root route (for tests).
    #[must_use]
    pub fn current_route(&self) -> RouteId {
        self.frame.current()
    }

    #[cfg(test)]
    /// Whether the pane is open (for tests).
    #[must_use]
    pub const fn pane_open(&self) -> bool {
        self.pane_open
    }

    // -----------------------------------------------------------------------
    // Raw window events -> registry dispatch
    // -----------------------------------------------------------------------

    fn key_modifiers(&self) -> KeyModifiers {
        KeyModifiers {
            ctrl: self.modifiers.control_key(),
            alt: self.modifiers.alt_key(),
            shift: self.modifiers.shift_key(),
            windows: self.modifiers.super_key(),
        }
    }

    fn current_mode(&self) -> MainPaneMode {
        shell::display_mode(self.window_size.0)
    }

    fn input_context(&self) -> InputContext {
        let mode = self.current_mode();
        let player_active = self.player_visibility != PlayerVisibilityState::Hidden;
        let media = self.media_session && player_active;
        InputContext {
            focused_text_input: self.focused_text_input,
            ime_composing: self.ime_composing,
            dialog_open: self.critical_error.is_some(),
            menu_open: false,
            player_visible: player_active,
            player_compact: self.window.mode() == WindowViewMode::Compact,
            player_fullscreen: self.window.mode() == WindowViewMode::FullScreen,
            player_minimal: self.player_visibility == PlayerVisibilityState::Minimal,
            controls_visible: self.player_visibility == PlayerVisibilityState::Visible
                && !self.controls_hidden,
            media_present: media,
            active_item: media,
            can_seek: media,
            paused: false,
            playing: media,
            subtitle_tracks: usize::from(media),
            selection_visible: false,
            selection_remove_visible: false,
            list_has_items: false,
            more_menu_open: false,
            media_menu_open: false,
            has_file_location: false,
            playlist_delete_menu_open: false,
            queue_nonempty: self.queue_nonempty,
            nav_expanded: mode == MainPaneMode::Expanded,
            gesture_press_and_hold: true,
        }
    }

    /// Handles a raw winit window event. Returns `true` when the event was consumed by the input
    /// registry so the host must not forward it to egui (avoiding double-handling of chords).
    pub fn on_window_event(&mut self, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::ModifiersChanged(mods) => {
                let was_alt = self.modifiers.alt_key();
                self.modifiers = mods.state();
                if !was_alt
                    && self.modifiers.alt_key()
                    && self.player_visibility != PlayerVisibilityState::Visible
                    && self.critical_error.is_none()
                    && !self.focused_text_input
                {
                    self.key_tips_active = true;
                    self.key_tip_prefix = None;
                    self.request_repaint();
                }
                false
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let Some(key) = key_from_winit(event.physical_key) else {
                    return false;
                };
                if self.key_tips_active && event.state == ElementState::Pressed {
                    if !self.focused_text_input {
                        if let KeyCode::Letter(ch) = key {
                            self.handle_access_key(ch);
                            return true;
                        }
                        if key == KeyCode::Escape {
                            self.key_tips_active = false;
                            self.key_tip_prefix = None;
                            self.request_repaint();
                            return true;
                        }
                    }
                    // Any other key (e.g. Alt+Left Back, or text focus) cancels key-tip mode
                    // and dispatches normally instead of being swallowed.
                    self.key_tips_active = false;
                    self.key_tip_prefix = None;
                    self.request_repaint();
                }
                if event.state == ElementState::Released {
                    if key == KeyCode::Space && self.hold_key_down {
                        self.hold_key_down = false;
                        let outcome = self.bindings.hold_release(now_ms(), self.hold_rate);
                        self.emit_hold_outcome("release", outcome);
                        if outcome.toggle_play_pause {
                            self.emit_action("play_pause", &[("source", "hold"), ("deferred", "1")]);
                        }
                        self.request_repaint();
                    }
                    return false;
                }
                let input = InputEvent {
                    key,
                    modifiers: self.key_modifiers(),
                    pressed: true,
                    repeat: event.repeat,
                    device: InputDevice::Keyboard,
                };
                let handled = self.dispatch_input_event(input);
                if handled && key == KeyCode::Space && self.hold_key_down {
                    let context = self.input_context();
                    let outcome = self.bindings.hold_press(
                        now_ms(),
                        context.gesture_press_and_hold,
                        context.playing,
                        self.hold_rate,
                    );
                    if outcome.toggle_play_pause {
                        self.emit_action("play_pause", &[("source", "space"), ("deferred", "1")]);
                        self.hold_key_down = false;
                    } else {
                        self.request_repaint_after(Duration::from_millis(50));
                    }
                }
                handled
            }
            WindowEvent::MouseInput { state, button, .. } => match button {
                MouseButton::Back => {
                    let input = InputEvent {
                        key: KeyCode::MouseXButton1,
                        modifiers: self.key_modifiers(),
                        pressed: *state == ElementState::Pressed,
                        repeat: false,
                        device: InputDevice::Mouse,
                    };
                    self.dispatch_input_event(input)
                }
                MouseButton::Left => {
                    if *state == ElementState::Pressed {
                        self.left_down = true;
                        self.drag_start = self.pointer_pos;
                        self.drag_last = self.pointer_pos;
                    } else {
                        self.left_down = false;
                        if self.drag_start.is_some() {
                            self.drag_start = None;
                            self.drag_last = None;
                            let end = self.bindings.gestures.on_manipulation_completed();
                            if e2e::enabled() {
                                e2e::marker(
                                    "gesture",
                                    &[
                                        ("kind", "slide_end"),
                                        ("override_ms", &end.override_controls_hide_delay_ms.to_string()),
                                    ],
                                );
                            }
                        }
                    }
                    false
                }
                _ => false,
            },
            WindowEvent::CursorMoved { position, .. } => {
                let ppp = self.ppp.max(0.1);
                let pos = Pos2::new(position.x as f32 / ppp, position.y as f32 / ppp);
                self.pointer_pos = Some(pos);
                if self.left_down
                    && self.player_visibility == PlayerVisibilityState::Visible
                    && self.media_session
                    && let (Some(last), Some(start)) = (self.drag_last, self.drag_start)
                {
                    let dx = f64::from(pos.x - last.x);
                    let dy = f64::from(pos.y - last.y);
                    let cum_x = f64::from(pos.x - start.x);
                    let cum_y = f64::from(pos.y - start.y);
                    let out = self
                        .bindings
                        .gestures
                        .process_slide(dx, dy, cum_x, cum_y, true, 0.0);
                    if e2e::enabled()
                        && !matches!(out.effect, screenbox_ui::input::gestures::SlideEffect::None)
                    {
                        let effect = match out.effect {
                            screenbox_ui::input::gestures::SlideEffect::VolumeDelta(d) => {
                                format!("volume:{d}")
                            }
                            screenbox_ui::input::gestures::SlideEffect::Seek { offset_ms, .. } => {
                                format!("seek:{offset_ms:.0}")
                            }
                            screenbox_ui::input::gestures::SlideEffect::None => "none".to_owned(),
                        };
                        e2e::marker("gesture", &[("kind", "slide"), ("effect", &effect)]);
                    }
                    self.drag_last = Some(pos);
                }
                false
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                let (surface, value) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => {
                        if x.abs() > y.abs() {
                            (WheelSurface::PlayerHorizontal, f64::from(*x))
                        } else {
                            (WheelSurface::PlayerVertical, f64::from(*y))
                        }
                    }
                    MouseScrollDelta::PixelDelta(p) => {
                        if p.x.abs() > p.y.abs() {
                            (WheelSurface::PlayerHorizontal, p.x / 40.0)
                        } else {
                            (WheelSurface::PlayerVertical, p.y / 40.0)
                        }
                    }
                };
                if self.player_visibility == PlayerVisibilityState::Visible && self.media_session {
                    let touchpad = matches!(
                        phase,
                        winit::event::TouchPhase::Started
                            | winit::event::TouchPhase::Moved
                            | winit::event::TouchPhase::Ended
                            | winit::event::TouchPhase::Cancelled
                    );
                    let wheel = WheelEvent {
                        delta: value,
                        modifiers: self.key_modifiers(),
                        is_touchpad: Some(touchpad),
                        can_seek: true,
                    };
                    let outcome = pointer::wheel(surface, &wheel);
                    if e2e::enabled() {
                        match outcome {
                            WheelOutcome::VolumeDelta { delta, .. } => {
                                e2e::marker(
                                    "wheel",
                                    &[
                                        ("surface", "player_vertical"),
                                        ("kind", "volume"),
                                        ("delta", &delta.to_string()),
                                    ],
                                );
                            }
                            WheelOutcome::PlayerSeekSeconds { seconds, .. } => {
                                let seek = self.bindings.wheel_seek.apply(now_ms(), seconds, 0.0);
                                e2e::marker(
                                    "wheel",
                                    &[
                                        ("surface", "player_horizontal"),
                                        ("kind", "seek"),
                                        ("seconds", &format!("{seconds:.2}")),
                                        ("target_ms", &format!("{:.0}", seek.target_ms)),
                                    ],
                                );
                            }
                            WheelOutcome::None => {
                                e2e::marker("wheel", &[("surface", "player"), ("kind", "none")]);
                            }
                            WheelOutcome::SeekBarMillis { .. } | WheelOutcome::ListScroll => {}
                        }
                    }
                    return true;
                }
                if e2e::enabled() {
                    e2e::marker("wheel", &[("surface", "list"), ("delta", &format!("{value:.2}"))]);
                }
                false
            }
            WindowEvent::Ime(ime) => {
                match ime {
                    Ime::Preedit(text, _) => self.ime_composing = !text.is_empty(),
                    Ime::Commit(_) | Ime::Disabled | Ime::Enabled => {
                        self.ime_composing = false;
                    }
                }
                false
            }
            WindowEvent::HoveredFile(path) => {
                let kind = dnd_kind(&path.to_string_lossy());
                self.hovered_items.push(kind);
                let target = if self.player_visibility == PlayerVisibilityState::Visible {
                    DndTarget::Player
                } else {
                    DndTarget::Shell
                };
                let hover = pointer::dnd_drag_over(
                    target,
                    &self.hovered_items,
                    DndContext {
                        enqueue_all_files_in_folder: false,
                        current_has_media: self.media_session,
                    },
                );
                if e2e::enabled() {
                    e2e::marker(
                        "dnd",
                        &[
                            ("kind", "hover"),
                            (
                                "target",
                                if target == DndTarget::Player {
                                    "Player"
                                } else {
                                    "Shell"
                                },
                            ),
                            ("accepted", if hover.accepted { "1" } else { "0" }),
                            (
                                "operation",
                                if hover.operation == pointer::DndOperation::Link {
                                    "Link"
                                } else {
                                    "None"
                                },
                            ),
                            ("caption", hover.caption.unwrap_or("")),
                        ],
                    );
                }
                false
            }
            WindowEvent::HoveredFileCancelled => {
                self.hovered_items.clear();
                false
            }
            WindowEvent::DroppedFile(path) => {
                self.hovered_items.clear();
                let kind = dnd_kind(&path.to_string_lossy());
                self.handle_drop(&[kind], &path.to_string_lossy());
                false
            }
            _ => false,
        }
    }

    fn handle_drop(&mut self, kinds: &[DndItemKind], label: &str) {
        let target = if self.player_visibility == PlayerVisibilityState::Visible {
            DndTarget::Player
        } else {
            DndTarget::Shell
        };
        let context = DndContext {
            enqueue_all_files_in_folder: false,
            current_has_media: self.media_session,
        };
        let outcome = pointer::dnd_drop(target, kinds, context);
        if e2e::enabled() {
            e2e::marker(
                "dnd",
                &[
                    ("kind", "drop"),
                    (
                        "target",
                        if target == DndTarget::Player {
                            "Player"
                        } else {
                            "Shell"
                        },
                    ),
                    ("accepted", if outcome.accepted { "1" } else { "0" }),
                    ("action", dnd_action_name(outcome.action)),
                    ("path", label),
                ],
            );
        }
        if outcome.accepted
            && matches!(
                outcome.action,
                pointer::DndAction::PlayFiles { .. } | pointer::DndAction::PlayUri
            )
        {
            self.media_session = true;
            self.queue_nonempty = true;
            // Upstream default AutoResize=Never: playing a file shows the minimal player.
            self.set_player_visibility(PlayerVisibilityState::Minimal);
            self.emit_action(
                "drop_play",
                &[(
                    "target",
                    if target == DndTarget::Player {
                        "Player"
                    } else {
                        "Shell"
                    },
                )],
            );
        }
    }

    fn handle_access_key(&mut self, ch: char) {
        let ch = ch.to_ascii_uppercase();
        if let Some(prefix) = self.key_tip_prefix {
            self.key_tips_active = false;
            self.key_tip_prefix = None;
            if prefix == 'N' {
                let action = match ch {
                    'E' => Some(InputAction::TogglePane),
                    'F' => Some(InputAction::FocusSearch),
                    'H' => Some(InputAction::NavigateHome),
                    'M' => Some(InputAction::NavigateMusic),
                    'V' => Some(InputAction::NavigateVideos),
                    'N' => Some(InputAction::NavigateNetwork),
                    'Q' => Some(InputAction::NavigateQueue),
                    'P' => Some(InputAction::NavigatePlaylists),
                    'S' => Some(InputAction::NavigateSettings),
                    _ => None,
                };
                if let Some(action) = action {
                    self.emit_action("access_key", &[("key", &format!("N{ch}"))]);
                    self.apply_action(action);
                }
            }
            self.request_repaint();
            return;
        }
        match ch {
            'N' => {
                self.key_tip_prefix = Some('N');
                self.emit_action("access_key", &[("key", "N")]);
            }
            'B' => {
                self.key_tips_active = false;
                self.emit_action("access_key", &[("key", "B")]);
                self.go_back();
            }
            _ => {
                self.key_tips_active = false;
            }
        }
        self.request_repaint();
    }

    fn dispatch_input_event(&mut self, event: InputEvent) -> bool {
        let context = self.input_context();
        let Some(dispatched) = screenbox_ui::input::dispatch(&event, &context) else {
            return false;
        };
        let action = dispatched.action;
        if self.input_target.actions.len() >= 64 {
            self.input_target.actions.clear();
        }
        self.input_target.apply(dispatched);
        if e2e::enabled() {
            e2e::marker(
                "input",
                &[
                    ("action", &format!("{action:?}")),
                    ("scope", &format!("{:?}", dispatched.spec.scope)),
                    ("id", dispatched.spec.id),
                    ("repeat", if event.repeat { "1" } else { "0" }),
                ],
            );
        }
        if action == InputAction::PlayPauseHold {
            self.hold_key_down = true;
        }
        self.apply_action(action);
        if event.repeat && matches!(action, InputAction::TogglePane | InputAction::FocusSearch) {
            // Repeat policy is enforced by dispatch (IgnoreRepeat); nothing extra.
        }
        true
    }

    fn apply_action(&mut self, action: InputAction) {
        let player_visible = self.player_visibility == PlayerVisibilityState::Visible;
        match action {
            InputAction::TogglePane if !player_visible => {
                self.pane_open = !self.pane_open;
                self.force_closed = !self.pane_open;
                self.emit_action("toggle_pane", &[("open", if self.pane_open { "1" } else { "0" })]);
            }
            InputAction::FocusSearch if !player_visible => {
                if !self.pane_open {
                    self.pane_open = true;
                    self.force_closed = false;
                }
                self.search_focus = true;
                self.emit_action("focus_search", &[]);
            }
            InputAction::TogglePane | InputAction::FocusSearch => {}
            InputAction::Back => {
                self.go_back();
            }
            InputAction::NavigateHome => self.navigate_item(ShellNavItem::Home),
            InputAction::NavigateMusic => self.navigate_item(ShellNavItem::Music),
            InputAction::NavigateVideos => self.navigate_item(ShellNavItem::Videos),
            InputAction::NavigateNetwork => self.navigate_item(ShellNavItem::Network),
            InputAction::NavigateQueue => self.navigate_item(ShellNavItem::PlayQueue),
            InputAction::NavigatePlaylists => self.navigate_item(ShellNavItem::Playlists),
            InputAction::NavigateSettings => self.navigate_item(ShellNavItem::Settings),
            InputAction::ToggleFullscreen => self.toggle_fullscreen(),
            InputAction::ToggleCompactOverlay => self.toggle_compact_overlay(),
            InputAction::TogglePlayer => match self.player_visibility {
                PlayerVisibilityState::Visible => {
                    self.player_go_back();
                    self.emit_action("toggle_player", &[("state", player_name(self.player_visibility))]);
                }
                _ if self.queue_nonempty || self.media_session => {
                    self.set_player_visibility(PlayerVisibilityState::Visible);
                    self.emit_action("toggle_player", &[("state", "visible")]);
                }
                _ => {}
            },
            InputAction::RestorePlayer => {
                self.set_player_visibility(PlayerVisibilityState::Visible);
                self.emit_action("restore_player", &[]);
            }
            InputAction::MinimizePlayer => self.minimize_player(),
            InputAction::EscapePlayer => self.player_escape(),
            InputAction::ResizeGrow => self.resize_window_action(1.1, "grow"),
            InputAction::ResizeShrink => self.resize_window_action(0.9, "shrink"),
            InputAction::Resize50Percent => self.resize_window_action(0.5, "50"),
            InputAction::Resize100Percent => self.resize_window_action(1.0, "100"),
            InputAction::Resize150Percent => self.resize_window_action(1.5, "150"),
            InputAction::ResizeFit => self.resize_fit(),
            InputAction::SeekPercent(percent) => {
                self.emit_action(
                    "seek_percent",
                    &[("percent", &percent.to_string()), ("deferred", "1")],
                );
            }
            // Player transport/seek/volume/mute/shuffle/repeat/subtitles/menu/selection and list
            // actions: dispatch is real (marker emitted above); targets arrive in P7. No OSD and
            // no playback state is faked.
            other => {
                self.emit_action("deferred", &[("action", &format!("{other:?}"))]);
            }
        }
        self.request_repaint();
    }

    // -----------------------------------------------------------------------
    // Shell state transitions
    // -----------------------------------------------------------------------

    fn emit_action(&self, name: &str, fields: &[(&str, &str)]) {
        if !e2e::enabled() {
            return;
        }
        let mut all: Vec<(&str, &str)> = Vec::with_capacity(fields.len() + 1);
        all.push(("name", name));
        all.extend_from_slice(fields);
        e2e::marker("action", &all);
    }

    fn emit_navigate(&mut self, route: RouteId, param: &RouteParam, source: &str) {
        let page = self.frame.current_page();
        let title = self.frame.title();
        let selected = self.selected_nav.map_or("none", ShellNavItem::tag);
        if e2e::enabled() {
            e2e::marker(
                "action",
                &[
                    ("name", "navigate"),
                    ("route", route.name()),
                    ("page", &title),
                    ("owner", page.owner()),
                    ("placeholder", if page.is_placeholder() { "1" } else { "0" }),
                    ("selected", selected),
                    ("back", if self.frame.can_go_back() { "1" } else { "0" }),
                    ("source", source),
                    ("param", param.label().unwrap_or("none")),
                ],
            );
        }
    }

    /// Navigates the root frame to `route`. Same-route navigation with a different parameter is
    /// allowed (upstream `ContentFrame.Navigate` pushes a new entry); only identical route+param
    /// is suppressed.
    pub fn navigate_to(&mut self, route: RouteId, param: RouteParam, source: &str) -> bool {
        if route == self.frame.current() && param == *self.frame.current_param() {
            self.emit_action("navigate_suppressed", &[("route", route.name())]);
            return false;
        }
        if self.player_visibility == PlayerVisibilityState::Visible {
            self.player_go_back();
        }
        if !self.frame.navigate(route, param.clone()) {
            self.emit_action("navigate_suppressed", &[("route", route.name())]);
            return false;
        }
        self.selected_nav = route.selected_nav(&param);
        self.emit_navigate(route, &param, source);
        self.request_repaint();
        true
    }

    fn navigate_item(&mut self, item: ShellNavItem) {
        let route = routes::route_for_nav(item);
        let mode = self.current_mode();
        // NavigationView closes a light-dismissible pane when an item is invoked, even when the
        // destination is already the current page (duplicate suppression happens after).
        if self.pane_open && matches!(mode, MainPaneMode::Compact | MainPaneMode::Minimal) {
            self.pane_open = false;
            self.force_closed = false;
        }
        if route == self.frame.current() {
            self.selected_nav = Some(item);
            self.emit_action("navigate_suppressed", &[("route", route.name())]);
            self.request_repaint();
            return;
        }
        let _ = self.navigate_to(route, RouteParam::None, "nav");
    }

    /// Back request with upstream `TryGoBack` precedence: overlay pane (closes and falls through) ->
    /// visible player -> nested frame -> root frame. Returns whether the request was handled.
    pub fn go_back(&mut self) -> bool {
        let mode = self.current_mode();
        let pane_closed = self.pane_open && matches!(mode, MainPaneMode::Compact | MainPaneMode::Minimal);
        if pane_closed {
            self.pane_open = false;
        }
        if self.player_visibility == PlayerVisibilityState::Visible {
            let handled = self.player_go_back();
            self.emit_action(
                "back",
                &[("handled", if handled { "1" } else { "0" }), ("stage", "player")],
            );
            return handled;
        }
        if self.frame.nested_can_go_back() {
            let handled = self.frame.nested_go_back();
            self.emit_action(
                "back",
                &[
                    ("handled", if handled { "1" } else { "0" }),
                    ("stage", "nested"),
                    ("route", self.frame.current().name()),
                ],
            );
            self.request_repaint();
            return handled;
        }
        if self.frame.can_go_back() {
            let handled = self.frame.go_back();
            if handled {
                let route = self.frame.current();
                let param = self.frame.current_param().clone();
                self.selected_nav = route.selected_nav(&param);
                self.emit_action(
                    "back",
                    &[
                        ("handled", "1"),
                        ("stage", "frame"),
                        ("route", route.name()),
                        ("page", &self.frame.title()),
                        ("selected", self.selected_nav.map_or("none", ShellNavItem::tag)),
                        ("back", if self.frame.can_go_back() { "1" } else { "0" }),
                    ],
                );
            }
            self.request_repaint();
            return handled;
        }
        if pane_closed {
            self.emit_action("back", &[("handled", "1"), ("stage", "pane")]);
            self.request_repaint();
            return true;
        }
        self.emit_action("back", &[("handled", "0"), ("stage", "none")]);
        false
    }

    /// `PlayerPageViewModel.GoBack`: FullScreen/Compact exit the window mode (player stays
    /// visible); Default collapses to Minimal/Hidden.
    fn player_go_back(&mut self) -> bool {
        let (handled, commands) = self.window.go_back();
        if handled {
            self.push_window_commands(commands);
            return true;
        }
        self.collapse_player();
        true
    }

    fn collapse_player(&mut self) {
        let state = if self.queue_nonempty {
            PlayerVisibilityState::Minimal
        } else {
            PlayerVisibilityState::Hidden
        };
        self.set_player_visibility(state);
        self.emit_action("player_collapse", &[("state", player_name(state))]);
    }

    fn player_escape(&mut self) {
        let mode = self.window.mode();
        if matches!(mode, WindowViewMode::Compact | WindowViewMode::FullScreen) {
            let (handled, commands) = self.window.go_back();
            if handled {
                self.push_window_commands(commands);
                self.emit_action("escape_player", &[("stage", "window_mode")]);
            }
        } else if self.player_visibility == PlayerVisibilityState::Visible {
            self.controls_hidden = true;
            self.emit_action("escape_player", &[("stage", "controls")]);
        }
        self.request_repaint();
    }

    fn minimize_player(&mut self) {
        if self.player_visibility == PlayerVisibilityState::Visible {
            let (handled, commands) = self.window.go_back();
            if handled {
                self.push_window_commands(commands);
                self.emit_action(
                    "minimize_player",
                    &[(
                        "stage",
                        if self.window.mode() == WindowViewMode::Default {
                            "window_mode"
                        } else {
                            "window_mode_stay"
                        },
                    )],
                );
            } else {
                self.collapse_player();
                self.emit_action("minimize_player", &[("state", "minimal")]);
            }
        }
        self.request_repaint();
    }

    fn set_player_visibility(&mut self, state: PlayerVisibilityState) {
        self.controls_hidden = false;
        self.player_visibility = state;
        if state == PlayerVisibilityState::Hidden {
            self.search_focus = false;
            if self.hold_key_down {
                self.hold_key_down = false;
                let outcome = self.bindings.hold.cancel(self.hold_rate);
                self.emit_hold_outcome("cancel", outcome);
            }
        } else {
            self.media_session = self.media_session || state == PlayerVisibilityState::Visible;
            self.queue_nonempty = self.queue_nonempty || self.media_session;
        }
        self.emit_action("player_visibility", &[("state", player_name(state))]);
        self.request_repaint();
    }

    fn toggle_fullscreen(&mut self) {
        if self.window.mode() == WindowViewMode::Compact {
            self.emit_action("fullscreen", &[("ignored", "1")]);
            return;
        }
        let commands = self.window.toggle_fullscreen(self.bounds);
        if !commands.is_empty() {
            self.push_window_commands(commands);
            if self.window.mode() == WindowViewMode::FullScreen {
                self.set_player_visibility(PlayerVisibilityState::Visible);
            }
            self.emit_action(
                "fullscreen",
                &[(
                    "on",
                    if self.window.mode() == WindowViewMode::FullScreen {
                        "1"
                    } else {
                        "0"
                    },
                )],
            );
        }
    }

    fn toggle_compact_overlay(&mut self) {
        let commands = self
            .window
            .toggle_compact(self.bounds, self.media_has_video, self.media_aspect);
        if !commands.is_empty() {
            self.push_window_commands(commands);
            if self.window.mode() == WindowViewMode::Compact {
                self.set_player_visibility(PlayerVisibilityState::Visible);
            }
            self.emit_action(
                "compact_overlay",
                &[(
                    "on",
                    if self.window.mode() == WindowViewMode::Compact {
                        "1"
                    } else {
                        "0"
                    },
                )],
            );
        }
    }

    fn resize_window_action(&mut self, scalar: f64, label: &str) {
        let desired = Size::new(f64::from(self.window_size.0), f64::from(self.window_size.1));
        let max = self.max_size;
        if let Some(result) = window::resize_window(desired, scalar, max) {
            self.push_window_commands(vec![WindowCommand::SetInnerSize(Size::new(
                result.width,
                result.height,
            ))]);
            self.emit_action(
                "resize",
                &[("kind", label), ("scalar", &format!("{:.2}", result.scalar))],
            );
        }
    }

    fn resize_fit(&mut self) {
        let desired = Size::new(f64::from(self.window_size.0), f64::from(self.window_size.1));
        let max = self.max_size;
        if let Some(result) = window::resize_window(desired, 0.0, max) {
            self.push_window_commands(vec![WindowCommand::SetInnerSize(Size::new(
                result.width,
                result.height,
            ))]);
            self.emit_action("resize", &[("kind", "fit")]);
        }
    }

    fn toggle_maximize(&mut self) {
        let maximized = !self.maximized;
        self.push_window_commands(vec![WindowCommand::SetMaximized(maximized)]);
        self.emit_action("maximize", &[("on", if maximized { "1" } else { "0" })]);
    }

    fn push_window_commands(&mut self, commands: Vec<WindowCommand>) {
        for command in commands {
            self.host_commands.push(HostCommand::Window(command));
        }
        if let Some(last) = self.host_commands.last() {
            let _ = last;
        }
        self.request_repaint();
    }

    fn request_repaint(&mut self) {
        self.repaint_requested = true;
    }

    fn request_repaint_after(&self, _delay: Duration) {}

    fn emit_hold_outcome(&mut self, phase: &str, outcome: screenbox_ui::input::HoldOutcome) {
        // State updates are unconditional; only marker emission is gated on E2E mode.
        if let Some(rate) = outcome.set_rate {
            self.hold_rate = rate;
        }
        if !e2e::enabled() {
            return;
        }
        let mut fields: Vec<(&str, &str)> = vec![("phase", phase)];
        if outcome.toggle_play_pause {
            fields.push(("toggle", "1"));
        }
        let rate = outcome.set_rate.map(|r| format!("{r:.1}"));
        if let Some(rate) = &rate {
            fields.push(("rate", rate.as_str()));
        }
        let osd = outcome.osd.map(|osd| format!("{:?}", osd.kind));
        if let Some(osd) = &osd {
            fields.push(("osd", osd.as_str()));
        }
        e2e::marker("hold", &fields);
    }

    // -----------------------------------------------------------------------
    // Frame
    // -----------------------------------------------------------------------

    fn refresh_tokens(&mut self) -> ThemeTokens {
        if let Some(watcher) = &self.watcher
            && let Some(system) = watcher.try_latest()
        {
            self.system = system;
        }
        if self.options.fast_animations {
            self.system.motion = MotionPreferences {
                reduce_motion: false,
                animations_enabled: false,
            };
        }
        ThemeState::new(self.theme, self.system).tokens()
    }

    fn report_control(&mut self, label: &str, rect: Rect) {
        if !e2e::enabled() {
            return;
        }
        let rounded = (
            rect.min.x.round() as i32,
            rect.min.y.round() as i32,
            rect.width().round() as i32,
            rect.height().round() as i32,
        );
        if self.reported_controls.get(label) == Some(&rounded) {
            return;
        }
        self.reported_controls.insert(label.to_owned(), rounded);
        let sx = f32::from(self.window_origin.0 as i16) + rect.center().x * self.ppp;
        let sy = f32::from(self.window_origin.1 as i16) + rect.center().y * self.ppp;
        let (x, y, w, h) = (
            fmt1(rect.min.x),
            fmt1(rect.min.y),
            fmt1(rect.width()),
            fmt1(rect.height()),
        );
        let (sx, sy) = (fmt1(sx), fmt1(sy));
        e2e::marker(
            "control",
            &[
                ("label", label),
                ("x", &x),
                ("y", &y),
                ("w", &w),
                ("h", &h),
                ("sx", &sx),
                ("sy", &sy),
            ],
        );
    }

    fn emit_state_if_changed(&mut self, state: shell::ShellState, mode: MainPaneMode, width: f32) {
        let snapshot = StateSnapshot {
            state: state.name(),
            mode: mode_name(mode),
            width: width.round() as i32,
            pane_open: self.pane_open,
            route: self.frame.current(),
            title: self.frame.title(),
            selected: self.selected_nav.map(ShellNavItem::tag),
            back: self.frame.can_go_back(),
            player: player_name(self.player_visibility),
            view_mode: self.window.mode() as u8,
        };
        if self.last_state.as_ref() == Some(&snapshot) {
            return;
        }
        // A state change re-emits every control marker on the next frame so `click_control`
        // always resolves a control from the current state (never a stale previous-layout rect).
        self.reported_controls.clear();
        if e2e::enabled() {
            e2e::marker(
                "state",
                &[
                    ("state", snapshot.state),
                    ("mode", snapshot.mode),
                    ("width", &snapshot.width.to_string()),
                    ("pane", if snapshot.pane_open { "1" } else { "0" }),
                    ("route", snapshot.route.name()),
                    ("title", &snapshot.title),
                    ("selected", snapshot.selected.unwrap_or("none")),
                    ("back", if snapshot.back { "1" } else { "0" }),
                    ("player", snapshot.player),
                    ("view_mode", window_mode_name(self.window.mode())),
                ],
            );
        }
        self.last_state = Some(snapshot);
    }

    fn emit_window_mode_if_changed(&mut self) {
        let mode = self.window.mode();
        if self.emitted_window_mode == Some(mode) {
            return;
        }
        self.emitted_window_mode = Some(mode);
        if e2e::enabled() {
            let (w, h) = (fmt1(self.window_size.0), fmt1(self.window_size.1));
            e2e::marker(
                "window_mode",
                &[("mode", window_mode_name(mode)), ("width", &w), ("height", &h)],
            );
        }
    }

    fn emit_player_if_changed(&mut self) {
        if self.emitted_player == Some(self.player_visibility) {
            return;
        }
        self.emitted_player = Some(self.player_visibility);
        if e2e::enabled() {
            e2e::marker(
                "player",
                &[
                    ("visibility", player_name(self.player_visibility)),
                    ("marker", "Placeholder — Player (P7-B10)"),
                ],
            );
        }
    }

    /// Renders one frame into the root egui `Ui` (full window rect in points).
    pub fn ui(&mut self, ui: &mut Ui) {
        let now = Instant::now();
        if !self.first_frame_logged {
            self.first_frame_logged = true;
            self.last_heartbeat = now;
            if e2e::enabled() {
                e2e::marker("first_frame", &[("ms", &format!("{:.1}", e2e::elapsed_ms()))]);
            }
        }
        self.frame_count += 1;
        if let Some(previous) = self.last_frame_at {
            let delta = now.duration_since(previous).as_secs_f32() * 1000.0;
            if delta < 500.0 {
                self.frame_times.push(delta);
            }
        }
        self.last_frame_at = Some(now);

        let full = ui.max_rect();
        let (width, height) = (full.width(), full.height());
        self.window_size = (width, height);
        self.ppp = ui.ctx().pixels_per_point();
        ui.ctx()
            .set_theme(ThemeState::new(self.theme, self.system).egui_theme());
        let tokens = self.refresh_tokens();

        // Pending test hooks injected once.
        let mut gamepad = std::mem::take(&mut self.pending_gamepad);
        for name in &gamepad {
            if let Some(key) = gamepad_key(name) {
                self.inject_gamepad(key);
            }
        }
        gamepad.clear();
        let drops = std::mem::take(&mut self.pending_drop);
        for path in &drops {
            let kind = dnd_kind(path);
            self.handle_drop(&[kind], path);
        }

        self.process_deferred_events(now);

        ui.painter()
            .rect_filled(full, CornerRadius::ZERO, tokens.palette.mica.to_color32());

        let mode = shell::display_mode(width);
        // WinUI adaptive layout (`NavigationView.cpp:1458-1496`): a display-mode change closes
        // the pane in Compact/Minimal, and reopens it in Expanded unless the user force-closed it.
        if self.last_layout_mode != Some(mode) {
            let first = self.last_layout_mode.is_none();
            self.last_layout_mode = Some(mode);
            if first {
                self.initial_pane_resolved = true;
                self.pane_open = mode == MainPaneMode::Expanded;
            } else {
                match mode {
                    MainPaneMode::Expanded => {
                        if !self.force_closed {
                            self.pane_open = true;
                        }
                    }
                    MainPaneMode::Compact | MainPaneMode::Minimal => {
                        self.pane_open = false;
                        self.force_closed = false;
                    }
                }
            }
        }
        let player_visible = self.player_visibility == PlayerVisibilityState::Visible;
        let critical = self.critical_error.is_some();
        let mut state = shell::shell_state(mode, self.pane_open, player_visible, critical);
        // Upstream `Hidden` collapses the titlebar independently of the critical-error content
        // state; when the player overlay covers a critical error the titlebar stays hidden.
        let draw_state = if player_visible && critical {
            shell::ShellState::Hidden
        } else {
            state
        };
        if self.last_shell_state != Some(draw_state.name()) {
            if let Some(previous) = self.last_shell_state {
                self.transition_from = Some(previous);
                self.transition_start = Some(now);
            }
            self.last_shell_state = Some(draw_state.name());
        }
        let transition_active = self
            .transition_start
            .is_some_and(|start| now.duration_since(start) < Duration::from_millis(200));

        if critical && !self.emitted_critical {
            self.emitted_critical = true;
            if e2e::enabled() {
                let message = self.critical_error.clone().unwrap_or_default();
                e2e::marker("error", &[("shown", "1"), ("message", &message)]);
            }
        }

        if player_visible {
            self.draw_player_overlay(ui, &tokens, full);
        } else if critical {
            self.draw_critical_error(ui, &tokens, full, draw_state);
        } else {
            self.draw_shell(ui, &tokens, full, width, height);
        }

        if draw_state.shows_titlebar() {
            self.draw_titlebar(ui, &tokens, width, draw_state);
        }

        // Recompute the state after the draw may have toggled the pane or navigated.
        let mode = shell::display_mode(width);
        state = if player_visible && critical {
            shell::ShellState::Hidden
        } else {
            shell::shell_state(mode, self.pane_open, player_visible, critical)
        };
        self.emit_state_if_changed(state, mode, width);
        self.emit_window_mode_if_changed();
        self.emit_player_if_changed();

        // Test-mode heartbeat.
        if now.duration_since(self.last_heartbeat) >= Duration::from_secs(1) {
            let elapsed = now.duration_since(self.last_heartbeat);
            let mut times = std::mem::take(&mut self.frame_times);
            times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let pct = |p: f64| {
                times
                    .get(((times.len().saturating_sub(1)) as f64 * p).round() as usize)
                    .copied()
                    .unwrap_or(0.0)
            };
            if e2e::enabled() {
                e2e::marker(
                    "frame",
                    &[
                        ("n", &self.frame_count.to_string()),
                        (
                            "fps",
                            &format!("{:.1}", times.len() as f64 / elapsed.as_secs_f64()),
                        ),
                        ("p50", &format!("{:.2}", pct(0.50))),
                        ("p95", &format!("{:.2}", pct(0.95))),
                        ("max", &format!("{:.2}", times.last().copied().unwrap_or(0.0))),
                    ],
                );
            }
            self.last_heartbeat = now;
        }

        // `--exit-after` harness convenience.
        if let Some(limit) = self.exit_after
            && now.duration_since(self.last_heartbeat) <= Duration::from_secs(3600)
            && e2e::elapsed_ms() >= limit.as_millis() as f64
            && self.exit_reason.is_none()
        {
            self.emit_action("exit_after", &[]);
            self.request_close("exit_after");
            self.host_commands.push(HostCommand::Close);
        }

        if self.repaint_requested {
            self.repaint_requested = false;
            ui.ctx().request_repaint();
        }
        if transition_active {
            ui.ctx().request_repaint();
        } else if self.transition_start.is_some() {
            self.transition_start = None;
            self.transition_from = None;
        }
        // Keep text-input ownership current for the next event batch and drive the heartbeat.
        self.focused_text_input = ui.ctx().text_edit_focused();
        if self.hold_key_down {
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(1000));
        }
    }

    fn process_deferred_events(&mut self, now: Instant) {
        if self.hold_key_down {
            let outcome = self.bindings.hold_tick(now_ms(), self.hold_rate);
            if outcome.set_rate.is_some() || outcome.osd.is_some() || outcome.toggle_play_pause {
                self.emit_hold_outcome("tick", outcome);
            }
            let _ = now;
        }
    }

    fn draw_shell(&mut self, ui: &mut Ui, tokens: &ThemeTokens, full: Rect, width: f32, height: f32) {
        let mode = shell::display_mode(width);
        let model = ShellNavModel::ltr();
        let selected_tag = self.selected_nav.map_or("", ShellNavItem::tag);
        let window_title = self.title.clone();
        // Inline navigation width (Expanded open 320, rail 48 in compact / collapsed, 0 minimal).
        let inline_nav_width = match mode {
            MainPaneMode::Expanded if self.pane_open => OPEN_PANE_WIDTH,
            MainPaneMode::Expanded | MainPaneMode::Compact => COMPACT_PANE_WIDTH,
            MainPaneMode::Minimal => 0.0,
        };

        let mut nav_outcome = None;
        let query_before = self.search_query.clone();
        if state_shows_nav(self.critical_error.is_some(), self.player_visibility) {
            let mut query = std::mem::take(&mut self.search_query);
            let suggestions = std::mem::take(&mut self.ui_suggestions);
            let focus_search = self.search_focus;
            self.search_focus = false;
            // Upstream NavigationView sits at the window origin behind the transparent titlebar;
            // the content grid carries the 48 pt top padding (MainPage.xaml:232).
            let nav_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height));
            let mut nav_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(nav_rect)
                    .id_salt("shell-nav-host"),
            );
            nav_ui.set_clip_rect(full);
            let (toggle_key, search_key, back_key, _close_key) =
                screenbox_ui::shell::navigation::button_access_keys();
            let outcome = NavigationView::new("shell-nav", model.main(), mode, selected_tag)
                .footer(model.footer())
                .settings(false)
                .title(&window_title)
                .pane_open(self.pane_open)
                .pane_keys(false)
                .back_visible(true)
                .back_button(self.frame.can_go_back() && self.focused)
                .key_tips(self.key_tips_active, self.key_tip_prefix)
                .button_key_tips(Some(toggle_key), Some(search_key), Some(back_key))
                .search_box(&mut query, &suggestions)
                .focus_search(focus_search)
                .show(&mut nav_ui, tokens, height);
            self.search_query = query;
            self.ui_suggestions = suggestions;
            nav_outcome = Some(outcome);
        }

        if let Some(outcome) = nav_outcome {
            let controls = outcome.controls.clone();
            for control in &controls {
                self.report_control(&control.label, control.rect);
            }
            if outcome.toggle_requested {
                let new_open = !self.pane_open;
                self.pane_open = new_open;
                if mode == MainPaneMode::Expanded {
                    self.force_closed = !new_open;
                } else {
                    self.force_closed = false;
                }
                self.emit_action("toggle_pane", &[("open", if self.pane_open { "1" } else { "0" })]);
                self.request_repaint();
            }
            if outcome.back_requested {
                self.go_back();
            }
            if let Some(id) = &outcome.activated
                && let Some(item) = ShellNavItem::from_tag(id)
            {
                self.navigate_item(item);
            }
            if outcome.settings_activated {
                self.navigate_item(ShellNavItem::Settings);
            }
            if outcome.search_requested {
                if !self.pane_open {
                    self.pane_open = true;
                    self.force_closed = false;
                }
                self.search_focus = true;
                self.emit_action("focus_search", &[]);
                self.request_repaint();
            }
            if let Some(search) = &outcome.search {
                self.handle_search_outcome(search.clone(), query_before);
            } else {
                self.search_open = false;
                self.search_highlight = None;
            }
        }

        // Upstream ContentGrid has Padding="0,48,0,0" (MainPage.xaml:232): content starts below
        // the transparent titlebar in every display mode.
        let content_top = 48.0;
        if self.player_visibility == PlayerVisibilityState::Minimal {
            let content_left = inline_nav_width;
            let content_rect = Rect::from_min_max(Pos2::new(content_left, content_top), full.max);
            let mut content_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(content_rect)
                    .id_salt("shell-content-mini"),
            );
            content_ui.set_clip_rect(content_rect);
            self.draw_placeholder_page(&mut content_ui, tokens);
            let margin = if mode == MainPaneMode::Minimal {
                (8.0, 6.0)
            } else {
                (12.0, 10.0)
            };
            let bar = Rect::from_min_max(
                Pos2::new(content_left + margin.0, full.bottom() - 128.0 - margin.1),
                Pos2::new(full.right() - margin.0, full.bottom() - margin.1),
            );
            self.draw_mini_bar(ui, tokens, bar);
        } else if self.critical_error.is_none() {
            let content_left = inline_nav_width;
            let content_rect = Rect::from_min_max(
                Pos2::new(content_left, content_top),
                Pos2::new(full.right(), full.bottom()),
            );
            let mut content_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(content_rect)
                    .id_salt("shell-content"),
            );
            content_ui.set_clip_rect(content_rect);
            self.draw_placeholder_page(&mut content_ui, tokens);
        }
    }

    fn draw_titlebar(&mut self, ui: &mut Ui, tokens: &ThemeTokens, width: f32, state: shell::ShellState) {
        let title = self.title.clone();
        let height = state.titlebar_height();
        let mut margin = state.titlebar_margin_left();
        if let (Some(from), Some(start)) = (self.transition_from, self.transition_start) {
            let motion = if self.options.fast_animations {
                MotionPreferences {
                    reduce_motion: true,
                    animations_enabled: true,
                }
            } else {
                MotionPreferences::DEFAULT
            };
            let t = (Instant::now().duration_since(start).as_secs_f32() / 0.2).clamp(0.0, 1.0);
            margin += shell::transitions::titlebar_slide(from, state.name(), t, motion);
        }
        let maximized = self.maximized;
        let active = self.focused;
        let rect = titlebar_rect(width, height);
        let mut outcome = None;
        egui::Area::new(Id::unique("shell-titlebar-area"))
            .order(egui::Order::Tooltip)
            .fixed_pos(Pos2::ZERO)
            .show(ui.ctx(), |area_ui| {
                area_ui.set_width(width);
                outcome = Some(
                    ShellTitleBar::new(&title, margin, height)
                        .maximized(maximized)
                        .active(active)
                        .show(area_ui, tokens, rect),
                );
            });
        let Some(outcome) = outcome else {
            return;
        };
        let bar = outcome.rect;
        let h = height.height();
        let cap_w = 46.0;
        // Linux shell titlebar: only a simple Close caption button (no minimize/maximize
        // chrome; double-click titlebar still toggles maximize, and window-manager shortcuts
        // remain available).
        let close = Rect::from_min_size(Pos2::new(bar.right() - cap_w, bar.top()), Vec2::new(cap_w, h));
        self.report_control("Close", close);
        if outcome.toggle_maximize {
            self.toggle_maximize();
        }
        if let Some(screenbox_ui::widgets::command_bar::CaptionButton::Close) = outcome.caption {
            self.emit_action("caption", &[("name", "Close")]);
            self.request_close("window_closed");
            self.host_commands.push(HostCommand::Close);
        }
        if outcome.dragging && !self.drag_active {
            self.host_commands.push(HostCommand::DragWindow);
        }
        self.drag_active = outcome.dragging;
    }

    fn draw_placeholder_page(&mut self, ui: &mut Ui, tokens: &ThemeTokens) {
        let rect = ui.max_rect();
        let title = self.frame.title();
        let page = self.frame.current_page();
        let marker = if page.is_placeholder() {
            format!("Placeholder — {title} ({})", page.owner())
        } else {
            String::new()
        };
        let pad = if rect.width() < 701.0 { 16.0 } else { 56.0 };
        let palette = tokens.palette;

        let heading_pos = Pos2::new(rect.left() + pad, rect.top() + 4.0);
        let heading_rect = style::text_at(
            ui,
            Id::unique("shell-page-title"),
            heading_pos,
            Align2::LEFT_TOP,
            &title,
            &typography::page_title_style(),
            palette.text_primary,
        );
        let hit = Rect::from_min_size(
            heading_pos,
            Vec2::new(heading_rect.width().max(64.0), heading_rect.height().max(32.0)),
        );
        let response = ui.interact(hit, Id::unique("shell-page-title-hit"), Sense::hover());
        let label = title.clone();
        response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, &label));
        response.ctx.accesskit_node_builder(response.id, |node| {
            node.set_level(1);
        });

        if !marker.is_empty() {
            let marker_rect = style::text_at(
                ui,
                Id::unique("shell-placeholder-marker"),
                rect.center(),
                Align2::CENTER_CENTER,
                &marker,
                &TextRole::Body.style(),
                palette.text_secondary,
            );
            let marker_hit = ui.interact(
                marker_rect,
                Id::unique("shell-placeholder-marker-hit"),
                Sense::hover(),
            );
            marker_hit.widget_info(|| WidgetInfo::labeled(Role::Label, true, &marker));
        }
    }

    fn draw_mini_bar(&mut self, ui: &mut Ui, tokens: &ThemeTokens, bar: Rect) {
        let palette = tokens.palette;
        // Upstream PlayerPage MiniPlayer state: 128 pt overlay, 8 pt padding, Control corner
        // radius, 1 pt MiniPlayerRevealBorderBrush border, bottom-pane shadow.
        let radius = CornerRadius::same(tokens.radii.large);
        let shadow = egui::epaint::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: egui::Color32::from_black_alpha(64),
        };
        ui.painter().add(egui::epaint::RectShape::new(
            bar,
            radius,
            palette.acrylic_fallback.to_color32(),
            egui::Stroke::new(1.0, palette.stroke.to_color32()),
            egui::StrokeKind::Inside,
        ));
        let _ = shadow;
        ui.painter().rect_stroke(
            bar,
            radius,
            egui::Stroke::new(1.0, palette.stroke.to_color32()),
            egui::StrokeKind::Inside,
        );
        let inner = bar.shrink(8.0);
        let marker = "Placeholder — Player (P7-B10)";
        style::text_at(
            ui,
            Id::unique("shell-mini-marker"),
            Pos2::new(inner.left() + 8.0, inner.center().y),
            Align2::LEFT_CENTER,
            marker,
            &TextRole::Subtitle.style(),
            palette.text_primary,
        );
        let restore_label = screenbox_i18n::lookup(screenbox_i18n::Key::RestoreView);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    Pos2::new(inner.right() - 140.0, inner.center().y - 16.0),
                    Vec2::new(140.0, 32.0),
                ))
                .id_salt("shell-mini-restore"),
        );
        let response = Button::new(restore_label).show(&mut child, tokens);
        self.report_control(restore_label, response.rect);
        if response.clicked() {
            self.set_player_visibility(PlayerVisibilityState::Visible);
            self.emit_action("restore_player", &[("source", "button")]);
        }
    }

    fn draw_player_overlay(&mut self, ui: &mut Ui, tokens: &ThemeTokens, full: Rect) {
        let palette = tokens.palette;
        // Player surface placeholder: black video area, heading + centered marker only (real
        // surface/controls/OSD are P7-B10/B11).
        ui.painter()
            .rect_filled(full, CornerRadius::ZERO, egui::Color32::BLACK);
        let title = screenbox_i18n::lookup(screenbox_i18n::Key::SettingsCategoryPlayer);
        let pad = 56.0;
        let heading_pos = Pos2::new(full.left() + pad, full.top() + 24.0);
        let heading = style::text_at(
            ui,
            Id::unique("shell-player-title"),
            heading_pos,
            Align2::LEFT_TOP,
            title,
            &typography::page_title_style(),
            palette.text_primary,
        );
        let hit = Rect::from_min_size(
            heading_pos,
            Vec2::new(heading.width().max(64.0), heading.height().max(32.0)),
        );
        let response = ui.interact(hit, Id::unique("shell-player-title-hit"), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, title));
        let marker = "Placeholder — Player (P7-B10)";
        let marker_rect = style::text_at(
            ui,
            Id::unique("shell-player-marker"),
            full.center(),
            Align2::CENTER_CENTER,
            marker,
            &TextRole::Subtitle.style(),
            palette.text_secondary,
        );
        let marker_hit = ui.interact(marker_rect, Id::unique("shell-player-marker-hit"), Sense::hover());
        marker_hit.widget_info(|| WidgetInfo::labeled(Role::Label, true, marker));
    }

    fn draw_critical_error(
        &mut self,
        ui: &mut Ui,
        tokens: &ThemeTokens,
        full: Rect,
        state: shell::ShellState,
    ) {
        let palette = tokens.palette;
        let _ = state;
        // Upstream MainPage CriticalErrorInfo + ErrorInfo.xaml: Margin 0,32,0,0, ScrollViewer
        // Padding ContentPagePadding (56,0), Grid MaxWidth 1024 Padding 0,32,0,48.
        let content_left = full.left() + 56.0;
        let content_right = full.right() - 56.0;
        let grid_width = (content_right - content_left).min(1024.0);
        let mut y = full.top() + 32.0 + 32.0;
        let emoticon_style = egui::FontId::new(128.0, egui::FontFamily::Proportional);
        let emoticon = ":(";
        let emoticon_galley = ui.painter().layout_no_wrap(
            emoticon.to_owned(),
            emoticon_style,
            palette.text_primary.to_color32(),
        );
        ui.painter().galley(
            Pos2::new(content_left, y),
            emoticon_galley.clone(),
            palette.text_primary.to_color32(),
        );
        y += emoticon_galley.size().y + 16.0;

        let description = screenbox_i18n::lookup(screenbox_i18n::Key::CriticalError);
        let message = self.critical_error.clone().unwrap_or_default();
        let message_style = egui::FontId::new(28.0, egui::FontFamily::Proportional);
        if !message.is_empty() {
            let galley = ui.painter().layout(
                message.clone(),
                message_style,
                palette.text_primary.to_color32(),
                grid_width,
            );
            ui.painter().galley(
                Pos2::new(content_left, y),
                galley.clone(),
                palette.text_primary.to_color32(),
            );
            let hit = Rect::from_min_size(Pos2::new(content_left, y), galley.size());
            let response = ui.interact(hit, Id::unique("shell-error-message"), Sense::hover());
            let alert = format!("{description}: {message}");
            response.widget_info(|| WidgetInfo::labeled(Role::Alert, true, &alert));
            response.ctx.accesskit_node_builder(response.id, |node| {
                node.set_live(egui::accesskit::Live::Assertive);
            });
            y += galley.size().y + 40.0;
        }

        // QR pixel-art content (148x148 white border + accent 4 pt strokes) on the left, help link
        // and description in column 1.
        let qr_side = 148.0_f32;
        let qr_rect = Rect::from_min_size(Pos2::new(content_left, y), Vec2::splat(qr_side));
        ui.painter()
            .rect_filled(qr_rect, CornerRadius::ZERO, egui::Color32::WHITE);
        let mut cx = 0.0_f32;
        let mut cy = 0.0_f32;
        for token in QR_PATH.split_whitespace() {
            if let Some(rest) = token.strip_prefix('M') {
                if let Some((x, yy)) = rest.split_once(',') {
                    cx = x.parse().unwrap_or(0.0);
                    cy = yy.parse().unwrap_or(0.0);
                }
            } else if let Some(rest) = token.strip_prefix('H') {
                let x2: f32 = rest.parse().unwrap_or(cx);
                let p1 = qr_rect.min + Vec2::new(cx, cy);
                let p2 = qr_rect.min + Vec2::new(x2, cy);
                ui.painter()
                    .line_segment([p1, p2], egui::Stroke::new(4.0, palette.accent.to_color32()));
                cx = x2;
            }
        }
        let qr_hit = ui.interact(qr_rect, Id::unique("shell-error-qr"), Sense::hover());
        qr_hit.widget_info(|| WidgetInfo::labeled(Role::Image, true, "QR code"));

        let col_left = qr_rect.right() + 20.0;
        let col_width = (content_left + grid_width - col_left).max(120.0);
        let more = screenbox_i18n::lookup(screenbox_i18n::Key::CriticalErrorMoreInformation);
        let url = "https://github.com/huynhsontung/Screenbox";
        let help_text = format!("{more} {url}");
        let help_style = TextRole::Subtitle.style();
        let help = ui.painter().layout(
            help_text.clone(),
            help_style.font_id(),
            palette.text_primary.to_color32(),
            col_width,
        );
        ui.painter().galley(
            Pos2::new(col_left, y),
            help.clone(),
            palette.text_primary.to_color32(),
        );
        let help_hit = Rect::from_min_size(Pos2::new(col_left, y), help.size());
        let help_response = ui.interact(help_hit, Id::unique("shell-error-help"), Sense::click());
        help_response.widget_info(|| WidgetInfo::labeled(Role::Link, true, &help_text));
        if help_response.clicked() {
            self.emit_action("critical_error_link", &[("url", url)]);
        }
        let desc_top = y + help.size().y + 24.0;
        let body_style = TextRole::Body.style();
        let desc = ui.painter().layout(
            description.to_owned(),
            body_style.font_id(),
            palette.text_primary.to_color32(),
            col_width,
        );
        ui.painter().galley(
            Pos2::new(col_left, desc_top),
            desc.clone(),
            palette.text_primary.to_color32(),
        );
        let desc_hit = Rect::from_min_size(Pos2::new(col_left, desc_top), desc.size());
        let desc_response = ui.interact(desc_hit, Id::unique("shell-error-description"), Sense::hover());
        desc_response.widget_info(|| WidgetInfo::labeled(Role::Label, true, description));
        let _ = content_right;
    }
    fn refresh_suggestions(&mut self) {
        let query = self.search_query.clone();
        self.suggestion_kinds.clear();
        self.suggestion_texts.clear();
        if query.trim().is_empty() {
            self.ui_suggestions.clear();
            if e2e::enabled() {
                e2e::marker("search_suggestions", &[("count", "0"), ("query", "")]);
            }
            return;
        }
        let results = self.library.suggestions(&query);
        let mut has_none = false;
        let mut new_rows = Vec::new();
        for item in &results {
            if item.kind == SearchSuggestionType::None {
                has_none = true;
                continue;
            }
            new_rows.push(search_binding::to_suggestion(item.kind, &item.text));
            self.suggestion_kinds.push(item.kind);
            self.suggestion_texts.push(item.text.clone());
        }
        // Update the UI collection in place (no clear/add-all wipe; stable order, no animation).
        let _ = search_binding::replace_in_place(&mut self.ui_suggestions, new_rows);
        if e2e::enabled() {
            let count = self.ui_suggestions.len().to_string();
            e2e::marker(
                "search_suggestions",
                &[
                    ("count", &count),
                    ("query", &query),
                    (
                        "empty_template",
                        if self.ui_suggestions.is_empty() && has_none {
                            "1"
                        } else {
                            "0"
                        },
                    ),
                ],
            );
            for (index, item) in results.iter().enumerate() {
                if item.kind == SearchSuggestionType::None {
                    continue;
                }
                let accessible = search_binding::accessible_name(item.kind, &item.text);
                let icon = search_binding::suggestion_icon(item.kind)
                    .map_or("none".to_owned(), |icon| format!("{icon:?}"));
                e2e::marker(
                    "suggestion",
                    &[
                        ("index", &index.to_string()),
                        ("kind", &format!("{:?}", item.kind)),
                        ("text", &item.text),
                        ("accessible", &accessible),
                        ("icon", &icon),
                    ],
                );
            }
        }
    }

    fn handle_search_outcome(
        &mut self,
        outcome: screenbox_ui::widgets::input::AutoSuggestOutcome,
        previous_query: String,
    ) {
        let previous_open = self.search_open;
        if outcome.empty_chosen {
            self.clear_search();
            self.close_overlay_after_search();
            self.emit_action("search_noop", &[]);
        } else if let Some(index) = outcome.chosen {
            self.choose_suggestion(index);
        } else if outcome.submitted {
            self.submit_search();
        } else if outcome.changed {
            self.refresh_suggestions();
            self.request_repaint();
        }
        self.search_open = outcome.open;
        if outcome.open {
            if let Some(index) = outcome.highlighted
                && self.search_highlight != Some(index)
            {
                self.search_highlight = Some(index);
                if e2e::enabled() {
                    let text = self.suggestion_texts.get(index).cloned().unwrap_or_default();
                    e2e::marker(
                        "search_highlight",
                        &[("index", &index.to_string()), ("text", &text)],
                    );
                }
            }
            if outcome.highlighted.is_none() {
                self.search_highlight = None;
            }
        } else {
            self.search_highlight = None;
        }
        if e2e::enabled() {
            if self.search_query != previous_query {
                e2e::marker("text", &[("value", &self.search_query)]);
            }
            if self.search_open != previous_open {
                e2e::marker(
                    "search",
                    &[
                        ("open", if self.search_open { "1" } else { "0" }),
                        ("query", &self.search_query),
                    ],
                );
            }
        }
    }

    fn clear_search(&mut self) {
        self.search_query.clear();
        self.ui_suggestions.clear();
        self.suggestion_kinds.clear();
        self.suggestion_texts.clear();
        self.search_highlight = None;
        self.search_open = false;
    }

    fn close_overlay_after_search(&mut self) {
        if self.pane_open && self.current_mode() != MainPaneMode::Expanded {
            self.pane_open = false;
            self.force_closed = false;
        }
    }

    fn choose_suggestion(&mut self, index: usize) {
        let Some(kind) = self.suggestion_kinds.get(index).copied() else {
            return;
        };
        let text = self.suggestion_texts.get(index).cloned().unwrap_or_default();
        if e2e::enabled() {
            e2e::marker(
                "action",
                &[
                    ("name", "search_choose"),
                    ("kind", &format!("{kind:?}")),
                    ("text", &text),
                ],
            );
        }
        self.clear_search();
        match search_binding::suggestion_target(kind) {
            SuggestionTarget::PlayMedia => {
                // `PlayMediaMessage` playback is P7-B10; the shell opens the placeholder player
                // overlay with the item considered active (no fake playback/OSD).
                self.media_session = true;
                self.queue_nonempty = true;
                self.set_player_visibility(PlayerVisibilityState::Minimal);
                self.emit_action("play_media", &[("text", &text), ("deferred", "1")]);
            }
            SuggestionTarget::AlbumDetails => {
                self.navigate_to(
                    RouteId::AlbumDetails,
                    RouteParam::Entity { label: text },
                    "search",
                );
            }
            SuggestionTarget::ArtistDetails => {
                self.navigate_to(
                    RouteId::ArtistDetails,
                    RouteParam::Entity { label: text },
                    "search",
                );
            }
            SuggestionTarget::PlaylistDetails => {
                self.navigate_to(
                    RouteId::PlaylistDetails,
                    RouteParam::Entity { label: text },
                    "search",
                );
            }
            SuggestionTarget::Nothing => {}
        }
        self.close_overlay_after_search();
        self.request_repaint();
    }

    fn submit_search(&mut self) {
        let raw = self.search_query.clone();
        let query = search_binding::submit_query(&raw);
        self.clear_search();
        if let Some(query) = query {
            let total = self.library.result_total(&query);
            if e2e::enabled() {
                e2e::marker(
                    "action",
                    &[
                        ("name", "search_submit"),
                        ("query", &query),
                        ("results", &total.to_string()),
                        ("route", RouteId::SearchResult.name()),
                    ],
                );
            }
            self.navigate_to(
                RouteId::SearchResult,
                RouteParam::Search { query: query.clone() },
                "search",
            );
        } else {
            self.emit_action("search_noop", &[]);
        }
        self.close_overlay_after_search();
        self.request_repaint();
    }
}

fn state_shows_nav(critical: bool, player: PlayerVisibilityState) -> bool {
    !critical && player != PlayerVisibilityState::Visible
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell() -> Shell {
        Shell::new(ShellOptions::default())
    }

    fn shell_with(media: bool) -> Shell {
        let mut s = shell();
        if media {
            s.options.media_session = true;
            s.media_session = true;
            s.queue_nonempty = true;
            s.player_visibility = PlayerVisibilityState::Visible;
        }
        s
    }

    #[test]
    fn title_and_initial_state_are_home_expanded_with_no_back() {
        let s = shell();
        assert_eq!(s.title, "Screenbox");
        assert_eq!(s.current_route(), RouteId::Home);
        assert_eq!(s.selected_nav, Some(ShellNavItem::Home));
        assert!(s.pane_open());
        assert_eq!(s.player_visibility(), PlayerVisibilityState::Hidden);
        assert!(!s.frame.can_go_back());
    }

    #[test]
    fn navigation_from_items_and_shortcuts_syncs_selection_and_back_stack() {
        let mut s = shell();
        s.navigate_item(ShellNavItem::Music);
        assert_eq!(s.current_route(), RouteId::Music);
        assert_eq!(s.selected_nav, Some(ShellNavItem::Music));
        assert_eq!(s.frame.back_entries(), &[RouteId::Home]);
        // Duplicate navigation is suppressed and pushes no back entry.
        assert!(!s.navigate_to(RouteId::Music, RouteParam::None, "test"));
        assert_eq!(s.frame.back_entries(), &[RouteId::Home]);
        s.navigate_item(ShellNavItem::Settings);
        assert_eq!(s.current_route(), RouteId::Settings);
        assert_eq!(s.selected_nav, Some(ShellNavItem::Settings));
        let handled = s.go_back();
        assert!(handled);
        assert_eq!(s.current_route(), RouteId::Music);
        assert_eq!(s.selected_nav, Some(ShellNavItem::Music));
        assert!(s.go_back());
        assert_eq!(s.current_route(), RouteId::Home);
        assert!(!s.go_back());
    }

    #[test]
    fn detail_routes_clear_selection_unless_navigation_metadata_gives_a_root() {
        let mut s = shell();
        s.navigate_to(
            RouteId::AlbumDetails,
            RouteParam::Entity {
                label: "Abbey Road".into(),
            },
            "test",
        );
        assert_eq!(s.selected_nav, None);
        s.navigate_to(
            RouteId::ArtistDetails,
            RouteParam::NavigationMetadata {
                root_vm: routes::VmKind::Music,
                label: Some("Beatles".into()),
            },
            "test",
        );
        assert_eq!(s.selected_nav, Some(ShellNavItem::Music));
        // Search result clears selection.
        s.navigate_to(
            RouteId::SearchResult,
            RouteParam::Search { query: "in".into() },
            "test",
        );
        assert_eq!(s.selected_nav, None);
    }

    #[test]
    fn back_precedence_pane_then_player_then_nested_then_root() {
        // A compact overlay open on a parameterized page closes the pane AND returns to the
        // previous page in the same request (upstream TryGoBack falls through after closing).
        let mut s = shell();
        s.window_size = (800.0, 600.0);
        s.navigate_to(
            RouteId::AlbumDetails,
            RouteParam::Entity {
                label: "In Rainbows".into(),
            },
            "test",
        );
        assert_eq!(s.frame.title(), "In Rainbows");
        s.pane_open = true;
        assert!(s.go_back());
        assert!(!s.pane_open);
        assert_eq!(s.current_route(), RouteId::Home);

        // Nested frame back precedes the root frame.
        let mut n = shell();
        n.navigate_item(ShellNavItem::Videos);
        assert_eq!(n.frame.active_tab(), Some(RouteId::FolderView));
        assert!(n.frame.select_tab(RouteId::AllVideos));
        assert!(n.go_back());
        assert_eq!(n.current_route(), RouteId::Videos);
        assert_eq!(n.frame.active_tab(), Some(RouteId::FolderView));
        assert!(n.go_back());
        assert_eq!(n.current_route(), RouteId::Home);

        // Visible player leaves to mini when the queue is non-empty.
        let mut p = shell_with(true);
        assert_eq!(p.player_visibility(), PlayerVisibilityState::Visible);
        assert!(p.go_back());
        assert_eq!(p.player_visibility(), PlayerVisibilityState::Minimal);
        assert_eq!(p.current_route(), RouteId::Home);
    }

    #[test]
    fn go_back_restores_parameterized_page_title_and_selection() {
        let mut s = shell();
        s.navigate_to(
            RouteId::AlbumDetails,
            RouteParam::NavigationMetadata {
                root_vm: routes::VmKind::Music,
                label: Some("Discovery".into()),
            },
            "test",
        );
        assert_eq!(s.selected_nav, Some(ShellNavItem::Music));
        s.navigate_to(RouteId::Settings, RouteParam::None, "test");
        assert!(s.go_back());
        assert_eq!(s.current_route(), RouteId::AlbumDetails);
        assert_eq!(s.frame.title(), "Discovery");
        assert_eq!(s.selected_nav, Some(ShellNavItem::Music));
        assert!(s.frame.current_param().label() == Some("Discovery"));
    }

    #[test]
    fn same_route_search_with_new_query_navigates_and_pushes_history() {
        let mut s = shell();
        s.navigate_to(
            RouteId::SearchResult,
            RouteParam::Search {
                query: "beethoven".into(),
            },
            "search",
        );
        assert!(s.navigate_to(
            RouteId::SearchResult,
            RouteParam::Search {
                query: "sintel".into()
            },
            "search",
        ));
        assert_eq!(
            s.frame.current_param(),
            &RouteParam::Search {
                query: "sintel".into()
            }
        );
        assert_eq!(s.frame.back_entries().len(), 2);
    }

    #[test]
    fn visible_player_go_back_exits_window_mode_first() {
        let mut s = shell_with(true);
        s.window_size = (800.0, 600.0);
        s.pane_open = false;
        // Enter compact overlay while player visible (enabled condition: active item).
        s.apply_action(InputAction::ToggleCompactOverlay);
        assert_eq!(s.window.mode(), WindowViewMode::Compact);
        assert!(
            s.host_commands
                .iter()
                .any(|c| matches!(c, HostCommand::Window(WindowCommand::SetAlwaysOnTop(true))))
        );
        // Fullscreen toggle is ignored while compact.
        s.apply_action(InputAction::ToggleFullscreen);
        assert_eq!(s.window.mode(), WindowViewMode::Compact);
        // Back exits compact instead of hiding the player.
        s.host_commands.clear();
        assert!(s.go_back());
        assert_eq!(s.window.mode(), WindowViewMode::Default);
        assert_eq!(s.player_visibility(), PlayerVisibilityState::Visible);
        assert!(
            s.host_commands
                .iter()
                .any(|c| matches!(c, HostCommand::Window(WindowCommand::SetAlwaysOnTop(false))))
        );
    }

    #[test]
    fn navigation_while_player_visible_collapses_player_before_navigating() {
        let mut s = shell_with(true);
        s.navigate_item(ShellNavItem::Videos);
        assert_eq!(s.player_visibility(), PlayerVisibilityState::Minimal);
        assert_eq!(s.current_route(), RouteId::Videos);
        // Duplicate navigation to the current page is suppressed before touching the player.
        let mut s = shell();
        s.media_session = true;
        s.set_player_visibility(PlayerVisibilityState::Visible);
        s.queue_nonempty = false;
        s.navigate_item(ShellNavItem::Home);
        assert_eq!(s.player_visibility(), PlayerVisibilityState::Visible);
        // A real navigation from a visible player with an empty queue collapses to Hidden.
        s.navigate_item(ShellNavItem::Music);
        assert_eq!(s.player_visibility(), PlayerVisibilityState::Hidden);
    }

    #[test]
    fn compact_and_minimal_pane_rules_close_overlay_on_navigation() {
        let mut s = shell();
        s.window_size = (800.0, 600.0);
        s.pane_open = true;
        s.navigate_item(ShellNavItem::Videos);
        assert!(!s.pane_open, "selecting an item closes the compact overlay");
        s.window_size = (600.0, 360.0);
        s.pane_open = true;
        s.navigate_item(ShellNavItem::Network);
        assert!(!s.pane_open, "selecting an item closes the minimal overlay");
    }

    #[test]
    fn search_focus_opens_the_pane_from_any_mode() {
        let mut s = shell();
        s.pane_open = false;
        s.apply_action(InputAction::FocusSearch);
        assert!(s.pane_open);
        assert!(s.search_focus);
    }

    #[test]
    fn search_fixture_suggestions_map_categories_and_choices() {
        let mut s = Shell::new(ShellOptions {
            search_fixture: true,
            ..ShellOptions::default()
        });
        s.search_query = "sin".into();
        s.refresh_suggestions();
        assert_eq!(s.ui_suggestions.len(), 5);
        let kinds: Vec<SearchSuggestionType> = s.suggestion_kinds.clone();
        assert!(kinds.contains(&SearchSuggestionType::Song));
        assert!(kinds.contains(&SearchSuggestionType::Video));
        assert!(kinds.contains(&SearchSuggestionType::Artist));
        assert!(kinds.contains(&SearchSuggestionType::Album));
        assert!(kinds.contains(&SearchSuggestionType::Playlist));
        // Every row carries its category glyph and formatted accessible name.
        for (row, kind) in s.ui_suggestions.iter().zip(&s.suggestion_kinds) {
            assert_eq!(row.icon, search_binding::suggestion_icon(*kind));
            let text = row.text.clone();
            assert_eq!(
                row.accessible_name.as_deref(),
                Some(search_binding::accessible_name(*kind, &text).as_str())
            );
        }
        // Choosing an album navigates AlbumDetails with a plain entity param (selection cleared).
        let index = s
            .suggestion_kinds
            .iter()
            .position(|kind| *kind == SearchSuggestionType::Album)
            .unwrap();
        s.choose_suggestion(index);
        assert_eq!(s.current_route(), RouteId::AlbumDetails);
        assert_eq!(s.selected_nav, None);
        assert!(s.search_query.is_empty());
        assert!(s.ui_suggestions.is_empty());
        // Submitting a trimmed query navigates SearchResult and clears the search.
        s.search_query = "  beethoven  ".into();
        s.refresh_suggestions();
        s.submit_search();
        assert_eq!(s.current_route(), RouteId::SearchResult);
        assert_eq!(
            s.frame.current_param(),
            &RouteParam::Search {
                query: "beethoven".into()
            }
        );
        assert!(s.search_query.is_empty());
        // Blank submit does nothing and clears suggestions.
        s.search_query = "   ".into();
        s.refresh_suggestions();
        let before = s.current_route();
        s.submit_search();
        assert_eq!(s.current_route(), before);
        assert!(s.search_query.is_empty());
    }

    #[test]
    fn choosing_media_opens_player_placeholder_without_fake_playback() {
        let mut s = Shell::new(ShellOptions {
            search_fixture: true,
            ..ShellOptions::default()
        });
        s.search_query = "sin".into();
        s.refresh_suggestions();
        let index = s
            .suggestion_kinds
            .iter()
            .position(|kind| *kind == SearchSuggestionType::Video)
            .unwrap();
        s.choose_suggestion(index);
        assert_eq!(s.player_visibility(), PlayerVisibilityState::Minimal);
        assert_eq!(s.current_route(), RouteId::Home);
        assert!(s.search_query.is_empty());
    }

    #[test]
    fn empty_library_query_shows_the_empty_template() {
        let mut s = shell();
        s.search_query = "beethoven".into();
        s.refresh_suggestions();
        assert!(s.ui_suggestions.is_empty());
        assert!(s.suggestion_kinds.is_empty());
        // Search still submits to the placeholder results page.
        s.submit_search();
        assert_eq!(s.current_route(), RouteId::SearchResult);
    }

    #[test]
    fn critical_error_disables_navigation_actions_through_the_input_context() {
        let mut s = shell();
        assert!(!s.input_context().dialog_open);
        s.set_critical_error("boom".into());
        let context = s.input_context();
        assert!(context.dialog_open);
        let event = InputEvent {
            key: KeyCode::Letter('E'),
            modifiers: KeyModifiers::CTRL,
            pressed: true,
            repeat: false,
            device: InputDevice::Keyboard,
        };
        assert!(screenbox_ui::input::dispatch(&event, &context).is_none());
    }

    #[test]
    fn key_mapping_keeps_numpad_top_row_and_oem_keys_distinct() {
        assert_eq!(
            key_from_winit(PhysicalKey::Code(WinitKeyCode::Numpad5)),
            Some(KeyCode::Numpad(5))
        );
        assert_eq!(
            key_from_winit(PhysicalKey::Code(WinitKeyCode::Digit5)),
            Some(KeyCode::Digit(5))
        );
        assert_eq!(
            key_from_winit(PhysicalKey::Code(WinitKeyCode::Equal)),
            Some(KeyCode::OemPlus)
        );
        assert_eq!(
            key_from_winit(PhysicalKey::Code(WinitKeyCode::Minus)),
            Some(KeyCode::OemMinus)
        );
        assert_eq!(
            key_from_winit(PhysicalKey::Code(WinitKeyCode::Comma)),
            Some(KeyCode::OemComma)
        );
        assert_eq!(
            key_from_winit(PhysicalKey::Code(WinitKeyCode::Period)),
            Some(KeyCode::OemPeriod)
        );
        assert_eq!(
            key_from_winit(PhysicalKey::Code(WinitKeyCode::F11)),
            Some(KeyCode::Function(11))
        );
        assert_eq!(key_from_winit(PhysicalKey::Code(WinitKeyCode::Backquote)), None);
    }

    #[test]
    fn dnd_kind_classifies_paths_and_uris() {
        assert_eq!(dnd_kind("https://example.com/v.mp4"), DndItemKind::Uri);
        assert_eq!(dnd_kind("/music/song.flac"), DndItemKind::MediaFile);
        assert_eq!(dnd_kind("/videos/movie.mkv"), DndItemKind::MediaFile);
        assert_eq!(dnd_kind("/subtitles/en.srt"), DndItemKind::SubtitleFile);
        assert_eq!(dnd_kind("/tmp/unknown.bin"), DndItemKind::Unsupported);
    }

    #[test]
    fn window_resize_actions_respect_the_maximum_size() {
        let mut s = shell();
        s.window_size = (1280.0, 720.0);
        s.max_size = Size::new(1904.0, 1024.0);
        let size_after = |s: &mut Shell, action: InputAction| -> (f64, f64) {
            s.host_commands.clear();
            s.apply_action(action);
            s.host_commands
                .iter()
                .find_map(|c| match c {
                    HostCommand::Window(WindowCommand::SetInnerSize(size)) => Some((size.width, size.height)),
                    _ => None,
                })
                .expect("SetInnerSize command")
        };
        let grow = size_after(&mut s, InputAction::ResizeGrow);
        assert!(
            (grow.0 - 1408.0).abs() < 0.01 && (grow.1 - 792.0).abs() < 0.01,
            "{grow:?}"
        );
        let shrink = size_after(&mut s, InputAction::ResizeShrink);
        assert!(
            (shrink.0 - 1152.0).abs() < 0.01 && (shrink.1 - 648.0).abs() < 0.01,
            "{shrink:?}"
        );
        let half = size_after(&mut s, InputAction::Resize50Percent);
        assert!(
            (half.0 - 640.0).abs() < 0.01 && (half.1 - 360.0).abs() < 0.01,
            "{half:?}"
        );
        let full = size_after(&mut s, InputAction::Resize150Percent);
        assert!(
            (full.0 - 1904.0).abs() < 0.01 && (full.1 - 1071.0).abs() < 0.01,
            "{full:?}"
        );
        let fit = size_after(&mut s, InputAction::ResizeFit);
        assert!(
            (fit.0 - 1820.444).abs() < 0.01 && (fit.1 - 1024.0).abs() < 0.01,
            "{fit:?}"
        );
    }

    #[test]
    fn shortcut_dispatch_navigates_and_syncs_selection() {
        let mut s = shell();
        let press = |key: KeyCode, ctrl: bool| InputEvent {
            key,
            modifiers: if ctrl {
                KeyModifiers::CTRL
            } else {
                KeyModifiers::NONE
            },
            pressed: true,
            repeat: false,
            device: InputDevice::Keyboard,
        };
        assert!(s.dispatch_input_event(press(KeyCode::Letter('U'), true)));
        assert_eq!(s.current_route(), RouteId::Music);
        assert_eq!(s.selected_nav, Some(ShellNavItem::Music));
        assert!(s.dispatch_input_event(press(KeyCode::Letter('H'), true)));
        assert_eq!(s.current_route(), RouteId::Home);
        assert_eq!(s.selected_nav, Some(ShellNavItem::Home));
    }

    #[test]
    fn access_keys_two_stage_sequence_invokes_navigation_and_pane_toggle() {
        let mut s = shell();
        s.key_tips_active = true;
        s.handle_access_key('n');
        assert_eq!(s.key_tip_prefix, Some('N'));
        s.handle_access_key('e');
        assert!(!s.pane_open, "NE toggles the pane closed");
        assert!(!s.key_tips_active);
        s.key_tips_active = true;
        s.handle_access_key('N');
        s.handle_access_key('M');
        assert_eq!(s.current_route(), RouteId::Music);
        assert!(!s.key_tips_active);
        // B is a single-stage back key.
        s.key_tips_active = true;
        s.handle_access_key('b');
        assert_eq!(s.current_route(), RouteId::Home);
    }

    #[test]
    fn critical_error_blocks_shell_and_player_shortcuts_and_ignores_nav_state_changes() {
        let mut s = shell();
        s.set_critical_error("boom".into());
        let context = s.input_context();
        assert!(context.dialog_open);
        for (key, ctrl, alt) in [
            (KeyCode::Letter('E'), true, false),
            (KeyCode::Letter('F'), true, false),
            (KeyCode::Letter('U'), true, false),
            (KeyCode::Letter('H'), true, false),
            (KeyCode::Left, false, true),
            (KeyCode::Function(11), false, false),
            (KeyCode::Letter('M'), true, false),
            (KeyCode::Escape, false, false),
            (KeyCode::Letter('P'), false, false),
        ] {
            let modifiers = KeyModifiers::new(ctrl, alt, false, false);
            let event = InputEvent {
                key,
                modifiers,
                pressed: true,
                repeat: false,
                device: InputDevice::Keyboard,
            };
            assert!(
                screenbox_ui::input::dispatch(&event, &context).is_none(),
                "critical error must block {key:?}"
            );
        }
        // The window can still be closed via the caption path.
        s.request_close("window_closed");
        assert_eq!(s.exit_reason(), Some("window_closed"));
    }

    #[test]
    fn escape_hides_controls_in_default_mode_and_keeps_the_player_visible() {
        let mut s = shell_with(true);
        assert!(!s.controls_hidden());
        s.apply_action(InputAction::EscapePlayer);
        assert!(s.controls_hidden());
        assert_eq!(s.player_visibility(), PlayerVisibilityState::Visible);
        assert!(!s.input_context().controls_visible);
        s.set_player_visibility(PlayerVisibilityState::Minimal);
        assert!(!s.controls_hidden());
    }

    #[test]
    fn toggle_pane_and_focus_search_are_ignored_while_the_player_is_visible() {
        let mut s = shell_with(true);
        s.pane_open = false;
        s.apply_action(InputAction::TogglePane);
        assert!(!s.pane_open);
        s.apply_action(InputAction::FocusSearch);
        assert!(!s.pane_open);
        assert!(!s.search_focus);
    }
}
