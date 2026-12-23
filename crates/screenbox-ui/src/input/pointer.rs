//! Pointer/mouse/wheel semantics and drag-and-drop decisions (P6-B3 T6.3.3).
//!
//! Pure state helpers ported from upstream `PlayerPageViewModel.OnPlayerClick/OnPointerMoved`,
//! `PlayerElement.xaml.cs`, `PlayerElementViewModel.ProcessPointerWheelInput`,
//! `SeekBarViewModel.OnSeekBarPointerWheelChanged`, `VolumeControl.xaml.cs`, `MainPage.xaml.cs`
//! (XButton1 back) and the `AllowDrop`/`OnDrop` rules of `MainPage`/`PlayerPage`/`PlayQueueControl`/
//! `PlaylistDetailsPage`. The app bindings connect winit pointer/DnD events to these decisions.

use super::actions::{InputAction, OsdKind, OsdMessage};
use super::gestures::{
    is_touchpad_delta_f64, player_wheel_seek_seconds, player_wheel_volume_step, seek_bar_wheel_millis,
    volume_slider_wheel_step,
};
use super::keyboard::KeyModifiers;

/// Which button produced a pointer press.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Primary,
    Secondary,
    Middle,
    /// Browser back button (`XButton1`).
    XButton1,
    /// Browser forward button (`XButton2`, inert upstream).
    XButton2,
}

/// Window action for a double-click on the title bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TitleBarDoubleClick {
    ToggleMaximize,
}

/// What a primary click on the player surface should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayerClickOutcome {
    /// Controls were visible and the tap gesture is disabled: hide the controls and cursor.
    HideControls,
    /// Controls were hidden: show them and restart the auto-hide delay.
    ShowControlsAndRestartDelay,
    /// Controls visible with a configured tap gesture: the click goes to the GestureTap
    /// debounce/action path instead (and the page focuses the first control).
    DelegateToGesture,
}

/// Interprets a primary click on the player surface (`PlayerPageViewModel.OnPlayerClick`).
#[must_use]
pub const fn player_click(controls_hidden: bool, tap_enabled: bool) -> PlayerClickOutcome {
    if controls_hidden {
        PlayerClickOutcome::ShowControlsAndRestartDelay
    } else if tap_enabled {
        PlayerClickOutcome::DelegateToGesture
    } else {
        PlayerClickOutcome::HideControls
    }
}

/// Double-click on the player video toggles fullscreen (`VideoViewButton_OnDoubleTapped` → page).
#[must_use]
pub const fn player_double_click() -> InputAction {
    InputAction::ToggleFullscreen
}

/// Double-click on the title bar toggles maximize/restore (`TitleBar.cs`).
#[must_use]
pub const fn titlebar_double_click() -> TitleBarDoubleClick {
    TitleBarDoubleClick::ToggleMaximize
}

/// Mouse-button actions: `XButton1` is shell back; middle/forward/inert buttons and primary/
/// secondary (which are selection/context-menu gestures) have no direct action.
#[must_use]
pub const fn mouse_button_action(button: MouseButton) -> Option<InputAction> {
    match button {
        MouseButton::XButton1 => Some(InputAction::Back),
        MouseButton::Primary | MouseButton::Secondary | MouseButton::Middle | MouseButton::XButton2 => None,
    }
}

/// Pointer cursor visibility in the player (`WindowService` hides the cursor when controls hide;
/// leaving the window does not hide controls immediately, so the caller passes the live controls
/// state).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CursorMode {
    Default,
    Hidden,
}

/// Cursor mode for the player surface; outside the player it is always the default cursor.
#[must_use]
pub const fn cursor_mode(player_visible: bool, controls_visible: bool) -> CursorMode {
    if player_visible && !controls_visible {
        CursorMode::Hidden
    } else {
        CursorMode::Default
    }
}

/// Controls auto-hide delay (`ControlsHideDelay`, default 3 s).
#[must_use]
pub const fn controls_hide_delay_ms(configured_ms: u32) -> u32 {
    // 0 is clamped to the default per the settings contract (P7-B9 owns the settings UI).
    if configured_ms == 0 { 3000 } else { configured_ms }
}

