//! The animation layer: transitions driven entirely by [`crate::tokens::MotionTokens`].
//!
//! Nothing here hard-codes a duration or a curve. A widget asks for the transition it needs
//! ([`Transition::Brush`] for fills, [`Transition::Flyout`] for overlays, [`Transition::Page`] for a
//! page change, [`Transition::Item`] for a list reveal) and gets a `0.0..=1.0` progress back. When
//! motion is reduced or disabled the token durations are already zero
//! ([`MotionTokens::effective`]), so the progress jumps to its end state and no caller needs a
//! reduced-motion branch.
//!
//! The module also carries the two composable helpers widgets use: [`lerp`] for interpolating a
//! value and [`Eased`] for reading a curve from a token.

use egui::{Id, Pos2, Rect, Ui, Vec2};

use crate::theme::ThemeTokens;
use crate::tokens::{Easing, MotionTokens};

use super::style::animate_bool;

/// Which token duration a transition uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Transition {
    /// Fill, border and text colour change (`brush_ms`, 83 ms).
    Brush,
    /// Flyout, menu and tooltip enter/exit (`fast_ms`, 167 ms).
    Flyout,
    /// Standard content enter/exit (`normal_ms`, 250 ms).
    Standard,
    /// List item reveal (`item_ms`, 333 ms).
    Item,
    /// Player mode change (`mode_ms`, 240 ms).
    Mode,
    /// Player controls auto-hide (`controls_hide_ms`, 300 ms).
    ControlsHide,
    /// Page transition (`page_ms`, 500 ms).
    Page,
    /// Long ambient motion (`long_ms`, 1000 ms).
    Long,
}

impl Transition {
    /// Duration in milliseconds for a token set.
    #[must_use]
    pub const fn duration_ms(self, motion: &MotionTokens) -> u16 {
        match self {
            Self::Brush => motion.brush_ms,
            Self::Flyout => motion.fast_ms,
            Self::Standard => motion.normal_ms,
            Self::Item => motion.item_ms,
            Self::Mode => motion.mode_ms,
            Self::ControlsHide => motion.controls_hide_ms,
            Self::Page => motion.page_ms,
            Self::Long => motion.long_ms,
        }
    }

    /// The curve this transition uses.
    #[must_use]
    pub const fn easing(self, motion: &MotionTokens) -> Easing {
        match self {
            Self::Brush | Self::Flyout | Self::Item => motion.easing_enter,
            Self::Standard | Self::Page | Self::Mode => motion.easing_move,
            Self::ControlsHide => motion.easing_exit,
            Self::Long => motion.easing_linear,
        }
    }

    /// Whether this transition ends instantly under the current tokens.
    #[must_use]
    pub fn is_instant(self, motion: &MotionTokens) -> bool {
        self.duration_ms(motion) == 0
    }
}

/// Animate `target` with the duration and curve of `transition`.
pub fn progress(ui: &Ui, id: Id, target: bool, transition: Transition, tokens: &ThemeTokens) -> f32 {
    animate_bool(
        ui,
        id,
        target,
        transition.duration_ms(&tokens.motion),
        transition.easing(&tokens.motion),
    )
}

/// Animate an `f32` towards `target` over `transition`.
pub fn value(ui: &Ui, id: Id, target: f32, transition: Transition, tokens: &ThemeTokens) -> f32 {
    ui.ctx().animate_value_with_time(
        id,
        target,
        f32::from(transition.duration_ms(&tokens.motion)) / 1000.0,
    )
}

/// Linear interpolation between `from` and `to`.
#[must_use]
pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t.clamp(0.0, 1.0)
}

/// A token curve sampled at `t`, with the curve chosen from the token set.
#[must_use]
pub fn eased(easing: Easing, t: f32) -> f32 {
    easing.evaluate(t)
}

/// A transition that eases a value between two bounds.
#[derive(Clone, Copy, Debug)]
pub struct Eased {
    /// Curve to apply.
    pub easing: Easing,
    /// Start of the range.
    pub from: f32,
    /// End of the range.
    pub to: f32,
}

impl Eased {
    /// Builds a range for a transition.
    #[must_use]
    pub const fn new(easing: Easing, from: f32, to: f32) -> Self {
        Self { easing, from, to }
    }

    /// Samples the eased range at `t`.
    #[must_use]
    pub fn at(self, t: f32) -> f32 {
        lerp(self.from, self.to, self.easing.evaluate(t))
    }
}

