//! Media metadata models.
//!
//! Upstream keeps music and video tags in two separate objects that always exist together inside
//! [`MediaInfo`], so a caller never has to ask whether the music tags are available. That shape is
//! preserved here: `MediaInfo` owns both [`MusicInfo`] and [`VideoInfo`] unconditionally, and
//! [`MediaPlaybackType`] decides which one is meaningful.
//!
//! Derives are wider than the upstream JSON contract needs. Only the DTOs in [`super::dto`] cross a
//! JSON boundary today; the derives here exist so later batches (settings, diagnostics) can reuse
//! these types without a second conversion layer.

use serde::{Deserialize, Serialize};

use crate::enums::{MediaPlaybackType, MediaProperty};
use crate::time::{DateTimeOffset, TimeSpan};

/// The properties shared by music and video tags (`IMediaProperties` upstream).
///
/// Used where the code does not care whether it is looking at a song or a video — the properties
/// panel, the metadata merge in P2-B5, and the recent-entry title fallback.
pub trait MediaProperties {
    /// Display title.
    fn title(&self) -> &str;
    /// Release year; `0` when unknown.
    fn year(&self) -> u32;
    /// Media length; zero when unknown.
    fn duration(&self) -> TimeSpan;
}

/// Music tags (`MusicInfo` upstream).
///
/// Every string defaults to `""` and every number to `0`, matching the C# property initializers.
/// Upstream joins multi-value tags with `", "` while reading them, so these fields are plain
/// strings rather than lists.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MusicInfo {
    /// Track title.
    pub title: String,
    /// Contributing artist.
    pub artist: String,
    /// Album name.
    pub album: String,
    /// Album artist (may differ from [`Self::artist`] on compilations).
    pub album_artist: String,
    /// Composers, comma-joined.
    pub composers: String,
    /// Genre, comma-joined.
    pub genre: String,
    /// One-based track number; `0` when unknown.
    pub track_number: u32,
    /// Release year; `0` when unknown.
    pub year: u32,
    /// Track length.
    pub duration: TimeSpan,
    /// Bit rate in bits per second.
    pub bitrate: u32,
}

impl MediaProperties for MusicInfo {
    fn title(&self) -> &str {
        &self.title
    }

    fn year(&self) -> u32 {
        self.year
    }

    fn duration(&self) -> TimeSpan {
        self.duration
    }
}

/// Video tags (`VideoInfo` upstream).
///
/// The last three fields are filled from libvlc's live metadata rather than from the file's
/// container tags, which is why they live here instead of in a separate type.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct VideoInfo {
    /// Video title.
    pub title: String,
    /// Subtitle.
    pub subtitle: String,
    /// Producers, comma-joined.
    pub producers: String,
    /// Writers, comma-joined.
    pub writers: String,
    /// Video length.
    pub duration: TimeSpan,
    /// Release year; `0` when unknown.
    pub year: u32,
    /// Frame width in pixels; `0` when unknown.
    pub width: u32,
    /// Frame height in pixels; `0` when unknown.
    pub height: u32,
    /// Bit rate in bits per second.
    pub bitrate: u32,
    /// Series name, from libvlc metadata.
    pub show_name: String,
    /// Season number or name, from libvlc metadata.
    pub season: String,
    /// Episode number or name, from libvlc metadata.
    pub episode: String,
}

impl MediaProperties for VideoInfo {
    fn title(&self) -> &str {
        &self.title
    }

    fn year(&self) -> u32 {
        self.year
    }

    fn duration(&self) -> TimeSpan {
        self.duration
    }
}

