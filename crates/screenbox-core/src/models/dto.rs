//! Persistence DTOs, ported from `Screenbox.Core/Models/`.
//!
//! Only two of these cross a JSON boundary in upstream: [`PlaylistRecordDto`] and
//! [`RawMediaRecordDto`], via `CoreJsonContext` (a `System.Text.Json` source-generated context in
//! metadata mode). The JSON contract is therefore the `System.Text.Json` default:
//!
//! - property names are the C# property names, **PascalCase** (`"DisplayName"`, `"MediaType"`);
//! - every property is written, including defaults and `null`s;
//! - [`MediaPlaybackType`] is written as its **member name** (`"Music"`), because upstream annotates
//!   it with `[JsonStringEnumConverter<MediaPlaybackType>]`; that is the one enum upstream's JSON
//!   contract mentions. Every ported enum writes its name and reads a name or an integer — see
//!   [`crate::enums`] — and integer persistence uses `as_i32`, not serde;
//! - [`TimeSpan`] is written as `"hh:mm:ss(.fffffff)"` and [`DateTimeOffset`] as ISO 8601 with the
//!   `+00:00` offset;
//! - deserialization is lenient about missing properties and enums-as-integers, matching what
//!   `System.Text.Json` accepts by default (missing property → default, unknown member → error).
//!
//! One difference is textual only: `System.Text.Json`'s default encoder writes `\u0027` for `'` and
//! `\u002B` for `+`, while `serde_json` writes those characters literally. Both are the same JSON
//! once parsed. Upstream's own tests compare deserialized values, and so do the parity tests.
//!
//! Golden fixtures for all of this live in `crates/screenbox-core/tests/fixtures/json/` and are
//! checked by `crates/screenbox-core/tests/json_parity.rs`.
//!
//! The remaining DTOs here are in-memory shapes exchanged with the database layer in P3. They are
//! serializable so diagnostics and tests can print them, but no upstream JSON contract exists for
//! them.

use serde::{Deserialize, Serialize};

use crate::enums::{MediaPlaybackType, RecentItemKind};
use crate::models::media::{MediaInfo, MusicInfo, VideoInfo};
use crate::time::{DateTimeOffset, TimeSpan};

/// One media item as stored in the library cache or a playlist file (`RawMediaRecordDto`).
///
/// This is the flat row shape of `media_records`: music tags and video tags live side by side, and
/// [`Self::to_media_info`] folds them into the type-appropriate [`MediaInfo`]. It is also the
/// element type of [`PlaylistRecordDto::items`], which is why the PascalCase JSON names are
/// contract.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawMediaRecordDto {
    /// Canonical media location (path or URI).
    pub path: String,
    /// Display title.
    pub title: String,
    /// What kind of media this is; serialized by member name.
    pub media_type: MediaPlaybackType,
    /// When the item was added to the library. SQLite column `date_added` stores
    /// `DateAdded.UtcDateTime.Ticks` — [`DateTimeOffset::utc_ticks`].
    pub date_added: DateTimeOffset,
    /// Media length. SQLite column `duration_ticks` stores [`TimeSpan::ticks`].
    pub duration: TimeSpan,
    /// Release year.
    pub year: u32,
    /// Music: contributing artist.
    pub artist: String,
    /// Music: album name.
    pub album: String,
    /// Music: album artist.
    pub album_artist: String,
    /// Music: composers, comma-joined.
    pub composers: String,
    /// Music: genre, comma-joined.
    pub genre: String,
    /// Music: one-based track number.
    pub track_number: u32,
    /// Music: bit rate in bits per second.
    pub bitrate: u32,
    /// Video: subtitle.
    pub subtitle: String,
    /// Video: producers, comma-joined.
    pub producers: String,
    /// Video: writers, comma-joined.
    pub writers: String,
    /// Video: frame width in pixels.
    pub width: u32,
    /// Video: frame height in pixels.
    pub height: u32,
    /// Video: bit rate in bits per second. Separate from [`Self::bitrate`], which holds the audio
    /// tag rate; `to_media_info` moves this one into `VideoInfo::bitrate`.
    pub video_bitrate: u32,
}

