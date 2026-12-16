//! `System.DateTimeOffset` — an instant plus the offset it was observed in.
//!
//! Only UTC arithmetic is modelled. Upstream stores `UtcTicks` (or `UtcDateTime.Ticks`, which is the same number)
//! in SQLite and compares `DateTimeOffset` values by instant; the offset exists so a value written by another
//! process keeps the offset it was written with. Local-time formatting belongs to the UI layer.

use std::fmt;
use std::str::FromStr;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::span::{TICKS_PER_DAY, TICKS_PER_MINUTE, TICKS_PER_SECOND};

/// Ticks from `0001-01-01T00:00:00Z` to the Unix epoch (`1970-01-01T00:00:00Z`).
pub const UNIX_EPOCH_TICKS: i64 = 621_355_968_000_000_000;
/// Largest valid UTC tick count: `9999-12-31T23:59:59.9999999Z`.
pub const MAX_UTC_TICKS: i64 = 3_155_378_975_999_999_999;
/// Largest offset magnitude `DateTimeOffset` allows, in minutes: ±14 h.
pub const MIN_OFFSET_MINUTES: i16 = 14 * 60;

/// An instant with a UTC offset, with `DateTimeOffset` equality semantics.
///
/// Two values that denote the same instant are equal even when their offsets differ — this is what
/// `DateTimeOffset.Equals` does, and it matters when a value read from SQLite (`+00:00`) is compared to one parsed
/// from a playlist written in another time zone.
#[derive(Clone, Copy)]
pub struct DateTimeOffset {
    /// Ticks of the UTC instant since `0001-01-01T00:00:00Z`.
    utc_ticks: i64,
    /// Offset from UTC in minutes, in `-840..=840`, in multiples of one minute.
    offset_minutes: i16,
}

/// A value that is not a valid `DateTimeOffset` (out of range, or not an ISO 8601 instant).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DateTimeError {
    /// The tick count, offset or calendar field is outside the representable range.
    #[error("date/time out of range: {0}")]
    OutOfRange(String),
    /// The text is not an ISO 8601 date/time.
    #[error("invalid ISO 8601 date/time: {0:?}")]
    Invalid(String),
}

impl DateTimeOffset {
    /// `DateTimeOffset.MinValue` (also `default(DateTimeOffset)`): `0001-01-01T00:00:00+00:00`.
    pub const MIN: Self = Self {
        utc_ticks: 0,
        offset_minutes: 0,
    };
    /// `DateTimeOffset.MaxValue`: `9999-12-31T23:59:59.9999999+00:00`.
    pub const MAX: Self = Self {
        utc_ticks: MAX_UTC_TICKS,
        offset_minutes: 0,
    };
    /// The Unix epoch, `1970-01-01T00:00:00+00:00`.
    pub const UNIX_EPOCH: Self = Self {
        utc_ticks: UNIX_EPOCH_TICKS,
        offset_minutes: 0,
    };

    /// Builds a value from UTC ticks (since `0001-01-01T00:00:00Z`) and an offset in minutes.
    ///
    /// The offset must be a multiple of one minute within ±14 h; ticks must be in
    /// `0..=MAX_UTC_TICKS`.
    pub fn from_utc_ticks(utc_ticks: i64, offset_minutes: i16) -> Result<Self, DateTimeError> {
        if !(0..=MAX_UTC_TICKS).contains(&utc_ticks) {
            return Err(DateTimeError::OutOfRange(format!("utc ticks {utc_ticks}")));
        }
        if !(-MIN_OFFSET_MINUTES..=MIN_OFFSET_MINUTES).contains(&offset_minutes) {
            return Err(DateTimeError::OutOfRange(format!(
                "offset minutes {offset_minutes}"
            )));
        }
        // The clock reading (utc + offset) must also stay inside years 1..=9999.
        let local = utc_ticks.saturating_add(i64::from(offset_minutes).saturating_mul(TICKS_PER_MINUTE));
        if !(0..=MAX_UTC_TICKS).contains(&local) {
            return Err(DateTimeError::OutOfRange(format!("local ticks {local}")));
        }
        Ok(Self {
            utc_ticks,
            offset_minutes,
        })
    }

