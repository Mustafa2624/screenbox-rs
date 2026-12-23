//! Touchpad heuristics, player gestures and pointer-wheel math (P6-B3 T6.3.4).
//!
//! Ported from upstream `Screenbox.Core/Helpers/TouchpadHelper.cs`,
//! `Screenbox.Core/ViewModels/PlayerElementViewModel.cs` (OnClick, ProcessSwipeGesture,
//! ProcessSlideGesture, ProcessHoldingGesture, ProcessPlayerGesture, ProcessPointerWheelInput),
//! `SeekBarViewModel.OnSeekBarPointerWheelChanged` and `VolumeControl.xaml.cs`.
//! `screenbox-ui` cannot depend on `screenbox-core`, so the algorithm is duplicated here (and its
//! tests carry the upstream vectors); `screenbox-app/src/input_bindings.rs` maps the action kinds
//! onto `screenbox_core::PlaybackActionKind`.

use std::cell::Cell;

use super::actions::{OsdKind, OsdMessage, PlaybackActionKind};
use super::keyboard::KeyModifiers;

// ---------------------------------------------------------------------------
// TouchpadHelper
// ---------------------------------------------------------------------------

/// One wheel notch (`WheelDelta`).
pub const WHEEL_DELTA: i32 = 120;
/// After a granular delta, a wheel-like delta within this window is still touchpad input.
pub const GESTURE_TIMEOUT_MS: i64 = 300;

thread_local! {
    static LAST_GRANULAR: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Whether a wheel delta came from a precision touchpad (`TouchpadHelper.IsTouchpadDelta`).
#[must_use]
pub fn is_touchpad_delta(delta: i32) -> bool {
    is_touchpad_delta_at(delta, next_clock_millis())
}

/// Fractional overload (`IsTouchpadDelta(double)`): rounds half to even like `.NET Math.Round`.
#[must_use]
pub fn is_touchpad_delta_f64(delta: f64) -> bool {
    is_touchpad_delta_at(delta.round_ties_even() as i32, next_clock_millis())
}

/// Tests the heuristic with an explicit monotonic clock (milliseconds).
///
/// Deviation from upstream: upstream reads `Environment.TickCount64` directly; the injectable clock
/// keeps the 300 ms timeout testable without sleeping (the same deviation as
/// `screenbox-core::helpers::touchpad`).
#[must_use]
pub fn is_touchpad_delta_at(delta: i32, now_millis: u64) -> bool {
    if delta == 0 {
        return false;
    }
    let granular = delta.unsigned_abs() < WHEEL_DELTA as u32 || delta % WHEEL_DELTA != 0;
    if granular {
        LAST_GRANULAR.with(|last| last.set(Some(now_millis)));
        return true;
    }
    LAST_GRANULAR.with(|last| {
        let within = last
            .get()
            .is_some_and(|previous| now_millis.saturating_sub(previous) < GESTURE_TIMEOUT_MS as u64);
        if within {
            last.set(Some(now_millis));
        }
        within
    })
}

/// Forgets the current gesture (`TouchpadHelper.Reset`).
pub fn reset_touchpad() {
    LAST_GRANULAR.with(|last| last.set(None));
}

fn next_clock_millis() -> u64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let elapsed = EPOCH.get_or_init(Instant::now).elapsed();
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

// ---------------------------------------------------------------------------
// Wheel math
// ---------------------------------------------------------------------------

/// Player pointer wheel vertical volume step: ±2, inverted for precision touchpads.
#[must_use]
pub fn player_wheel_volume_step(delta: i32, touchpad: bool) -> i32 {
    if delta == 0 {
        0
    } else if touchpad {
        if delta < 0 { 2 } else { -2 }
    } else if delta > 0 {
        2
    } else {
        -2
    }
}

/// Player pointer wheel horizontal seek in seconds (`-(delta / 12)`, minimum magnitude 0.5 s).
#[must_use]
pub fn player_wheel_seek_seconds(delta: f64) -> f64 {
    let seek = -(delta / 12.0);
    if seek.abs() < 0.5 {
        if seek > 0.0 {
            0.5
        } else if seek < 0.0 {
            -0.5
        } else {
            0.0
        }
    } else {
        seek
    }
}

/// Volume slider wheel step: ±5, inverted for precision touchpads.
#[must_use]
pub fn volume_slider_wheel_step(delta: i32, touchpad: bool) -> i32 {
    if delta == 0 {
        0
    } else if touchpad {
        if delta < 0 { 5 } else { -5 }
    } else if delta > 0 {
        5
    } else {
        -5
    }
}

/// Seek bar wheel seek in milliseconds: default 5 s, Ctrl 10 s, Shift 2 s; inverted for touchpad.
#[must_use]
pub fn seek_bar_wheel_millis(delta: f64, modifiers: KeyModifiers, touchpad: bool) -> i64 {
    if delta == 0.0 {
        return 0;
    }
    let step = if modifiers.ctrl {
        10_000
    } else if modifiers.shift {
        2_000
    } else {
        5_000
    };
    let positive = if touchpad { delta < 0.0 } else { delta > 0.0 };
    if positive { step } else { -step }
}

// ---------------------------------------------------------------------------
// Gesture settings and state machine
// ---------------------------------------------------------------------------

/// Gesture settings from `PlayerSettingsContext` with the desktop defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GestureSettings {
    pub tap: PlaybackActionKind,
    pub swipe_up: PlaybackActionKind,
    pub swipe_down: PlaybackActionKind,
    pub swipe_left: PlaybackActionKind,
    pub swipe_right: PlaybackActionKind,
    pub slide_vertical: bool,
    pub slide_horizontal: bool,
    pub press_and_hold: bool,
    pub rewind_step_seconds: f64,
    pub fast_forward_step_seconds: f64,
    /// `RawPixelsPerViewPixel` used by slide deltas (1.0 at 100% scale).
    pub raw_pixels_per_view_pixel: f64,
}

