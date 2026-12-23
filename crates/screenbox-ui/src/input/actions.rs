//! Typed input actions, scopes, enable conditions and OSD messages for P6-B3.
//!
//! The accelerator registry dispatches typed [`InputAction`] values (never string matching) to the
//! active target. Shell/page/player widgets receive these actions through the typed message
//! interface; `screenbox-app::input_bindings` maps the playback-gesture subset onto
//! `screenbox-core`'s `PlaybackActionKind` and playback/service targets.

use crate::icons::Icon;

use super::keyboard::{KeyCode, KeyModifiers};

/// Where a shortcut is active. Precedence (highest first): dialog > popup/menu > text input >
/// player > page/list > shell > global.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum InputScope {
    /// Application-wide fallback (lowest precedence).
    Global,
    /// Shell/title-bar/navigation shortcuts.
    Shell,
    /// Page-level list/grid shortcuts (select-all, Delete, context).
    List,
    /// Page shortcuts.
    Page,
    /// Player page/controls while the player is active.
    Player,
    /// Open popup/menu item accelerators (only while that popup/menu is open).
    Popup,
    /// Modal dialog keys (highest precedence).
    Dialog,
}

impl InputScope {
    /// Higher value = higher precedence.
    #[must_use]
    pub const fn priority(self) -> u8 {
        match self {
            Self::Global => 0,
            Self::Shell => 1,
            Self::List | Self::Page => 2,
            Self::Player => 3,
            Self::Popup => 4,
            Self::Dialog => 5,
        }
    }
}

/// The typed action a shortcut or gesture dispatches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputAction {
    /// Toggle the navigation pane (`Ctrl+E`).
    TogglePane,
    /// Focus the pane search box (`Ctrl+F`).
    FocusSearch,
    /// Go back (`Alt+Left`, mouse back button).
    Back,
    /// Navigate to Home (`Ctrl+H`).
    NavigateHome,
    /// Navigate to Music (`Ctrl+U`).
    NavigateMusic,
    /// Navigate to Videos (`Ctrl+D`).
    NavigateVideos,
    /// Navigate to Network (`Ctrl+N`).
    NavigateNetwork,
    /// Navigate to Play queue (`Ctrl+Q`).
    NavigateQueue,
    /// Navigate to Playlists (`Ctrl+P`).
    NavigatePlaylists,
    /// Navigate to Settings (`Ctrl+G`).
    NavigateSettings,

    /// Toggle play/pause immediately (`P`, `K`, gamepad X); repeat ignored.
    PlayPause,
    /// Space/GamepadX preview press with 500 ms hold-to-speed semantics.
    PlayPauseHold,
    /// Previous track (`Shift+P`, `PageUp`).
    PreviousTrack,
    /// Next track (`Shift+N`, `PageDown`).
    NextTrack,
    /// Toggle mute (`M`).
    ToggleMute,
    /// Toggle shuffle (`Ctrl+S`).
    ToggleShuffle,
    /// Cycle repeat mode (`Ctrl+R`).
    ToggleRepeat,
    /// Toggle subtitles when exactly one track exists (`C`).
    ToggleSubtitle,
    /// Cycle subtitles forward (`Ctrl+C`).
    CycleSubtitleForward,
    /// Cycle subtitles backward (`Ctrl+Shift+C`).
    CycleSubtitleBackward,
    /// Toggle compact overlay/PiP (`Ctrl+M`).
    ToggleCompactOverlay,
    /// Toggle fullscreen (`F`, `F11`).
    ToggleFullscreen,
    /// Open file(s) (`Ctrl+O`).
    OpenFiles,
    /// Open media properties (`Ctrl+I`).
    Properties,
    /// Save the current frame (`Shift+S`).
    SaveFrame,
    /// Open the cast flyout (`Ctrl+K`).
    Cast,

    /// Volume up by 5 (`=`, `+`, `Up`).
    VolumeUp,
    /// Volume down by 5 (`-`, `_`, `Down`).
    VolumeDown,
    /// Seek backward by the default step (5 s).
    SeekBackward,
    /// Seek backward by 2x.
    SeekBackwardDouble,
    /// Seek backward by 0.2x.
    SeekBackwardSlow,
    /// Seek forward by the default step (5 s).
    SeekForward,
    /// Seek forward by 2x.
    SeekForwardDouble,
    /// Seek forward by 0.2x.
    SeekForwardSlow,
    /// Rewind by the configured step (`J`).
    RewindStep,
    /// Fast-forward by the configured step (`L`).
    FastForwardStep,
    /// Step one frame backward (`,`).
    FrameStepBackward,
    /// Step one frame forward (`.`).
    FrameStepForward,
    /// Increase playback rate by 0.25x (`Shift+.`).
    RateUp,
    /// Decrease playback rate by 0.25x (`Shift+,`).
    RateDown,
    /// Grow the window by 10% (`Ctrl+=`).
    ResizeGrow,
    /// Shrink the window by 10% (`Ctrl+-`).
    ResizeShrink,
    /// Resize the window to 50% of the video (`1`).
    Resize50Percent,
    /// Resize the window to 100% of the video (`2`).
    Resize100Percent,
    /// Resize the window to 150% of the video (`3`).
    Resize150Percent,
    /// Resize the window to fill the work area (`4`).
    ResizeFit,
    /// Seek to `n * 10 %` (numpad `0`..`9`, 0 = 0 %, 9 = 90 %).
    SeekPercent(u8),
    /// Seek to the start (`Home`).
    SeekStart,
    /// Seek to the end (`End`).
    SeekEnd,
    /// Player Escape: exit compact/fullscreen or hide controls.
    EscapePlayer,
    /// Restore the mini player (`I` on the restore button).
    RestorePlayer,
    /// Minimize to fullscreen (`I` on the minimize button).
    MinimizePlayer,
    /// Show the play queue flyout (gamepad Y).
    ShowPlayQueue,
    /// Open the player context menu (gamepad Menu).
    ShowPlayerMenu,
    /// Hide player controls (gamepad B).
    HidePlayerControls,
    /// Toggle player visibility (gamepad View).
    TogglePlayer,

    /// Select all items in the active list/grid (`Ctrl+A`).
    SelectAll,
    /// Delete the current selection (`Delete`).
    DeleteSelection,
    /// Clear the selection (`Escape` on the selection bar).
    ClearSelection,
    /// Open the media target in the file explorer (`F3` in the media menu).
    OpenInFileExplorer,
}