/// A slide-in entrance: content moves `offset` logical points along `axis` and fades in.
#[derive(Clone, Copy, Debug)]
pub struct SlideIn {
    /// Distance to travel.
    pub offset: f32,
    /// `true` for a vertical slide, `false` for horizontal.
    pub vertical: bool,
}

impl SlideIn {
    /// A downward slide of `offset` points (menus, flyouts).
    #[must_use]
    pub const fn down(offset: f32) -> Self {
        Self {
            offset,
            vertical: true,
        }
    }

    /// A rightward slide of `offset` points (page transitions).
    #[must_use]
    pub const fn right(offset: f32) -> Self {
        Self {
            offset,
            vertical: false,
        }
    }

    /// The translation for a progress value.
    #[must_use]
    pub fn translate(self, progress: f32) -> egui::Vec2 {
        let remaining = 1.0 - progress.clamp(0.0, 1.0);
        if self.vertical {
            egui::Vec2::new(0.0, self.offset * remaining)
        } else {
            egui::Vec2::new(self.offset * remaining, 0.0)
        }
    }
}

/// Period of an ambient animation under reduced motion: twice the normal `long_ms`, so essential
/// progress feedback still moves but at a calmer pace.
pub const REDUCED_MOTION_AMBIENT_CYCLE_SECS: f32 = 2.0;

/// A continuous ambient animation phase in `0.0..1.0`, looping over `long_ms`.
///
/// Used by the indeterminate progress bar and ring, the visualizer background and the skeleton
/// shimmer. When animations are disabled the phase is pinned at [`AMBIENT_STILL_PHASE`], a quarter
/// of the cycle so the still frame shows the pills in motion rather than parked at their start.
/// Under reduced motion the indicator keeps animating at half speed (essential status feedback),
/// which is what distinguishes reduced motion from disabled animations.
#[must_use]
pub fn ambient_phase(ui: &Ui, tokens: &ThemeTokens) -> f32 {
    if tokens.is_static() {
        return AMBIENT_STILL_PHASE;
    }
    let cycle = if tokens.is_reduced_motion() {
        REDUCED_MOTION_AMBIENT_CYCLE_SECS
    } else {
        f32::from(tokens.motion.long_ms.max(1)) / 1000.0
    };
    let time = ui.input(|input| input.time) as f32;
    (time % cycle) / cycle
}

/// The phase painted when motion is reduced: a point in the loop where both staggered pills are
/// fully inside their track (not entering or leaving), so a still bar reads as "in progress".
pub const AMBIENT_STILL_PHASE: f32 = 0.45;

/// A looping sweep progress for an ambient animation: `sweeps` whole passes per `long_ms`
/// period, offset by `offset` cycles.
///
/// The pass count is an integer so `fract` closes seamlessly at the loop wrap; a fractional
/// speed (the old `1.35`) wrapped the fast pill at an arbitrary point in the period, and a
/// fractional `fract` on top of a clamped position left it parked at the track's leading edge
/// for part of every pass. The curve is the token ease applied inside each pass.
#[must_use]
pub fn ambient_sweep(phase: f32, sweeps: u32, offset: f32, easing: Easing) -> f32 {
    let pass = (phase * sweeps as f32 + offset).fract();
    easing.evaluate(pass)
}

/// The pill rect of an indeterminate bar for a sweep progress `t` in `0.0..=1.0`.
///
/// The pill is `pill_width` wide and travels the full track plus its own width: at `t == 0` it
/// sits just outside the trailing edge, at `t == 1` just outside the leading edge, so the loop
/// wrap moves it between two invisible positions (no jump on screen). Clipping the painter to
/// the track hides the entrance and exit; the bar must clip for this to look right.
#[must_use]
pub fn sweep_pill(track: Rect, pill_width: f32, t: f32) -> Rect {
    let pill_width = pill_width.min(track.width()).max(0.0);
    let travel = track.width() + pill_width;
    Rect::from_min_size(
        Pos2::new(
            track.left() + travel * t.clamp(0.0, 1.0) - pill_width,
            track.top(),
        ),
        Vec2::new(pill_width, track.height()),
    )
}

/// Requests a repaint while an ambient animation is running.
///
/// Reduced motion caps the cadence at ~30 Hz to keep the calmer animation from driving a full
/// 60 Hz repaint loop; disabled animations request nothing.
pub fn drive_ambient(ui: &Ui, tokens: &ThemeTokens) {
    if tokens.is_static() {
        return;
    }
    if tokens.is_reduced_motion() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(33));
    } else {
        ui.ctx().request_repaint();
    }
}