impl GestureSettings {
    /// Desktop defaults (Xbox defaults None/false are not used on Linux).
    #[must_use]
    pub const fn desktop() -> Self {
        Self {
            tap: PlaybackActionKind::PlayPause,
            swipe_up: PlaybackActionKind::IncreaseVolume,
            swipe_down: PlaybackActionKind::DecreaseVolume,
            swipe_left: PlaybackActionKind::Rewind,
            swipe_right: PlaybackActionKind::FastForward,
            slide_vertical: true,
            slide_horizontal: true,
            press_and_hold: true,
            rewind_step_seconds: 5.0,
            fast_forward_step_seconds: 5.0,
            raw_pixels_per_view_pixel: 1.0,
        }
    }
}

impl Default for GestureSettings {
    fn default() -> Self {
        Self::desktop()
    }
}

/// Swipe threshold in pixels (`ProcessSwipeGesture`).
pub const SWIPE_THRESHOLD: f64 = 100.0;
/// Slide orientation-lock threshold in pixels.
pub const SLIDE_LOCK_THRESHOLD: f64 = 50.0;
/// Tap debounce in milliseconds (`Debounce(..., 200)`).
pub const TAP_DEBOUNCE_MS: u64 = 200;
/// Fixed `GestureStepAmount` used by tap and swipe action processing.
pub const GESTURE_STEP_AMOUNT: f64 = 5.0;

/// Which axis a slide manipulation locked to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlideOrientation {
    #[default]
    None,
    Vertical,
    Horizontal,
}

/// A resolved player gesture action effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlaybackEffect {
    /// Toggle play/pause.
    TogglePlayPause,
    /// Seek relative by seconds (with time-change override).
    SeekSeconds(f64),
    /// Change volume by this integer amount.
    VolumeDelta(i32),
    /// Change playback rate to this value (clamped 0.25..=4.0).
    Rate(f64),
    /// Navigate to the previous track.
    PreviousTrack,
    /// Navigate to the next track.
    NextTrack,
    /// Navigate to the previous chapter.
    PreviousChapter,
    /// Navigate to the next chapter.
    NextChapter,
}

/// Effect returned by processing one gesture action.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GestureEffect {
    pub effect: Option<PlaybackEffect>,
    pub osd: Option<OsdMessage>,
    pub time_change_override: bool,
}

