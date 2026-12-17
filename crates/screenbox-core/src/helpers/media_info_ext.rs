//! Selective metadata merge (`Screenbox.Core/Helpers/MediaInfoExtensions.cs`).
//!
//! A media item's metadata arrives from several places at different times: the filename when the file is
//! discovered, the container tags when it is probed, live metadata from libvlc when it starts playing, and whatever
//! is already in the library. Each source is incomplete. The merge rule is "first non-empty value wins, with
//! `target` taking precedence", so merging a partially-known item into a well-known one never erases a field, and
//! merging the other way round fills the gaps.
//!
//! "Empty" is per field type: `Unknown` for the media type, `0` for numbers, [`DateTimeOffset::MIN`] for the
//! modification date, `None` for the artwork URI, `""` for strings, and a non-positive [`TimeSpan`] for durations.
//!
//! Both tag sets are merged even though only one is meaningful for the item's type, because the type itself may
//! come from the other side of the merge: a file first indexed as music can turn out to be a video, and the tags
//! read so far must survive that.

use crate::enums::MediaPlaybackType;
use crate::models::{MediaInfo, MusicInfo, VideoInfo};
use crate::time::{DateTimeOffset, TimeSpan};

/// Merges `source`'s populated fields into `target`, keeping every field `target` already has
/// (`MediaInfoExtensions.MergeSelective`).
///
/// Returns a new value; neither argument is modified.
#[must_use]
pub fn merge_selective(target: &MediaInfo, source: &MediaInfo) -> MediaInfo {
    let media_type = if target.media_type != MediaPlaybackType::Unknown {
        target.media_type
    } else {
        source.media_type
    };

    let music = MusicInfo {
        title: prefer_str(&target.music_properties.title, &source.music_properties.title),
        artist: prefer_str(&target.music_properties.artist, &source.music_properties.artist),
        album: prefer_str(&target.music_properties.album, &source.music_properties.album),
        album_artist: prefer_str(
            &target.music_properties.album_artist,
            &source.music_properties.album_artist,
        ),
        composers: prefer_str(
            &target.music_properties.composers,
            &source.music_properties.composers,
        ),
        genre: prefer_str(&target.music_properties.genre, &source.music_properties.genre),
        track_number: prefer_positive(
            target.music_properties.track_number,
            source.music_properties.track_number,
        ),
        year: prefer_positive(target.music_properties.year, source.music_properties.year),
        duration: prefer_duration(target.music_properties.duration, source.music_properties.duration),
        bitrate: prefer_positive(target.music_properties.bitrate, source.music_properties.bitrate),
    };

    let video = VideoInfo {
        title: prefer_str(&target.video_properties.title, &source.video_properties.title),
        subtitle: prefer_str(
            &target.video_properties.subtitle,
            &source.video_properties.subtitle,
        ),
        producers: prefer_str(
            &target.video_properties.producers,
            &source.video_properties.producers,
        ),
        writers: prefer_str(&target.video_properties.writers, &source.video_properties.writers),
        duration: prefer_duration(target.video_properties.duration, source.video_properties.duration),
        year: prefer_positive(target.video_properties.year, source.video_properties.year),
        width: prefer_positive(target.video_properties.width, source.video_properties.width),
        height: prefer_positive(target.video_properties.height, source.video_properties.height),
        bitrate: prefer_positive(target.video_properties.bitrate, source.video_properties.bitrate),
        show_name: prefer_str(
            &target.video_properties.show_name,
            &source.video_properties.show_name,
        ),
        season: prefer_str(&target.video_properties.season, &source.video_properties.season),
        episode: prefer_str(&target.video_properties.episode, &source.video_properties.episode),
    };

    let mut merged = MediaInfo::new_full(media_type, music, video);
    merged.size = if target.size > 0 { target.size } else { source.size };
    merged.date_modified = if target.date_modified != DateTimeOffset::MIN {
        target.date_modified
    } else {
        source.date_modified
    };
    merged.artwork_uri = target.artwork_uri.clone().or_else(|| source.artwork_uri.clone());
    merged
}

fn prefer_str(target: &str, source: &str) -> String {
    if target.is_empty() {
        source.to_string()
    } else {
        target.to_string()
    }
}

fn prefer_positive(target: u32, source: u32) -> u32 {
    if target > 0 { target } else { source }
}

