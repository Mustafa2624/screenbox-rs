//! Tag and audio-property reading with `lofty` (T2.3.2, audio half).
//!
//! Upstream read tags through WinRT's `MusicProperties`/`VideoProperties`, which are a projection of the Windows
//! shell property handler. The port reads them directly out of the file. `lofty` covers the formats the port needs
//! (MP3/ID3v2, FLAC/OGG Vorbis comments, MP4 `ilst`, WAV, APE, AIFF, …) and additionally reports duration, sample
//! rate, channels, bit depth and bit rate.
//!
//! # Field mapping
//!
//! Upstream's `MusicInfo(MusicProperties)` constructor joins each multi-valued tag with `", "`. `lofty` exposes
//! tags one value at a time, so `joined_value` does the same join here. `ItemKey` is the format-neutral key; the
//! crate maps `TITLE`/`©nam`/`Title` etc. onto it, so one lookup covers every container.
//!
//! | `MusicInfo` field | `lofty` key(s) |
//! |---|---|
//! | `title` | `TrackTitle` |
//! | `artist` | `TrackArtist`, then `TrackArtists` (multi-value), then `AlbumArtist` |
//! | `album` | `AlbumTitle` |
//! | `album_artist` | `AlbumArtist` |
//! | `composers` | `Composer` (joined) |
//! | `genre` | `Genre` (joined) |
//! | `track_number` | `TrackNumber` (`"3/12"` → `3`) |
//! | `year` | `Year`, then `RecordingDate`, then `OriginalReleaseDate` (first four digits) |
//! | `duration` | file properties, else the container |
//! | `bitrate` | audio bit rate in **bits/s** (upstream's `MusicProperties.Bitrate` is bits/s) |
//!
//! Video files use the same tag store: `VideoInfo.title` is `TrackTitle`, `subtitle` is `TrackSubtitle` (or the
//! description), and `producers`/`writers` are the joined `Producer`/`Writer` tags.
//!
//! # Two upstream quirks preserved
//!
//! - `lofty` reports bit rates in **kbps**; every `*Info.bitrate` field is bits/s, and the properties panel divides
//!   by 1000 to print `"128 kbps"`. The conversion happens once, here.
//! - `MusicProperties.Bitrate` is the *audio* rate, not the file's overall rate, so an MP3 with large embedded art
//!   does not report an inflated bit rate.
//!
//! # Failure is not an error
//!
//! A file `lofty` cannot parse yields [`Tags::default`] and the caller keeps the filesystem facts (size, date) and
//! the extension-derived media type. `lofty` returns `Result` for every read and never panics on bad input.

use std::path::Path;
use std::time::Duration;

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::prelude::ItemKey;
use lofty::probe::Probe;
use lofty::tag::Tag;
use screenbox_core::models::MusicInfo;
use screenbox_core::time::TimeSpan;

/// The tags and audio properties read from one file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    /// Music tags; empty fields when the file has none.
    ///
    /// A video file fills the same fields — `title` is the video title — because both upstream tag models are views
    /// of one property store.
    pub music: MusicInfo,
    /// Producers joined with `", "` (`VideoInfo.producers`).
    pub producers: String,
    /// Writers joined with `", "` (`VideoInfo.writers`).
    pub writers: String,
    /// The tag's subtitle/description (`VideoInfo.subtitle`), when present.
    pub subtitle: Option<String>,
    /// True when `lofty` parsed the file at all, even if it carried no tags.
    pub parsed: bool,
    /// The primary tag's format name (e.g. `"ID3v2"`), for diagnostics.
    pub tag_format: Option<String>,
}