/// Result of a player-surface click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickOutcome {
    /// Gesture tap is disabled or no media: nothing to do.
    Ignore,
    /// Single tap started the 200 ms debounce.
    Pending,
    /// Second tap within 200 ms cancelled the pending tap.
    DoubleTap,
}

/// Result of a slide manipulation event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlideOutput {
    pub orientation: SlideOrientation,
    pub effect: SlideEffect,
    pub time_change_override: bool,
}

/// The concrete adjustment produced by a slide event.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SlideEffect {
    #[default]
    None,
    /// Vertical slide: change volume by this amount.
    VolumeDelta(i32),
    /// Horizontal slide: seek by `offset_ms` relative to the captured baseline (target position).
    Seek { offset_ms: f64, target_ms: f64 },
}

/// The control-hide/time-override messages sent on manipulation completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManipulationEnd {
    pub override_controls_hide_delay_ms: u32,
    pub time_change_override: bool,
}

/// Holding gesture state transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldingState {
    Started,
    Completed,
    Canceled,
}

/// Result of a holding gesture transition.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HoldingOutcome {
    pub rate_change: Option<f64>,
    pub osd: Option<OsdMessage>,
    pub is_holding: bool,
}

/// The PlayerElement gesture state machine.
#[derive(Clone, Copy, Debug)]
pub struct PlayerGestures {
    pub settings: GestureSettings,
    slide_orientation: SlideOrientation,
    slide_baseline_ms: Option<f64>,
    slide_seek_offset_ms: f64,
    tap_deadline_ms: Option<u64>,
    pending_tap: Option<PlaybackActionKind>,
    rate_before_hold: Option<f64>,
    is_holding: bool,
}

impl PlayerGestures {
    /// Creates the state machine with the given settings.
    #[must_use]
    pub const fn new(settings: GestureSettings) -> Self {
        Self {
            settings,
            slide_orientation: SlideOrientation::None,
            slide_baseline_ms: None,
            slide_seek_offset_ms: 0.0,
            tap_deadline_ms: None,
            pending_tap: None,
            rate_before_hold: None,
            is_holding: false,
        }
    }

    /// `true` while a hold-to-speed gesture is active (`IsHolding`).
    #[must_use]
    pub const fn is_holding(&self) -> bool {
        self.is_holding
    }

    /// `true` while a single tap is waiting for the 200 ms debounce.
    #[must_use]
    pub const fn tap_pending(&self) -> bool {
        self.tap_deadline_ms.is_some()
    }

    /// Handles a tap/click on the player surface (`OnClick`).
    pub fn on_click(&mut self, now_ms: u64, media_present: bool) -> ClickOutcome {
        if self.settings.tap == PlaybackActionKind::None || !media_present {
            return ClickOutcome::Ignore;
        }
        if let Some(deadline) = self.tap_deadline_ms
            && now_ms < deadline
        {
            self.tap_deadline_ms = None;
            self.pending_tap = None;
            return ClickOutcome::DoubleTap;
        }
        // A stale deadline (flush missed) falls through and starts a fresh tap.
        self.tap_deadline_ms = Some(now_ms.saturating_add(TAP_DEBOUNCE_MS));
        self.pending_tap = Some(self.settings.tap);
        ClickOutcome::Pending
    }

    /// Polls the tap debounce; returns the configured tap action once 200 ms elapsed.
    pub fn tick(&mut self, now_ms: u64) -> Option<PlaybackActionKind> {
        let deadline = self.tap_deadline_ms?;
        if now_ms < deadline {
            return None;
        }
        self.tap_deadline_ms = None;
        self.pending_tap.take()
    }

    /// Interprets a swipe manipulation (`ProcessSwipeGesture`).
    pub fn process_swipe(&mut self, cumulative_x: f64, cumulative_y: f64) -> Option<PlaybackActionKind> {
        if self.is_holding {
            return None;
        }
        let abs_x = cumulative_x.abs();
        let abs_y = cumulative_y.abs();
        let gesture = if abs_x > abs_y && abs_x >= SWIPE_THRESHOLD && !self.settings.slide_horizontal {
            if cumulative_x > 0.0 {
                self.settings.swipe_right
            } else {
                self.settings.swipe_left
            }
        } else if abs_y > abs_x && abs_y >= SWIPE_THRESHOLD && !self.settings.slide_vertical {
            if cumulative_y > 0.0 {
                self.settings.swipe_down
            } else {
                self.settings.swipe_up
            }
        } else {
            PlaybackActionKind::None
        };
        (gesture != PlaybackActionKind::None).then_some(gesture)
    }