impl InputAction {
    /// Static OSD message for actions that show a badge without a dynamic value; volume/rate/seek
    /// values are filled by the target. None for actions that never show an OSD badge.
    #[must_use]
    pub const fn osd_kind(self) -> Option<OsdKind> {
        match self {
            Self::PlayPause => Some(OsdKind::PlayPause),
            Self::VolumeUp | Self::VolumeDown => Some(OsdKind::Volume),
            Self::ToggleMute => Some(OsdKind::Mute),
            Self::SeekBackward
            | Self::SeekBackwardDouble
            | Self::SeekBackwardSlow
            | Self::RewindStep
            | Self::SeekPercent(_)
            | Self::SeekStart => Some(OsdKind::Rewind),
            Self::SeekForward
            | Self::SeekForwardDouble
            | Self::SeekForwardSlow
            | Self::FastForwardStep
            | Self::SeekEnd => Some(OsdKind::FastForward),
            Self::RateUp => Some(OsdKind::RateUp),
            Self::RateDown => Some(OsdKind::RateDown),
            Self::PreviousTrack => Some(OsdKind::Previous),
            Self::NextTrack => Some(OsdKind::Next),
            _ => None,
        }
    }

    /// Whether this action is a play/pause transport action (for the double-fire guard).
    #[must_use]
    pub const fn is_play_pause(self) -> bool {
        matches!(self, Self::PlayPause | Self::PlayPauseHold)
    }
}

/// The 11 playback gesture action kinds from upstream `PlaybackActionKind` (plus `None`).
///
/// `screenbox-ui` cannot depend on `screenbox-core` (check-deps R2);
/// `screenbox-app/src/input_bindings.rs` maps these onto the core enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlaybackActionKind {
    /// No action.
    #[default]
    None,
    /// Toggle play/pause.
    PlayPause,
    /// Rewind by the configured step.
    Rewind,
    /// Fast-forward by the configured step.
    FastForward,
    /// Decrease volume.
    DecreaseVolume,
    /// Increase volume.
    IncreaseVolume,
    /// Decrease playback rate.
    DecreaseRate,
    /// Increase playback rate.
    IncreaseRate,
    /// Previous track.
    PreviousTrack,
    /// Next track.
    NextTrack,
    /// Previous chapter.
    PreviousChapter,
    /// Next chapter.
    NextChapter,
}