/// The fields of a media view model that [`RawMediaRecordDto::from_media`] reads.
///
/// Upstream's `FromMediaViewModel(MediaViewModel)` takes the view model directly. The model layer
/// cannot name that type (`MediaViewModel` arrives in P5-B3), so the dependency is inverted: the
/// P5-B3 view model implements this trait and `from_media` takes `&impl MediaRecordSource`.
pub trait MediaRecordSource {
    /// `MediaViewModel.Location`.
    fn location(&self) -> &str;
    /// `MediaViewModel.Name`.
    fn name(&self) -> &str;
    /// `MediaViewModel.MediaType`.
    fn media_type(&self) -> MediaPlaybackType;
    /// `MediaViewModel.DateAdded`.
    fn date_added(&self) -> DateTimeOffset;
    /// `MediaViewModel.Duration` — the effective duration, music tags first.
    fn duration(&self) -> TimeSpan;
    /// `MediaViewModel.MediaInfo`.
    fn media_info(&self) -> &MediaInfo;
}

impl RawMediaRecordDto {
    /// Builds the record for a media item (`FromMediaViewModel(MediaViewModel)`).
    ///
    /// Every field is copied from both tag sets regardless of media type, exactly as upstream
    /// does: a music row can carry video tags and vice versa. The one type-dependent field is
    /// `year`, which is taken from the tag set selected by `media_type`.
    ///
    /// `?Sized` so a `&dyn MediaRecordSource` (the playlist service's `Arc<dyn MediaRecordSource>` items) works
    /// without a concrete wrapper.
    #[must_use]
    pub fn from_media(media: &(impl MediaRecordSource + ?Sized)) -> Self {
        let media_type = media.media_type();
        let media_info = media.media_info();
        let music = &media_info.music_properties;
        let video = &media_info.video_properties;
        Self {
            path: media.location().to_string(),
            title: media.name().to_string(),
            media_type,
            date_added: media.date_added(),
            duration: media.duration(),
            year: if media_type == MediaPlaybackType::Music {
                music.year
            } else {
                video.year
            },
            artist: music.artist.clone(),
            album: music.album.clone(),
            album_artist: music.album_artist.clone(),
            composers: music.composers.clone(),
            genre: music.genre.clone(),
            track_number: music.track_number,
            bitrate: music.bitrate,
            subtitle: video.subtitle.clone(),
            producers: video.producers.clone(),
            writers: video.writers.clone(),
            width: video.width,
            height: video.height,
            video_bitrate: video.bitrate,
        }
    }

    /// Rebuilds [`MediaInfo`] from this row (`ToMediaInfo()`).
    ///
    /// - `Music`: [`MediaInfo::from_music`] from the music columns.
    /// - `Video`: [`MediaInfo::from_video`], with `VideoInfo::bitrate` taken from
    ///   [`Self::video_bitrate`] (the music `bitrate` column is ignored).
    /// - anything else (`Unknown`, `Image`, `Playlist`): title, year and duration are stamped onto
    ///   both tag sets by [`MediaInfo::with_metadata`], and all tag columns are dropped.
    ///
    /// `date_added` is **not** carried into `MediaInfo`: upstream keeps it on the view model, next
    /// to the media info rather than inside it.
    #[must_use]
    pub fn to_media_info(&self) -> MediaInfo {
        if self.media_type == MediaPlaybackType::Music {
            return MediaInfo::from_music(MusicInfo {
                title: self.title.clone(),
                artist: self.artist.clone(),
                album: self.album.clone(),
                album_artist: self.album_artist.clone(),
                composers: self.composers.clone(),
                genre: self.genre.clone(),
                track_number: self.track_number,
                year: self.year,
                duration: self.duration,
                bitrate: self.bitrate,
            });
        }

        if self.media_type == MediaPlaybackType::Video {
            return MediaInfo::from_video(VideoInfo {
                title: self.title.clone(),
                subtitle: self.subtitle.clone(),
                producers: self.producers.clone(),
                writers: self.writers.clone(),
                year: self.year,
                duration: self.duration,
                width: self.width,
                height: self.height,
                bitrate: self.video_bitrate,
                show_name: String::new(),
                season: String::new(),
                episode: String::new(),
            });
        }

        MediaInfo::with_metadata(self.media_type, &self.title, self.year, self.duration)
    }
}