impl Tags {
    /// Reads tags and audio properties from `path`, never failing.
    #[must_use]
    pub fn read(path: &Path) -> Self {
        let options = ParseOptions::new()
            // Tags are the point of this module; properties come along for duration/bitrate.
            .read_properties(true)
            .read_tags(true)
            // Artwork is read separately, only when a thumbnail is requested (see `thumbnails::embedded`). Reading
            // it here would copy megabytes of JPEG into memory for every probed file.
            .read_cover_art(false);

        let Ok(tagged) = Probe::open(path).and_then(|probe| probe.options(options).read()) else {
            return Self::default();
        };

        let properties = tagged.properties();
        let tag = tagged.primary_tag().or_else(|| tagged.first_tag());

        let mut tags = Tags {
            parsed: true,
            tag_format: tag.map(|tag| format!("{:?}", tag.tag_type())),
            ..Self::default()
        };

        tags.music.duration = time_span(properties.duration());
        // `lofty` reports kbps; the domain model stores bits/s.
        tags.music.bitrate = properties
            .audio_bitrate()
            .map_or(0, |kbps| kbps.saturating_mul(1000));

        if let Some(tag) = tag {
            tags.music.title = string_value(tag, ItemKey::TrackTitle).unwrap_or_default();
            tags.music.artist = artist(tag).unwrap_or_default();
            tags.music.album = string_value(tag, ItemKey::AlbumTitle).unwrap_or_default();
            tags.music.album_artist = string_value(tag, ItemKey::AlbumArtist).unwrap_or_default();
            tags.music.composers = joined_value(tag, ItemKey::Composer).unwrap_or_default();
            tags.music.genre = joined_value(tag, ItemKey::Genre).unwrap_or_default();
            tags.music.track_number = track_number(tag);
            tags.music.year = year(tag).unwrap_or_default();
            tags.producers = joined_value(tag, ItemKey::Producer).unwrap_or_default();
            tags.writers = joined_value(tag, ItemKey::Writer).unwrap_or_default();
            tags.subtitle =
                string_value(tag, ItemKey::TrackSubtitle).or_else(|| string_value(tag, ItemKey::Description));
        }

        tags
    }

    /// True when no tag field carries a value.
    #[must_use]
    pub fn is_untagged(&self) -> bool {
        self.music == MusicInfo::default()
            && self.producers.is_empty()
            && self.writers.is_empty()
            && self.subtitle.is_none()
    }
}