impl PlaybackActionKind {
    /// Every variant, in upstream declaration order.
    pub const ALL: &'static [Self] = &[
        Self::None,
        Self::PlayPause,
        Self::Rewind,
        Self::FastForward,
        Self::DecreaseVolume,
        Self::IncreaseVolume,
        Self::DecreaseRate,
        Self::IncreaseRate,
        Self::PreviousTrack,
        Self::NextTrack,
        Self::PreviousChapter,
        Self::NextChapter,
    ];

    /// The number of variants (including `None`).
    pub const COUNT: usize = Self::ALL.len();

    /// The integer values from upstream `PlaybackActionKind` (`screenbox-core/src/enums/playback.rs`).
    #[must_use]
    pub const fn upstream_value(self) -> u8 {
        match self {
            Self::None => 0,
            Self::PlayPause => 1,
            Self::Rewind => 2,
            Self::FastForward => 3,
            Self::DecreaseVolume => 4,
            Self::IncreaseVolume => 5,
            Self::DecreaseRate => 6,
            Self::IncreaseRate => 7,
            Self::PreviousTrack => 8,
            Self::NextTrack => 9,
            Self::PreviousChapter => 10,
            Self::NextChapter => 11,
        }
    }
}

/// OSD badge kinds from upstream `PlaybackCommandKind` / `GlyphConverter.ToOsdBadgeGlyph`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OsdKind {
    /// Play badge (`E768`).
    Play,
    /// Pause badge (`E769`).
    Pause,
    /// Play/pause toggle (resolved by the target from playback state).
    PlayPause,
    /// Rewind badge (`E973`).
    Rewind,
    /// Fast-forward badge (`E974`).
    FastForward,
    /// Next track badge (`E893`).
    Next,
    /// Previous track badge (`E892`).
    Previous,
    /// Volume badge (level glyph `E992`–`E995`).
    Volume,
    /// Mute badge (`E74F`).
    Mute,
    /// Playback-rate up badge (`E628`).
    RateUp,
    /// Playback-rate down badge (`E627`).
    RateDown,
}

impl OsdKind {
    /// Register icon for this badge (`GlyphConverter.ToOsdBadgeGlyph` mapping).
    #[must_use]
    pub const fn icon(self) -> Icon {
        match self {
            Self::Play | Self::PlayPause => Icon::Play,
            Self::Pause => Icon::Pause,
            Self::Rewind => Icon::ChevronLeftMed,
            Self::FastForward => Icon::ChevronRightMed,
            Self::Next => Icon::Next,
            Self::Previous => Icon::Previous,
            Self::Volume => Icon::Volume3,
            Self::Mute => Icon::Mute,
            Self::RateUp => Icon::FastForward,
            Self::RateDown => Icon::Rewind,
        }
    }

    /// Volume badge icon for a concrete level (four speaker levels; 0/muted uses Mute).
    #[must_use]
    pub const fn volume_icon(volume: i32, max_volume: i32) -> Icon {
        super::keyboard::osd_volume_icon(volume, max_volume)
    }
}

/// A typed OSD message. OSD surfaces/timers are P7-B11; P6-B3 emits the badge/value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OsdMessage {
    /// Badge kind.
    pub kind: OsdKind,
    /// Optional numeric value (volume 0..MaxVolume, rate, percent).
    pub value: Option<f64>,
    /// `Timeout.InfiniteTimeSpan` for an ongoing hold OSD.
    pub infinite: bool,
}

impl OsdMessage {
    /// A finite badge message.
    #[must_use]
    pub const fn new(kind: OsdKind, value: Option<f64>) -> Self {
        Self {
            kind,
            value,
            infinite: false,
        }
    }