/// A durable user playlist (`PlaylistRecordDto`). **JSON contract** — see module docs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct PlaylistRecordDto {
    /// Playlist id; also the `playlists.id` primary key.
    pub id: String,
    /// Name shown in the UI.
    pub display_name: String,
    /// When the playlist last changed (newest first in SQLite). `playlists.last_updated` stores
    /// [`DateTimeOffset::utc_ticks`].
    pub last_updated: DateTimeOffset,
    /// The playlist's items in sort order. Defaults to empty, never null.
    pub items: Vec<RawMediaRecordDto>,
}

/// A persisted recent entry, optionally enriched with the library record of a single media item
/// (`RecentEntryDto`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RecentEntryDto {
    /// Dedupe key: `QueueOrigin::get_entry_id` (`"{kind}|{normalized}"`).
    pub id: String,
    /// What the entry points at.
    pub kind: RecentItemKind,
    /// Origin source id (media location, folder path, playlist id, album/artist key).
    pub source_id: String,
    /// Display title.
    pub title: String,
    /// Optional subtitle or caption.
    pub subtitle: Option<String>,
    /// Optional WinRT access token from the Windows app; kept for schema compatibility, `None` on
    /// Linux.
    pub token: Option<String>,
    /// When the entry was last played. `recent_entries.last_played` stores [`DateTimeOffset::utc_ticks`].
    pub last_played: DateTimeOffset,
    /// Cached library metadata joined from `media_records` for `SingleMedia` entries. In upstream's
    /// SQL this is only populated when the entry is `SingleMedia` **and** a `media_records` row
    /// exists for `source_id`; `None` otherwise.
    pub media_record: Option<RawMediaRecordDto>,
}

/// One row of the music library cache (`MusicCacheRecordDto`).
///
/// The music half of [`RawMediaRecordDto`] plus the cache's folder list: no media type (the table
/// query filters by it) and no video columns.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MusicCacheRecordDto {
    /// Canonical media location.
    pub path: String,
    /// Display title.
    pub title: String,
    /// When the item was added to the library (`date_added` = [`DateTimeOffset::utc_ticks`]).
    pub date_added: DateTimeOffset,
    /// Track length (`duration_ticks` = [`TimeSpan::ticks`]).
    pub duration: TimeSpan,
    /// Release year.
    pub year: u32,
    /// Contributing artist.
    pub artist: String,
    /// Album name.
    pub album: String,
    /// Album artist.
    pub album_artist: String,
    /// Composers, comma-joined.
    pub composers: String,
    /// Genre, comma-joined.
    pub genre: String,
    /// One-based track number.
    pub track_number: u32,
    /// Bit rate in bits per second.
    pub bitrate: u32,
}

/// One row of the video library cache (`VideoCacheRecordDto`).
///
/// The video half of [`RawMediaRecordDto`], with the cache's `video_bitrate` column.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct VideoCacheRecordDto {
    /// Canonical media location.
    pub path: String,
    /// Display title.
    pub title: String,
    /// When the item was added to the library (`date_added` = [`DateTimeOffset::utc_ticks`]).
    pub date_added: DateTimeOffset,
    /// Video length (`duration_ticks` = [`TimeSpan::ticks`]).
    pub duration: TimeSpan,
    /// Release year.
    pub year: u32,
    /// Subtitle.
    pub subtitle: String,
    /// Producers, comma-joined.
    pub producers: String,
    /// Writers, comma-joined.
    pub writers: String,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Bit rate in bits per second.
    pub video_bitrate: u32,
}

/// What a cache load read from SQLite (`RawCacheLoadResultDto`).
///
/// The cache is valid only when its stored folder list still matches the configured library
/// folders; `folder_paths` is what the database layer compares against.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawCacheLoadResultDto {
    /// Folder paths recorded alongside the cached rows.
    pub folder_paths: Vec<String>,
    /// The cached rows.
    pub records: Vec<RawMediaRecordDto>,
}

