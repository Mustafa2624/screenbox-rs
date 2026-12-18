//! Metadata extraction for libvlc playback items (`VlcMetadataService` + `VlcMediaExtensions.GetMediaInfo`).
//!
//! Upstream reads metadata from a live `LibVLCSharp.Media` after making sure it has been parsed. The port keeps
//! the same flow and mapping, isolated behind the private `MetaSource` trait so the pure mapping can be tested
//! without libvlc:
//!
//! * [`VlcMetadataService::get_media_info`] downcasts the [`PlaybackMetadataItem`] to [`VlcPlaybackItem`] and
//!   returns `None` for anything else (upstream throws `NotSupportedException`; the core trait documents this
//!   deviation).
//! * If the media is not parsed yet, it waits for parsing through
//!   [`parse_and_wait`](crate::player::vlc_media::parse_and_wait) with upstream's 10 s timeout, honouring the
//!   cancellation token.
//! * A media that is still not parsed, not playing and has no tracks yields `None`; otherwise
//!   `build_media_info` produces the [`MediaInfo`].
//!
//! 4.x dropped `ParsedStatus` and `Media.State`, so on that backend "parsed done" is `is_parsed()` and "playing"
//! is never true through the media query; the three-way checks still behave like upstream once 4.x is playing,
//! because parsed tracks are then present.

use core::ffi::c_int;
use std::str::FromStr;

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::is_non_file_uri;
use screenbox_core::models::{MediaInfo, MusicInfo, SessionId, VideoInfo};
use screenbox_core::services::{PlaybackMetadataItem, PlaybackMetadataService};
use screenbox_core::time::{DateTimeOffset, TimeSpan};

use crate::abi::types::{meta, parsed_status, track_type};
use crate::handle::{Media, PlayerState, VlcTrackInfo};
use crate::player::VlcPlaybackItem;

/// Upstream's `DefaultParseTimeout` (`TimeSpan.FromSeconds(10)`).
pub const DEFAULT_PARSE_TIMEOUT: TimeSpan = TimeSpan::from_secs(10);

/// Backend-independent metadata source, implemented by [`handle::Media`](Media) and a test fake.
trait MetaSource {
    fn is_parsed(&self) -> bool;
    /// `ParsedStatus == Done`; on 4.x, which has no parsed status query, `is_parsed()`.
    fn parse_complete(&self) -> bool;
    /// `State == Playing`; false on 4.x, which removed the media state query.
    fn is_playing(&self) -> bool;
    fn tracks(&self) -> Vec<VlcTrackInfo>;
    fn duration_us(&self) -> i64;
    fn meta(&self, meta: c_int) -> Option<String>;
    fn mrl(&self) -> String;
    fn parse_and_wait(&self, timeout: TimeSpan, token: &CancellationToken) -> bool;
}

impl MetaSource for Media {
    fn is_parsed(&self) -> bool {
        Media::is_parsed(self)
    }

    fn parse_complete(&self) -> bool {
        match Media::parsed_status(self) {
            Some(status) => status == parsed_status::DONE,
            // 4.x removed `libvlc_media_get_parsed_status`; parsed is the is_parsed flag.
            None => Media::is_parsed(self),
        }
    }

    fn is_playing(&self) -> bool {
        Media::state(self) == Some(PlayerState::Playing)
    }

    fn tracks(&self) -> Vec<VlcTrackInfo> {
        Media::tracks(self)
    }

    fn duration_us(&self) -> i64 {
        Media::duration_us(self)
    }

    fn meta(&self, key: c_int) -> Option<String> {
        Media::meta(self, key)
    }

    fn mrl(&self) -> String {
        Media::mrl(self)
    }

    fn parse_and_wait(&self, timeout: TimeSpan, token: &CancellationToken) -> bool {
        crate::player::vlc_media::parse_and_wait(self, timeout, token)
    }
}

/// Reads metadata from libvlc media (`VlcMetadataService`).
#[derive(Debug, Clone, Copy, Default)]
pub struct VlcMetadataService;

impl VlcMetadataService {
    /// Creates the service.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl PlaybackMetadataService for VlcMetadataService {
    fn get_media_info(
        &self,
        item: &dyn PlaybackMetadataItem,
        cancellation_token: &CancellationToken,
    ) -> Option<MediaInfo> {
        if cancellation_token.is_cancelled() {
            return None;
        }
        let item = item.as_any().downcast_ref::<VlcPlaybackItem>()?;
        get_media_info_from_source(item.media(), cancellation_token)
    }
}