    /// An infinite badge message (hold-to-speed RateUp).
    #[must_use]
    pub const fn infinite(kind: OsdKind, value: Option<f64>) -> Self {
        Self {
            kind,
            value,
            infinite: true,
        }
    }

    /// The register icon for this message (volume uses the level glyph at `value`).
    #[must_use]
    pub fn icon(self) -> Icon {
        if self.kind == OsdKind::Volume {
            let volume = self.value.unwrap_or(0.0).round() as i32;
            OsdKind::volume_icon(volume, 100)
        } else {
            self.kind.icon()
        }
    }
}

/// Whether an accelerator repeats while the key is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RepeatPolicy {
    /// Auto-repeat ticks dispatch again (volume, seek, percent, resize, rate, sliders).
    Repeat,
    /// Only a distinct press dispatches (play/pause, toggles, menu items, dialogs, tracks).
    IgnoreRepeat,
}

/// When a registry entry is enabled. Disabled conditions block the action and emit no OSD.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnabledCondition {
    /// Always enabled (context flags may still suppress by scope/precedence).
    Always,
    /// Media is loaded/active.
    MediaPresent,
    /// Player is visible.
    PlayerVisible,
    /// Player is visible and media is present.
    PlayerVisibleAndMedia,
    /// Player visible, not in compact mode.
    PlayerVisibleNotCompact,
    /// Player visible, paused, and seekable (frame stepping).
    PlayerVisiblePausedCanSeek,
    /// Player visible in the minimal/restore state.
    PlayerVisibleMinimal,
    /// Player visible in fullscreen/minimize state.
    PlayerVisibleFullscreen,
    /// Player visible in default mode with controls shown (gamepad B hide controls).
    PlayerVisibleDefaultControls,
    /// Active playback item (and not disabled).
    ActiveItem,
    /// Active item with media loaded.
    ActiveItemAndMedia,
    /// Media present, not compact and not fullscreen (window resize).
    MediaPresentNotCompactFullscreen,
    /// Exactly one subtitle track is available (plain `C`).
    SubtitleSingleTrack,
    /// Selection exists and the remove command is visible.
    SelectionRemoveVisible,
    /// Selection bar is visible.
    SelectionVisible,
    /// Active list has at least one item (`Ctrl+A`).
    ListHasItems,
    /// The player More menu is open (menu-item mirrors).
    MoreMenuOpen,
    /// A media menu is open and the target has a file location (`F3`).
    MediaMenuOpenWithLocation,
    /// The playlist delete menu item is open.
    PlaylistDeleteMenuOpen,
    /// Queue has at least one item (shell gamepad).
    QueueNonEmpty,
    /// Queue non-empty and player visible (gamepad triggers).
    QueueNonEmptyAndPlayerVisible,
    /// Queue non-empty and (player visible or navigation pane expanded) (gamepad View).
    QueueNonEmptyAndPlayerOrNavExpanded,
}

impl EnabledCondition {
    /// Evaluates the condition against the current input context.
    #[must_use]
    pub const fn satisfied(self, context: &InputContext) -> bool {
        match self {
            Self::Always => true,
            Self::MediaPresent => context.media_present,
            Self::PlayerVisible => context.player_visible,
            Self::PlayerVisibleAndMedia => context.player_visible && context.media_present,
            Self::PlayerVisibleNotCompact => context.player_visible && !context.player_compact,
            Self::PlayerVisiblePausedCanSeek => context.player_visible && context.paused && context.can_seek,
            Self::PlayerVisibleMinimal => context.player_visible && context.player_minimal,
            Self::PlayerVisibleFullscreen => context.player_visible && context.player_fullscreen,
            Self::PlayerVisibleDefaultControls => {
                context.player_visible
                    && !context.player_compact
                    && !context.player_fullscreen
                    && !context.player_minimal
                    && context.controls_visible
            }
            Self::ActiveItem => context.active_item,
            Self::ActiveItemAndMedia => context.active_item && context.media_present,
            Self::MediaPresentNotCompactFullscreen => {
                context.media_present && !context.player_compact && !context.player_fullscreen
            }
            Self::SubtitleSingleTrack => context.player_visible && context.subtitle_tracks == 1,
            Self::SelectionRemoveVisible => context.selection_visible && context.selection_remove_visible,
            Self::SelectionVisible => context.selection_visible,
            Self::ListHasItems => context.list_has_items,
            Self::MoreMenuOpen => context.more_menu_open,
            Self::MediaMenuOpenWithLocation => context.media_menu_open && context.has_file_location,
            Self::PlaylistDeleteMenuOpen => context.playlist_delete_menu_open,
            Self::QueueNonEmpty => context.queue_nonempty,
            Self::QueueNonEmptyAndPlayerVisible => context.queue_nonempty && context.player_visible,
            Self::QueueNonEmptyAndPlayerOrNavExpanded => {
                context.queue_nonempty && (context.player_visible || context.nav_expanded)
            }
        }
    }
}

