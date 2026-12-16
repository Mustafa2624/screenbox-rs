//! `System.TimeSpan` — a signed 100 ns tick count.
//!
//! The tick count is the persisted form (`*_ticks` SQLite columns), and the `"c"` constant format is the JSON form,
//! so both are part of the public surface rather than private detail.

use std::fmt;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};
use std::str::FromStr;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Ticks in one microsecond.
pub const TICKS_PER_MICROSECOND: i64 = 10;
/// Ticks in one millisecond.
pub const TICKS_PER_MILLISECOND: i64 = 10_000;
/// Ticks in one second.
pub const TICKS_PER_SECOND: i64 = 10_000_000;
/// Ticks in one minute.
pub const TICKS_PER_MINUTE: i64 = 600_000_000;
/// Ticks in one hour.
pub const TICKS_PER_HOUR: i64 = 36_000_000_000;
/// Ticks in one day.
pub const TICKS_PER_DAY: i64 = 864_000_000_000;

/// A signed time interval with .NET `TimeSpan` semantics: one tick is 100 ns.
///
/// `TimeSpan` is used for every duration in the domain model — media length, playback position, chapter offsets —
/// because that is what upstream stores and what libvlc reports (converted). Keeping the .NET representation means
/// no precision is lost at the persistence boundary and no rounding drift accumulates across a queue.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeSpan {
    ticks: i64,
}

impl TimeSpan {
    /// The zero interval.
    pub const ZERO: Self = Self { ticks: 0 };
    /// The smallest representable interval (`TimeSpan.MinValue`).
    pub const MIN: Self = Self { ticks: i64::MIN };
    /// The largest representable interval (`TimeSpan.MaxValue`).
    pub const MAX: Self = Self { ticks: i64::MAX };
    /// The "never expires" interval (`System.Threading.Timeout.InfiniteTimeSpan`), -1 ms.
    ///
    /// Timers treat it as "run once, never reschedule"; the OSD uses it as "keep showing until replaced".
    pub const INFINITE: Self = Self {
        ticks: -TICKS_PER_MILLISECOND,
    };

    /// Wraps a raw tick count (100 ns units).
    #[must_use]
    pub const fn from_ticks(ticks: i64) -> Self {
        Self { ticks }
    }

    /// The raw tick count (100 ns units).
    #[must_use]
    pub const fn ticks(self) -> i64 {
        self.ticks
    }

    /// Whole microseconds, truncating towards zero.
    #[must_use]
    pub const fn as_micros(self) -> i64 {
        self.ticks / TICKS_PER_MICROSECOND
    }

    /// Whole milliseconds, truncating towards zero.
    #[must_use]
    pub const fn as_millis(self) -> i64 {
        self.ticks / TICKS_PER_MILLISECOND
    }

    /// Whole seconds, truncating towards zero.
    #[must_use]
    pub const fn as_secs(self) -> i64 {
        self.ticks / TICKS_PER_SECOND
    }

    /// Whole days, truncating towards zero.
    #[must_use]
    pub const fn as_days(self) -> i64 {
        self.ticks / TICKS_PER_DAY
    }