/// Metadata for one media item (`MediaInfo` upstream).
///
/// Both tag sets always exist. Constructing a `MediaInfo` therefore never fails and never returns
/// a half-initialised value, which is what lets callers read `music_properties.artist` on a video
/// without a null check.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaInfo {
    /// What kind of media this is.
    pub media_type: MediaPlaybackType,
    /// Video tags; meaningful when [`Self::media_type`] is [`MediaPlaybackType::Video`].
    pub video_properties: VideoInfo,
    /// Music tags; meaningful when [`Self::media_type`] is [`MediaPlaybackType::Music`].
    pub music_properties: MusicInfo,
    /// File size in bytes; `0` when not read from the filesystem.
    pub size: u64,
    /// File modification time; [`DateTimeOffset::MIN`] when unknown.
    pub date_modified: DateTimeOffset,
    /// Cover art location; `None` when the media has no artwork.
    ///
    /// Upstream holds a `Uri`; the port keeps the URI as text because nothing in the domain layer
    /// needs to resolve it, and the artwork loader (P2-B3) parses it where it is used.
    pub artwork_uri: Option<String>,
}

impl Default for MediaInfo {
    fn default() -> Self {
        Self::new(MediaPlaybackType::Unknown)
    }
}

impl MediaInfo {
    /// Creates empty metadata of the given type (`new MediaInfo(mediaType)`).
    #[must_use]
    pub fn new(media_type: MediaPlaybackType) -> Self {
        Self::with_metadata(media_type, "", 0, TimeSpan::ZERO)
    }

    /// Creates metadata with a title, year and duration stamped onto **both** tag sets.
    ///
    /// Upstream does this so the UI can show a title and length for an item whose tags have not been
    /// parsed yet, without branching on media type.
    #[must_use]
    pub fn with_metadata(media_type: MediaPlaybackType, title: &str, year: u32, duration: TimeSpan) -> Self {
        let music = MusicInfo {
            title: title.to_string(),
            year,
            duration,
            ..MusicInfo::default()
        };
        let video = VideoInfo {
            title: title.to_string(),
            year,
            duration,
            ..VideoInfo::default()
        };

        Self {
            media_type,
            video_properties: video,
            music_properties: music,
            size: 0,
            date_modified: DateTimeOffset::MIN,
            artwork_uri: None,
        }
    }

    /// Wraps parsed music tags (`internal MediaInfo(IMediaProperties)` with `MusicInfo`).
    ///
    /// Takes ownership rather than copying, matching the upstream constructor.
    #[must_use]
    pub fn from_music(music: MusicInfo) -> Self {
        Self {
            media_type: MediaPlaybackType::Music,
            video_properties: VideoInfo::default(),
            music_properties: music,
            size: 0,
            date_modified: DateTimeOffset::MIN,
            artwork_uri: None,
        }
    }

    /// Wraps parsed video tags (`internal MediaInfo(IMediaProperties)` with `VideoInfo`).
    #[must_use]
    pub fn from_video(video: VideoInfo) -> Self {
        Self {
            media_type: MediaPlaybackType::Video,
            video_properties: video,
            music_properties: MusicInfo::default(),
            size: 0,
            date_modified: DateTimeOffset::MIN,
            artwork_uri: None,
        }
    }

    /// Builds metadata from an explicit type and both tag sets
    /// (`new MediaInfo(mediaType, musicProperties, videoProperties)`).
    #[must_use]
    pub fn new_full(media_type: MediaPlaybackType, music: MusicInfo, video: VideoInfo) -> Self {
        Self {
            media_type,
            video_properties: video,
            music_properties: music,
            size: 0,
            date_modified: DateTimeOffset::MIN,
            artwork_uri: None,
        }
    }

    /// The tag set selected by [`Self::media_type`], when it has one.
    ///
    /// `Image`, `Playlist` and `Unknown` have no tag set; callers that need a title for those use
    /// [`Self::display_title`].
    #[must_use]
    pub fn properties(&self) -> Option<&dyn MediaProperties> {
        match self.media_type {
            MediaPlaybackType::Music => Some(&self.music_properties),
            MediaPlaybackType::Video => Some(&self.video_properties),
            _ => None,
        }
    }

    /// The title to show: the music title for music, the video title otherwise.
    ///
    /// Mirrors the `VideoProperties.Title`/`MusicProperties.Title` split that upstream reads in the
    /// properties panel and in recent entries.
    #[must_use]
    pub fn display_title(&self) -> &str {
        if self.media_type == MediaPlaybackType::Music {
            &self.music_properties.title
        } else {
            &self.video_properties.title
        }
    }