/// `OnPointerMoved` behavior: shows controls and restarts the auto-hide delay unless visibility is
/// overridden or the seek bar is being dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PointerMoveOutcome {
    pub show_controls: bool,
    pub restart_hide_delay: bool,
}

/// Interprets pointer motion over the player.
#[must_use]
pub const fn pointer_moved(visibility_override: bool, seek_bar_interacting: bool) -> PointerMoveOutcome {
    if visibility_override {
        PointerMoveOutcome {
            show_controls: false,
            restart_hide_delay: false,
        }
    } else if seek_bar_interacting {
        PointerMoveOutcome {
            show_controls: true,
            restart_hide_delay: false,
        }
    } else {
        PointerMoveOutcome {
            show_controls: true,
            restart_hide_delay: true,
        }
    }
}

/// The target a pointer wheel event is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WheelSurface {
    /// Player surface vertical wheel (volume ±2, touchpad inverted).
    PlayerVertical,
    /// Player surface horizontal wheel (seek `-(delta/12)` s, min 0.5 s).
    PlayerHorizontal,
    /// Volume slider wheel (±5, touchpad inverted).
    VolumeSlider,
    /// Seek bar wheel (5 s / Ctrl 10 s / Shift 2 s, touchpad inverted, signed seek OSD).
    SeekBar,
    /// Lists/grids scroll normally (no Ctrl+wheel zoom upstream).
    List,
}

/// A wheel event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelEvent {
    pub delta: f64,
    pub modifiers: KeyModifiers,
    /// Explicit touchpad classification; `None` runs the `TouchpadHelper` heuristic.
    pub is_touchpad: Option<bool>,
    /// Player media can seek (for horizontal player/seek-bar wheels).
    pub can_seek: bool,
}

/// Result of a wheel event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WheelOutcome {
    /// No change.
    None,
    /// Change volume by this integer step; emit a Volume OSD badge.
    VolumeDelta { delta: i32, osd: OsdMessage },
    /// Player horizontal seek by seconds; override time changes and show position status.
    PlayerSeekSeconds {
        seconds: f64,
        time_change_override: bool,
    },
    /// Seek bar seek by signed milliseconds; emit signed-time OSD status.
    SeekBarMillis { millis: i64, osd: OsdMessage },
    /// Normal list scroll (no action emitted by this module).
    ListScroll,
}

impl WheelEvent {
    /// Resolves touchpad classification (explicit or via the heuristic).
    #[must_use]
    pub fn touchpad(&self) -> bool {
        self.is_touchpad
            .unwrap_or_else(|| is_touchpad_delta_f64(self.delta))
    }
}

/// Interprets a pointer wheel event for a surface.
#[must_use]
pub fn wheel(surface: WheelSurface, event: &WheelEvent) -> WheelOutcome {
    let touchpad = event.touchpad();
    match surface {
        WheelSurface::PlayerVertical => {
            let delta = player_wheel_volume_step(event.delta.round() as i32, touchpad);
            if delta == 0 {
                WheelOutcome::None
            } else {
                WheelOutcome::VolumeDelta {
                    delta,
                    osd: OsdMessage::new(OsdKind::Volume, None),
                }
            }
        }
        WheelSurface::PlayerHorizontal => {
            if !event.can_seek || event.delta == 0.0 {
                WheelOutcome::None
            } else {
                WheelOutcome::PlayerSeekSeconds {
                    seconds: player_wheel_seek_seconds(event.delta),
                    time_change_override: true,
                }
            }
        }
        WheelSurface::VolumeSlider => {
            let delta = volume_slider_wheel_step(event.delta.round() as i32, touchpad);
            if delta == 0 {
                WheelOutcome::None
            } else {
                WheelOutcome::VolumeDelta {
                    delta,
                    osd: OsdMessage::new(OsdKind::Volume, None),
                }
            }
        }
        WheelSurface::SeekBar => {
            if !event.can_seek {
                return WheelOutcome::None;
            }
            let millis = seek_bar_wheel_millis(event.delta, event.modifiers, touchpad);
            if millis == 0 {
                WheelOutcome::None
            } else {
                WheelOutcome::SeekBarMillis {
                    millis,
                    osd: OsdMessage::new(OsdKind::FastForward, Some(millis as f64 / 1000.0)),
                }
            }
        }
        WheelSurface::List => WheelOutcome::ListScroll,
    }
}