impl RawCacheLoadResultDto {
    /// True when the cached folder list no longer matches `current_folders` (`AreLibraryPathsChanged`).
    ///
    /// The cache is keyed to the folders that produced it: adding, removing, renaming or replacing a library
    /// folder makes every row suspect, so the caller rescans instead of trusting the snapshot. The comparison is
    /// by count plus membership, which is upstream's `Count` check followed by
    /// `cachedPath => paths.Contains(cachedPath, OrdinalIgnoreCase)`. With the counts equal, "every cached path
    /// is in `current_folders`" is the same as set equality.
    ///
    /// Case folding is Unicode `to_lowercase`, the same rule [`Located`](crate::models::library::Located) uses for
    /// its location index: it matches .NET's ordinal-ignore-case comparison for the ASCII paths that reach it and
    /// diverges only for a handful of characters (documented on `LocationIndex`).
    ///
    /// An empty cache against an empty folder list is *not* changed; an empty cache against a configured folder
    /// list is, so a first run with folders set scans rather than reporting an empty fresh library.
    #[must_use]
    pub fn folder_paths_changed(&self, current_folders: &[String]) -> bool {
        if self.folder_paths.len() != current_folders.len() {
            return true;
        }
        let current: Vec<String> = current_folders.iter().map(|path| path.to_lowercase()).collect();
        self.folder_paths
            .iter()
            .any(|cached| !current.contains(&cached.to_lowercase()))
    }

    /// True when there is nothing cached (`Records.Count == 0` in upstream's caller).
    ///
    /// Upstream treats an empty record list as "no cache" before it even compares folders, so a fresh database
    /// never skips its first scan.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

/// One saved playback position (`MediaPlaybackProgress`).
///
/// Upstream is a mutable record with a parameterless constructor that yields
/// `("", TimeSpan.Zero)`; [`Default`] is that constructor.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct MediaPlaybackProgress {
    /// Media location the position belongs to.
    pub location: String,
    /// How far playback had got. `playback_progress.position_ticks` stores [`TimeSpan::ticks`].
    pub position: TimeSpan,
}

impl MediaPlaybackProgress {
    /// Creates a progress entry.
    #[must_use]
    pub fn new(location: impl Into<String>, position: TimeSpan) -> Self {
        Self {
            location: location.into(),
            position,
        }
    }
}

/// A value bound to a SQL parameter (`object Value` in `SqlParameterDto`).
///
/// Upstream stores an arbitrary CLR object in `SqlParameterDto.Value`, defaulting to `DBNull`.
/// The port enumerates the value kinds the database layer actually binds so the binder in P3 is an
/// exhaustive match rather than a downcast chain.
///
/// `Real` holds an `f64`, so the type is `PartialEq` but not `Eq` — the same trade-off as `f64` itself.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "Type", content = "Value")]
pub enum SqlValue {
    /// SQL `NULL` (`DBNull.Value`, the default).
    #[default]
    Null,
    /// A 64-bit integer (covers the `uint` and enum-as-`int` columns).
    Integer(i64),
    /// A floating-point number.
    Real(f64),
    /// A text value.
    Text(String),
    /// A blob.
    Blob(Vec<u8>),
}

impl SqlValue {
    /// True for [`SqlValue::Null`].
    #[must_use]
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }
}

impl From<i64> for SqlValue {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}

impl From<i32> for SqlValue {
    fn from(value: i32) -> Self {
        Self::Integer(i64::from(value))
    }
}

impl From<u32> for SqlValue {
    fn from(value: u32) -> Self {
        Self::Integer(i64::from(value))
    }
}

impl From<bool> for SqlValue {
    fn from(value: bool) -> Self {
        Self::Integer(i64::from(value))
    }
}

impl From<&str> for SqlValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

impl From<String> for SqlValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

/// A named SQL parameter (`SqlParameterDto`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct SqlParameter {
    /// Parameter name including its sigil, e.g. `"@mt"`.
    pub name: String,
    /// Bound value; `SqlValue::Null` when not set.
    pub value: SqlValue,
}