    /// Interprets a slide manipulation event (`ProcessSlideGesture`).
    pub fn process_slide(
        &mut self,
        delta_x: f64,
        delta_y: f64,
        cumulative_x: f64,
        cumulative_y: f64,
        can_seek: bool,
        current_position_ms: f64,
    ) -> SlideOutput {
        if self.is_holding {
            return SlideOutput {
                orientation: self.slide_orientation,
                effect: SlideEffect::None,
                time_change_override: false,
            };
        }
        let scale = self.settings.raw_pixels_per_view_pixel.max(f64::EPSILON);
        let abs_x = cumulative_x.abs();
        let abs_y = cumulative_y.abs();
        if self.slide_orientation == SlideOrientation::None {
            if abs_y > abs_x && abs_y >= SLIDE_LOCK_THRESHOLD && self.settings.slide_vertical {
                self.slide_orientation = SlideOrientation::Vertical;
            } else if abs_x > abs_y && abs_x >= SLIDE_LOCK_THRESHOLD && self.settings.slide_horizontal {
                self.slide_orientation = SlideOrientation::Horizontal;
                self.slide_baseline_ms = Some(current_position_ms);
                self.slide_seek_offset_ms = 0.0;
            }
        }
        match self.slide_orientation {
            SlideOrientation::Vertical => {
                let delta = (-(delta_y / scale)).trunc() as i32;
                SlideOutput {
                    orientation: SlideOrientation::Vertical,
                    effect: SlideEffect::VolumeDelta(delta),
                    time_change_override: false,
                }
            }
            SlideOrientation::Horizontal if can_seek => {
                let offset = 200.0 / scale * delta_x;
                self.slide_seek_offset_ms += offset;
                let baseline = self.slide_baseline_ms.unwrap_or(current_position_ms);
                SlideOutput {
                    orientation: SlideOrientation::Horizontal,
                    effect: SlideEffect::Seek {
                        offset_ms: offset,
                        target_ms: baseline + self.slide_seek_offset_ms,
                    },
                    time_change_override: true,
                }
            }
            _ => SlideOutput {
                orientation: self.slide_orientation,
                effect: SlideEffect::None,
                time_change_override: false,
            },
        }
    }

    /// Finishes a manipulation (`OnManipulationCompleted`): resets the slide orientation and asks
    /// the player to override the controls hide delay by 100 ms and clear the time override.
    pub fn on_manipulation_completed(&mut self) -> ManipulationEnd {
        self.slide_orientation = SlideOrientation::None;
        self.slide_baseline_ms = None;
        self.slide_seek_offset_ms = 0.0;
        ManipulationEnd {
            override_controls_hide_delay_ms: 100,
            time_change_override: false,
        }
    }

    /// Interprets a holding gesture (`ProcessHoldingGesture`).
    pub fn process_holding(
        &mut self,
        state: HoldingState,
        press_and_hold: bool,
        paused: bool,
        current_rate: f64,
    ) -> HoldingOutcome {
        if !press_and_hold {
            return HoldingOutcome::default();
        }
        if !self.is_holding && paused {
            return HoldingOutcome::default();
        }
        match state {
            HoldingState::Started if !self.is_holding => {
                self.rate_before_hold = Some(current_rate);
                let effective = if current_rate >= 2.0 { 4.0 } else { 2.0 };
                let mut outcome = HoldingOutcome {
                    rate_change: None,
                    osd: None,
                    is_holding: true,
                };
                if (current_rate - effective).abs() > f64::EPSILON {
                    outcome.rate_change = Some(effective);
                    outcome.osd = Some(OsdMessage::infinite(OsdKind::RateUp, Some(effective)));
                }
                self.is_holding = true;
                outcome
            }
            HoldingState::Completed | HoldingState::Canceled if self.is_holding => {
                let before = self.rate_before_hold.take().unwrap_or(current_rate);
                self.is_holding = false;
                let mut outcome = HoldingOutcome {
                    rate_change: None,
                    osd: None,
                    is_holding: false,
                };
                if (current_rate - before).abs() > f64::EPSILON {
                    outcome.rate_change = Some(before);
                    outcome.osd = Some(OsdMessage::new(OsdKind::RateDown, Some(before)));
                }
                outcome
            }
            _ => HoldingOutcome {
                is_holding: self.is_holding,
                ..HoldingOutcome::default()
            },
        }
    }