/// Debounced 1-second baseline for player horizontal wheel seeking
/// (`_pointerWheelTimer.Debounce(() => _timeBeforeManipulation = Position, 1s, true)`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WheelSeekState {
    last_ms: Option<u64>,
    baseline_ms: f64,
    offset_ms: f64,
}

/// Result of applying a horizontal wheel seek.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelSeekResult {
    pub offset_ms: f64,
    pub baseline_ms: f64,
    pub target_ms: f64,
    pub time_change_override: bool,
}

impl WheelSeekState {
    /// Applies a horizontal wheel step at `now_ms` relative to `current_position_ms`; a gap of
    /// more than 1 s starts a new baseline/accumulation window.
    pub fn apply(&mut self, now_ms: u64, delta_seconds: f64, current_position_ms: f64) -> WheelSeekResult {
        let new_window = self.last_ms.is_none_or(|last| now_ms.saturating_sub(last) > 1000);
        if new_window {
            self.baseline_ms = current_position_ms;
            self.offset_ms = 0.0;
        }
        self.last_ms = Some(now_ms);
        self.offset_ms += delta_seconds * 1000.0;
        WheelSeekResult {
            offset_ms: self.offset_ms,
            baseline_ms: self.baseline_ms,
            target_ms: self.baseline_ms + self.offset_ms,
            time_change_override: true,
        }
    }
}

// ---------------------------------------------------------------------------
// Drag & drop
// ---------------------------------------------------------------------------

/// The kind of a dropped item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DndItemKind {
    /// A playable media file.
    MediaFile,
    /// A folder (expanded according to `GeneralSettings.EnqueueAllFilesInFolder`).
    Folder,
    /// A URI/link (played as a network stream).
    Uri,
    /// A supported external subtitle file.
    SubtitleFile,
    /// An unsupported item.
    Unsupported,
}

/// The drop target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DndTarget {
    /// Shell NavigationView (`AllowDrop=True`).
    Shell,
    /// Player page root.
    Player,
    /// Play queue control/page.
    PlayQueue,
    /// Playlist details page.
    Playlist,
    /// An unsupported target (rejected with no change).
    Unsupported,
}

/// Accepted drag operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DndOperation {
    None,
    Link,
}

/// What the target should do on drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DndAction {
    /// Reject with no change.
    Reject,
    /// Play a single URI/link.
    PlayUri,
    /// Play the dropped files/folders (enqueue-all-folder setting respected).
    PlayFiles { enqueue_all_in_folder: bool },
    /// Add the single supported subtitle as an external subtitle of the current playback.
    AddExternalSubtitle,
    /// Append files to the play queue.
    AppendQueue,
    /// Add items to the playlist.
    AddPlaylist,
}

/// Drag-over feedback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DndHover {
    pub accepted: bool,
    pub operation: DndOperation,
    pub caption: Option<&'static str>,
}

/// Drop resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DndOutcome {
    pub accepted: bool,
    pub operation: DndOperation,
    pub action: DndAction,
}

/// Context for drag-and-drop decisions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DndContext {
    /// `GeneralSettings.EnqueueAllFilesInFolder`.
    pub enqueue_all_files_in_folder: bool,
    /// The player currently has media playing (needed for external subtitle add).
    pub current_has_media: bool,
}

fn supported(item: DndItemKind) -> bool {
    item != DndItemKind::Unsupported
}