    /// Merges another metadata value's populated fields into this one, keeping every field this value already has
    /// (`MediaInfoExtensions.MergeSelective`).
    ///
    /// Returns a new value; neither side is modified. See [`crate::helpers::media_info_ext`] for the per-field rule.
    #[must_use]
    pub fn merge_selective(&self, source: &Self) -> Self {
        crate::helpers::media_info_ext::merge_selective(self, source)
    }

    /// The length to show: the music duration when it is positive, else the video duration.
    ///
    /// This is `MediaViewModel.Duration`, which prefers music tags because a file can be indexed as
    /// music while carrying a video stream whose duration is unset.
    #[must_use]
    pub fn effective_duration(&self) -> TimeSpan {
        if self.music_properties.duration > TimeSpan::ZERO {
            self.music_properties.duration
        } else {
            self.video_properties.duration
        }
    }
}

/// One row of the properties panel (`MediaMetadata` upstream).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct MediaMetadata {
    /// Which property this row shows.
    pub key: MediaProperty,
    /// The formatted value.
    pub value: String,
}

impl MediaMetadata {
    /// Creates a metadata row.
    #[must_use]
    pub fn new(key: MediaProperty, value: impl Into<String>) -> Self {
        Self {
            key,
            value: value.into(),
        }
    }
}

/// Chapter timing and title (`ChapterInfo` upstream, a `readonly record struct`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ChapterInfo {
    /// Offset of the chapter from the start of the media.
    pub start_time: TimeSpan,
    /// Chapter length; zero when the container does not state one.
    pub duration: TimeSpan,
    /// Chapter title; `None` when the container has none.
    pub title: Option<String>,
}

impl ChapterInfo {
    /// Creates a chapter.
    #[must_use]
    pub fn new(start_time: TimeSpan, duration: TimeSpan, title: Option<String>) -> Self {
        Self {
            start_time,
            duration,
            title,
        }
    }
}

/// A sanitized chapter cue (`Windows.Media.Core.ChapterCue`).
///
/// Upstream's type is a WinRT platform class the seek bar and chapter progress bar bind to. The port needs the same
/// three values and nothing else, so it is a plain struct here; `ChapterHelper` is what produces it, and the UI
/// (P7) formats `title` and seeks to `start_time`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ChapterCue {
    /// Chapter title; empty when the container gave none.
    pub title: String,
    /// Offset of the chapter from the start of the media.
    pub start_time: TimeSpan,
    /// Chapter length, already clamped to the next chapter or the media's end.
    pub duration: TimeSpan,
}

impl ChapterCue {
    /// Creates a cue.
    #[must_use]
    pub fn new(title: impl Into<String>, start_time: TimeSpan, duration: TimeSpan) -> Self {
        Self {
            title: title.into(),
            start_time,
            duration,
        }
    }
}

/// A raw chapter as libvlc reports it (`LibVLCSharp.Shared.Structures.ChapterDescription`).
///
/// `LibVLCSharp`'s struct is engine-specific, so the port keeps the three values it carries and lets
/// `screenbox-vlc` (P4-B3) fill them in. `ChapterHelper::from_vlc_descriptions` turns these into [`ChapterCue`]s.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct ChapterDescription {
    /// Chapter offset in milliseconds as libvlc reports it.
    pub time_offset_ms: i64,
    /// Chapter length in milliseconds, or `0`/`-1` when the container does not state one.
    pub duration_ms: i64,
    /// Chapter name, when the container has one.
    pub name: Option<String>,
}

impl ChapterDescription {
    /// Creates a description.
    #[must_use]
    pub fn new(time_offset_ms: i64, duration_ms: i64, name: Option<String>) -> Self {
        Self {
            time_offset_ms,
            duration_ms,
            name,
        }
    }
}

/// A language as reported by a track or by the system (`LanguageInfo` upstream).
///
/// The fields are mutable upstream (they are refreshed when the system language changes), so they
/// are plain public fields here rather than a tuple struct.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct LanguageInfo {
    /// The language's name in that language, e.g. `"Deutsch"`.
    pub native_name: String,
    /// The normalized BCP-47 tag, e.g. `"de-DE"`.
    pub language_tag: String,
}