    /// Builds a UTC value from a tick count, as `new DateTimeOffset(ticks, TimeSpan.Zero)` does on database reads.
    pub fn from_utc(utc_ticks: i64) -> Result<Self, DateTimeError> {
        Self::from_utc_ticks(utc_ticks, 0)
    }

    /// Builds a value from a calendar date and clock time in UTC.
    #[allow(clippy::too_many_arguments)]
    pub fn from_ymd_hms(
        year: i32,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
        ticks: u32,
    ) -> Result<Self, DateTimeError> {
        let days = days_from_civil(year, month, day)
            .ok_or_else(|| DateTimeError::OutOfRange(format!("{year:04}-{month:02}-{day:02}")))?;
        if hour > 23 || minute > 59 || second > 59 || ticks > 9_999_999 {
            return Err(DateTimeError::OutOfRange(format!(
                "{hour:02}:{minute:02}:{second:02}.{ticks:07}"
            )));
        }
        let utc_ticks = days
            .checked_mul(TICKS_PER_DAY)
            .and_then(|value| value.checked_add(i64::from(hour) * 3_600 * TICKS_PER_SECOND))
            .and_then(|value| value.checked_add(i64::from(minute) * 60 * TICKS_PER_SECOND))
            .and_then(|value| value.checked_add(i64::from(second) * TICKS_PER_SECOND))
            .and_then(|value| value.checked_add(i64::from(ticks)))
            .ok_or_else(|| DateTimeError::OutOfRange("calendar overflow".to_string()))?;
        Self::from_utc(utc_ticks)
    }

    /// The UTC tick count (`UtcTicks`), the value the SQLite schema stores.
    #[must_use]
    pub const fn utc_ticks(self) -> i64 {
        self.utc_ticks
    }

    /// The clock-reading tick count (`Ticks`): UTC ticks plus the offset. Not the persisted value.
    #[must_use]
    pub const fn ticks(self) -> i64 {
        self.utc_ticks + self.offset_minutes as i64 * TICKS_PER_MINUTE
    }

    /// The offset from UTC in minutes.
    #[must_use]
    pub const fn offset_minutes(self) -> i16 {
        self.offset_minutes
    }

    /// Seconds since the Unix epoch, flooring towards the past like `DateTimeOffset.ToUnixTimeSeconds`
    /// (a time 0.5 s before the epoch is `-1`, not `0`).
    #[must_use]
    pub const fn to_unix_seconds(self) -> i64 {
        (self.utc_ticks - UNIX_EPOCH_TICKS).div_euclid(TICKS_PER_SECOND)
    }

    /// Builds a UTC value from seconds since the Unix epoch.
    pub fn from_unix_seconds(seconds: i64) -> Result<Self, DateTimeError> {
        let ticks = seconds
            .checked_mul(TICKS_PER_SECOND)
            .and_then(|value| value.checked_add(UNIX_EPOCH_TICKS))
            .ok_or_else(|| DateTimeError::OutOfRange(format!("unix seconds {seconds}")))?;
        Self::from_utc(ticks)
    }

    /// The current instant in UTC (the port does not track the local offset; see module docs).
    #[must_use]
    pub fn now() -> Self {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let ticks = i64::try_from(since_epoch.as_nanos() / 100)
            .ok()
            .and_then(|value| value.checked_add(UNIX_EPOCH_TICKS))
            .unwrap_or(MAX_UTC_TICKS);
        Self {
            utc_ticks: ticks.clamp(0, MAX_UTC_TICKS),
            offset_minutes: 0,
        }
    }

