//! Supported-format tables and extension classification (`FilesHelpers`).
//!
//! The lists mirror `Screenbox.Core/Helpers/FilesHelpers.cs` member for member and in order. They drive
//! [`crate::media_source::FileMediaSource`]'s [`MediaPlaybackType`] and, from P2-B2 on, file pickers, library
//! queries and the supported-file filters. `is_supported_*` accept either `.ext` or `ext` and compare
//! case-insensitively (upstream normalizes `.ext` and lowercases it).
//!
//! Upstream also has `IStorageFile` overloads (`IsSupportedAudio(StorageFile)`, ...) and `GetMediaTypeForFile`,
//! which read a WinRT file's extension and content type. The pure content-type rule lives in
//! [`media_type_for_file`]; the adapter that supplies the extension/content type from the Linux file model arrives
//! with the filesystem batch (P2-B2) so both layers share one table.

use std::borrow::Cow;

use crate::enums::MediaPlaybackType;

/// Extensions of audio files that can be played (upstream `SupportedAudioFormats`).
pub const SUPPORTED_AUDIO_FORMATS: &[&str] = &[
    ".mp3", ".wav", ".wma", ".aac", ".mid", ".midi", ".mpa", ".ogg", ".oga", ".opus", ".weba", ".flac",
    ".m4a", ".m4b", ".wv", ".wvc", ".aiff", ".aif", ".aifc", ".ac3", ".ape", ".dts", ".nist", ".ra", ".spx",
];

/// Extensions of video files that can be played (upstream `SupportedVideoFormats`).
pub const SUPPORTED_VIDEO_FORMATS: &[&str] = &[
    ".avi", ".mp4", ".wmv", ".mov", ".mkv", ".flv", ".3gp", ".3g2", ".m4v", ".mpg", ".mpeg", ".webm", ".rm",
    ".rmvb", ".asf", ".wm", ".wtv", ".f4v", ".swf", ".vob", ".mxf", ".ogv", ".ogm", ".ts", ".mts", ".m2ts",
    ".m2t",
];

/// Extensions of playlist files that can be expanded (upstream `SupportedPlaylistFormats`).
pub const SUPPORTED_PLAYLIST_FORMATS: &[&str] = &[".m3u8", ".m3u"];

/// Extensions of subtitle files that can be loaded (upstream `SupportedSubtitleFormats`).
pub const SUPPORTED_SUBTITLE_FORMATS: &[&str] = &[".srt", ".vtt", ".ass", ".idx", ".sub"];

/// Image extensions and their MIME types, for the `image*` content-type rule of [`media_type_for_file`].
///
/// Upstream reads `StorageFile.ContentType` from the shell, so any image the OS recognises classifies as
/// [`MediaPlaybackType::Image`]. Linux has no equivalent query without a MIME database, and the port only needs the
/// distinction for files it shows in a library, so this table covers the formats a media player is likely to meet.
/// It is not the manifest's association list: images are not openable media, only displayable thumbnails.
pub const IMAGE_CONTENT_TYPES: &[(&str, &str)] = &[
    (".png", "image/png"),
    (".jpg", "image/jpeg"),
    (".jpeg", "image/jpeg"),
    (".jpe", "image/jpeg"),
    (".jfif", "image/jpeg"),
    (".gif", "image/gif"),
    (".bmp", "image/bmp"),
    (".webp", "image/webp"),
    (".tif", "image/tiff"),
    (".tiff", "image/tiff"),
    (".ico", "image/x-icon"),
    (".svg", "image/svg+xml"),
    (".heic", "image/heic"),
    (".heif", "image/heif"),
    (".avif", "image/avif"),
];