impl LanguageInfo {
    /// Creates a language entry.
    #[must_use]
    pub fn new(native_name: impl Into<String>, language_tag: impl Into<String>) -> Self {
        Self {
            native_name: native_name.into(),
            language_tag: language_tag.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_stamps_title_year_and_duration_on_both_tag_sets() {
        let info = MediaInfo::with_metadata(MediaPlaybackType::Video, "Clip", 2024, TimeSpan::from_secs(90));

        assert_eq!(info.video_properties.title, "Clip");
        assert_eq!(info.music_properties.title, "Clip");
        assert_eq!(info.video_properties.year, 2024);
        assert_eq!(info.music_properties.year, 2024);
        assert_eq!(info.video_properties.duration, TimeSpan::from_secs(90));
        assert_eq!(info.music_properties.duration, TimeSpan::from_secs(90));
        assert_eq!(info.size, 0);
        assert_eq!(info.date_modified, DateTimeOffset::MIN);
        assert_eq!(info.artwork_uri, None);
    }

    #[test]
    fn empty_metadata_is_unknown_with_no_tags() {
        let info = MediaInfo::default();
        assert_eq!(info.media_type, MediaPlaybackType::Unknown);
        assert!(info.properties().is_none(), "unknown media has no tag set");
        assert_eq!(info.display_title(), "");
        assert_eq!(info.effective_duration(), TimeSpan::ZERO);
    }

    #[test]
    fn properties_selects_the_tag_set_for_the_media_type() {
        let mut info = MediaInfo::new(MediaPlaybackType::Music);
        info.music_properties.artist = "M83".to_string();
        info.video_properties.title = "not music".to_string();

        let properties = info.properties().expect("music has tags");
        assert_eq!(properties.title(), "");
        assert_eq!(properties.year(), 0);
        assert_eq!(properties.duration(), TimeSpan::ZERO);
        assert_eq!(info.music_properties.artist, "M83");
        // `display_title` follows the media type, not the populated field.
        assert_eq!(info.display_title(), "");
    }

    #[test]
    fn effective_duration_prefers_music_tags() {
        let mut info = MediaInfo::new(MediaPlaybackType::Music);
        info.music_properties.duration = TimeSpan::from_secs(200);
        info.video_properties.duration = TimeSpan::from_secs(999);
        assert_eq!(info.effective_duration(), TimeSpan::from_secs(200));

        info.music_properties.duration = TimeSpan::ZERO;
        assert_eq!(info.effective_duration(), TimeSpan::from_secs(999));
    }

    #[test]
    fn from_music_and_from_video_leave_the_other_tag_set_empty() {
        let music = MusicInfo {
            album: "Hurry Up, We're Dreaming".to_string(),
            ..MusicInfo::default()
        };
        let info = MediaInfo::from_music(music);
        assert_eq!(info.media_type, MediaPlaybackType::Music);
        assert_eq!(info.music_properties.album, "Hurry Up, We're Dreaming");
        assert_eq!(info.video_properties, VideoInfo::default());

        let video = VideoInfo {
            width: 3840,
            ..VideoInfo::default()
        };
        let info = MediaInfo::from_video(video);
        assert_eq!(info.media_type, MediaPlaybackType::Video);
        assert_eq!(info.video_properties.width, 3840);
        assert_eq!(info.music_properties, MusicInfo::default());
    }

    #[test]
    fn json_field_names_are_pascal_case_like_dotnet_properties() {
        let json = serde_json::to_value(MediaInfo::new(MediaPlaybackType::Music)).unwrap();
        assert_eq!(json["MediaType"], serde_json::json!("Music"));
        assert_eq!(json["MusicProperties"]["AlbumArtist"], serde_json::json!(""));
        assert_eq!(json["VideoProperties"]["ShowName"], serde_json::json!(""));
        assert_eq!(
            json["DateModified"],
            serde_json::json!("0001-01-01T00:00:00+00:00")
        );
        assert_eq!(json["ArtworkUri"], serde_json::Value::Null);
    }
}