    /// Returns this instant expressed with another offset (the clock reading changes, the instant does not).
    pub fn with_offset_minutes(self, offset_minutes: i16) -> Result<Self, DateTimeError> {
        Self::from_utc_ticks(self.utc_ticks, offset_minutes)
    }

    /// Splits the clock reading into `(year, month, day, hour, minute, second, ticks_of_second)`.
    #[must_use]
    pub fn to_parts(self) -> (i32, u32, u32, u32, u32, u32, u32) {
        let local = self.ticks();
        let days = local / TICKS_PER_DAY;
        let time = local % TICKS_PER_DAY;
        let (year, month, day) = civil_from_days(days);
        let hour = (time / (3_600 * TICKS_PER_SECOND)) as u32;
        let minute = (time % (3_600 * TICKS_PER_SECOND) / (60 * TICKS_PER_SECOND)) as u32;
        let second = (time % (60 * TICKS_PER_SECOND) / TICKS_PER_SECOND) as u32;
        let ticks = (time % TICKS_PER_SECOND) as u32;
        (year, month, day, hour, minute, second, ticks)
    }

    /// Formats the value the way `System.Text.Json` does for `DateTimeOffset`:
    /// `yyyy-MM-ddTHH:mm:ss[.FFFFFFF](+|-)HH:mm`, with trailing fractional zeroes removed and `+00:00` for UTC.
    #[must_use]
    pub fn to_iso8601(self) -> String {
        use std::fmt::Write as _;

        let (year, month, day, hour, minute, second, ticks) = self.to_parts();
        let mut out = String::with_capacity(33);
        let _ = write!(
            out,
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"
        );
        if ticks != 0 {
            let mut fraction = format!("{ticks:07}");
            while fraction.ends_with('0') {
                fraction.pop();
            }
            out.push('.');
            out.push_str(&fraction);
        }
        let offset = i32::from(self.offset_minutes);
        let sign = if offset < 0 { '-' } else { '+' };
        let abs = offset.unsigned_abs();
        let _ = write!(out, "{sign}{:02}:{:02}", abs / 60, abs % 60);
        out
    }
}

impl Default for DateTimeOffset {
    fn default() -> Self {
        Self::MIN
    }
}

impl PartialEq for DateTimeOffset {
    fn eq(&self, other: &Self) -> bool {
        self.utc_ticks == other.utc_ticks
    }
}

impl Eq for DateTimeOffset {}

impl PartialOrd for DateTimeOffset {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for DateTimeOffset {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.utc_ticks.cmp(&other.utc_ticks)
    }
}

impl std::hash::Hash for DateTimeOffset {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.utc_ticks.hash(state);
    }
}

impl fmt::Display for DateTimeOffset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_iso8601())
    }
}

impl fmt::Debug for DateTimeOffset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DateTimeOffset({})", self.to_iso8601())
    }
}

