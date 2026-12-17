//! Human-readable duration strings (`Screenbox.Core/Common/Humanizer.cs`).
//!
//! Upstream lives in `Common/` rather than `Helpers/` but belongs with the other pure helpers here. Two call sites
//! use it: the now-playing OSD (`"1:23 / 4:56"`, `MessengerExtensions`) and the playback status text
//! (`PlayerElementViewModel`). Both want the compact `m:ss` / `h:mm:ss` form rather than a localized
//! "5 minutes 3 seconds", which is why this is a formatter and not an `screenbox-i18n` plural string.
//!
//! # Deviation: the sign is emitted once
//!
//! Upstream writes
//!
//! ```csharp
//! long hours = Math.Abs((long)duration.TotalHours);
//! return (duration < TimeSpan.Zero ? "-" : "") +
//!        (hours != 0 ? $"{hours}:{duration:mm}:{duration:ss}" : duration.ToString(@"%m\:ss"));
//! ```
//!
//! `TimeSpan.ToString` with a custom format already prepends `-` for a negative value, so a negative duration comes
//! out as `"--1:30"`. A negative duration only reaches this formatter from corrupt container metadata, and the
//! doubled sign is plainly a bug, so the port emits the sign once and formats the magnitude. Positive durations —
//! the only ones the UI shows — are byte-for-byte identical.

use std::fmt::Write as _;

use crate::time::{TICKS_PER_HOUR, TICKS_PER_MINUTE, TICKS_PER_SECOND, TimeSpan};

/// Formats a duration as `m:ss`, or `h:mm:ss` from one hour up (`Humanizer.ToDuration`).
///
/// Minutes are not padded in the `m:ss` form (`"5:03"`) and are padded in the `h:mm:ss` form (`"1:02:03"`),
/// exactly like the .NET `%m` / `mm` format specifiers upstream uses. Sub-second ticks are truncated.
#[must_use]
pub fn to_duration(duration: TimeSpan) -> String {
    let ticks = duration.ticks().unsigned_abs();
    let hour = TICKS_PER_HOUR.unsigned_abs();
    let minute = TICKS_PER_MINUTE.unsigned_abs();
    let second = TICKS_PER_SECOND.unsigned_abs();

    let hours = ticks / hour;
    let minutes = (ticks % hour) / minute;
    let seconds = (ticks % minute) / second;

    let mut out = String::with_capacity(12);
    if duration.is_negative() {
        out.push('-');
    }
    if hours != 0 {
        let _ = write!(out, "{hours}:{minutes:02}:{seconds:02}");
    } else {
        let _ = write!(out, "{minutes}:{seconds:02}");
    }
    out
}

/// Formats a millisecond count as a duration (`Humanizer.ToDuration(double)`).
///
/// `TimeSpan.FromMilliseconds` rounds half away from zero, which [`TimeSpan::from_millis_f64`] reproduces.
#[must_use]
pub fn to_duration_millis(millis: f64) -> String {
    to_duration(TimeSpan::from_millis_f64(millis))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_is_zero_minutes_and_zero_seconds() {
        assert_eq!(to_duration(TimeSpan::ZERO), "0:00");
    }

    #[test]
    fn under_an_hour_omits_the_hour_and_does_not_pad_minutes() {
        assert_eq!(to_duration(TimeSpan::from_secs(303)), "5:03");
        assert_eq!(to_duration(TimeSpan::from_secs(59)), "0:59");
        assert_eq!(to_duration(TimeSpan::from_secs(9 * 60 + 5)), "9:05");
        assert_eq!(to_duration(TimeSpan::from_secs(59 * 60 + 59)), "59:59");
    }

    #[test]
    fn from_one_hour_pads_minutes_and_seconds() {
        assert_eq!(to_duration(TimeSpan::from_secs(3723)), "1:02:03");
        assert_eq!(to_duration(TimeSpan::from_secs(3600)), "1:00:00");
        assert_eq!(
            to_duration(TimeSpan::from_secs(10 * 3600 + 45 * 60 + 30)),
            "10:45:30"
        );
    }

    #[test]
    fn sub_second_ticks_are_truncated() {
        assert_eq!(
            to_duration(TimeSpan::from_secs(90) + TimeSpan::from_ticks(9_999_999)),
            "1:30"
        );
    }

    #[test]
    fn negative_durations_carry_one_leading_sign() {
        assert_eq!(to_duration(-TimeSpan::from_secs(90)), "-1:30");
        assert_eq!(to_duration(-TimeSpan::from_secs(3723)), "-1:02:03");
    }

    #[test]
    fn extreme_values_do_not_overflow() {
        assert_eq!(to_duration(TimeSpan::MAX), "256204778:48:05");
        assert_eq!(to_duration(TimeSpan::MIN), "-256204778:48:05");
    }

    #[test]
    fn millisecond_overload_rounds_like_time_span_from_milliseconds() {
        assert_eq!(to_duration_millis(303_000.0), "5:03");
        assert_eq!(to_duration_millis(90_499.0), "1:30");
        assert_eq!(to_duration_millis(-90_000.0), "-1:30");
    }
}