/// Upstream's `GetMediaInfoInternalAsync` over an abstract source.
fn get_media_info_from_source(
    source: &dyn MetaSource,
    cancellation_token: &CancellationToken,
) -> Option<MediaInfo> {
    if !source.is_parsed() || !source.parse_complete() {
        let _ = source.parse_and_wait(DEFAULT_PARSE_TIMEOUT, cancellation_token);
    }

    if cancellation_token.is_cancelled() {
        return None;
    }

    if !source.parse_complete() && !source.is_playing() && source.tracks().is_empty() {
        return None;
    }

    Some(build_media_info(source))
}

/// Port of `VlcMediaExtensions.GetMediaInfo`.
fn build_media_info(source: &dyn MetaSource) -> MediaInfo {
    let tracks = source.tracks();
    let mut has_video_track = false;
    let mut video_width = 0u32;
    let mut video_height = 0u32;
    let mut video_bitrate = 0u32;
    let mut audio_bitrate = 0u32;

    for track in &tracks {
        match track.kind {
            track_type::VIDEO => {
                has_video_track = true;
                if video_width == 0 && track.width > 0 {
                    video_width = track.width;
                    video_height = track.height;
                }
                if video_bitrate == 0 && track.bitrate > 0 {
                    video_bitrate = track.bitrate;
                }
            }
            track_type::AUDIO if audio_bitrate == 0 && track.bitrate > 0 => {
                audio_bitrate = track.bitrate;
            }
            _ => {}
        }
    }

    let media_type = if has_video_track {
        MediaPlaybackType::Video
    } else if source.parse_complete() || source.is_playing() || !tracks.is_empty() {
        MediaPlaybackType::Music
    } else {
        MediaPlaybackType::Unknown
    };

    let duration_us = source.duration_us();
    let duration = if duration_us > 0 {
        TimeSpan::from_micros(duration_us)
    } else {
        TimeSpan::ZERO
    };

    let mrl = source.mrl();
    let title = normalize_title(source.meta(meta::TITLE).as_deref(), &mrl);
    let artist = source.meta(meta::ARTIST).unwrap_or_default();
    let album = source.meta(meta::ALBUM).unwrap_or_default();
    let album_artist = source.meta(meta::ALBUM_ARTIST).unwrap_or_default();
    let genre = source.meta(meta::GENRE).unwrap_or_default();
    let track_number = parse_track_number(source.meta(meta::TRACK_NUMBER).as_deref());
    let year = parse_year(source.meta(meta::DATE).as_deref());
    let description = source.meta(meta::DESCRIPTION).unwrap_or_default();
    let show_name = source.meta(meta::SHOW_NAME).unwrap_or_default();
    let season = source.meta(meta::SEASON).unwrap_or_default();
    let episode = source.meta(meta::EPISODE).unwrap_or_default();
    let artwork_uri = source.meta(meta::ARTWORK_URL).filter(|url| is_non_file_uri(url));

    let music_info = MusicInfo {
        title: title.clone(),
        artist,
        album,
        album_artist,
        genre,
        track_number,
        year,
        duration,
        bitrate: audio_bitrate,
        ..MusicInfo::default()
    };

    let video_info = VideoInfo {
        title,
        subtitle: description,
        duration,
        year,
        width: video_width,
        height: video_height,
        bitrate: video_bitrate,
        show_name,
        season,
        episode,
        ..VideoInfo::default()
    };

    let mut info = MediaInfo::new_full(media_type, music_info, video_info);
    info.artwork_uri = artwork_uri;
    info
}

/// `NormalizeTitle`: blank, GUID-shaped, or equal to the MRL's percent-decoded last segment → empty.
fn normalize_title(raw_title: Option<&str>, mrl: &str) -> String {
    let Some(raw_title) = raw_title else {
        return String::new();
    };
    if raw_title.trim().is_empty() {
        return String::new();
    }
    if SessionId::from_str(raw_title).is_ok() {
        return String::new();
    }
    if !mrl.is_empty()
        && let Some(segment) = last_mrl_segment(mrl)
    {
        let default_segment_name = percent_decode(segment);
        if raw_title == default_segment_name {
            return String::new();
        }
    }
    raw_title.to_string()
}