    /// Total seconds as a float, matching `TimeSpan.TotalSeconds`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn as_secs_f64(self) -> f64 {
        self.ticks as f64 / TICKS_PER_SECOND as f64
    }

    /// Builds an interval from a microsecond count (VLC reports microseconds).
    ///
    /// Saturates at [`TimeSpan::MIN`]/[`TimeSpan::MAX`] instead of panicking; .NET throws `OverflowException`.
    #[must_use]
    pub const fn from_micros(micros: i64) -> Self {
        Self {
            ticks: micros.saturating_mul(TICKS_PER_MICROSECOND),
        }
    }

    /// Builds an interval from a millisecond count. Saturates on overflow.
    #[must_use]
    pub const fn from_millis(millis: i64) -> Self {
        Self {
            ticks: millis.saturating_mul(TICKS_PER_MILLISECOND),
        }
    }

    /// Builds an interval from a fractional millisecond count, rounding half away from zero like
    /// `TimeSpan.FromMilliseconds(double)`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    pub fn from_millis_f64(millis: f64) -> Self {
        let scaled = millis * TICKS_PER_MILLISECOND as f64;
        if scaled.is_nan() {
            return Self::ZERO;
        }
        if scaled >= i64::MAX as f64 {
            return Self::MAX;
        }
        if scaled <= i64::MIN as f64 {
            return Self::MIN;
        }
        let rounded = if scaled >= 0.0 { scaled + 0.5 } else { scaled - 0.5 };
        Self {
            ticks: rounded as i64,
        }
    }

    /// Builds an interval from a second count. Saturates on overflow.
    #[must_use]
    pub const fn from_secs(secs: i64) -> Self {
        Self {
            ticks: secs.saturating_mul(TICKS_PER_SECOND),
        }
    }

    /// Builds an interval from a minute count. Saturates on overflow.
    #[must_use]
    pub const fn from_minutes(minutes: i64) -> Self {
        Self {
            ticks: minutes.saturating_mul(TICKS_PER_MINUTE),
        }
    }

    /// Builds an interval from an hour count. Saturates on overflow.
    #[must_use]
    pub const fn from_hours(hours: i64) -> Self {
        Self {
            ticks: hours.saturating_mul(TICKS_PER_HOUR),
        }
    }

    /// Builds an interval from a day count. Saturates on overflow.
    #[must_use]
    pub const fn from_days(days: i64) -> Self {
        Self {
            ticks: days.saturating_mul(TICKS_PER_DAY),
        }
    }

    /// True when the interval is exactly zero.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.ticks == 0
    }

    /// True when this is [`Self::INFINITE`], the `Timeout.InfiniteTimeSpan` sentinel.
    #[must_use]
    pub const fn is_infinite(self) -> bool {
        self.ticks == -TICKS_PER_MILLISECOND
    }

    /// True when the interval is negative.
    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.ticks < 0
    }

    /// The absolute value; panics on `TimeSpan::MIN`, where no positive value exists.
    #[must_use]
    pub fn abs(self) -> Self {
        Self {
            ticks: self
                .ticks
                .checked_abs()
                .expect("TimeSpan::MIN has no absolute value"),
        }
    }

    /// Converts to a standard [`std::time::Duration`], or `None` when negative.
    #[must_use]
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    pub const fn to_duration(self) -> Option<std::time::Duration> {
        if self.ticks < 0 {
            return None;
        }
        let ticks = self.ticks as u64;
        let secs = ticks / TICKS_PER_SECOND as u64;
        let nanos = ((ticks % TICKS_PER_SECOND as u64) * 100) as u32;
        Some(std::time::Duration::new(secs, nanos))
    }

    /// Truncates a standard [`std::time::Duration`] to 100 ns resolution.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn from_std(duration: std::time::Duration) -> Self {
        let secs = i64::try_from(duration.as_secs()).unwrap_or(i64::MAX);
        let sub_tick_nanos = i64::from(duration.subsec_nanos() / 100);
        Self {
            ticks: secs
                .saturating_mul(TICKS_PER_SECOND)
                .saturating_add(sub_tick_nanos),
        }
    }

    /// The `"c"` constant format: `[-][d.]hh:mm:ss[.fffffff]`.
    ///
    /// This is byte-for-byte what `TimeSpan.ToString()` returns and therefore what `System.Text.Json` writes.
    #[must_use]
    pub fn to_constant_string(self) -> String {
        use std::fmt::Write as _;

        let mut out = String::with_capacity(16);
        if self.ticks < 0 {
            out.push('-');
        }
        let abs = self.ticks.unsigned_abs();
        let day = TICKS_PER_DAY.unsigned_abs();
        let hour = TICKS_PER_HOUR.unsigned_abs();
        let minute = TICKS_PER_MINUTE.unsigned_abs();
        let second = TICKS_PER_SECOND.unsigned_abs();

        let days = abs / day;
        let rest = abs % day;
        let hours = rest / hour;
        let rest = rest % hour;
        let minutes = rest / minute;
        let rest = rest % minute;
        let seconds = rest / second;
        let fraction = rest % second;

        if days > 0 {
            let _ = write!(out, "{days}.");
        }
        let _ = write!(out, "{hours:02}:{minutes:02}:{seconds:02}");
        if fraction > 0 {
            let _ = write!(out, ".{fraction:07}");
        }
        out
    }
}