    /// Processes a configured gesture action (`ProcessPlayerGesture`).
    #[must_use]
    pub fn action_effect(
        &self,
        action: PlaybackActionKind,
        change: f64,
        can_seek: bool,
        current_rate: f64,
    ) -> GestureEffect {
        let rate_delta = change / 20.0;
        match action {
            PlaybackActionKind::None => GestureEffect::default(),
            PlaybackActionKind::PlayPause => GestureEffect {
                effect: Some(PlaybackEffect::TogglePlayPause),
                osd: Some(OsdMessage::new(OsdKind::PlayPause, None)),
                time_change_override: false,
            },
            PlaybackActionKind::Rewind => {
                if can_seek {
                    GestureEffect {
                        effect: Some(PlaybackEffect::SeekSeconds(-self.settings.rewind_step_seconds)),
                        osd: Some(OsdMessage::new(OsdKind::Rewind, None)),
                        time_change_override: true,
                    }
                } else {
                    GestureEffect::default()
                }
            }
            PlaybackActionKind::FastForward => {
                if can_seek {
                    GestureEffect {
                        effect: Some(PlaybackEffect::SeekSeconds(
                            self.settings.fast_forward_step_seconds,
                        )),
                        osd: Some(OsdMessage::new(OsdKind::FastForward, None)),
                        time_change_override: true,
                    }
                } else {
                    GestureEffect::default()
                }
            }
            PlaybackActionKind::DecreaseVolume => GestureEffect {
                effect: Some(PlaybackEffect::VolumeDelta(-(change as i32))),
                osd: Some(OsdMessage::new(OsdKind::Volume, None)),
                time_change_override: false,
            },
            PlaybackActionKind::IncreaseVolume => GestureEffect {
                effect: Some(PlaybackEffect::VolumeDelta(change as i32)),
                osd: Some(OsdMessage::new(OsdKind::Volume, None)),
                time_change_override: false,
            },
            PlaybackActionKind::DecreaseRate => {
                let rate = (current_rate - rate_delta).clamp(0.25, 4.0);
                GestureEffect {
                    effect: Some(PlaybackEffect::Rate(rate)),
                    osd: Some(OsdMessage::new(OsdKind::RateDown, Some(rate))),
                    time_change_override: false,
                }
            }
            PlaybackActionKind::IncreaseRate => {
                let rate = (current_rate + rate_delta).clamp(0.25, 4.0);
                GestureEffect {
                    effect: Some(PlaybackEffect::Rate(rate)),
                    osd: Some(OsdMessage::new(OsdKind::RateUp, Some(rate))),
                    time_change_override: false,
                }
            }
            PlaybackActionKind::PreviousTrack => GestureEffect {
                effect: Some(PlaybackEffect::PreviousTrack),
                osd: Some(OsdMessage::new(OsdKind::Previous, None)),
                time_change_override: false,
            },
            PlaybackActionKind::NextTrack => GestureEffect {
                effect: Some(PlaybackEffect::NextTrack),
                osd: Some(OsdMessage::new(OsdKind::Next, None)),
                time_change_override: false,
            },
            PlaybackActionKind::PreviousChapter => GestureEffect {
                effect: Some(PlaybackEffect::PreviousChapter),
                osd: None,
                time_change_override: false,
            },
            PlaybackActionKind::NextChapter => GestureEffect {
                effect: Some(PlaybackEffect::NextChapter),
                osd: None,
                time_change_override: false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() {
        reset_touchpad();
    }

    #[test]
    fn touchpad_heuristic_matches_upstream_vectors() {
        fresh();
        assert!(!is_touchpad_delta_at(0, 10_000));
        for delta in [120, -120, 240, -240, 360, -360] {
            fresh();
            assert!(!is_touchpad_delta_at(delta, 10_000), "delta {delta} is a wheel");
        }
        for delta in [1, -1, 15, -25, 60, -119, 121, -125] {
            fresh();
            assert!(is_touchpad_delta_at(delta, 10_000), "delta {delta} is touchpad");
        }
        fresh();
        assert!(is_touchpad_delta_at(15, 10_000));
        assert!(is_touchpad_delta_at(120, 10_050));
        assert!(is_touchpad_delta_at(80, 10_100));
        assert!(is_touchpad_delta_at(120, 10_299));
        assert!(!is_touchpad_delta_at(240, 10_600));
        fresh();
        assert!(is_touchpad_delta_at(15, 10_000));
        reset_touchpad();
        assert!(!is_touchpad_delta_at(120, 10_050));
        fresh();
        assert!(!is_touchpad_delta_f64(119.5));
        fresh();
        assert!(!is_touchpad_delta_f64(120.5));
        fresh();
        assert!(is_touchpad_delta_f64(15.4));
    }

    #[test]
    fn wheel_steps_invert_for_touchpads() {
        assert_eq!(player_wheel_volume_step(120, false), 2);
        assert_eq!(player_wheel_volume_step(-120, false), -2);
        assert_eq!(player_wheel_volume_step(120, true), -2);
        assert_eq!(player_wheel_volume_step(-120, true), 2);
        assert_eq!(player_wheel_volume_step(0, false), 0);
        assert_eq!(volume_slider_wheel_step(120, false), 5);
        assert_eq!(volume_slider_wheel_step(-120, false), -5);
        assert_eq!(volume_slider_wheel_step(120, true), -5);
        assert_eq!(volume_slider_wheel_step(-15, true), 5);
        assert_eq!(volume_slider_wheel_step(0, true), 0);
        assert_eq!(player_wheel_seek_seconds(120.0), -10.0);
        assert_eq!(player_wheel_seek_seconds(-120.0), 10.0);
        assert_eq!(player_wheel_seek_seconds(1.0), -0.5);
        assert_eq!(player_wheel_seek_seconds(-1.0), 0.5);
        assert_eq!(player_wheel_seek_seconds(0.0), 0.0);
        assert_eq!(seek_bar_wheel_millis(120.0, KeyModifiers::NONE, false), 5_000);
        assert_eq!(seek_bar_wheel_millis(-120.0, KeyModifiers::NONE, false), -5_000);
        assert_eq!(seek_bar_wheel_millis(120.0, KeyModifiers::CTRL, false), 10_000);
        assert_eq!(seek_bar_wheel_millis(120.0, KeyModifiers::SHIFT, false), 2_000);
        assert_eq!(seek_bar_wheel_millis(120.0, KeyModifiers::NONE, true), -5_000);
        assert_eq!(seek_bar_wheel_millis(-120.0, KeyModifiers::NONE, true), 5_000);
        assert_eq!(seek_bar_wheel_millis(0.0, KeyModifiers::NONE, false), 0);
    }

    #[test]
    fn tap_debounce_and_double_tap_cancel() {
        let mut gestures = PlayerGestures::new(GestureSettings::desktop());
        assert_eq!(gestures.on_click(0, true), ClickOutcome::Pending);
        assert!(gestures.tap_pending());
        assert_eq!(gestures.tick(199), None);
        assert_eq!(gestures.tick(200), Some(PlaybackActionKind::PlayPause));
        assert!(!gestures.tap_pending());
        // Second click inside 200 ms cancels the pending tap.
        assert_eq!(gestures.on_click(1000, true), ClickOutcome::Pending);
        assert_eq!(gestures.on_click(1150, true), ClickOutcome::DoubleTap);
        assert_eq!(gestures.tick(2000), None);
        // Tap disabled / no media ignores.
        let mut disabled = PlayerGestures::new(GestureSettings {
            tap: PlaybackActionKind::None,
            ..GestureSettings::desktop()
        });
        assert_eq!(disabled.on_click(0, true), ClickOutcome::Ignore);
        assert_eq!(gestures.on_click(0, false), ClickOutcome::Ignore);
    }

    #[test]
    fn swipe_threshold_direction_and_disabled_slide() {
        let mut gestures = PlayerGestures::new(GestureSettings::desktop());
        // Slide gestures are enabled by default, so swipe is gated off on both axes.
        assert_eq!(gestures.process_swipe(150.0, 0.0), None);
        assert_eq!(gestures.process_swipe(0.0, -150.0), None);
        let mut swipes = PlayerGestures::new(GestureSettings {
            slide_horizontal: false,
            slide_vertical: false,
            ..GestureSettings::desktop()
        });
        assert_eq!(swipes.process_swipe(99.0, 0.0), None);
        assert_eq!(
            swipes.process_swipe(100.0, 0.0),
            Some(PlaybackActionKind::FastForward)
        );
        assert_eq!(
            swipes.process_swipe(-100.0, 0.0),
            Some(PlaybackActionKind::Rewind)
        );
        assert_eq!(
            swipes.process_swipe(0.0, 100.0),
            Some(PlaybackActionKind::DecreaseVolume)
        );
        assert_eq!(
            swipes.process_swipe(0.0, -100.0),
            Some(PlaybackActionKind::IncreaseVolume)
        );
        // Dominant axis wins; equal axes do nothing.
        assert_eq!(
            swipes.process_swipe(120.0, -110.0),
            Some(PlaybackActionKind::FastForward)
        );
        assert_eq!(swipes.process_swipe(100.0, 100.0), None);
    }

    #[test]
    fn slide_locks_at_50px_and_maps_axes() {
        let mut gestures = PlayerGestures::new(GestureSettings::desktop());
        let out = gestures.process_slide(5.0, 49.0, 5.0, 49.0, true, 10_000.0);
        assert_eq!(out.orientation, SlideOrientation::None);
        let out = gestures.process_slide(2.0, 60.0, 7.0, 109.0, true, 10_000.0);
        assert_eq!(out.orientation, SlideOrientation::Vertical);
        assert_eq!(out.effect, SlideEffect::VolumeDelta(-60));
        assert!(!out.time_change_override);
        assert_eq!(
            gestures
                .on_manipulation_completed()
                .override_controls_hide_delay_ms,
            100
        );

        let mut horizontal = PlayerGestures::new(GestureSettings::desktop());
        let out = horizontal.process_slide(10.0, 1.0, 10.0, 1.0, true, 10_000.0);
        assert_eq!(out.effect, SlideEffect::None);
        let out = horizontal.process_slide(10.0, 0.0, 100.0, 0.0, true, 10_000.0);
        assert_eq!(out.orientation, SlideOrientation::Horizontal);
        assert_eq!(
            out.effect,
            SlideEffect::Seek {
                offset_ms: 2000.0,
                target_ms: 12_000.0
            }
        );
        assert!(out.time_change_override);
        let out = horizontal.process_slide(-5.0, 0.0, 95.0, 0.0, true, 12_000.0);
        assert_eq!(
            out.effect,
            SlideEffect::Seek {
                offset_ms: -1000.0,
                target_ms: 11_000.0
            }
        );
        // Non-seekable horizontal slide emits no effect.
        let mut no_seek = PlayerGestures::new(GestureSettings::desktop());
        no_seek.process_slide(100.0, 0.0, 100.0, 0.0, false, 0.0);
        assert_eq!(
            no_seek.process_slide(5.0, 0.0, 105.0, 0.0, false, 0.0).effect,
            SlideEffect::None
        );
    }

    #[test]
    fn holding_gesture_switches_and_restores_rate() {
        let mut gestures = PlayerGestures::new(GestureSettings::desktop());
        assert_eq!(
            gestures
                .process_holding(HoldingState::Started, true, true, 1.0)
                .rate_change,
            None
        );
        let started = gestures.process_holding(HoldingState::Started, true, false, 1.0);
        assert_eq!(started.rate_change, Some(2.0));
        assert!(
            started
                .osd
                .as_ref()
                .is_some_and(|osd| osd.kind == OsdKind::RateUp && osd.infinite)
        );
        assert!(gestures.is_holding());
        let completed = gestures.process_holding(HoldingState::Completed, true, false, 2.0);
        assert_eq!(completed.rate_change, Some(1.0));
        assert_eq!(completed.osd.map(|osd| osd.kind), Some(OsdKind::RateDown));
        assert!(!gestures.is_holding());
        // At >= 2.0x the hold doubles to 4.0x; canceled restores like completed.
        let started = gestures.process_holding(HoldingState::Started, true, false, 2.5);
        assert_eq!(started.rate_change, Some(4.0));
        let canceled = gestures.process_holding(HoldingState::Canceled, true, false, 4.0);
        assert_eq!(canceled.rate_change, Some(2.5));
        // Disabled or paused start does nothing.
        assert_eq!(
            gestures
                .process_holding(HoldingState::Started, false, false, 1.0)
                .rate_change,
            None
        );
        assert_eq!(
            gestures
                .process_holding(HoldingState::Started, true, true, 1.0)
                .rate_change,
            None
        );
        // Already at the effective rate (>= 2.0x holds at 4.0x): no rate/OSD change but holding
        // stays true.
        let started = gestures.process_holding(HoldingState::Started, true, false, 4.0);
        assert_eq!(started.rate_change, None);
        assert!(started.is_holding);
    }

    #[test]
    fn gesture_actions_map_to_effects_and_osd() {
        let gestures = PlayerGestures::new(GestureSettings::desktop());
        let effect = gestures.action_effect(PlaybackActionKind::PlayPause, 5.0, false, 1.0);
        assert_eq!(effect.effect, Some(PlaybackEffect::TogglePlayPause));
        assert_eq!(effect.osd.map(|osd| osd.kind), Some(OsdKind::PlayPause));
        assert_eq!(
            gestures
                .action_effect(PlaybackActionKind::Rewind, 5.0, true, 1.0)
                .effect,
            Some(PlaybackEffect::SeekSeconds(-5.0))
        );
        assert_eq!(
            gestures
                .action_effect(PlaybackActionKind::FastForward, 5.0, true, 1.0)
                .effect,
            Some(PlaybackEffect::SeekSeconds(5.0))
        );
        assert_eq!(
            gestures
                .action_effect(PlaybackActionKind::Rewind, 5.0, false, 1.0)
                .effect,
            None
        );
        assert_eq!(
            gestures
                .action_effect(PlaybackActionKind::IncreaseVolume, 5.0, false, 1.0)
                .effect,
            Some(PlaybackEffect::VolumeDelta(5))
        );
        assert_eq!(
            gestures
                .action_effect(PlaybackActionKind::DecreaseVolume, 5.0, false, 1.0)
                .effect,
            Some(PlaybackEffect::VolumeDelta(-5))
        );
        let rate = gestures.action_effect(PlaybackActionKind::IncreaseRate, 5.0, false, 1.0);
        assert_eq!(rate.effect, Some(PlaybackEffect::Rate(1.25)));
        // rateDelta = change / 20.0 = 0.25.
        assert_eq!(rate.osd.map(|osd| osd.kind), Some(OsdKind::RateUp));
        assert_eq!(
            gestures
                .action_effect(PlaybackActionKind::IncreaseRate, 100.0, false, 3.9)
                .effect,
            Some(PlaybackEffect::Rate(4.0))
        );
        assert_eq!(
            gestures
                .action_effect(PlaybackActionKind::DecreaseRate, 100.0, false, 0.3)
                .effect,
            Some(PlaybackEffect::Rate(0.25))
        );
        assert_eq!(
            gestures
                .action_effect(PlaybackActionKind::PreviousTrack, 5.0, false, 1.0)
                .effect,
            Some(PlaybackEffect::PreviousTrack)
        );
        assert_eq!(
            gestures
                .action_effect(PlaybackActionKind::NextChapter, 5.0, false, 1.0)
                .effect,
            Some(PlaybackEffect::NextChapter)
        );
    }
}