/// A staggered list reveal: item `index` starts after `stagger_ms * index`.
///
/// Capped at `max_stagger_ms` so a 10,000-row list does not fade for minutes; the cap is the
/// `normal_ms` token, i.e. one full standard transition.
#[must_use]
pub fn stagger_delay_ms(index: usize, motion: &MotionTokens) -> u16 {
    let per_item = 16u32;
    let cap = u32::from(motion.normal_ms);
    (u32::try_from(index).unwrap_or(u32::MAX) * per_item).min(cap) as u16
}

/// The reveal progress of a staggered item.
pub fn stagger_progress(ui: &Ui, id: Id, index: usize, revealed: bool, tokens: &ThemeTokens) -> f32 {
    let delay = f64::from(stagger_delay_ms(index, &tokens.motion)) / 1000.0;
    if !revealed {
        // Forget the start time so the next reveal plays the stagger again.
        ui.ctx()
            .data_mut(|d| d.remove_temp::<f64>(id.with("stagger-start")));
    } else if delay > 0.0 {
        let now = ui.input(|input| input.time);
        // `animate_bool` cannot delay, so a not-yet-due item reports 0 and the widget asks for a
        // repaint at the due time.
        let started = ui
            .ctx()
            .data_mut(|d| *d.get_temp_mut_or_insert_with(id.with("stagger-start"), || now));
        if now - started < delay {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(
                (delay - (now - started)).max(0.0),
            ));
            return 0.0;
        }
    }
    progress(ui, id.with("stagger"), revealed, Transition::Item, tokens)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::MotionPreferences;

    #[test]
    fn transitions_read_the_matching_token() {
        let motion = MotionTokens::fluent();
        assert_eq!(Transition::Brush.duration_ms(&motion), 83);
        assert_eq!(Transition::Flyout.duration_ms(&motion), 167);
        assert_eq!(Transition::Standard.duration_ms(&motion), 250);
        assert_eq!(Transition::Item.duration_ms(&motion), 333);
        assert_eq!(Transition::Mode.duration_ms(&motion), 240);
        assert_eq!(Transition::ControlsHide.duration_ms(&motion), 300);
        assert_eq!(Transition::Page.duration_ms(&motion), 500);
        assert_eq!(Transition::Long.duration_ms(&motion), 1000);
    }

    #[test]
    fn reduced_motion_makes_every_transition_instant() {
        let motion = MotionTokens::fluent().effective(MotionPreferences {
            reduce_motion: true,
            animations_enabled: true,
        });
        for transition in [
            Transition::Brush,
            Transition::Flyout,
            Transition::Standard,
            Transition::Item,
            Transition::Mode,
            Transition::ControlsHide,
            Transition::Page,
            Transition::Long,
        ] {
            assert!(transition.is_instant(&motion), "{transition:?}");
        }
    }

    #[test]
    fn lerp_and_eased_clamp() {
        assert_eq!(lerp(0.0, 10.0, 0.5), 5.0);
        assert_eq!(lerp(0.0, 10.0, -1.0), 0.0);
        assert_eq!(lerp(0.0, 10.0, 2.0), 10.0);
        assert_eq!(eased(Easing::Linear, 0.25), 0.25);
        let range = Eased::new(Easing::QuadraticEaseIn, 10.0, 20.0);
        assert_eq!(range.at(0.0), 10.0);
        assert_eq!(range.at(1.0), 20.0);
        assert!(range.at(0.5) < 15.0, "ease-in is below the midpoint");
    }

    #[test]
    fn slide_in_translates_towards_zero() {
        let slide = SlideIn::down(12.0);
        assert_eq!(slide.translate(0.0), egui::Vec2::new(0.0, 12.0));
        assert_eq!(slide.translate(1.0), egui::Vec2::ZERO);
        let right = SlideIn::right(8.0);
        assert_eq!(right.translate(0.5), egui::Vec2::new(4.0, 0.0));
    }

    #[test]
    fn stagger_delay_is_capped() {
        let motion = MotionTokens::fluent();
        assert_eq!(stagger_delay_ms(0, &motion), 0);
        assert_eq!(stagger_delay_ms(4, &motion), 64);
        assert_eq!(stagger_delay_ms(10_000, &motion), 250);
    }
}
