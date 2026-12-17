//! M3U/M3U8 playlist expansion (`M3uPlaylistMediaSource`).
//!
//! The parsing rules follow upstream exactly:
//!
//! 1. Read the playlist bytes through the injected [`PlaylistReader`]. An unreadable playlist yields an empty
//!    list. UTF-8 is the default (`.m3u8` is explicitly UTF-8, and modern .NET's `Encoding.Default` for `.m3u` is
//!    UTF-8 too); a UTF-8/UTF-16/UTF-32 byte-order mark switches decoding.
//! 2. If the content contains `#EXT-X-TARGETDURATION` or `#EXT-X-STREAM-INF` (case-insensitive), it is an HLS
//!    adaptive-stream manifest and returns an empty list so the player opens it directly.
//! 3. Lines are split on `\n`, blank lines removed, and each remaining line trimmed.
//!    - `#EXTINF:<duration>[ <attrs>],<title>` sets the title (trimmed, empty → `None`) and duration for the next
//!      entry. The duration is parsed as a floating-point second count with the invariant culture; a missing
//!      comma, a non-number or a negative value leaves the duration unset. A value `0` is omitted on the item.
//!    - Other `#` lines are comments. They do not reset a pending `#EXTINF`.
//!    - Any other line is an entry. A Windows drive path or absolute POSIX path is a file path; a `file:` URI
//!      becomes a path; another absolute URI (`https:`, `rtsp:`, ...) stays a URI; anything else is resolved
//!      relative to the playlist's absolute directory (relative paths in a relative playlist are skipped, as
//!      upstream's `UriKind.Absolute` base construction fails). Dot segments are resolved and percent escapes
//!      decoded on resolved local paths.
//! 4. The entry is created through the same factory rules as [`super::MediaSourceFactory::create`]. Entries that
//!    cannot be resolved or created are skipped; the pending `#EXTINF` title/duration is reset after every entry
//!    line whether or not it produced an item.
//! 5. Cancellation is checked before every line and returns [`MediaSourceError::Cancelled`].

use std::fmt;
use std::sync::Arc;

use crate::enums::MediaPlaybackType;
use crate::helpers::CancellationToken;
use crate::time::{TICKS_PER_SECOND, TimeSpan};

use super::factory::create_source;
use super::path;
use super::uri;
use super::{
    ExpandableMediaSource, ExpandedMediaItem, FileMediaSource, MediaSource, MediaSourceError, PlaylistReader,
};

const EXTINF_PREFIX: &str = "#EXTINF:";

/// An M3U/M3U8 playlist source (`M3uPlaylistMediaSource`).
///
/// It is a [`FileMediaSource`] (the playlist is a file, with [`MediaPlaybackType::Playlist`]) and an
/// [`ExpandableMediaSource`]. Children are built with the same creation rules as the factory and the same
/// [`PlaylistReader`], so nested playlists expand with the same reader without the factory holding a reference
/// back to its sources.
pub struct M3uPlaylistMediaSource {
    file: FileMediaSource,
    reader: Arc<dyn PlaylistReader>,
}

impl M3uPlaylistMediaSource {
    /// Creates a playlist source for `path` that reads through `reader`.
    #[must_use]
    pub fn new(path: impl Into<String>, reader: Arc<dyn PlaylistReader>) -> Self {
        Self {
            file: FileMediaSource::new(path),
            reader,
        }
    }

    /// The underlying file source (path, name, extension, token).
    #[must_use]
    pub fn file(&self) -> &FileMediaSource {
        &self.file
    }
}

impl MediaSource for M3uPlaylistMediaSource {
    fn location(&self) -> &str {
        self.file.location()
    }

    fn name(&self) -> &str {
        self.file.name()
    }

    fn media_type(&self) -> MediaPlaybackType {
        self.file.media_type()
    }

    fn as_file(&self) -> Option<&FileMediaSource> {
        Some(&self.file)
    }

    fn as_expandable(&self) -> Option<&dyn ExpandableMediaSource> {
        Some(self as &dyn ExpandableMediaSource)
    }
}

impl ExpandableMediaSource for M3uPlaylistMediaSource {
    fn expand(
        &self,
        cancellation_token: &CancellationToken,
    ) -> Result<Vec<ExpandedMediaItem>, MediaSourceError> {
        let Some(bytes) = self.reader.read_playlist(self.file.path()) else {
            return Ok(Vec::new());
        };
        let content = decode_playlist_bytes(&bytes);
        if is_hls_manifest(&content) {
            return Ok(Vec::new());
        }

        let base_dir = path::absolute_base_directory(self.file.path());
        let mut result = Vec::new();
        let mut ext_inf_title = String::new();
        let mut ext_inf_duration = TimeSpan::ZERO;

        for raw_line in content.split('\n').filter(|line| !line.is_empty()) {
            if cancellation_token.is_cancelled() {
                return Err(MediaSourceError::Cancelled);
            }
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if starts_with_extinf(line) {
                (ext_inf_title, ext_inf_duration) = parse_extinf(line);
                continue;
            }
            if line.starts_with('#') {
                continue;
            }

            // Upstream resets the pending EXTINF values in a `finally` around every entry line, whether or not
            // the line resolves to a source. Comment lines above bypass that reset.
            let title = std::mem::take(&mut ext_inf_title);
            let duration = std::mem::take(&mut ext_inf_duration);
            let Some(target) = resolve_entry(line, base_dir.as_deref()) else {
                continue;
            };
            let Ok(source) = create_source(&target, &self.reader) else {
                continue;
            };
            result.push(ExpandedMediaItem::new(
                source,
                (!title.is_empty()).then_some(title),
                (duration > TimeSpan::ZERO).then_some(duration),
            ));
        }
        Ok(result)
    }
}