/// Drag-over feedback for a target: shell and player accept files/folders/URIs with the `Link`
/// operation and caption "Play"; queue/playlist accept playable items; unsupported targets reject.
#[must_use]
pub fn dnd_drag_over(target: DndTarget, items: &[DndItemKind], context: DndContext) -> DndHover {
    match target {
        DndTarget::Shell | DndTarget::Player => {
            let accepted = items.iter().any(|item| supported(*item));
            let _ = context;
            DndHover {
                accepted,
                operation: if accepted {
                    DndOperation::Link
                } else {
                    DndOperation::None
                },
                caption: accepted.then_some("Play"),
            }
        }
        DndTarget::PlayQueue | DndTarget::Playlist => {
            let accepted = items.iter().any(|item| {
                matches!(
                    item,
                    DndItemKind::MediaFile | DndItemKind::Folder | DndItemKind::Uri
                )
            });
            DndHover {
                accepted,
                operation: if accepted {
                    DndOperation::Link
                } else {
                    DndOperation::None
                },
                caption: None,
            }
        }
        DndTarget::Unsupported => DndHover {
            accepted: false,
            operation: DndOperation::None,
            caption: None,
        },
    }
}

/// Resolves a drop on the target (`OnDrop` rules).
#[must_use]
pub fn dnd_drop(target: DndTarget, items: &[DndItemKind], context: DndContext) -> DndOutcome {
    if items.is_empty() || !items.iter().any(|item| supported(*item)) {
        return DndOutcome {
            accepted: false,
            operation: DndOperation::None,
            action: DndAction::Reject,
        };
    }
    let reject = DndOutcome {
        accepted: false,
        operation: DndOperation::None,
        action: DndAction::Reject,
    };
    match target {
        DndTarget::Shell => {
            // Shell NavigationView accepts files/folders/URIs and forwards them as DragDropMessage.
            let uri_only = items.len() == 1 && items[0] == DndItemKind::Uri;
            let action = if uri_only {
                DndAction::PlayUri
            } else {
                DndAction::PlayFiles {
                    enqueue_all_in_folder: context.enqueue_all_files_in_folder,
                }
            };
            DndOutcome {
                accepted: true,
                operation: DndOperation::Link,
                action,
            }
        }
        DndTarget::Player => {
            // A single supported subtitle file adds an external subtitle to current playback;
            // otherwise files/URIs play (with EnqueueAllFilesInFolder / WebLink rules).
            if items.len() == 1 && items[0] == DndItemKind::SubtitleFile && context.current_has_media {
                DndOutcome {
                    accepted: true,
                    operation: DndOperation::Link,
                    action: DndAction::AddExternalSubtitle,
                }
            } else if items.len() == 1 && items[0] == DndItemKind::Uri {
                DndOutcome {
                    accepted: true,
                    operation: DndOperation::Link,
                    action: DndAction::PlayUri,
                }
            } else if items.iter().any(|item| {
                matches!(
                    item,
                    DndItemKind::MediaFile | DndItemKind::Folder | DndItemKind::Uri
                )
            }) {
                DndOutcome {
                    accepted: true,
                    operation: DndOperation::Link,
                    action: DndAction::PlayFiles {
                        enqueue_all_in_folder: context.enqueue_all_files_in_folder,
                    },
                }
            } else {
                reject
            }
        }
        DndTarget::PlayQueue => {
            if items.iter().any(|item| {
                matches!(
                    item,
                    DndItemKind::MediaFile | DndItemKind::Folder | DndItemKind::Uri
                )
            }) {
                DndOutcome {
                    accepted: true,
                    operation: DndOperation::Link,
                    action: DndAction::AppendQueue,
                }
            } else {
                reject
            }
        }
        DndTarget::Playlist => {
            if items.iter().any(|item| {
                matches!(
                    item,
                    DndItemKind::MediaFile | DndItemKind::Folder | DndItemKind::Uri
                )
            }) {
                DndOutcome {
                    accepted: true,
                    operation: DndOperation::Link,
                    action: DndAction::AddPlaylist,
                }
            } else {
                reject
            }
        }
        DndTarget::Unsupported => reject,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_click_and_double_clicks_follow_the_contract() {
        assert_eq!(
            player_click(true, true),
            PlayerClickOutcome::ShowControlsAndRestartDelay
        );
        assert_eq!(
            player_click(true, false),
            PlayerClickOutcome::ShowControlsAndRestartDelay
        );
        assert_eq!(player_click(false, true), PlayerClickOutcome::DelegateToGesture);
        assert_eq!(player_click(false, false), PlayerClickOutcome::HideControls);
        assert_eq!(player_double_click(), InputAction::ToggleFullscreen);
        assert_eq!(titlebar_double_click(), TitleBarDoubleClick::ToggleMaximize);
        assert_eq!(
            mouse_button_action(MouseButton::XButton1),
            Some(InputAction::Back)
        );
        assert_eq!(mouse_button_action(MouseButton::Primary), None);
        assert_eq!(mouse_button_action(MouseButton::Secondary), None);
        assert_eq!(mouse_button_action(MouseButton::Middle), None);
        assert_eq!(mouse_button_action(MouseButton::XButton2), None);
    }

    #[test]
    fn cursor_and_pointer_move_rules() {
        assert_eq!(cursor_mode(true, false), CursorMode::Hidden);
        assert_eq!(cursor_mode(true, true), CursorMode::Default);
        assert_eq!(cursor_mode(false, false), CursorMode::Default);
        assert_eq!(controls_hide_delay_ms(0), 3000);
        assert_eq!(controls_hide_delay_ms(5000), 5000);
        assert_eq!(
            pointer_moved(false, false),
            PointerMoveOutcome {
                show_controls: true,
                restart_hide_delay: true
            }
        );
        assert_eq!(
            pointer_moved(false, true),
            PointerMoveOutcome {
                show_controls: true,
                restart_hide_delay: false
            }
        );
        assert_eq!(
            pointer_moved(true, false),
            PointerMoveOutcome {
                show_controls: false,
                restart_hide_delay: false
            }
        );
    }

    #[test]
    fn wheel_surfaces_apply_upstream_steps_and_inversion() {
        let mouse = WheelEvent {
            delta: 120.0,
            modifiers: KeyModifiers::NONE,
            is_touchpad: Some(false),
            can_seek: true,
        };
        assert!(matches!(
            wheel(WheelSurface::PlayerVertical, &mouse),
            WheelOutcome::VolumeDelta { delta: 2, .. }
        ));
        let touchpad = WheelEvent {
            is_touchpad: Some(true),
            ..mouse
        };
        assert!(matches!(
            wheel(WheelSurface::PlayerVertical, &touchpad),
            WheelOutcome::VolumeDelta { delta: -2, .. }
        ));
        assert!(matches!(
            wheel(WheelSurface::VolumeSlider, &mouse),
            WheelOutcome::VolumeDelta { delta: 5, .. }
        ));
        assert!(matches!(
            wheel(WheelSurface::VolumeSlider, &touchpad),
            WheelOutcome::VolumeDelta { delta: -5, .. }
        ));
        assert_eq!(
            wheel(WheelSurface::PlayerHorizontal, &mouse),
            WheelOutcome::PlayerSeekSeconds {
                seconds: -10.0,
                time_change_override: true
            }
        );
        assert_eq!(
            wheel(
                WheelSurface::PlayerHorizontal,
                &WheelEvent {
                    can_seek: false,
                    ..mouse
                }
            ),
            WheelOutcome::None
        );
        assert!(matches!(
            wheel(WheelSurface::SeekBar, &mouse),
            WheelOutcome::SeekBarMillis { millis: 5000, .. }
        ));
        assert!(matches!(
            wheel(
                WheelSurface::SeekBar,
                &WheelEvent {
                    modifiers: KeyModifiers::CTRL,
                    ..mouse
                }
            ),
            WheelOutcome::SeekBarMillis { millis: 10000, .. }
        ));
        assert!(matches!(
            wheel(
                WheelSurface::SeekBar,
                &WheelEvent {
                    modifiers: KeyModifiers::SHIFT,
                    ..mouse
                }
            ),
            WheelOutcome::SeekBarMillis { millis: 2000, .. }
        ));
        assert!(matches!(
            wheel(WheelSurface::SeekBar, &touchpad),
            WheelOutcome::SeekBarMillis { millis: -5000, .. }
        ));
        assert_eq!(wheel(WheelSurface::List, &mouse), WheelOutcome::ListScroll);
        // Automatic touchpad detection: a granular delta classifies as touchpad.
        crate::input::gestures::reset_touchpad();
        let auto = WheelEvent {
            delta: 30.0,
            modifiers: KeyModifiers::NONE,
            is_touchpad: None,
            can_seek: true,
        };
        assert!(auto.touchpad());
        crate::input::gestures::reset_touchpad();
    }

    #[test]
    fn wheel_seek_baseline_resets_after_one_second() {
        let mut state = WheelSeekState::default();
        let first = state.apply(0, -10.0, 50_000.0);
        assert_eq!(first.baseline_ms, 50_000.0);
        assert_eq!(first.offset_ms, -10_000.0);
        assert_eq!(first.target_ms, 40_000.0);
        let second = state.apply(500, -2.0, 40_000.0);
        assert_eq!(second.baseline_ms, 50_000.0);
        assert_eq!(second.offset_ms, -12_000.0);
        assert_eq!(second.target_ms, 38_000.0);
        assert!(second.time_change_override);
        let new_window = state.apply(1600, 5.0, 38_000.0);
        assert_eq!(new_window.baseline_ms, 38_000.0);
        assert_eq!(new_window.offset_ms, 5_000.0);
        assert_eq!(new_window.target_ms, 43_000.0);
    }

    #[test]
    fn dnd_drop_paths_and_rejections() {
        let ctx = DndContext {
            enqueue_all_files_in_folder: true,
            current_has_media: true,
        };
        // Shell accepts files/folders/URIs, Link + caption Play.
        let hover = dnd_drag_over(DndTarget::Shell, &[DndItemKind::MediaFile], ctx);
        assert!(hover.accepted);
        assert_eq!(hover.operation, DndOperation::Link);
        assert_eq!(hover.caption, Some("Play"));
        assert_eq!(
            dnd_drop(DndTarget::Shell, &[DndItemKind::Folder], ctx).action,
            DndAction::PlayFiles {
                enqueue_all_in_folder: true
            }
        );
        assert_eq!(
            dnd_drop(DndTarget::Shell, &[DndItemKind::Uri], ctx).action,
            DndAction::PlayUri
        );
        // Player: single subtitle adds external subtitle; media file plays files; URI plays URI.
        assert_eq!(
            dnd_drop(DndTarget::Player, &[DndItemKind::SubtitleFile], ctx).action,
            DndAction::AddExternalSubtitle
        );
        assert_eq!(
            dnd_drop(
                DndTarget::Player,
                &[DndItemKind::SubtitleFile],
                DndContext {
                    current_has_media: false,
                    ..ctx
                }
            )
            .action,
            DndAction::Reject
        );
        assert_eq!(
            dnd_drop(DndTarget::Player, &[DndItemKind::MediaFile], ctx).action,
            DndAction::PlayFiles {
                enqueue_all_in_folder: true
            }
        );
        assert_eq!(
            dnd_drop(DndTarget::Player, &[DndItemKind::Uri], ctx).action,
            DndAction::PlayUri
        );
        // Queue appends, playlist adds; subtitle-only / unsupported rejected.
        assert_eq!(
            dnd_drop(DndTarget::PlayQueue, &[DndItemKind::MediaFile], ctx).action,
            DndAction::AppendQueue
        );
        assert_eq!(
            dnd_drop(DndTarget::Playlist, &[DndItemKind::Folder], ctx).action,
            DndAction::AddPlaylist
        );
        assert_eq!(
            dnd_drop(DndTarget::PlayQueue, &[DndItemKind::SubtitleFile], ctx).action,
            DndAction::Reject
        );
        assert_eq!(
            dnd_drop(DndTarget::Unsupported, &[DndItemKind::MediaFile], ctx).action,
            DndAction::Reject
        );
        assert!(!dnd_drop(DndTarget::Shell, &[], ctx).accepted);
        assert!(!dnd_drop(DndTarget::Shell, &[DndItemKind::Unsupported], ctx).accepted);
        assert!(!dnd_drag_over(DndTarget::Unsupported, &[DndItemKind::MediaFile], ctx).accepted);
    }
}