/// Reads a single-valued tag.
fn string_value(tag: &Tag, key: ItemKey) -> Option<String> {
    tag.get_string(key)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

/// Reads a tag that may repeat and joins the values with `", "` (`string.Join(", ", values)`).
fn joined_value(tag: &Tag, key: ItemKey) -> Option<String> {
    let values: Vec<&str> = tag
        .get_strings(key)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect();
    match values.as_slice() {
        [] => None,
        [single] => Some((*single).to_string()),
        many => Some(many.join(", ")),
    }
}

/// The contributing artist, preferring the singular tag then the multi-value one then the album artist.
fn artist(tag: &Tag) -> Option<String> {
    string_value(tag, ItemKey::TrackArtist)
        .or_else(|| joined_value(tag, ItemKey::TrackArtists))
        .or_else(|| string_value(tag, ItemKey::AlbumArtist))
}

/// The first four digits of the first date tag that parses as a year.
fn year(tag: &Tag) -> Option<u32> {
    [
        ItemKey::Year,
        ItemKey::RecordingDate,
        ItemKey::OriginalReleaseDate,
    ]
    .into_iter()
    .filter_map(|key| tag.get_string(key))
    .find_map(|value| {
        let digits: String = value
            .trim()
            .chars()
            .take_while(char::is_ascii_digit)
            .take(4)
            .collect();
        digits.parse().ok().filter(|year| *year > 0)
    })
}

/// Reads a track number, taking the part before any `/total` (`"3/12"` → `3`).
fn track_number(tag: &Tag) -> u32 {
    tag.get_string(ItemKey::TrackNumber)
        .and_then(|value| {
            let head = value.split('/').next().unwrap_or(value).trim();
            head.parse::<u32>().ok()
        })
        .unwrap_or_default()
}

/// Converts a `std::time::Duration` to a [`TimeSpan`], saturating rather than wrapping.
fn time_span(duration: Duration) -> TimeSpan {
    i64::try_from(duration.as_nanos() / 100).map_or(TimeSpan::MAX, TimeSpan::from_ticks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::tag::{Tag, TagType};

    /// Builds a Vorbis-comment tag: it maps every `ItemKey` used here, including the Vorbis-only `Year` key
    /// (`ItemKey::Year` has no ID3v2 frame; real MP3s carry the date as `RecordingDate`, which the fixtures exercise).
    fn tag_with(items: &[(ItemKey, &str)]) -> Tag {
        let mut tag = Tag::new(TagType::VorbisComments);
        for (key, value) in items {
            // `push` keeps repeated keys (genre, composer); `insert_text` would replace.
            tag.push(lofty::tag::TagItem::new(
                *key,
                lofty::tag::ItemValue::Text((*value).to_string()),
            ));
        }
        tag
    }

    #[test]
    fn year_takes_the_first_four_digits_of_a_date() {
        assert_eq!(year(&tag_with(&[(ItemKey::Year, "2026")])), Some(2026));
        assert_eq!(
            year(&tag_with(&[(ItemKey::RecordingDate, "1999-05-01")])),
            Some(1999)
        );
        assert_eq!(
            year(&tag_with(&[(ItemKey::OriginalReleaseDate, "1984")])),
            Some(1984)
        );
        assert_eq!(year(&tag_with(&[(ItemKey::Year, "not a year")])), None);
        assert_eq!(year(&tag_with(&[(ItemKey::Year, "0000")])), None);
        assert_eq!(year(&tag_with(&[])), None);
    }

    #[test]
    fn track_number_ignores_the_total() {
        assert_eq!(track_number(&tag_with(&[(ItemKey::TrackNumber, "3/12")])), 3);
        assert_eq!(track_number(&tag_with(&[(ItemKey::TrackNumber, " 7 ")])), 7);
        assert_eq!(track_number(&tag_with(&[(ItemKey::TrackNumber, "A")])), 0);
        assert_eq!(track_number(&tag_with(&[])), 0);
    }

    #[test]
    fn joined_values_use_the_upstream_separator() {
        let tag = tag_with(&[(ItemKey::Genre, "Rock"), (ItemKey::Genre, "Pop")]);
        assert_eq!(joined_value(&tag, ItemKey::Genre), Some("Rock, Pop".to_string()));
        assert_eq!(
            joined_value(&tag_with(&[(ItemKey::Genre, "Rock")]), ItemKey::Genre),
            Some("Rock".to_string())
        );
        assert_eq!(joined_value(&tag, ItemKey::Composer), None);
    }

    #[test]
    fn artist_prefers_the_singular_tag() {
        let tag = tag_with(&[(ItemKey::TrackArtist, "Lead"), (ItemKey::AlbumArtist, "Various")]);
        assert_eq!(artist(&tag), Some("Lead".to_string()));
        assert_eq!(
            artist(&tag_with(&[(ItemKey::AlbumArtist, "Various")])),
            Some("Various".to_string())
        );
        assert_eq!(artist(&tag_with(&[])), None);
    }

    #[test]
    fn blank_tag_values_are_ignored() {
        assert_eq!(
            string_value(&tag_with(&[(ItemKey::TrackTitle, "   ")]), ItemKey::TrackTitle),
            None
        );
        assert_eq!(
            string_value(&tag_with(&[(ItemKey::TrackTitle, " Song ")]), ItemKey::TrackTitle).as_deref(),
            Some("Song")
        );
    }

    #[test]
    fn missing_file_parses_to_default() {
        let tags = Tags::read(Path::new("/definitely/not/a/song.mp3"));
        assert_eq!(tags, Tags::default());
        assert!(!tags.parsed);
        assert!(tags.is_untagged());
    }

    #[test]
    fn durations_convert_from_nanos() {
        assert_eq!(time_span(Duration::from_secs(5)), TimeSpan::from_secs(5));
        assert_eq!(
            time_span(Duration::from_millis(1500)),
            TimeSpan::from_millis(1500)
        );
        assert_eq!(time_span(Duration::MAX), TimeSpan::MAX);
    }
}