impl fmt::Display for TimeSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_constant_string())
    }
}

impl fmt::Debug for TimeSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TimeSpan({} ticks, {})", self.ticks, self.to_constant_string())
    }
}

impl Add for TimeSpan {
    type Output = Self;

    /// Panics on overflow, mirroring `TimeSpan.operator+` throwing `OverflowException`.
    fn add(self, rhs: Self) -> Self {
        Self {
            ticks: self
                .ticks
                .checked_add(rhs.ticks)
                .expect("TimeSpan addition overflowed"),
        }
    }
}

impl AddAssign for TimeSpan {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}

impl Sub for TimeSpan {
    type Output = Self;

    /// Panics on overflow, mirroring `TimeSpan.operator-` throwing `OverflowException`.
    fn sub(self, rhs: Self) -> Self {
        Self {
            ticks: self
                .ticks
                .checked_sub(rhs.ticks)
                .expect("TimeSpan subtraction overflowed"),
        }
    }
}

impl SubAssign for TimeSpan {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}

impl Neg for TimeSpan {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            ticks: self.ticks.checked_neg().expect("TimeSpan::MIN cannot be negated"),
        }
    }
}

/// Error returned when a string is not a valid .NET `TimeSpan` literal.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid TimeSpan literal: {0:?}")]
pub struct ParseTimeSpanError(String);

impl FromStr for TimeSpan {
    type Err = ParseTimeSpanError;

    /// Parses the `"c"` format plus the shorter forms `TimeSpan.Parse` accepts: `"d"` (days), `"hh:mm"`,
    /// `"hh:mm:ss"`, `"d.hh:mm:ss"`, with an optional fractional last field.
    ///
    /// Parsing is intentionally more lenient than serialization: legacy playlist files were written by several app
    /// versions.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let fail = || ParseTimeSpanError(text.to_string());
        let trimmed = text.trim();
        let (negative, body) = match trimmed.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
        };
        if body.is_empty() {
            return Err(fail());
        }

        // A days component either starts the four-field form "d.…" or is the whole string "d[.frac]".
        let (days, fields): (i64, &str) = match body.split_once('.') {
            Some((head, rest)) if rest.contains(':') => {
                let days = parse_u64(head).map_err(|()| fail())?;
                let days = i64::try_from(days).map_err(|_| fail())?;
                (days, rest)
            }
            Some(_) | None => (0, body),
        };

        let mut ticks = days.checked_mul(TICKS_PER_DAY).ok_or_else(fail)?;

        if !fields.contains(':') {
            // Single field: whole days plus an optional fraction of a day.
            match fields.split_once('.') {
                Some((whole, fraction)) => {
                    let days = parse_u64(whole).map_err(|()| fail())?;
                    let days = i64::try_from(days).map_err(|_| fail())?;
                    ticks = days.checked_mul(TICKS_PER_DAY).ok_or_else(fail)?;
                    let digit_ticks = parse_fraction_digits(fraction).ok_or_else(fail)?;
                    // `digit_ticks` is the fraction in 10⁻⁷ units of a day.
                    let fraction_ticks = digit_ticks
                        .checked_mul(TICKS_PER_DAY)
                        .map(|value| value / 10_000_000)
                        .ok_or_else(fail)?;
                    ticks = ticks.checked_add(fraction_ticks).ok_or_else(fail)?;
                }
                None => {
                    if days != 0 {
                        return Err(fail());
                    }
                    let days = parse_u64(fields).map_err(|()| fail())?;
                    let days = i64::try_from(days).map_err(|_| fail())?;
                    ticks = days.checked_mul(TICKS_PER_DAY).ok_or_else(fail)?;
                }
            }
        } else {
            let parts: Vec<&str> = fields.split(':').collect();
            let scales: &[i64] = match parts.len() {
                2 => &[TICKS_PER_MINUTE, TICKS_PER_SECOND],
                3 => &[TICKS_PER_HOUR, TICKS_PER_MINUTE, TICKS_PER_SECOND],
                4 => &[TICKS_PER_DAY, TICKS_PER_HOUR, TICKS_PER_MINUTE, TICKS_PER_SECOND],
                _ => return Err(fail()),
            };
            for (index, part) in parts.iter().enumerate() {
                let is_last = index + 1 == parts.len();
                let (whole, fraction) = match part.split_once('.') {
                    Some((whole, fraction)) if is_last => (whole, Some(fraction)),
                    Some(_) => return Err(fail()),
                    None => (*part, None),
                };
                let value = parse_u64(whole).map_err(|()| fail())?;
                let value = i64::try_from(value).map_err(|_| fail())?;
                let mut part_ticks = value.checked_mul(scales[index]).ok_or_else(fail)?;
                if let Some(fraction) = fraction {
                    // Fractional digits of the last field: for the seconds field this is directly ticks.
                    let fraction_ticks = parse_fraction_digits(fraction).ok_or_else(fail)?;
                    let scale = scales[index];
                    let scaled = if scale == TICKS_PER_SECOND {
                        fraction_ticks
                    } else {
                        (u128::from(fraction_ticks.unsigned_abs()) * scale as u128 / 10_000_000) as i64
                    };
                    part_ticks = part_ticks.checked_add(scaled).ok_or_else(fail)?;
                }
                ticks = ticks.checked_add(part_ticks).ok_or_else(fail)?;
            }
        }

        if negative {
            ticks = ticks.checked_neg().ok_or_else(fail)?;
        }
        Ok(Self { ticks })
    }
}