/// Days between `0001-01-01` (day 0) and a proleptic Gregorian date, or `None` for an invalid date.
fn days_from_civil(year: i32, month: u32, day: u32) -> Option<i64> {
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let month_days = [
        31,
        if is_leap(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if day > month_days[(month - 1) as usize] {
        return None;
    }
    // Shift the year so March is month 0; days from the civil epoch (0001-03-01 is -306 days from 0001-01-01).
    let y = i64::from(if month <= 2 { year - 1 } else { year });
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let m = i64::from(if month > 2 { month - 3 } else { month + 9 }); // March = 0
    let doy = (153 * m + 2) / 5 + i64::from(day) - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    let days_from_civil_epoch = era * 146_097 + doe - 719_468;
    // Hinnant's epoch is 1970-01-01; 0001-01-01 is 719_162 days earlier.
    Some(days_from_civil_epoch + 719_162)
}

/// Inverse of [`days_from_civil`]; day 0 is `0001-01-01`.
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    // Hinnant's algorithm counts days from 1970-01-01 and uses `z = days + 719_468` internally. This function counts
    // from 0001-01-01, which is 719_162 days earlier, so the shift is `719_468 - 719_162 = 306`.
    let z = days + 306;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11], March = 0
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

impl FromStr for DateTimeOffset {
    type Err = DateTimeError;

    /// Parses an ISO 8601 instant: `YYYY-MM-DD[T ]HH:MM[:SS[.fffffff]](Z|±HH:MM|±HHMM)`.
    ///
    /// A value without an offset is rejected rather than assumed to be local or UTC; .NET's default
    /// `DateTimeOffset.Parse` would use the machine's time zone, which the port deliberately does not model.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || DateTimeError::Invalid(text.to_string());
        let trimmed = text.trim();
        let (date_part, time_part) = trimmed.split_once(['T', 't', ' ']).ok_or_else(invalid)?;

        let mut date_fields = date_part.split('-');
        let year: i32 = date_fields
            .next()
            .ok_or_else(invalid)?
            .parse()
            .map_err(|_| invalid())?;
        let month: u32 = date_fields
            .next()
            .ok_or_else(invalid)?
            .parse()
            .map_err(|_| invalid())?;
        let day: u32 = date_fields
            .next()
            .ok_or_else(invalid)?
            .parse()
            .map_err(|_| invalid())?;
        if date_fields.next().is_some() {
            return Err(invalid());
        }

        // Split the offset from the time: find the last '+'/'-' after the hours, or a trailing 'Z'.
        let (clock, offset_minutes) = if let Some(stripped) = time_part.strip_suffix(['Z', 'z']) {
            (stripped, 0_i16)
        } else if let Some(index) = time_part.rfind(['+', '-']) {
            let (clock, offset) = time_part.split_at(index);
            (clock, parse_offset(offset).ok_or_else(invalid)?)
        } else {
            return Err(invalid());
        };

        let (hms, fraction) = match clock.split_once('.') {
            Some((hms, fraction)) => (hms, Some(fraction)),
            None => (clock, None),
        };
        let mut time_fields = hms.split(':');
        let hour: u32 = time_fields
            .next()
            .ok_or_else(invalid)?
            .parse()
            .map_err(|_| invalid())?;
        let minute: u32 = time_fields
            .next()
            .ok_or_else(invalid)?
            .parse()
            .map_err(|_| invalid())?;
        let second: u32 = match time_fields.next() {
            Some(value) => value.parse().map_err(|_| invalid())?,
            None => 0,
        };
        if time_fields.next().is_some() {
            return Err(invalid());
        }

        let ticks = match fraction {
            Some(fraction) => {
                if fraction.is_empty()
                    || fraction.len() > 7
                    || !fraction.bytes().all(|byte| byte.is_ascii_digit())
                {
                    return Err(invalid());
                }
                let mut value: u32 = fraction.parse().map_err(|_| invalid())?;
                for _ in fraction.len()..7 {
                    value *= 10;
                }
                value
            }
            None => 0,
        };

        let days = days_from_civil(year, month, day).ok_or_else(invalid)?;
        if hour > 23 || minute > 59 || second > 59 {
            return Err(invalid());
        }
        let local_ticks = days
            .checked_mul(TICKS_PER_DAY)
            .and_then(|value| value.checked_add(i64::from(hour) * 3_600 * TICKS_PER_SECOND))
            .and_then(|value| value.checked_add(i64::from(minute) * 60 * TICKS_PER_SECOND))
            .and_then(|value| value.checked_add(i64::from(second) * TICKS_PER_SECOND))
            .and_then(|value| value.checked_add(i64::from(ticks)))
            .ok_or_else(invalid)?;
        let utc_ticks = local_ticks
            .checked_sub(i64::from(offset_minutes) * TICKS_PER_MINUTE)
            .ok_or_else(invalid)?;
        Self::from_utc_ticks(utc_ticks, offset_minutes)
    }
}