impl fmt::Display for M3uPlaylistMediaSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.location())
    }
}

impl fmt::Debug for M3uPlaylistMediaSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("M3uPlaylistMediaSource")
            .field("file", &self.file)
            .finish_non_exhaustive()
    }
}

fn starts_with_extinf(line: &str) -> bool {
    line.len() >= EXTINF_PREFIX.len()
        && line.as_bytes()[..EXTINF_PREFIX.len()].eq_ignore_ascii_case(EXTINF_PREFIX.as_bytes())
}

fn is_hls_manifest(content: &str) -> bool {
    let lowercase = content.to_ascii_lowercase();
    lowercase.contains("#ext-x-targetduration") || lowercase.contains("#ext-x-stream-inf")
}

/// Resolves one non-comment playlist entry to a target path or URI.
fn resolve_entry(line: &str, base_dir: Option<&str>) -> Option<String> {
    if path::is_windows_drive_path(line) || line.starts_with('/') {
        return Some(uri::percent_decode(line));
    }
    if let Some((scheme, rest)) = uri::split_scheme(line)
        && !rest.is_empty()
    {
        if scheme.eq_ignore_ascii_case("file") {
            return uri::file_uri_to_path(line).ok();
        }
        return Some(line.to_string());
    }
    path::resolve_relative(base_dir?, line)
}

fn parse_extinf(line: &str) -> (String, TimeSpan) {
    let body = line.get(EXTINF_PREFIX.len()..).unwrap_or("");
    let Some(comma_index) = body.find(',') else {
        return (String::new(), TimeSpan::ZERO);
    };
    let title = body.get(comma_index + 1..).unwrap_or("").trim();
    let duration_part = body.get(..comma_index).unwrap_or("").trim();
    let duration_text = duration_part
        .find(' ')
        .and_then(|space| duration_part.get(..space))
        .unwrap_or(duration_part);
    let duration = duration_text
        .parse::<f64>()
        .ok()
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        .map_or(TimeSpan::ZERO, time_span_from_seconds);
    let title = if title.is_empty() {
        String::new()
    } else {
        title.to_string()
    };
    (title, duration)
}

fn time_span_from_seconds(seconds: f64) -> TimeSpan {
    let ticks = seconds * TICKS_PER_SECOND as f64;
    if ticks >= i64::MAX as f64 {
        TimeSpan::MAX
    } else {
        TimeSpan::from_ticks(ticks as i64)
    }
}

/// Decodes playlist bytes the way `StreamReader(..., detectEncodingFromByteOrderMarks: true)` does: a byte-order
/// mark selects UTF-8/UTF-16/UTF-32, otherwise UTF-8 (with lossy replacement for invalid sequences).
fn decode_playlist_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE, 0x00, 0x00]) {
        return decode_utf32(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0x00, 0x00, 0xFE, 0xFF]) {
        return decode_utf32(rest, false);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return decode_utf16(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return decode_utf16(rest, false);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[first, second]| {
            if little_endian {
                u16::from_le_bytes([first, second])
            } else {
                u16::from_be_bytes([first, second])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

fn decode_utf32(bytes: &[u8], little_endian: bool) -> String {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[first, second, third, fourth]| {
            let value = if little_endian {
                u32::from_le_bytes([first, second, third, fourth])
            } else {
                u32::from_be_bytes([first, second, third, fourth])
            };
            char::from_u32(value).unwrap_or(char::REPLACEMENT_CHARACTER)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extinf_parser_handles_upstream_shapes() {
        assert_eq!(
            parse_extinf("#EXTINF:180,Artist One - Song One"),
            ("Artist One - Song One".to_string(), TimeSpan::from_secs(180))
        );
        assert_eq!(
            parse_extinf("#extinf:240,Song Two"),
            ("Song Two".to_string(), TimeSpan::from_secs(240))
        );
        assert_eq!(
            parse_extinf("#EXTINF:12.5 tvg-name=\"x\", Title "),
            ("Title".to_string(), TimeSpan::from_millis(12_500))
        );
        assert_eq!(
            parse_extinf("#EXTINF:10,"),
            (String::new(), TimeSpan::from_secs(10))
        );
        assert_eq!(parse_extinf("#EXTINF:10"), (String::new(), TimeSpan::ZERO));
        assert_eq!(
            parse_extinf("#EXTINF:-5,Bad"),
            ("Bad".to_string(), TimeSpan::ZERO)
        );
        assert_eq!(
            parse_extinf("#EXTINF:abc,Bad"),
            ("Bad".to_string(), TimeSpan::ZERO)
        );
    }

    #[test]
    fn byte_order_marks_are_honoured() {
        let utf8 = [0xEF, 0xBB, 0xBF, b'a', b'b'];
        assert_eq!(decode_playlist_bytes(&utf8), "ab");

        let mut utf16_le = vec![0xFF, 0xFE];
        for unit in "hi".encode_utf16() {
            utf16_le.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_playlist_bytes(&utf16_le), "hi");

        let mut utf16_be = vec![0xFE, 0xFF];
        for unit in "hi".encode_utf16() {
            utf16_be.extend_from_slice(&unit.to_be_bytes());
        }
        assert_eq!(decode_playlist_bytes(&utf16_be), "hi");
    }
}