/// `ParseTrackNumber`: trimmed, text before the first `/`, trimmed, `uint.TryParse`.
fn parse_track_number(raw_track_number: Option<&str>) -> u32 {
    let Some(raw_track_number) = raw_track_number else {
        return 0;
    };
    let trimmed = raw_track_number.trim();
    if trimmed.is_empty() {
        return 0;
    }
    let head = trimmed.split_once('/').map_or(trimmed, |(head, _)| head).trim();
    parse_u32_invariant(head).unwrap_or(0)
}

/// `ParseYear`: integer, then 4-char prefix, then `DateTimeOffset.TryParse`, else 0.
fn parse_year(raw_date: Option<&str>) -> u32 {
    let Some(raw_date) = raw_date else {
        return 0;
    };
    let trimmed = raw_date.trim();
    if trimmed.is_empty() {
        return 0;
    }
    if let Some(year) = parse_u32_invariant(trimmed) {
        return year;
    }
    if let Some(prefix) = trimmed.get(..4)
        && let Some(year) = parse_u32_invariant(prefix)
    {
        return year;
    }
    if let Ok(dto) = DateTimeOffset::from_str(raw_date) {
        let (year, ..) = dto.to_parts();
        return u32::try_from(year).unwrap_or(0);
    }
    0
}

/// `uint.TryParse(span, NumberStyles.Integer, InvariantCulture)`: ASCII digits with an optional leading `+`.
fn parse_u32_invariant(span: &str) -> Option<u32> {
    let span = span.strip_prefix('+').unwrap_or(span);
    if span.is_empty() || !span.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    span.parse::<u32>().ok()
}

/// The last path segment of an absolute URI, matching `Uri.Segments[^1]` for the cases libvlc MRLs use.
fn last_mrl_segment(mrl: &str) -> Option<&str> {
    let (_, rest) = split_scheme(mrl)?;
    if rest.is_empty() {
        return None;
    }
    let after_authority = if let Some(after_slashes) = rest.strip_prefix("//") {
        let end = after_slashes.find(['/', '?', '#']).unwrap_or(after_slashes.len());
        after_slashes.get(end..)?
    } else {
        rest
    };
    let path_end = after_authority.find(['?', '#']).unwrap_or(after_authority.len());
    let path = after_authority.get(..path_end)?;
    if path.is_empty() {
        return None;
    }
    if path == "/" {
        return Some("/");
    }
    if let Some(without_trailing) = path.strip_suffix('/') {
        let start = without_trailing.rfind('/').map_or(0, |index| index + 1);
        return path.get(start..);
    }
    let start = path.rfind('/').map_or(0, |index| index + 1);
    path.get(start..)
}

