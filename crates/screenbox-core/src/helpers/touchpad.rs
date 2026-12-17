//! Precision-touchpad wheel detection (`Screenbox.Core/Helpers/TouchpadHelper.cs`).
//!
//! A mouse wheel scrolls in discrete notches and reports a multiple of [`WHEEL_DELTA`] (120). A precision touchpad
//! reports fine-grained deltas instead — `|delta| < 120` or a value that is not a multiple of 120 — and the player
//! uses that difference to give touchpad scrolling a finer step than wheel scrolling.
//!
//! The heuristic cannot be decided per event: during a fast flick a touchpad emits values that *are* exact
//! multiples of 120. So the helper remembers when the last granular delta arrived and treats a wheel-like delta as
//! touchpad input when it lands within [`GESTURE_TIMEOUT_MS`] of one. That state is per-thread upstream
//! (`[ThreadStatic]`) and per-thread here, because the pointer events for one window arrive on one thread.
//!
//! # Deviation: injectable clock
//!
//! Upstream reads `Environment.TickCount64` directly, which makes the timeout untestable without sleeping. The port
//! keeps [`is_touchpad_delta`] as the production entry point but routes it through [`is_touchpad_delta_at`], which
//! takes the current millisecond reading. Tests drive the timeout deterministically.
//!
//! The remembered timestamp is an `Option` rather than `0`: upstream's `now - 0 < 300` is true during the first
//! 300 ms of process uptime, which would misclassify a wheel notch as touchpad input at startup.

use std::cell::Cell;
use std::time::Instant;

/// One wheel notch (`WheelDelta`).
pub const WHEEL_DELTA: i32 = 120;

/// How long after a granular delta a wheel-like delta still counts as touchpad input (`GestureTimeoutMs`).
pub const GESTURE_TIMEOUT_MS: i64 = 300;

thread_local! {
    static LAST_GRANULAR: Cell<Option<u64>> = const { Cell::new(None) };
    static EPOCH: Instant = Instant::now();
}

/// Whether a wheel delta came from a precision touchpad (`TouchpadHelper.IsTouchpadDelta`).
#[must_use]
pub fn is_touchpad_delta(delta: i32) -> bool {
    is_touchpad_delta_at(delta, elapsed_millis())
}

/// Whether a fractional wheel delta came from a precision touchpad (`IsTouchpadDelta(double)`).
///
/// Rounds half to even, like .NET's `Math.Round`.
#[must_use]
pub fn is_touchpad_delta_f64(delta: f64) -> bool {
    is_touchpad_delta(delta.round_ties_even() as i32)
}

/// [`is_touchpad_delta`] with an explicit clock reading, in milliseconds.
///
/// The clock must be monotonic. Any increasing source works; [`is_touchpad_delta`] uses milliseconds since the
/// first call on this thread.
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
        let within_gesture = last
            .get()
            .is_some_and(|previous| now_millis.saturating_sub(previous) < GESTURE_TIMEOUT_MS as u64);
        if within_gesture {
            last.set(Some(now_millis));
        }
        within_gesture
    })
}

/// Forgets the current gesture (`TouchpadHelper.Reset`), so the next wheel notch is classified on its own.
pub fn reset() {
    LAST_GRANULAR.with(|last| last.set(None));
}

fn elapsed_millis() -> u64 {
    let epoch = EPOCH.with(|epoch| *epoch);
    u64::try_from(epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serialises the tests, which share the thread-local gesture state.
    fn reset_state() {
        reset();
    }

    #[test]
    fn zero_is_never_touchpad() {
        reset_state();
        assert!(!is_touchpad_delta_at(0, 10_000));
    }

    #[test]
    fn standard_wheel_notches_are_not_touchpad() {
        for delta in [120, -120, 240, -240, 360, -360] {
            reset_state();
            assert!(
                !is_touchpad_delta_at(delta, 10_000),
                "delta {delta} should be a mouse wheel"
            );
        }
    }

    #[test]
    fn fine_grained_deltas_are_touchpad() {
        for delta in [1, -1, 15, -25, 60, -119, 121, -125] {
            reset_state();
            assert!(
                is_touchpad_delta_at(delta, 10_000),
                "delta {delta} should be a touchpad"
            );
        }
    }

    #[test]
    fn a_wheel_multiple_inside_a_gesture_is_still_touchpad() {
        reset_state();
        assert!(is_touchpad_delta_at(15, 10_000));
        assert!(is_touchpad_delta_at(120, 10_050));
        assert!(is_touchpad_delta_at(80, 10_100));
    }

    #[test]
    fn the_gesture_expires_after_the_timeout() {
        reset_state();
        assert!(is_touchpad_delta_at(15, 10_000));
        assert!(is_touchpad_delta_at(120, 10_299));
        // The second granular-free delta refreshed the timestamp, so 300 ms later is now outside the window.
        assert!(!is_touchpad_delta_at(240, 10_600));
    }

    #[test]
    fn a_wheel_notch_after_reset_is_not_touchpad() {
        reset_state();
        assert!(is_touchpad_delta_at(15, 10_000));
        reset_state();
        assert!(!is_touchpad_delta_at(120, 10_050));
    }

    #[test]
    fn the_fractional_overload_rounds_half_to_even() {
        reset_state();
        assert!(!is_touchpad_delta_f64(120.0));
        assert!(!is_touchpad_delta_f64(-120.0));
        assert!(is_touchpad_delta_f64(15.4));
        assert!(is_touchpad_delta_f64(-22.8));
        // 119.5 rounds to 120 (ties to even), a wheel notch; 120.5 also rounds to 120.
        reset_state();
        assert!(!is_touchpad_delta_f64(119.5));
        reset_state();
        assert!(!is_touchpad_delta_f64(120.5));
    }

    #[test]
    fn the_production_entry_point_uses_a_monotonic_clock() {
        reset_state();
        assert!(is_touchpad_delta(15));
        assert!(is_touchpad_delta(120));
        reset_state();
        assert!(!is_touchpad_delta(120));
    }
}