/// Deterministic input context for dispatch/precedence tests and app bindings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputContext {
    /// A text input has keyboard focus.
    pub focused_text_input: bool,
    /// An IME composition is active (no shortcuts fire).
    pub ime_composing: bool,
    /// A modal dialog is open.
    pub dialog_open: bool,
    /// A popup/menu is open.
    pub menu_open: bool,
    /// Player page is visible.
    pub player_visible: bool,
    /// Player is in compact overlay mode.
    pub player_compact: bool,
    /// Player is fullscreen.
    pub player_fullscreen: bool,
    /// Player is in minimal/restore (mini) mode.
    pub player_minimal: bool,
    /// Player controls are shown.
    pub controls_visible: bool,
    /// Media is loaded.
    pub media_present: bool,
    /// An active playback item exists.
    pub active_item: bool,
    /// Media can seek.
    pub can_seek: bool,
    /// Playback is paused.
    pub paused: bool,
    /// Playback is playing.
    pub playing: bool,
    /// Number of subtitle tracks on the active item.
    pub subtitle_tracks: usize,
    /// A selection exists.
    pub selection_visible: bool,
    /// The selection bar's remove command is visible.
    pub selection_remove_visible: bool,
    /// The active list/grid has items.
    pub list_has_items: bool,
    /// The player More menu is open.
    pub more_menu_open: bool,
    /// A media menu flyout is open.
    pub media_menu_open: bool,
    /// The media menu target has a file location.
    pub has_file_location: bool,
    /// The playlist delete menu item is open.
    pub playlist_delete_menu_open: bool,
    /// The play queue has at least one item.
    pub queue_nonempty: bool,
    /// The navigation pane is expanded.
    pub nav_expanded: bool,
    /// `GesturePressAndHold` setting is enabled.
    pub gesture_press_and_hold: bool,
}

/// Which device produced an input event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputDevice {
    /// Keyboard key.
    Keyboard,
    /// Gamepad button/axis.
    Gamepad,
    /// Mouse button.
    Mouse,
    /// Touch/pen contact.
    Touch,
    /// Precision touchpad.
    Touchpad,
}

/// A keyboard/gamepad input event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputEvent {
    /// Physical key/button.
    pub key: KeyCode,
    /// Modifiers held for this event.
    pub modifiers: KeyModifiers,
    /// `true` for press, `false` for release.
    pub pressed: bool,
    /// `true` when the OS generated an auto-repeat tick.
    pub repeat: bool,
    /// Originating device.
    pub device: InputDevice,
}

impl InputEvent {
    /// A key press with no modifiers.
    #[must_use]
    pub const fn press(key: KeyCode) -> Self {
        Self {
            key,
            modifiers: KeyModifiers::NONE,
            pressed: true,
            repeat: false,
            device: InputDevice::Keyboard,
        }
    }

    /// A key press with modifiers.
    #[must_use]
    pub const fn press_with(key: KeyCode, modifiers: KeyModifiers) -> Self {
        Self {
            key,
            modifiers,
            pressed: true,
            repeat: false,
            device: InputDevice::Keyboard,
        }
    }

    /// A gamepad press (or axis edge).
    #[must_use]
    pub const fn gamepad(key: KeyCode) -> Self {
        Self {
            key,
            modifiers: KeyModifiers::NONE,
            pressed: true,
            repeat: false,
            device: InputDevice::Gamepad,
        }
    }

    /// Marks the event as an OS auto-repeat tick.
    #[must_use]
    pub const fn repeat(mut self) -> Self {
        self.repeat = true;
        self
    }
}
