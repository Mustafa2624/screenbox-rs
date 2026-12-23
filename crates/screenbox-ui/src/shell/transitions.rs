//! Shell motion tokens: the upstream `MainPage.xaml` visual-state transitions and the implicit
//! navigation-view animations, in one place so reduced motion zeroes them all.
//!
//! Upstream `MainPage.xaml:316-456`: `Compact` ↔ `Expanded` slides the title bar by ±24 px and the
//! player frame by -272 px (= 320 - 48) while the nav item labels fade in over
//! `NavItemTextShowDuration` (0.2 s); `Compact` ↔ `CompactPaneOverlay` slides the title bar ±24 px.
//! `NavigationViewEx.cs:74-88,524-570` similarly animates the pane width.

use crate::tokens::MotionPreferences;

/// Title-bar slide offset for `Compact` ↔ `Expanded` (difference of the 72 and 48 margins).
pub const TITLEBAR_SLIDE_EXPANDED_DELTA: f32 = -24.0;
/// Title-bar slide offset in the reverse direction.
pub const TITLEBAR_SLIDE_COMPACT_DELTA: f32 = 24.0;
/// Player-frame slide offset for `Compact` ↔ `Expanded` (48 - 320 = -272).
pub const PLAYER_FRAME_SLIDE_DELTA: f32 = -272.0;
/// Nav-item label fade-in time (upstream `NavItemTextShowDuration` 0.2 s).
pub const NAV_LABEL_FADE_MS: f32 = 200.0;
/// Compact pane overlay slide offset (the pane slides in from the left over the content).
pub const PANE_OVERLAY_SLIDE_DISTANCE: f32 = 48.0;

/// How much of the shell transition is in effect given the motion preferences: 1.0 normally,
/// 0.0 under reduced motion (upstream's implicit hide animations are removed with reduced motion).
#[must_use]
pub const fn transition_scale(motion: MotionPreferences) -> f32 {
    if motion.reduce_motion || !motion.animations_enabled {
        0.0
    } else {
        1.0
    }
}

/// The title-bar horizontal offset while transitioning from `from` to `to` at progress `t` (0..=1).
#[must_use]
pub fn titlebar_slide(from: &str, to: &str, t: f32, motion: MotionPreferences) -> f32 {
    if transition_scale(motion) == 0.0 {
        return 0.0;
    }
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 1.0 };
    match (from, to) {
        ("Compact", "Expanded") | ("Compact", "CompactPaneOverlay") => {
            TITLEBAR_SLIDE_COMPACT_DELTA * (1.0 - t)
        }
        ("Expanded", "Compact") | ("CompactPaneOverlay", "Compact") => {
            TITLEBAR_SLIDE_EXPANDED_DELTA * (1.0 - t)
        }
        _ => 0.0,
    }
}

/// The player-frame horizontal offset while transitioning from `from` to `to` at `t` (0..=1).
#[must_use]
pub fn player_slide(from: &str, to: &str, t: f32, motion: MotionPreferences) -> f32 {
    if transition_scale(motion) == 0.0 {
        return 0.0;
    }
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 1.0 };
    match (from, to) {
        ("Compact", "Expanded") => PLAYER_FRAME_SLIDE_DELTA * (1.0 - t),
        ("Expanded", "Compact") => -PLAYER_FRAME_SLIDE_DELTA * (1.0 - t),
        _ => 0.0,
    }
}

/// Label opacity for the nav items at progress `t`: 0 → 1 over 200 ms in the expanded direction,
/// 1 → 0 in the compact direction, and constant when reduced motion removes the animation.
#[must_use]
pub fn nav_label_opacity(expanding: bool, t: f32, motion: MotionPreferences) -> f32 {
    if transition_scale(motion) == 0.0 {
        return if expanding { 1.0 } else { 0.0 };
    }
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 1.0 };
    if expanding { t } else { 1.0 - t }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NORMAL: MotionPreferences = MotionPreferences::DEFAULT;
    const REDUCED: MotionPreferences = MotionPreferences {
        reduce_motion: true,
        animations_enabled: true,
    };
    const DISABLED: MotionPreferences = MotionPreferences {
        reduce_motion: false,
        animations_enabled: false,
    };

    #[test]
    fn expanded_transition_offsets_match_main_page_xaml() {
        assert_eq!(titlebar_slide("Compact", "Expanded", 0.0, NORMAL), 24.0);
        assert_eq!(titlebar_slide("Compact", "Expanded", 1.0, NORMAL), 0.0);
        assert_eq!(titlebar_slide("Compact", "Expanded", 0.5, NORMAL), 12.0);
        assert_eq!(player_slide("Compact", "Expanded", 0.0, NORMAL), -272.0);
        assert_eq!(nav_label_opacity(true, 0.0, NORMAL), 0.0);
        assert_eq!(nav_label_opacity(true, 0.5, NORMAL), 0.5);
        assert_eq!(nav_label_opacity(true, 1.0, NORMAL), 1.0);
        assert_eq!(titlebar_slide("Compact", "CompactPaneOverlay", 0.0, NORMAL), 24.0);
    }

    #[test]
    fn reduced_motion_zeroes_transitions() {
        assert_eq!(titlebar_slide("Compact", "Expanded", 0.0, REDUCED), 0.0);
        assert_eq!(player_slide("Compact", "Expanded", 0.0, REDUCED), 0.0);
        assert_eq!(nav_label_opacity(true, 0.0, REDUCED), 1.0);
        assert_eq!(nav_label_opacity(false, 1.0, REDUCED), 0.0);
        assert_eq!(transition_scale(DISABLED), 0.0);
        assert_eq!(transition_scale(NORMAL), 1.0);
    }

    #[test]
    fn reverse_overlay_unknown_and_out_of_range_pairs() {
        assert_eq!(titlebar_slide("Expanded", "Compact", 0.0, NORMAL), -24.0);
        assert_eq!(
            titlebar_slide("CompactPaneOverlay", "Compact", 0.0, NORMAL),
            -24.0
        );
        assert_eq!(titlebar_slide("Compact", "Expanded", 2.0, NORMAL), 0.0);
        assert_eq!(titlebar_slide("Compact", "Expanded", -1.0, NORMAL), 24.0);
        assert_eq!(titlebar_slide("Expanded", "Minimal", 0.0, NORMAL), 0.0);
        assert_eq!(titlebar_slide("expanded", "Compact", 0.0, NORMAL), 0.0);
        assert_eq!(titlebar_slide("Compact", "Expanded", f32::NAN, NORMAL), 0.0);
        assert_eq!(player_slide("Expanded", "Compact", 0.0, NORMAL), 272.0);
        assert_eq!(player_slide("Compact", "Minimal", 0.0, NORMAL), 0.0);
        assert_eq!(player_slide("Compact", "Expanded", f32::NAN, NORMAL), 0.0);
        assert_eq!(nav_label_opacity(false, 0.5, NORMAL), 0.5);
        assert_eq!(nav_label_opacity(false, 0.0, NORMAL), 1.0);
        assert_eq!(nav_label_opacity(true, f32::NAN, NORMAL), 1.0);
        // Reduced motion zeroes every reverse/overlay direction as well.
        assert_eq!(titlebar_slide("Expanded", "Compact", 0.0, REDUCED), 0.0);
        assert_eq!(titlebar_slide("CompactPaneOverlay", "Compact", 0.0, REDUCED), 0.0);
        assert_eq!(player_slide("Expanded", "Compact", 0.0, REDUCED), 0.0);
        assert_eq!(nav_label_opacity(false, 1.0, REDUCED), 0.0);
    }
}