/// The MIME content type for an image extension (`StorageFile.ContentType` for the formats the port knows).
///
/// Accepts `.ext` or `ext` in any case; `None` for everything that is not in [`IMAGE_CONTENT_TYPES`].
#[must_use]
pub fn content_type_for_extension(extension: &str) -> Option<&'static str> {
    if extension.is_empty() {
        return None;
    }
    let with_dot = if extension.starts_with('.') {
        Cow::Borrowed(extension)
    } else {
        Cow::Owned(format!(".{extension}"))
    };
    IMAGE_CONTENT_TYPES
        .iter()
        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(&with_dot))
        .map(|(_, content_type)| *content_type)
}

/// Every playable format, in upstream's `video ++ audio ++ playlist` order (upstream `SupportedFormats`).
pub const SUPPORTED_FORMATS: &[&str] = &[
    // video
    ".avi", ".mp4", ".wmv", ".mov", ".mkv", ".flv", ".3gp", ".3g2", ".m4v", ".mpg", ".mpeg", ".webm", ".rm",
    ".rmvb", ".asf", ".wm", ".wtv", ".f4v", ".swf", ".vob", ".mxf", ".ogv", ".ogm", ".ts", ".mts", ".m2ts",
    ".m2t", // audio
    ".mp3", ".wav", ".wma", ".aac", ".mid", ".midi", ".mpa", ".ogg", ".oga", ".opus", ".weba", ".flac",
    ".m4a", ".m4b", ".wv", ".wvc", ".aiff", ".aif", ".aifc", ".ac3", ".ape", ".dts", ".nist", ".ra", ".spx",
    // playlist
    ".m3u8", ".m3u",
];

fn matches_list(extension: &str, list: &[&str]) -> bool {
    if extension.is_empty() {
        return false;
    }
    let with_dot = if extension.starts_with('.') {
        Cow::Borrowed(extension)
    } else {
        Cow::Owned(format!(".{extension}"))
    };
    list.iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(&with_dot))
}

/// True when `extension` is a supported audio extension (`IsSupportedAudio`).
#[must_use]
pub fn is_supported_audio(extension: &str) -> bool {
    matches_list(extension, SUPPORTED_AUDIO_FORMATS)
}

/// True when `extension` is a supported video extension (`IsSupportedVideo`).
#[must_use]
pub fn is_supported_video(extension: &str) -> bool {
    matches_list(extension, SUPPORTED_VIDEO_FORMATS)
}

/// True when `extension` is a supported playlist extension (`IsSupportedPlaylist`).
#[must_use]
pub fn is_supported_playlist(extension: &str) -> bool {
    matches_list(extension, SUPPORTED_PLAYLIST_FORMATS)
}

/// True when `extension` is a supported subtitle extension (`IsSupportedSubtitle`).
#[must_use]
pub fn is_supported_subtitle(extension: &str) -> bool {
    matches_list(extension, SUPPORTED_SUBTITLE_FORMATS)
}

/// True when `extension` is any playable format (`IsSupported`).
#[must_use]
pub fn is_supported(extension: &str) -> bool {
    matches_list(extension, SUPPORTED_FORMATS)
}

/// Classifies a file extension as a [`MediaPlaybackType`] (`GetMediaTypeForExtension`).
///
/// Video wins over audio, then playlists; anything else is [`MediaPlaybackType::Unknown`]. Image files are only
/// recognised from a resolved file's content type upstream (`GetMediaTypeForFile`), not from the extension.
#[must_use]
pub fn media_type_for_extension(extension: &str) -> MediaPlaybackType {
    if is_supported_video(extension) {
        MediaPlaybackType::Video
    } else if is_supported_audio(extension) {
        MediaPlaybackType::Music
    } else if is_supported_playlist(extension) {
        MediaPlaybackType::Playlist
    } else {
        MediaPlaybackType::Unknown
    }
}