/// `Uri` scheme splitter (ASCII alpha, then alphanumerics/`+`/`-`/`.`, at most 64 chars).
fn split_scheme(text: &str) -> Option<(&str, &str)> {
    let colon = text.find(':')?;
    let scheme = text.get(..colon)?;
    if scheme.is_empty() || scheme.len() > 64 {
        return None;
    }
    let bytes = scheme.as_bytes();
    if !bytes[0].is_ascii_alphabetic() {
        return None;
    }
    if !bytes[1..]
        .iter()
        .all(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
    {
        return None;
    }
    Some((scheme, text.get(colon + 1..)?))
}

/// `Uri.UnescapeDataString`: decodes `%XX` escapes, leaving malformed sequences and invalid UTF-8 leniently.
fn percent_decode(input: &str) -> String {
    if !input.contains('%') {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
        {
            decoded.push((high << 4) | low);
            index += 3;
            continue;
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use screenbox_core::media_source::FileMediaSource;

    use super::*;

    #[derive(Default)]
    struct FakeState {
        is_parsed: bool,
        parse_done: bool,
        playing: bool,
        parse_succeeds: bool,
        tracks: Vec<VlcTrackInfo>,
        duration_us: i64,
        metas: Vec<(c_int, String)>,
        mrl: String,
    }

    struct FakeSource {
        state: Mutex<FakeState>,
        parse_calls: AtomicUsize,
        cancel_on_parse: AtomicBool,
    }

    impl FakeSource {
        fn new(state: FakeState) -> Self {
            Self {
                state: Mutex::new(state),
                parse_calls: AtomicUsize::new(0),
                cancel_on_parse: AtomicBool::new(false),
            }
        }
    }

    impl MetaSource for FakeSource {
        fn is_parsed(&self) -> bool {
            self.state.lock().expect("lock").is_parsed
        }

        fn parse_complete(&self) -> bool {
            self.state.lock().expect("lock").parse_done
        }

        fn is_playing(&self) -> bool {
            self.state.lock().expect("lock").playing
        }

        fn tracks(&self) -> Vec<VlcTrackInfo> {
            self.state.lock().expect("lock").tracks.clone()
        }

        fn duration_us(&self) -> i64 {
            self.state.lock().expect("lock").duration_us
        }

        fn meta(&self, key: c_int) -> Option<String> {
            self.state
                .lock()
                .expect("lock")
                .metas
                .iter()
                .find(|(meta, _)| *meta == key)
                .map(|(_, value)| value.clone())
        }

        fn mrl(&self) -> String {
            self.state.lock().expect("lock").mrl.clone()
        }

        fn parse_and_wait(&self, _timeout: TimeSpan, token: &CancellationToken) -> bool {
            self.parse_calls.fetch_add(1, Ordering::SeqCst);
            if self.cancel_on_parse.load(Ordering::SeqCst) {
                token.cancel();
            }
            let mut state = self.state.lock().expect("lock");
            if state.parse_succeeds {
                state.is_parsed = true;
                state.parse_done = true;
                true
            } else {
                false
            }
        }
    }

    fn video_track(width: u32, height: u32, bitrate: u32) -> VlcTrackInfo {
        VlcTrackInfo {
            kind: track_type::VIDEO,
            width,
            height,
            bitrate,
            ..VlcTrackInfo::default()
        }
    }

    fn audio_track(bitrate: u32) -> VlcTrackInfo {
        VlcTrackInfo {
            kind: track_type::AUDIO,
            bitrate,
            ..VlcTrackInfo::default()
        }
    }

    fn parsed_state() -> FakeState {
        FakeState {
            is_parsed: true,
            parse_done: true,
            parse_succeeds: true,
            ..FakeState::default()
        }
    }

    fn complete_source(state: FakeState) -> FakeSource {
        FakeSource::new(state)
    }

    #[test]
    fn a_video_file_maps_tracks_tags_and_metadata() {
        let mut state = parsed_state();
        state.tracks = vec![
            video_track(0, 0, 0),
            video_track(1920, 1080, 4_000_000),
            video_track(1280, 720, 1_000_000),
            audio_track(0),
            audio_track(192_000),
        ];
        state.duration_us = 12_000_000;
        state.mrl = "file:///tmp/movie.mp4".to_string();
        state.metas = vec![
            (meta::TITLE, "A Movie".to_string()),
            (meta::DESCRIPTION, "Tagline".to_string()),
            (meta::DATE, "2024".to_string()),
            (meta::SHOW_NAME, "Show".to_string()),
            (meta::SEASON, "2".to_string()),
            (meta::EPISODE, "5".to_string()),
            (meta::ARTWORK_URL, "https://example.com/art.jpg".to_string()),
        ];
        let info = build_media_info(&complete_source(state));

        assert_eq!(info.media_type, MediaPlaybackType::Video);
        let video = &info.video_properties;
        assert_eq!(video.title, "A Movie");
        assert_eq!(video.subtitle, "Tagline");
        assert_eq!(video.year, 2024);
        assert_eq!(video.duration, TimeSpan::from_micros(12_000_000));
        assert_eq!(video.width, 1920);
        assert_eq!(video.height, 1080);
        assert_eq!(video.bitrate, 4_000_000);
        assert_eq!(video.show_name, "Show");
        assert_eq!(video.season, "2");
        assert_eq!(video.episode, "5");
        assert_eq!(video.producers, "");
        assert_eq!(video.writers, "");
        // Both tag sets get title/year/duration; music bitrate comes from the first audio track.
        assert_eq!(info.music_properties.title, "A Movie");
        assert_eq!(info.music_properties.year, 2024);
        assert_eq!(info.music_properties.duration, TimeSpan::from_micros(12_000_000));
        assert_eq!(info.music_properties.bitrate, 192_000);
        assert_eq!(info.artwork_uri.as_deref(), Some("https://example.com/art.jpg"));
    }

    #[test]
    fn an_audio_file_maps_music_tags_and_track_number_and_year() {
        let mut state = parsed_state();
        state.tracks = vec![audio_track(320_000)];
        state.duration_us = 123_000_000;
        state.mrl = "file:///music/song.flac".to_string();
        state.metas = vec![
            (meta::TITLE, "Song".to_string()),
            (meta::ARTIST, "Artist".to_string()),
            (meta::ALBUM, "Album".to_string()),
            (meta::ALBUM_ARTIST, "Album Artist".to_string()),
            (meta::GENRE, "Rock".to_string()),
            (meta::TRACK_NUMBER, " 3 / 12 ".to_string()),
            (meta::DATE, "2021-07-01T00:00:00Z".to_string()),
        ];
        let info = build_media_info(&complete_source(state));

        assert_eq!(info.media_type, MediaPlaybackType::Music);
        assert_eq!(info.artwork_uri, None);
        let music = &info.music_properties;
        assert_eq!(music.title, "Song");
        assert_eq!(music.artist, "Artist");
        assert_eq!(music.album, "Album");
        assert_eq!(music.album_artist, "Album Artist");
        assert_eq!(music.genre, "Rock");
        assert_eq!(music.composers, "");
        assert_eq!(music.track_number, 3);
        assert_eq!(music.year, 2021);
        assert_eq!(music.duration, TimeSpan::from_micros(123_000_000));
        assert_eq!(music.bitrate, 320_000);
        assert_eq!(info.video_properties.width, 0);
        assert_eq!(info.video_properties.bitrate, 0);
    }

    #[test]
    fn media_type_falls_back_to_music_or_unknown() {
        // Parsed, no video track → Music.
        let info = build_media_info(&complete_source(FakeState {
            is_parsed: true,
            parse_done: true,
            ..FakeState::default()
        }));
        assert_eq!(info.media_type, MediaPlaybackType::Music);

        // Not parsed but has tracks → Music.
        let state = FakeState {
            tracks: vec![audio_track(128_000)],
            ..FakeState::default()
        };
        let info = build_media_info(&complete_source(state));
        assert_eq!(info.media_type, MediaPlaybackType::Music);

        // Playing, not parsed, no tracks → Music.
        let state = FakeState {
            playing: true,
            ..FakeState::default()
        };
        let info = build_media_info(&complete_source(state));
        assert_eq!(info.media_type, MediaPlaybackType::Music);

        // Nothing known → Unknown.
        let info = build_media_info(&complete_source(FakeState::default()));
        assert_eq!(info.media_type, MediaPlaybackType::Unknown);
    }

    #[test]
    fn duration_and_bitrates_ignore_unknown_values() {
        let mut state = parsed_state();
        state.tracks = vec![video_track(640, 480, 0), audio_track(0)];
        state.duration_us = -1;
        let info = build_media_info(&complete_source(state));
        assert_eq!(info.video_properties.duration, TimeSpan::ZERO);
        assert_eq!(info.video_properties.width, 640);
        assert_eq!(info.video_properties.height, 480);
        assert_eq!(info.video_properties.bitrate, 0);
        assert_eq!(info.music_properties.bitrate, 0);
    }

    #[test]
    fn title_is_normalized_for_blank_guid_and_mrl_segment() {
        let guid = "12345678-1234-1234-1234-123456789abc";
        assert_eq!(normalize_title(Some("   "), ""), "");
        assert_eq!(normalize_title(None, ""), "");
        assert_eq!(normalize_title(Some(guid), ""), "");
        assert_eq!(normalize_title(Some("My Song"), ""), "My Song");

        // The last MRL segment is percent-decoded before comparing (Ordinal).
        assert_eq!(
            normalize_title(Some("My Song.mp3"), "file:///music/My%20Song.mp3"),
            ""
        );
        assert_eq!(
            normalize_title(Some("My Song.mp3"), "file:///other/My%20Song.mp3"),
            ""
        );
        assert_eq!(
            normalize_title(Some("Different.mp3"), "file:///music/My%20Song.mp3"),
            "Different.mp3"
        );
        // An absolute HTTP URI works too; the query string is not part of the segment.
        assert_eq!(
            normalize_title(Some("stream.mp3"), "https://example.com/a/stream.mp3?token=1"),
            ""
        );
        // A relative path is not an absolute URI, so no segment comparison happens.
        assert_eq!(normalize_title(Some("song.mp3"), "music/song.mp3"), "song.mp3");
    }

    #[test]
    fn track_number_and_year_follow_upstream_parse_rules() {
        assert_eq!(parse_track_number(None), 0);
        assert_eq!(parse_track_number(Some("")), 0);
        assert_eq!(parse_track_number(Some("7")), 7);
        assert_eq!(parse_track_number(Some(" 04 / 12 ")), 4);
        assert_eq!(parse_track_number(Some("+3/10")), 3);
        assert_eq!(parse_track_number(Some("abc")), 0);
        assert_eq!(parse_track_number(Some("-1")), 0);
        assert_eq!(parse_track_number(Some("4294967296")), 0);

        assert_eq!(parse_year(None), 0);
        assert_eq!(parse_year(Some("  ")), 0);
        assert_eq!(parse_year(Some("2023")), 2023);
        assert_eq!(parse_year(Some("2022-05-01")), 2022);
        assert_eq!(parse_year(Some("1999-01-01T10:00:00+02:00")), 1999);
        assert_eq!(parse_year(Some("Unknown")), 0);
        // Non-ASCII prefixes must not panic and do not parse as a number.
        assert_eq!(parse_year(Some("éééé")), 0);
    }

    #[test]
    fn artwork_is_kept_only_for_absolute_non_file_uris() {
        for (url, expected) in [
            ("https://example.com/a.jpg", Some("https://example.com/a.jpg")),
            ("rtsp://host/art.png", Some("rtsp://host/art.png")),
            ("file:///tmp/a.jpg", None),
            ("relative/a.jpg", None),
            ("", None),
        ] {
            let mut state = parsed_state();
            state.metas = vec![(meta::ARTWORK_URL, url.to_string())];
            let info = build_media_info(&complete_source(state));
            assert_eq!(info.artwork_uri.as_deref(), expected, "url = {url:?}");
        }
    }

    #[test]
    fn parsing_runs_only_when_needed_and_respects_cancellation() {
        let source = FakeSource::new(FakeState {
            parse_succeeds: true,
            ..FakeState::default()
        });
        let token = CancellationToken::new();
        let info = get_media_info_from_source(&source, &token).expect("parsed info");
        assert_eq!(source.parse_calls.load(Ordering::SeqCst), 1);
        assert_eq!(info.media_type, MediaPlaybackType::Music);

        // Already parsed and done: no second parse.
        let info = get_media_info_from_source(&source, &token).expect("cached info");
        assert_eq!(source.parse_calls.load(Ordering::SeqCst), 1);
        assert_eq!(info.media_type, MediaPlaybackType::Music);

        // Cancellation during parse returns None even if the state was filled in.
        let source = FakeSource::new(FakeState::default());
        source.cancel_on_parse.store(true, Ordering::SeqCst);
        let token = CancellationToken::new();
        assert!(get_media_info_from_source(&source, &token).is_none());
        assert!(token.is_cancelled());

        // Parse fails and there are no tracks: unavailable.
        let source = FakeSource::new(FakeState::default());
        assert!(get_media_info_from_source(&source, &CancellationToken::new()).is_none());
        assert_eq!(source.parse_calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_playing_media_without_parse_status_still_yields_info() {
        let source = FakeSource::new(FakeState {
            playing: true,
            parse_succeeds: false,
            ..FakeState::default()
        });
        let info =
            get_media_info_from_source(&source, &CancellationToken::new()).expect("playing media is usable");
        assert_eq!(info.media_type, MediaPlaybackType::Music);
    }

    struct UnsupportedItem(FileMediaSource);

    impl PlaybackMetadataItem for UnsupportedItem {
        fn source(&self) -> &dyn screenbox_core::media_source::MediaSource {
            &self.0
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    #[test]
    fn an_unsupported_item_returns_none() {
        let item = UnsupportedItem(FileMediaSource::new("/tmp/a.mp4"));
        let service = VlcMetadataService::new();
        assert!(service.get_media_info(&item, &CancellationToken::new()).is_none());
        assert!(
            service
                .get_media_info(&item, &CancellationToken::cancelled())
                .is_none()
        );
    }
}
