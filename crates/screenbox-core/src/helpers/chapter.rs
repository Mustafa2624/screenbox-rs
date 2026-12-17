//! Chapter sanitizing (`Screenbox.Core/Helpers/ChapterHelper.cs`).
//!
//! Containers lie about chapters. Issue #992 is the canonical example: a single chapter claims to start at
//! 01:54:39 in a 56-minute video, and a seek bar bound to it is unusable. Upstream therefore never trusts the
//! container's chapter list directly; every path goes through [`sanitize`] or [`from_vlc_descriptions`], which:
//!
//! 1. drop chapters that start before zero or at/after the media's end;
//! 2. sort the rest chronologically (stable, so equal start times keep container order);
//! 3. replace a missing or negative duration with the gap to the next chapter (or to the end of the media), and
//!    clamp an overlapping duration to that same gap;
//! 4. replace a missing title with `""`.
//!
//! Step 3 is what makes the last chapter of a stream without per-chapter durations still show a length: with a
//! known natural duration it gets `natural - start`, and with an unknown one (`TimeSpan::ZERO`, which is what
//! libvlc reports before a stream is parsed) it gets zero rather than a negative interval.
//!
//! # Nullable inputs
//!
//! Upstream accepts `null` and returns an empty list. The port takes a slice; `null` is `&[]`.

use crate::models::{ChapterCue, ChapterDescription, ChapterInfo};
use crate::time::TimeSpan;

/// The largest chapter offset a `TimeSpan` can hold, in milliseconds (`MaxSupportedMilliseconds`).
///
/// A larger millisecond count would overflow the tick conversion, so upstream discards such chapters rather than
/// wrapping. The value is `i64::MAX / 10_000`, i.e. `TimeSpan.MaxValue` rounded down to whole milliseconds.
pub const MAX_SUPPORTED_MILLISECONDS: i64 = i64::MAX / 10_000;

/// Converts libvlc chapter descriptions into validated cues (`ChapterHelper.FromVlcDescriptions`).
///
/// Offsets outside `0..=MAX_SUPPORTED_MILLISECONDS` are dropped, as are durations outside
/// `1..=MAX_SUPPORTED_MILLISECONDS` (a non-positive duration means "the container does not say", which
/// [`sanitize`] then fills in).
#[must_use]
pub fn from_vlc_descriptions(chapters: &[ChapterDescription], natural_duration: TimeSpan) -> Vec<ChapterCue> {
    let raw: Vec<ChapterInfo> = chapters
        .iter()
        .filter(|chapter| (0..=MAX_SUPPORTED_MILLISECONDS).contains(&chapter.time_offset_ms))
        .map(|chapter| {
            let duration = if chapter.duration_ms > 0 && chapter.duration_ms <= MAX_SUPPORTED_MILLISECONDS {
                TimeSpan::from_millis(chapter.duration_ms)
            } else {
                TimeSpan::ZERO
            };
            ChapterInfo::new(
                TimeSpan::from_millis(chapter.time_offset_ms),
                duration,
                chapter.name.clone(),
            )
        })
        .collect();

    sanitize(&raw, natural_duration)
}

/// Sanitizes and normalizes chapter cues (`ChapterHelper.Sanitize(IEnumerable<ChapterCue>, TimeSpan)`).
///
/// A cue's title is carried through as-is (a cue already has a non-null title), so this only re-runs the timing
/// rules.
#[must_use]
pub fn sanitize_cues(cues: &[ChapterCue], natural_duration: TimeSpan) -> Vec<ChapterCue> {
    let raw: Vec<ChapterInfo> = cues
        .iter()
        .map(|cue| ChapterInfo::new(cue.start_time, cue.duration, Some(cue.title.clone())))
        .collect();

    sanitize(&raw, natural_duration)
}