/// Parses an unsigned decimal integer, rejecting empty or non-digit input.
fn parse_u64(text: &str) -> Result<u64, ()> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(());
    }
    text.parse().map_err(|_| ())
}

/// Interprets 1–7 fractional digits as the fraction in 10⁻⁷ units (i.e. "0.5" → 5_000_000).
fn parse_fraction_digits(fraction: &str) -> Option<i64> {
    if fraction.is_empty() || fraction.len() > 7 || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut value: i64 = fraction.parse().ok()?;
    for _ in fraction.len()..7 {
        value *= 10;
    }
    Some(value)
}

impl Serialize for TimeSpan {
    /// Writes the `"c"` constant format, exactly as `System.Text.Json` does.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_constant_string())
    }
}

struct TimeSpanVisitor;

impl Visitor<'_> for TimeSpanVisitor {
    type Value = TimeSpan;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a .NET TimeSpan string such as \"00:04:00\"")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        value.parse().map_err(de::Error::custom)
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        // .NET never writes a bare integer for TimeSpan. Accepting one is a deliberate leniency for hand-written
        // fixtures and for callers that already hold a SQLite tick column.
        Ok(TimeSpan::from_ticks(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        i64::try_from(value)
            .map(TimeSpan::from_ticks)
            .map_err(|_| de::Error::custom("TimeSpan ticks out of range"))
    }
}