/// Classifies a file by extension and MIME content type (`GetMediaTypeForFile`).
///
/// The precedence matches upstream: video, audio, an `image*` content type
/// ([`MediaPlaybackType::Image`]), playlist, then [`MediaPlaybackType::Unknown`]. The extension accepts `ext`
/// or `.ext` in any case, like [`media_type_for_extension`].
#[must_use]
pub fn media_type_for_file(extension: &str, content_type: &str) -> MediaPlaybackType {
    if is_supported_video(extension) {
        MediaPlaybackType::Video
    } else if is_supported_audio(extension) {
        MediaPlaybackType::Music
    } else if content_type.starts_with("image") {
        MediaPlaybackType::Image
    } else if is_supported_playlist(extension) {
        MediaPlaybackType::Playlist
    } else {
        MediaPlaybackType::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combined_table_is_the_three_categories_in_upstream_order() {
        let expected: Vec<&str> = SUPPORTED_VIDEO_FORMATS
            .iter()
            .chain(SUPPORTED_AUDIO_FORMATS)
            .chain(SUPPORTED_PLAYLIST_FORMATS)
            .copied()
            .collect();
        assert_eq!(SUPPORTED_FORMATS, expected.as_slice());
    }

    #[test]
    fn extension_rules_match_upstream() {
        assert!(is_supported_audio(".flac") && is_supported_audio(".MP3") && is_supported_audio("flac"));
        assert!(!is_supported_audio(".mp4"));
        assert!(!is_supported_audio(""));
        assert!(is_supported_video(".ts") && is_supported_video(".m2ts") && is_supported_video(".mkv"));
        assert!(!is_supported_video(".mp3"));
        assert!(is_supported_playlist(".m3u") && is_supported_playlist(".M3U8"));
        assert!(!is_supported_playlist(".ts"));
        assert!(is_supported_subtitle(".srt") && is_supported_subtitle(".VTT"));
        assert!(!is_supported_subtitle(".mp4"));
        assert!(is_supported("mp3") && is_supported(".mkv") && is_supported(".m3u") && !is_supported(".txt"));
        assert_eq!(media_type_for_extension(".flac"), MediaPlaybackType::Music);
        assert_eq!(media_type_for_extension(".mp4"), MediaPlaybackType::Video);
        assert_eq!(media_type_for_extension(".m3u8"), MediaPlaybackType::Playlist);
        assert_eq!(media_type_for_extension(".jpg"), MediaPlaybackType::Unknown);
    }

    #[test]
    fn file_media_type_checks_image_content_type_after_audio_and_video() {
        assert_eq!(media_type_for_file(".png", "image/png"), MediaPlaybackType::Image);
        assert_eq!(media_type_for_file("", "image/jpeg"), MediaPlaybackType::Image);
        // Video/audio win over an image content type; image wins over playlist.
        assert_eq!(media_type_for_file(".mp4", "image/png"), MediaPlaybackType::Video);
        assert_eq!(media_type_for_file(".mp3", "image/png"), MediaPlaybackType::Music);
        assert_eq!(media_type_for_file(".m3u", "image/png"), MediaPlaybackType::Image);
        assert_eq!(
            media_type_for_file(".m3u", "audio/x-mpegurl"),
            MediaPlaybackType::Playlist
        );
        assert_eq!(
            media_type_for_file(".txt", "text/plain"),
            MediaPlaybackType::Unknown
        );
        assert_eq!(
            media_type_for_file(".png", "IMAGE/PNG"),
            MediaPlaybackType::Unknown
        );
    }

    #[test]
    fn table_sizes_match_upstream() {
        // Counts from FilesHelpers.cs: 27 video, 25 audio, 2 playlists, 5 subtitles.
        assert_eq!(SUPPORTED_VIDEO_FORMATS.len(), 27);
        assert_eq!(SUPPORTED_AUDIO_FORMATS.len(), 25);
        assert_eq!(SUPPORTED_PLAYLIST_FORMATS.len(), 2);
        assert_eq!(SUPPORTED_SUBTITLE_FORMATS.len(), 5);
        assert_eq!(SUPPORTED_FORMATS.len(), 27 + 25 + 2);
    }
}