fn prefer_duration(target: TimeSpan, source: TimeSpan) -> TimeSpan {
    if target > TimeSpan::ZERO { target } else { source }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{MusicInfo, VideoInfo};

    #[test]
    fn an_empty_target_takes_every_field_from_the_source() {
        let source_music = MusicInfo {
            title: "Source Song".to_string(),
            artist: "Source Artist".to_string(),
            album: "Source Album".to_string(),
            album_artist: "Source Album Artist".to_string(),
            composers: "Source Composer".to_string(),
            genre: "Rock".to_string(),
            track_number: 4,
            year: 2024,
            duration: TimeSpan::from_minutes(3),
            bitrate: 320_000,
        };
        let source_video = VideoInfo {
            title: "Source Video".to_string(),
            subtitle: "Source Subtitle".to_string(),
            producers: "Source Producer".to_string(),
            writers: "Source Writer".to_string(),
            duration: TimeSpan::from_minutes(120),
            year: 2023,
            width: 1920,
            height: 1080,
            bitrate: 6_000_000,
            show_name: "Source Show".to_string(),
            season: "Season 1".to_string(),
            episode: "Episode 2".to_string(),
        };
        let mut source = MediaInfo::new_full(MediaPlaybackType::Video, source_music, source_video);
        source.size = 2_000_000_000;
        source.date_modified = DateTimeOffset::MIN;
        source.artwork_uri = Some("https://example.com/cover.jpg".to_string());

        let merged = merge_selective(&MediaInfo::new(MediaPlaybackType::Unknown), &source);

        assert_eq!(merged.media_type, MediaPlaybackType::Video);
        assert_eq!(merged.size, 2_000_000_000);
        assert_eq!(merged.date_modified, DateTimeOffset::MIN);
        assert_eq!(
            merged.artwork_uri.as_deref(),
            Some("https://example.com/cover.jpg")
        );

        assert_eq!(merged.music_properties.title, "Source Song");
        assert_eq!(merged.music_properties.artist, "Source Artist");
        assert_eq!(merged.music_properties.album, "Source Album");
        assert_eq!(merged.music_properties.album_artist, "Source Album Artist");
        assert_eq!(merged.music_properties.composers, "Source Composer");
        assert_eq!(merged.music_properties.genre, "Rock");
        assert_eq!(merged.music_properties.track_number, 4);
        assert_eq!(merged.music_properties.year, 2024);
        assert_eq!(merged.music_properties.duration, TimeSpan::from_minutes(3));
        assert_eq!(merged.music_properties.bitrate, 320_000);

        assert_eq!(merged.video_properties.title, "Source Video");
        assert_eq!(merged.video_properties.subtitle, "Source Subtitle");
        assert_eq!(merged.video_properties.producers, "Source Producer");
        assert_eq!(merged.video_properties.writers, "Source Writer");
        assert_eq!(merged.video_properties.duration, TimeSpan::from_minutes(120));
        assert_eq!(merged.video_properties.year, 2023);
        assert_eq!(merged.video_properties.width, 1920);
        assert_eq!(merged.video_properties.height, 1080);
        assert_eq!(merged.video_properties.bitrate, 6_000_000);
        assert_eq!(merged.video_properties.show_name, "Source Show");
        assert_eq!(merged.video_properties.season, "Season 1");
        assert_eq!(merged.video_properties.episode, "Episode 2");
    }

    #[test]
    fn a_populated_target_keeps_its_fields_and_fills_only_the_gaps() {
        let target_music = MusicInfo {
            title: "Target Song".to_string(),
            artist: "Target Artist".to_string(),
            album: "Target Album".to_string(),
            bitrate: 256_000,
            ..MusicInfo::default()
        };
        let target_video = VideoInfo {
            title: "Target Movie".to_string(),
            producers: "Target Producer".to_string(),
            writers: "Target Writer".to_string(),
            bitrate: 5_000_000,
            width: 1920,
            height: 1080,
            ..VideoInfo::default()
        };
        let mut target = MediaInfo::new_full(MediaPlaybackType::Video, target_music, target_video);
        target.size = 1_000_000_000;
        target.date_modified = DateTimeOffset::MIN;
        target.artwork_uri = Some("https://example.com/target.jpg".to_string());

        let source_music = MusicInfo {
            artist: "Different Artist".to_string(),
            genre: "Electronic".to_string(),
            ..MusicInfo::default()
        };
        let source_video = VideoInfo {
            show_name: "Sci-Fi Show".to_string(),
            season: "Season 2".to_string(),
            episode: "Episode 5".to_string(),
            ..VideoInfo::default()
        };
        let mut source = MediaInfo::new_full(MediaPlaybackType::Music, source_music, source_video);
        source.artwork_uri = Some("https://example.com/source.jpg".to_string());

        let merged = merge_selective(&target, &source);

        assert_eq!(merged.media_type, MediaPlaybackType::Video);
        assert_eq!(merged.size, 1_000_000_000);
        assert_eq!(merged.date_modified, DateTimeOffset::MIN);
        assert_eq!(
            merged.artwork_uri.as_deref(),
            Some("https://example.com/target.jpg")
        );

        assert_eq!(merged.music_properties.title, "Target Song");
        assert_eq!(merged.music_properties.artist, "Target Artist");
        assert_eq!(merged.music_properties.album, "Target Album");
        assert_eq!(merged.music_properties.genre, "Electronic");
        assert_eq!(merged.music_properties.bitrate, 256_000);

        assert_eq!(merged.video_properties.title, "Target Movie");
        assert_eq!(merged.video_properties.producers, "Target Producer");
        assert_eq!(merged.video_properties.writers, "Target Writer");
        assert_eq!(merged.video_properties.bitrate, 5_000_000);
        assert_eq!(merged.video_properties.width, 1920);
        assert_eq!(merged.video_properties.height, 1080);
        assert_eq!(merged.video_properties.show_name, "Sci-Fi Show");
        assert_eq!(merged.video_properties.season, "Season 2");
        assert_eq!(merged.video_properties.episode, "Episode 5");
    }

    #[test]
    fn merging_is_idempotent() {
        let mut target = MediaInfo::new(MediaPlaybackType::Music);
        target.music_properties.title = "Song".to_string();
        let mut source = MediaInfo::new(MediaPlaybackType::Music);
        source.music_properties.artist = "Artist".to_string();

        let once = merge_selective(&target, &source);
        let twice = merge_selective(&once, &source);

        assert_eq!(once, twice);
    }
}
