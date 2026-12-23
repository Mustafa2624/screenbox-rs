//! P6-B3 app bindings: bridge the pure `screenbox-ui::input` registry/gesture layer to
//! `screenbox-core` action/OSD enums and deterministic input targets.
//!
//! The shell/player pages that consume these typed actions are wired in P6-B4/P7; this module owns
//! the typed mapping (never string dispatch) so those pages cannot drift from the registry or the
//! upstream `PlaybackActionKind`/`PlaybackCommandKind` values.

use screenbox_core::enums::{PlaybackActionKind as CoreActionKind, PlaybackCommandKind as CoreCommandKind};
use screenbox_ui::input::accelerators::{Dispatched, dispatch};
use screenbox_ui::input::actions::{
    InputAction, InputContext, InputEvent, OsdKind, OsdMessage, PlaybackActionKind as UiActionKind,
};
use screenbox_ui::input::gestures::{GestureSettings, PlayerGestures};
use screenbox_ui::input::pointer::WheelSeekState;
use screenbox_ui::input::{HoldOutcome, PlayPauseHold};

/// Maps a UI gesture action kind onto the core `PlaybackActionKind` enum.
#[must_use]
pub const fn to_core_action(kind: UiActionKind) -> CoreActionKind {
    match kind {
        UiActionKind::None => CoreActionKind::None,
        UiActionKind::PlayPause => CoreActionKind::PlayPause,
        UiActionKind::Rewind => CoreActionKind::Rewind,
        UiActionKind::FastForward => CoreActionKind::FastForward,
        UiActionKind::DecreaseVolume => CoreActionKind::DecreaseVolume,
        UiActionKind::IncreaseVolume => CoreActionKind::IncreaseVolume,
        UiActionKind::DecreaseRate => CoreActionKind::DecreaseRate,
        UiActionKind::IncreaseRate => CoreActionKind::IncreaseRate,
        UiActionKind::PreviousTrack => CoreActionKind::PreviousTrack,
        UiActionKind::NextTrack => CoreActionKind::NextTrack,
        UiActionKind::PreviousChapter => CoreActionKind::PreviousChapter,
        UiActionKind::NextChapter => CoreActionKind::NextChapter,
    }
}

/// Maps a core `PlaybackActionKind` onto the UI gesture action kind.
#[must_use]
pub const fn from_core_action(kind: CoreActionKind) -> UiActionKind {
    match kind {
        CoreActionKind::None => UiActionKind::None,
        CoreActionKind::PlayPause => UiActionKind::PlayPause,
        CoreActionKind::Rewind => UiActionKind::Rewind,
        CoreActionKind::FastForward => UiActionKind::FastForward,
        CoreActionKind::DecreaseVolume => UiActionKind::DecreaseVolume,
        CoreActionKind::IncreaseVolume => UiActionKind::IncreaseVolume,
        CoreActionKind::DecreaseRate => UiActionKind::DecreaseRate,
        CoreActionKind::IncreaseRate => UiActionKind::IncreaseRate,
        CoreActionKind::PreviousTrack => UiActionKind::PreviousTrack,
        CoreActionKind::NextTrack => UiActionKind::NextTrack,
        CoreActionKind::PreviousChapter => UiActionKind::PreviousChapter,
        CoreActionKind::NextChapter => UiActionKind::NextChapter,
    }
}

/// Resolves a UI OSD badge kind to the core `PlaybackCommandKind`; `PlayPause` is resolved from the
/// current playback state (`true` = playing → Pause command, `false` → Play command), matching
/// `PlayerOsdUpdateMessage` usage in the player controls.
#[must_use]
pub const fn to_core_osd(kind: OsdKind, playing: bool) -> CoreCommandKind {
    match kind {
        OsdKind::Play => CoreCommandKind::Play,
        OsdKind::Pause => CoreCommandKind::Pause,
        OsdKind::PlayPause => {
            if playing {
                CoreCommandKind::Pause
            } else {
                CoreCommandKind::Play
            }
        }
        OsdKind::Rewind => CoreCommandKind::Rewind,
        OsdKind::FastForward => CoreCommandKind::FastForward,
        OsdKind::Next => CoreCommandKind::Next,
        OsdKind::Previous => CoreCommandKind::Previous,
        OsdKind::Volume => CoreCommandKind::Volume,
        OsdKind::Mute => CoreCommandKind::Mute,
        OsdKind::RateUp => CoreCommandKind::RateUp,
        OsdKind::RateDown => CoreCommandKind::RateDown,
    }
}

/// The core OSD message (command + optional value) for a UI OSD message.
#[must_use]
pub fn core_osd(message: OsdMessage, playing: bool) -> (CoreCommandKind, Option<f64>) {
    (to_core_osd(message.kind, playing), message.value)
}

/// Deterministic typed input target for wiring/tests: records the dispatched action (no fake UI).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputTarget {
    pub actions: Vec<InputAction>,
}

impl InputTarget {
    /// Applies a dispatched registry entry to the target.
    pub fn apply(&mut self, dispatched: Dispatched) {
        self.actions.push(dispatched.action);
    }
}

/// Per-app input state that combines the registry dispatcher with the hold/gesture/wheel state
/// machines. Backends (winit keyboard/pointer) feed events into these methods.
#[derive(Clone, Debug)]
pub struct InputBindings {
    /// Space/GamepadX play-pause hold state machine.
    pub hold: PlayPauseHold,
    /// PlayerElement gesture state machine.
    pub gestures: PlayerGestures,
    /// Debounced player horizontal wheel baseline.
    pub wheel_seek: WheelSeekState,
}

impl InputBindings {
    /// Creates bindings with the given gesture settings.
    #[must_use]
    pub fn new(settings: GestureSettings) -> Self {
        Self {
            hold: PlayPauseHold::new(),
            gestures: PlayerGestures::new(settings),
            wheel_seek: WheelSeekState::default(),
        }
    }

    /// Dispatches a keyboard/gamepad event through the registry into the deterministic target.
    pub fn handle_key(
        &self,
        event: &InputEvent,
        context: &InputContext,
        target: &mut InputTarget,
    ) -> Option<InputAction> {
        let dispatched = dispatch(event, context)?;
        let action = dispatched.action;
        target.apply(dispatched);
        Some(action)
    }

    /// Feeds a Space/GamepadX press into the hold state machine.
    pub fn hold_press(
        &mut self,
        now_ms: u64,
        press_and_hold: bool,
        playing: bool,
        current_rate: f32,
    ) -> HoldOutcome {
        self.hold.press(now_ms, press_and_hold, playing, current_rate)
    }

    /// Polls the hold timer.
    pub fn hold_tick(&mut self, now_ms: u64, current_rate: f32) -> HoldOutcome {
        self.hold.tick(now_ms, current_rate)
    }

    /// Releases the hold key.
    pub fn hold_release(&mut self, now_ms: u64, current_rate: f32) -> HoldOutcome {
        self.hold.release(now_ms, current_rate)
    }

    /// Processes a configured gesture action with the UI action kind mapped to core.
    #[must_use]
    pub fn gesture_action(
        &self,
        kind: UiActionKind,
        change: f64,
        can_seek: bool,
        rate: f64,
    ) -> screenbox_ui::input::gestures::GestureEffect {
        self.gestures.action_effect(kind, change, can_seek, rate)
    }

    /// Maps a core `PlaybackActionKind` from settings onto the UI gesture action kind.
    #[must_use]
    pub const fn settings_action(kind: CoreActionKind) -> UiActionKind {
        from_core_action(kind)
    }
}