/// Parses `+HH:MM`, `-HH:MM`, `+HHMM` or `-HHMM` into signed minutes.
fn parse_offset(text: &str) -> Option<i16> {
    let (sign, rest) = match text.as_bytes().first()? {
        b'+' => (1_i32, &text[1..]),
        b'-' => (-1_i32, &text[1..]),
        _ => return None,
    };
    let (hours, minutes) = match rest.split_once(':') {
        Some((hours, minutes)) => (hours, minutes),
        None if rest.len() == 4 => rest.split_at(2),
        None => return None,
    };
    if hours.is_empty()
        || minutes.len() != 2
        || !hours.bytes().all(|byte| byte.is_ascii_digit())
        || !minutes.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let hours: i32 = hours.parse().ok()?;
    let minutes: i32 = minutes.parse().ok()?;
    if minutes > 59 || hours > 14 || (hours == 14 && minutes > 0) {
        return None;
    }
    let total = sign * (hours * 60 + minutes);
    i16::try_from(total).ok()
}

impl Serialize for DateTimeOffset {
    /// Writes the ISO 8601 string `System.Text.Json` produces for `DateTimeOffset`.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_iso8601())
    }
}

struct DateTimeOffsetVisitor;

impl Visitor<'_> for DateTimeOffsetVisitor {
    type Value = DateTimeOffset;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an ISO 8601 date/time string such as \"2025-06-15T12:00:00+00:00\"")
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        value.parse().map_err(de::Error::custom)
    }
}