impl SqlParameter {
    /// Creates a parameter with a value.
    #[must_use]
    pub fn new(name: impl Into<String>, value: impl Into<SqlValue>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_row_uses_the_video_bitrate_not_the_music_one() {
        let row = RawMediaRecordDto {
            title: "Clip".to_string(),
            media_type: MediaPlaybackType::Video,
            duration: TimeSpan::from_minutes(10),
            year: 2024,
            bitrate: 111,
            video_bitrate: 222,
            width: 3840,
            height: 2160,
            ..RawMediaRecordDto::default()
        };

        let info = row.to_media_info();
        assert_eq!(info.media_type, MediaPlaybackType::Video);
        assert_eq!(info.video_properties.bitrate, 222);
        assert_eq!(info.video_properties.width, 3840);
        assert_eq!(info.video_properties.subtitle, "");
        assert_eq!(info.music_properties, MusicInfo::default());
    }

    #[test]
    fn music_row_ignores_video_columns_and_round_trips() {
        let row = RawMediaRecordDto {
            title: "Midnight City".to_string(),
            media_type: MediaPlaybackType::Music,
            duration: TimeSpan::from_minutes(4),
            year: 2011,
            artist: "M83".to_string(),
            album: "Hurry Up, We're Dreaming".to_string(),
            track_number: 1,
            bitrate: 960_000,
            width: 1920,
            video_bitrate: 555,
            ..RawMediaRecordDto::default()
        };

        let info = row.to_media_info();
        assert_eq!(info.media_type, MediaPlaybackType::Music);
        assert_eq!(info.music_properties.artist, "M83");
        assert_eq!(info.music_properties.track_number, 1);
        assert_eq!(info.music_properties.bitrate, 960_000);
        assert_eq!(
            info.video_properties,
            VideoInfo::default(),
            "music rows drop video columns"
        );
    }

    /// A minimal `MediaRecordSource`, standing in for `MediaViewModel` until P5-B3.
    struct TestMedia {
        location: String,
        name: String,
        media_type: MediaPlaybackType,
        date_added: DateTimeOffset,
        duration: TimeSpan,
        media_info: MediaInfo,
    }

    impl MediaRecordSource for TestMedia {
        fn location(&self) -> &str {
            &self.location
        }

        fn name(&self) -> &str {
            &self.name
        }

        fn media_type(&self) -> MediaPlaybackType {
            self.media_type
        }

        fn date_added(&self) -> DateTimeOffset {
            self.date_added
        }

        fn duration(&self) -> TimeSpan {
            self.duration
        }

        fn media_info(&self) -> &MediaInfo {
            &self.media_info
        }
    }

    #[test]
    fn other_media_types_fall_back_to_title_year_and_duration() {
        let row = RawMediaRecordDto {
            title: "Cover".to_string(),
            media_type: MediaPlaybackType::Image,
            duration: TimeSpan::from_secs(5),
            year: 2020,
            artist: "dropped".to_string(),
            ..RawMediaRecordDto::default()
        };

        let info = row.to_media_info();
        assert_eq!(info.media_type, MediaPlaybackType::Image);
        assert_eq!(info.music_properties.title, "Cover");
        assert_eq!(info.video_properties.title, "Cover");
        assert_eq!(info.music_properties.year, 2020);
        assert_eq!(info.video_properties.duration, TimeSpan::from_secs(5));
        assert_eq!(
            info.music_properties.artist, "",
            "tag columns are dropped for other types"
        );
        assert_eq!(info.music_properties.track_number, 0);
    }

    #[test]
    fn from_media_takes_the_year_from_the_active_tag_set() {
        let mut info = MediaInfo::new(MediaPlaybackType::Music);
        info.music_properties.year = 2011;
        info.video_properties.year = 1999;
        info.music_properties.artist = "M83".to_string();
        info.video_properties.subtitle = "sub".to_string();

        let media = TestMedia {
            location: "C:\\Music\\track.flac".to_string(),
            name: "Midnight City".to_string(),
            media_type: MediaPlaybackType::Music,
            date_added: DateTimeOffset::UNIX_EPOCH,
            duration: TimeSpan::from_minutes(4),
            media_info: info,
        };
        let row = RawMediaRecordDto::from_media(&media);
        assert_eq!(row.year, 2011);
        assert_eq!(row.path, "C:\\Music\\track.flac");
        assert_eq!(row.artist, "M83");
        assert_eq!(
            row.subtitle, "sub",
            "video columns are copied even for music rows"
        );

        let video_media = TestMedia {
            media_type: MediaPlaybackType::Video,
            ..media
        };
        let video_row = RawMediaRecordDto::from_media(&video_media);
        assert_eq!(video_row.year, 1999);
    }

    #[test]
    fn defaults_match_the_csharp_initializers() {
        let playlist = PlaylistRecordDto::default();
        assert_eq!(playlist.id, "");
        assert_eq!(playlist.display_name, "");
        assert_eq!(playlist.last_updated, DateTimeOffset::MIN);
        assert!(playlist.items.is_empty());

        let recent = RecentEntryDto::default();
        assert_eq!(recent.kind, RecentItemKind::SingleMedia);
        assert_eq!(recent.subtitle, None);
        assert_eq!(recent.token, None);
        assert_eq!(recent.media_record, None);

        let progress = MediaPlaybackProgress::default();
        assert_eq!(progress.location, "");
        assert_eq!(progress.position, TimeSpan::ZERO);

        let parameter = SqlParameter::default();
        assert_eq!(parameter.name, "");
        assert!(parameter.value.is_null());
    }

    #[test]
    fn sql_value_conversions_cover_the_bound_column_types() {
        assert_eq!(SqlValue::from(-1_i64), SqlValue::Integer(-1));
        assert_eq!(
            SqlValue::from(MediaPlaybackType::Music.as_i32()),
            SqlValue::Integer(1)
        );
        assert_eq!(SqlValue::from(960_000_u32), SqlValue::Integer(960_000));
        assert_eq!(SqlValue::from(true), SqlValue::Integer(1));
        assert_eq!(SqlValue::from("text"), SqlValue::Text("text".to_string()));
        assert!(SqlValue::Null.is_null());
        assert!(!SqlValue::Integer(0).is_null());
    }

    #[test]
    fn cache_load_result_is_stale_when_the_folder_list_changes() {
        let folders = vec![r"C:\Music".to_string(), r"D:\Audio".to_string()];
        let record = RawMediaRecordDto {
            path: r"C:\Music\a.mp3".to_string(),
            ..RawMediaRecordDto::default()
        };
        let fresh = RawCacheLoadResultDto {
            folder_paths: folders.clone(),
            records: vec![record.clone()],
        };
        assert!(!fresh.folder_paths_changed(&folders));
        assert!(!fresh.is_empty());

        // Order does not matter: the comparison is by membership, like `Contains(..., OrdinalIgnoreCase)`.
        assert!(!fresh.folder_paths_changed(&[r"D:\Audio".to_string(), r"C:\Music".to_string()]));

        // Case does not matter either.
        assert!(!fresh.folder_paths_changed(&[r"c:\music".to_string(), r"d:\AUDIO".to_string()]));

        // Count differs.
        assert!(fresh.folder_paths_changed(&[r"C:\Music".to_string()]));
        // Same count, different folder.
        assert!(fresh.folder_paths_changed(&[r"C:\Music".to_string(), r"E:\Other".to_string()]));

        // A cache with rows but no folders recorded is stale against a configured list.
        let unkeyed = RawCacheLoadResultDto {
            folder_paths: Vec::new(),
            records: vec![record],
        };
        assert!(unkeyed.folder_paths_changed(&folders));
        // ... and not stale against an empty list (nothing configured, nothing cached).
        assert!(!RawCacheLoadResultDto::default().folder_paths_changed(&[]));

        // Empty records means "no cache" even when the folders still match.
        let empty = RawCacheLoadResultDto {
            folder_paths: folders.clone(),
            records: Vec::new(),
        };
        assert!(empty.is_empty());
        assert!(!empty.folder_paths_changed(&folders));
    }
}