/// Sanitizes and normalizes raw chapter entries into cues (`ChapterHelper.Sanitize(IEnumerable<ChapterInfo>, ...)`).
///
/// See the [module docs](self) for the four rules. `natural_duration` is the media's length; pass
/// [`TimeSpan::ZERO`] when it is not known yet.
#[must_use]
pub fn sanitize(chapters: &[ChapterInfo], natural_duration: TimeSpan) -> Vec<ChapterCue> {
    let mut valid: Vec<&ChapterInfo> = chapters
        .iter()
        .filter(|chapter| {
            chapter.start_time >= TimeSpan::ZERO
                && (natural_duration <= TimeSpan::ZERO || chapter.start_time < natural_duration)
        })
        .collect();
    // `OrderBy` upstream is a stable sort; equal start times keep container order, which the
    // "identical start times" case depends on.
    valid.sort_by_key(|chapter| chapter.start_time);

    let mut sanitized = Vec::with_capacity(valid.len());
    for (index, current) in valid.iter().enumerate() {
        let start_time = current.start_time;
        let max_allowed = if let Some(next) = valid.get(index + 1) {
            Some(next.start_time - start_time)
        } else if natural_duration > TimeSpan::ZERO {
            Some(natural_duration - start_time)
        } else {
            None
        };

        let mut duration = current.duration;
        if duration <= TimeSpan::ZERO {
            duration = max_allowed.unwrap_or(TimeSpan::ZERO);
        } else if let Some(max) = max_allowed {
            duration = duration.min(max);
        }

        sanitized.push(ChapterCue::new(
            current.title.as_deref().unwrap_or_default(),
            start_time,
            duration,
        ));
    }

    sanitized
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(start: TimeSpan, duration: TimeSpan, title: &str) -> ChapterInfo {
        ChapterInfo::new(start, duration, Some(title.to_string()))
    }

    #[test]
    fn sanitize_with_no_chapters_returns_empty() {
        assert!(sanitize(&[], TimeSpan::from_minutes(10)).is_empty());
    }

    #[test]
    fn chapter_starting_after_the_natural_duration_is_filtered_out() {
        // Issue #992: one chapter at 01:54:39 in a 56:28 video.
        let chapters = [info(
            TimeSpan::from_hours(1) + TimeSpan::from_minutes(54) + TimeSpan::from_secs(39),
            TimeSpan::from_millis(-1),
            "Credits",
        )];

        let result = sanitize(&chapters, TimeSpan::from_minutes(56) + TimeSpan::from_secs(28));

        assert!(result.is_empty());
    }

    #[test]
    fn multiple_chapters_with_a_faulty_last_chapter_keep_only_the_valid_ones() {
        let chapters = [
            info(TimeSpan::ZERO, TimeSpan::from_minutes(10), "Intro"),
            info(TimeSpan::from_minutes(10), TimeSpan::from_minutes(20), "Episode"),
            info(
                TimeSpan::from_hours(2),
                TimeSpan::from_minutes(5),
                "Faulty Credits",
            ),
        ];

        let result = sanitize(&chapters, TimeSpan::from_minutes(45));

        assert_eq!(result.len(), 2);
        assert_eq!(result[0].title, "Intro");
        assert_eq!(result[1].title, "Episode");
    }

    #[test]
    fn unknown_or_negative_durations_come_from_the_next_chapter_and_the_natural_duration() {
        let chapters = [
            info(TimeSpan::ZERO, TimeSpan::from_millis(-1), "Chapter 1"),
            info(TimeSpan::from_minutes(15), TimeSpan::ZERO, "Chapter 2"),
        ];

        let result = sanitize(&chapters, TimeSpan::from_minutes(45));

        assert_eq!(result.len(), 2);
        assert_eq!(result[0].duration, TimeSpan::from_minutes(15));
        assert_eq!(result[1].duration, TimeSpan::from_minutes(30));
    }

    #[test]
    fn a_negative_start_time_is_filtered_out() {
        let chapters = [
            info(TimeSpan::from_secs(-5), TimeSpan::from_secs(10), "Invalid"),
            info(TimeSpan::ZERO, TimeSpan::from_secs(10), "Valid"),
        ];

        let result = sanitize(&chapters, TimeSpan::from_minutes(10));

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].title, "Valid");
    }

    #[test]
    fn unsorted_chapters_are_sorted_chronologically() {
        let chapters = [
            info(TimeSpan::from_minutes(20), TimeSpan::from_minutes(5), "Part 2"),
            info(TimeSpan::from_minutes(5), TimeSpan::from_minutes(5), "Part 1"),
        ];

        let result = sanitize(&chapters, TimeSpan::from_minutes(30));

        assert_eq!(result.len(), 2);
        assert_eq!(result[0].title, "Part 1");
        assert_eq!(result[1].title, "Part 2");
    }

    #[test]
    fn an_overlapping_duration_is_clamped_to_the_next_chapter() {
        let chapters = [
            info(TimeSpan::ZERO, TimeSpan::from_minutes(20), "Chapter 1"),
            info(
                TimeSpan::from_minutes(10),
                TimeSpan::from_minutes(10),
                "Chapter 2",
            ),
        ];

        let result = sanitize(&chapters, TimeSpan::from_minutes(30));

        assert_eq!(result.len(), 2);
        assert_eq!(result[0].duration, TimeSpan::from_minutes(10));
        assert_eq!(result[1].duration, TimeSpan::from_minutes(10));
    }

    #[test]
    fn the_last_chapter_is_clamped_to_the_natural_duration() {
        let chapters = [info(
            TimeSpan::from_minutes(25),
            TimeSpan::from_minutes(30),
            "Ending",
        )];

        let result = sanitize(&chapters, TimeSpan::from_minutes(30));

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].duration, TimeSpan::from_minutes(5));
    }

    #[test]
    fn vlc_descriptions_with_no_chapters_return_empty() {
        assert!(from_vlc_descriptions(&[], TimeSpan::from_minutes(10)).is_empty());
    }

    #[test]
    fn vlc_descriptions_convert_milliseconds_and_drop_impossible_offsets() {
        let descriptions = [
            ChapterDescription::new(0, 60_000, Some("Intro".to_string())),
            ChapterDescription::new(-1, 60_000, Some("Before the start".to_string())),
            ChapterDescription::new(MAX_SUPPORTED_MILLISECONDS + 1, 0, None),
            ChapterDescription::new(120_000, -1, None),
        ];

        let result = from_vlc_descriptions(&descriptions, TimeSpan::from_minutes(5));

        assert_eq!(result.len(), 2);
        assert_eq!(result[0].title, "Intro");
        assert_eq!(result[0].start_time, TimeSpan::ZERO);
        assert_eq!(result[0].duration, TimeSpan::from_minutes(1));
        assert_eq!(result[1].start_time, TimeSpan::from_minutes(2));
        assert_eq!(result[1].title, "");
        // No stated duration: the gap to the end of the five-minute media.
        assert_eq!(result[1].duration, TimeSpan::from_minutes(3));
    }

    #[test]
    fn the_cue_overload_sanitizes_and_returns_cues() {
        let cues = [
            ChapterCue::new("Intro", TimeSpan::ZERO, TimeSpan::from_minutes(5)),
            ChapterCue::new("OutOfBounds", TimeSpan::from_hours(2), TimeSpan::from_minutes(5)),
        ];

        let result = sanitize_cues(&cues, TimeSpan::from_minutes(30));

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].title, "Intro");
    }

    #[test]
    fn zero_natural_duration_uses_the_gaps_and_leaves_the_last_chapter_at_zero() {
        let chapters = [
            info(TimeSpan::ZERO, TimeSpan::ZERO, "Part 1"),
            info(TimeSpan::from_minutes(10), TimeSpan::ZERO, "Part 2"),
        ];

        let result = sanitize(&chapters, TimeSpan::ZERO);

        assert_eq!(result.len(), 2);
        assert_eq!(result[0].duration, TimeSpan::from_minutes(10));
        assert_eq!(result[1].duration, TimeSpan::ZERO);
    }

    #[test]
    fn identical_start_times_give_the_first_chapter_zero_duration() {
        let chapters = [
            info(
                TimeSpan::from_minutes(5),
                TimeSpan::from_minutes(10),
                "Duplicate 1",
            ),
            info(
                TimeSpan::from_minutes(5),
                TimeSpan::from_minutes(5),
                "Duplicate 2",
            ),
        ];

        let result = sanitize(&chapters, TimeSpan::from_minutes(20));

        assert_eq!(result.len(), 2);
        assert_eq!(result[0].duration, TimeSpan::ZERO);
        assert_eq!(result[1].duration, TimeSpan::from_minutes(5));
    }

    #[test]
    fn a_missing_title_becomes_an_empty_string() {
        let chapters = [ChapterInfo::new(TimeSpan::ZERO, TimeSpan::from_secs(30), None)];

        let result = sanitize(&chapters, TimeSpan::from_minutes(1));

        assert_eq!(result[0].title, "");
    }
}