impl<'de> Deserialize<'de> for DateTimeOffset {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(DateTimeOffsetVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_conversions_round_trip_boundaries() {
        for (days, expected) in [
            (0, (1, 1, 1)),
            (365, (2, 1, 1)),
            (59, (1, 3, 1)),
            (1_095_362, (3000, 1, 1)),
            (738_944, (2024, 2, 29)),
            (739_615, (2025, 12, 31)),
            (3_652_058, (9999, 12, 31)),
        ] {
            assert_eq!(civil_from_days(days), expected, "day {days}");
            assert_eq!(days_from_civil(expected.0, expected.1, expected.2), Some(days));
        }
        assert_eq!(days_from_civil(2025, 2, 29), None);
        assert_eq!(days_from_civil(2025, 13, 1), None);
        assert_eq!(days_from_civil(2025, 4, 31), None);
    }

    #[test]
    fn unix_epoch_is_where_the_ticks_say() {
        assert_eq!(DateTimeOffset::UNIX_EPOCH.to_unix_seconds(), 0);
        assert_eq!(DateTimeOffset::UNIX_EPOCH.to_parts(), (1970, 1, 1, 0, 0, 0, 0));
        assert_eq!(
            DateTimeOffset::from_unix_seconds(0).unwrap(),
            DateTimeOffset::UNIX_EPOCH
        );
        assert_eq!(
            DateTimeOffset::from_unix_seconds(1_749_988_800)
                .unwrap()
                .to_iso8601(),
            "2025-06-15T12:00:00+00:00"
        );
        // Floors towards the past, like DateTimeOffset.ToUnixTimeSeconds.
        assert_eq!(
            DateTimeOffset::from_utc(UNIX_EPOCH_TICKS - 5_000_000)
                .unwrap()
                .to_unix_seconds(),
            -1
        );
    }

    #[test]
    fn iso8601_matches_system_text_json_shapes() {
        let noon = DateTimeOffset::from_ymd_hms(2025, 6, 15, 12, 0, 0, 0).unwrap();
        assert_eq!(noon.to_iso8601(), "2025-06-15T12:00:00+00:00");
        let with_fraction = DateTimeOffset::from_ymd_hms(2025, 6, 15, 12, 0, 0, 1_234_567).unwrap();
        assert_eq!(with_fraction.to_iso8601(), "2025-06-15T12:00:00.1234567+00:00");
        let trimmed = DateTimeOffset::from_ymd_hms(2025, 6, 15, 12, 0, 0, 1_500_000).unwrap();
        assert_eq!(trimmed.to_iso8601(), "2025-06-15T12:00:00.15+00:00");
        let offset = noon.with_offset_minutes(-420).unwrap();
        assert_eq!(offset.to_iso8601(), "2025-06-15T05:00:00-07:00");
        assert_eq!(offset.utc_ticks(), noon.utc_ticks());
        assert_eq!(DateTimeOffset::MIN.to_iso8601(), "0001-01-01T00:00:00+00:00");
        assert_eq!(
            DateTimeOffset::MAX.to_iso8601(),
            "9999-12-31T23:59:59.9999999+00:00"
        );
    }

    #[test]
    fn parses_offsets_fractions_and_zulu() {
        let zulu: DateTimeOffset = "2025-06-15T12:00:00Z".parse().unwrap();
        assert_eq!(zulu.offset_minutes(), 0);
        let offset: DateTimeOffset = "2025-06-15T05:00:00.5-07:00".parse().unwrap();
        // `.5` is half a second, so the instant is 12:00:00.5Z, half a second after the zulu value.
        assert_eq!(offset.utc_ticks() - zulu.utc_ticks(), 5_000_000);
        assert_eq!(
            offset.utc_ticks(),
            DateTimeOffset::from_ymd_hms(2025, 6, 15, 12, 0, 0, 5_000_000)
                .unwrap()
                .utc_ticks()
        );
        assert_eq!(
            "2025-06-15T12:00+0530"
                .parse::<DateTimeOffset>()
                .unwrap()
                .offset_minutes(),
            330
        );
        assert!(
            "2025-06-15T12:00:00".parse::<DateTimeOffset>().is_err(),
            "no offset is not an instant"
        );
        assert!("2025-06-15T25:00:00Z".parse::<DateTimeOffset>().is_err());
        assert!("2025-06-15T12:00:00+15:00".parse::<DateTimeOffset>().is_err());
        assert!("not a date".parse::<DateTimeOffset>().is_err());
    }

    #[test]
    fn equality_and_ordering_follow_the_instant_not_the_offset() {
        let utc = DateTimeOffset::from_ymd_hms(2025, 6, 15, 12, 0, 0, 0).unwrap();
        let shifted = utc.with_offset_minutes(-420).unwrap();
        assert_eq!(utc, shifted);
        assert_eq!(utc.cmp(&shifted), std::cmp::Ordering::Equal);
        let earlier = DateTimeOffset::from_ymd_hms(2025, 6, 15, 11, 59, 59, 0).unwrap();
        assert!(earlier < utc);
    }

    #[test]
    fn rejects_out_of_range_values() {
        assert!(DateTimeOffset::from_utc(-1).is_err());
        assert!(DateTimeOffset::from_utc(MAX_UTC_TICKS + 1).is_err());
        assert!(DateTimeOffset::from_utc_ticks(0, -421).is_err());
        assert!(
            DateTimeOffset::from_utc_ticks(0, -1).is_err(),
            "local time before year 1"
        );
        assert!(DateTimeOffset::from_utc_ticks(MAX_UTC_TICKS, 60).is_err());
        assert_eq!(DateTimeOffset::MIN.utc_ticks(), 0);
        assert_eq!(DateTimeOffset::default(), DateTimeOffset::MIN);
    }

    #[test]
    fn json_round_trips_with_offsets() {
        let value = DateTimeOffset::from_ymd_hms(2025, 6, 15, 12, 0, 0, 0).unwrap();
        assert_eq!(
            serde_json::to_string(&value).unwrap(),
            "\"2025-06-15T12:00:00+00:00\""
        );
        let parsed: DateTimeOffset = serde_json::from_str("\"2025-06-15T05:00:00.5-07:00\"").unwrap();
        assert_eq!(
            serde_json::to_string(&parsed).unwrap(),
            "\"2025-06-15T05:00:00.5-07:00\""
        );
        assert!(serde_json::from_str::<DateTimeOffset>("1749988800").is_err());
    }
}