impl<'de> Deserialize<'de> for TimeSpan {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(TimeSpanVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_format_matches_dotnet() {
        // Values cross-checked against `TimeSpan.ToString()` -> `"c"` / `System.Text.Json` output.
        assert_eq!(TimeSpan::ZERO.to_constant_string(), "00:00:00");
        assert_eq!(TimeSpan::from_secs(4).to_constant_string(), "00:00:04");
        assert_eq!(TimeSpan::from_minutes(4).to_constant_string(), "00:04:00");
        assert_eq!(TimeSpan::from_hours(2).to_constant_string(), "02:00:00");
        assert_eq!(
            TimeSpan::from_millis(1_500).to_constant_string(),
            "00:00:01.5000000"
        );
        assert_eq!(TimeSpan::from_ticks(1).to_constant_string(), "00:00:00.0000001");
        assert_eq!(TimeSpan::from_days(1).to_constant_string(), "1.00:00:00");
        assert_eq!(
            TimeSpan::from_ticks(TICKS_PER_DAY + TICKS_PER_HOUR).to_constant_string(),
            "1.01:00:00"
        );
        assert_eq!(TimeSpan::from_secs(-90).to_constant_string(), "-00:01:30");
        assert_eq!(TimeSpan::from_ticks(-1).to_constant_string(), "-00:00:00.0000001");
    }

    #[test]
    fn round_trips_every_documented_form() {
        for text in [
            "00:00:00",
            "00:00:04",
            "00:04:00",
            "1.00:00:00",
            "1.12:34:56",
            "00:00:01.5000000",
            "00:00:00.0000001",
            "-00:01:30",
            "-1.00:00:00",
            "10675199.02:48:05.4775807",
        ] {
            let parsed: TimeSpan = text.parse().expect(text);
            assert_eq!(parsed.to_constant_string(), text, "round trip of {text}");
        }
    }

    #[test]
    fn parses_the_short_forms_dotnet_accepts() {
        assert_eq!("4".parse::<TimeSpan>().unwrap(), TimeSpan::from_days(4));
        assert_eq!("0.5".parse::<TimeSpan>().unwrap(), TimeSpan::from_hours(12));
        assert_eq!("01:02".parse::<TimeSpan>().unwrap(), TimeSpan::from_secs(62));
        assert_eq!(
            "01:02:03".parse::<TimeSpan>().unwrap(),
            TimeSpan::from_secs(3_723)
        );
        assert_eq!(
            "1.02:03:04".parse::<TimeSpan>().unwrap(),
            TimeSpan::from_ticks(TICKS_PER_DAY + 7_384 * TICKS_PER_SECOND)
        );
        assert_eq!(
            "00:00:04.5".parse::<TimeSpan>().unwrap(),
            TimeSpan::from_millis(4_500)
        );
    }

    #[test]
    fn rejects_malformed_literals() {
        for text in [
            "",
            "-",
            "::",
            "aa:bb",
            "00:00:00.12345678",
            "1.2.3",
            "00:00:00.",
            "00:00:00:00:00",
            "00:60:61x",
        ] {
            assert!(text.parse::<TimeSpan>().is_err(), "{text:?} should not parse");
        }
    }

    #[test]
    fn json_uses_the_constant_format() {
        assert_eq!(
            serde_json::to_string(&TimeSpan::from_minutes(4)).unwrap(),
            "\"00:04:00\""
        );
        assert_eq!(
            serde_json::from_str::<TimeSpan>("\"00:00:01.5000000\"").unwrap(),
            TimeSpan::from_millis(1_500)
        );
        // Integer ticks are accepted as a convenience but never produced.
        assert_eq!(
            serde_json::from_str::<TimeSpan>("10000000").unwrap(),
            TimeSpan::from_secs(1)
        );
    }

    #[test]
    fn unit_conversions_are_exact() {
        assert_eq!(TimeSpan::from_micros(1_000_000), TimeSpan::from_secs(1));
        assert_eq!(TimeSpan::from_secs(1).as_micros(), 1_000_000);
        assert_eq!(TimeSpan::from_millis(1_500).as_millis(), 1_500);
        assert_eq!(TimeSpan::from_millis(1_500).as_secs(), 1);
        assert_eq!(
            TimeSpan::from_secs(3).to_duration(),
            Some(std::time::Duration::from_secs(3))
        );
        assert_eq!(TimeSpan::from_ticks(-1).to_duration(), None);
        assert_eq!(
            TimeSpan::from_std(std::time::Duration::from_millis(1_500)),
            TimeSpan::from_millis(1_500)
        );
    }

    #[test]
    fn from_millis_f64_rounds_like_dotnet() {
        assert_eq!(TimeSpan::from_millis_f64(0.5), TimeSpan::from_ticks(5_000));
        assert_eq!(TimeSpan::from_millis_f64(-0.5), TimeSpan::from_ticks(-5_000));
        // 1.00005 ms is 10,000.5 ticks; .NET adds 0.5 and truncates, so it rounds up to 10,001 ticks.
        assert_eq!(TimeSpan::from_millis_f64(1.000_05), TimeSpan::from_ticks(10_001));
    }

    #[test]
    fn arithmetic_matches_the_operator_semantics() {
        assert_eq!(
            TimeSpan::from_secs(1) + TimeSpan::from_secs(2),
            TimeSpan::from_secs(3)
        );
        assert_eq!(
            TimeSpan::from_secs(1) - TimeSpan::from_secs(2),
            TimeSpan::from_secs(-1)
        );
        assert_eq!(-TimeSpan::from_secs(2), TimeSpan::from_secs(-2));
        assert_eq!(TimeSpan::from_days(1).as_days(), 1);
    }
}
