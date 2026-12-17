//! URI parsing and conversion for media sources.
//!
//! Only the parts upstream's media sources use are modelled: scheme detection, `file:` → local path conversion,
//! the last path segment for a display name, and percent-decoding. The original string is always preserved as
//! the source's `Location`/`Uri` (upstream `Uri.OriginalString`). The port does not depend on a URL crate, so
//! canonicalization is deliberately limited to the cases these sources observe.

use std::fmt;

use crate::enums::MediaPlaybackType;

use super::path;
use super::{MediaSource, MediaSourceError};

/// Splits `scheme:rest` when `text` starts with a syntactically valid URI scheme.
///
/// The scheme is ASCII alphabetic followed by alphanumerics, `+`, `-` or `.`, at most 64 characters. Windows
/// drive prefixes (`C:\`, `a:`) are handled by callers before this function.
pub(crate) fn split_scheme(text: &str) -> Option<(&str, &str)> {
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

/// True when `text` is an absolute URI whose scheme is not `file` (`Uri.TryCreate(Absolute)` && `!IsFile`).
///
/// Used by [`super::MediaSourceFactory`] and later by location normalization; Windows drive paths are excluded.
#[must_use]
pub fn is_non_file_uri(text: &str) -> bool {
    if path::is_windows_drive_path(text) {
        return false;
    }
    matches!(split_scheme(text), Some((scheme, rest)) if !rest.is_empty() && !scheme.eq_ignore_ascii_case("file"))
}

/// Decodes `%XX` escapes, leaving malformed escapes and invalid UTF-8 sequences as replacement characters
/// (`Uri.UnescapeDataString` semantics, leniently).
pub(crate) fn percent_decode(input: &str) -> String {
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

/// Converts a `file:` URI to a local path (`Uri.LocalPath`).
///
/// - Percent escapes are decoded.
/// - `/C:/...` (Windows drive file URI) becomes `C:\...`, the form upstream's `Uri.LocalPath` assertions expect on
///   Windows and the port preserves on Linux for compatibility.
/// - A non-local authority (`file://host/share`) becomes a UNC path `\\host\share`.
/// - Local Unix paths (`file:///tmp/a.mp3`) stay `/tmp/a.mp3`.
pub(crate) fn file_uri_to_path(uri: &str) -> Result<String, MediaSourceError> {
    let Some((scheme, rest)) = split_scheme(uri) else {
        return Err(MediaSourceError::InvalidUri(uri.to_string()));
    };
    if !scheme.eq_ignore_ascii_case("file") || rest.is_empty() {
        return Err(MediaSourceError::InvalidUri(uri.to_string()));
    }

    let (authority, raw_path) = if let Some(after_slashes) = rest.strip_prefix("//") {
        let authority_end = after_slashes.find(['/', '?', '#']).unwrap_or(after_slashes.len());
        (
            after_slashes.get(..authority_end).unwrap_or(""),
            after_slashes.get(authority_end..).unwrap_or(""),
        )
    } else {
        ("", rest)
    };
    let path_end = raw_path.find(['?', '#']).unwrap_or(raw_path.len());
    let decoded = percent_decode(raw_path.get(..path_end).unwrap_or(""));

    if !authority.is_empty() && !authority.eq_ignore_ascii_case("localhost") {
        return Ok(format!("\\\\{authority}{}", decoded.replace('/', "\\")));
    }
    if let Some(windows_path) = windows_drive_path_from_uri(&decoded) {
        return Ok(windows_path);
    }
    if decoded.is_empty() {
        return Ok("/".to_string());
    }
    Ok(decoded)
}

fn windows_drive_path_from_uri(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    if bytes.len() < 3 || bytes[0] != b'/' || !bytes[1].is_ascii_alphabetic() {
        return None;
    }
    if !matches!(bytes[2], b':' | b'|') {
        return None;
    }
    if bytes.len() > 3 && !matches!(bytes[3], b'/' | b'\\') {
        return None;
    }
    let drive = char::from(bytes[1]);
    let remainder = path
        .get(3..)
        .unwrap_or("")
        .replace('/', "\\")
        .trim_start_matches('\\')
        .to_string();
    if remainder.is_empty() {
        Some(format!("{drive}:\\"))
    } else {
        Some(format!("{drive}:\\{remainder}"))
    }
}

/// The last path segment of an URI, including a trailing slash on the segment like `Uri.Segments.Last()`.
///
/// Returns `None` for opaque URIs (`about:blank`, `mailto:...`), which have no segments.
fn uri_last_segment(uri: &str) -> Option<&str> {
    let (_, rest) = split_scheme(uri)?;
    let path = if let Some(after_slashes) = rest.strip_prefix("//") {
        let authority_end = after_slashes.find(['/', '?', '#']).unwrap_or(after_slashes.len());
        after_slashes.get(authority_end..).unwrap_or("")
    } else if rest.starts_with('/') {
        rest
    } else {
        return None;
    };

    let path_end = path.find(['?', '#']).unwrap_or(path.len());
    let path = path.get(..path_end).unwrap_or("");
    if path.is_empty() {
        return Some("/");
    }
    let trimmed = path.strip_prefix('/').unwrap_or(path);
    if trimmed.is_empty() {
        return Some("/");
    }
    if let Some(without_trailing) = trimmed.strip_suffix('/') {
        let start = without_trailing.rfind('/').map_or(0, |index| index + 1);
        return trimmed.get(start..);
    }
    let start = trimmed.rfind('/').map_or(0, |index| index + 1);
    trimmed.get(start..)
}

/// A URI-addressed media source such as an HTTP or RTSP stream (`UriMediaSource`).
///
/// `location`/`uri` preserve the original URI string (`Uri.OriginalString`), while `name` is the percent-decoded
/// last path segment. The media type is always [`MediaPlaybackType::Unknown`], like upstream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UriMediaSource {
    original: String,
    name: String,
}

impl UriMediaSource {
    /// Wraps an absolute URI string.
    ///
    /// Returns [`MediaSourceError::InvalidUri`] when `uri` has no valid scheme or is only a scheme.
    pub fn new(uri: impl Into<String>) -> Result<Self, MediaSourceError> {
        let original = uri.into();
        if path::is_windows_drive_path(&original) {
            return Err(MediaSourceError::InvalidUri(original));
        }
        let Some((_, rest)) = split_scheme(&original) else {
            return Err(MediaSourceError::InvalidUri(original));
        };
        if rest.is_empty() {
            return Err(MediaSourceError::InvalidUri(original));
        }
        let name = uri_last_segment(&original).map_or_else(String::new, percent_decode);
        Ok(Self { original, name })
    }

    /// The URI string as it was supplied (`IUriMediaSource.Uri` in Rust string form; also `Location`).
    #[must_use]
    pub fn uri(&self) -> &str {
        &self.original
    }
}

impl MediaSource for UriMediaSource {
    fn location(&self) -> &str {
        &self.original
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn media_type(&self) -> MediaPlaybackType {
        MediaPlaybackType::Unknown
    }

    fn as_uri(&self) -> Option<&UriMediaSource> {
        Some(self)
    }
}

impl fmt::Display for UriMediaSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.original)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_convert_to_paths() {
        assert_eq!(
            file_uri_to_path("file:///C:/Media/Track01.flac").as_deref(),
            Ok(r"C:\Media\Track01.flac")
        );
        assert_eq!(
            file_uri_to_path("file:///tmp/media/My%20Song.mp3").as_deref(),
            Ok("/tmp/media/My Song.mp3")
        );
        assert_eq!(
            file_uri_to_path("file://localhost/tmp/media/song.mp3").as_deref(),
            Ok("/tmp/media/song.mp3")
        );
        assert_eq!(
            file_uri_to_path("file://server/share/media/song.mp3").as_deref(),
            Ok(r"\\server\share\media\song.mp3")
        );
        assert!(file_uri_to_path("https://example.com/song.mp3").is_err());
        assert!(file_uri_to_path("file:").is_err());
    }

    #[test]
    fn uri_names_are_decoded_last_segments() {
        let source = UriMediaSource::new("https://stream.example.com/live/audio.aac").expect("uri");
        assert_eq!(source.location(), "https://stream.example.com/live/audio.aac");
        assert_eq!(source.uri(), "https://stream.example.com/live/audio.aac");
        assert_eq!(source.name(), "audio.aac");
        assert_eq!(source.media_type(), MediaPlaybackType::Unknown);

        assert_eq!(
            UriMediaSource::new("https://example.com/a%20b.mp3?token=1")
                .expect("uri")
                .name(),
            "a b.mp3"
        );
        assert_eq!(
            UriMediaSource::new("https://example.com/dir/")
                .expect("uri")
                .name(),
            "dir/"
        );
        assert_eq!(
            UriMediaSource::new("https://example.com").expect("uri").name(),
            "/"
        );
        assert_eq!(UriMediaSource::new("about:blank").expect("uri").name(), "");
        assert!(UriMediaSource::new("not-a-uri").is_err());
        assert!(UriMediaSource::new("https:").is_err());
        assert!(UriMediaSource::new(r"C:\Music\a.mp3").is_err());
    }

    #[test]
    fn non_file_uri_detection_excludes_file_and_drive_paths() {
        assert!(is_non_file_uri("https://example.com/a.mp3"));
        assert!(is_non_file_uri("rtsp://camera/stream"));
        assert!(!is_non_file_uri("file:///tmp/a.mp3"));
        assert!(!is_non_file_uri(r"C:\Music\a.mp3"));
        assert!(!is_non_file_uri(r"C:/Music/a.mp3"));
        assert!(!is_non_file_uri("/tmp/a.mp3"));
        assert!(!is_non_file_uri("relative/a.mp3"));
    }
}
