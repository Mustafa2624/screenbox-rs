//! Cross-platform path inspection for file and playlist sources.
//!
//! Both `/` and `\` count as separators on every host. Upstream runs on Windows and its tests pass `C:\...`
//! strings; treating backslash as a separator on Linux keeps the same names, extensions and playlist base
//! directories without touching the filesystem. None of these helpers perform I/O.

use super::uri::percent_decode;

fn is_separator(byte: u8) -> bool {
    byte == b'/' || byte == b'\\'
}

/// The final path component (`Path.GetFileName`): the text after the last `/` or `\`.
#[must_use]
pub fn file_name(path: &str) -> &str {
    match path.as_bytes().iter().rposition(|&byte| is_separator(byte)) {
        Some(index) => path.get(index + 1..).unwrap_or(""),
        None => path,
    }
}

/// The extension including its leading period (`Path.GetExtension`), or an empty string.
///
/// Matches .NET's backward scan: `a.tar.gz` → `.gz`, `.bashrc` → `.bashrc`, `file.` and `noext` → empty.
#[must_use]
pub fn extension(path: &str) -> &str {
    let name = file_name(path);
    let bytes = name.as_bytes();
    match bytes.iter().rposition(|&byte| byte == b'.') {
        Some(index) if index + 1 < bytes.len() => name.get(index..).unwrap_or(""),
        _ => "",
    }
}

/// True when `path` starts with a Windows drive prefix (`C:`, `C|`).
///
/// C# `Uri.TryCreate` treats a one-letter scheme as a file path on Windows; the same rule keeps `C:\...` and
/// `C:/...` out of the URI branch on Linux. Drive-relative forms such as `C:folder` are treated as paths too.
#[must_use]
pub fn is_windows_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && matches!(bytes[1], b':' | b'|')
}

/// True when `path` is rooted: a POSIX absolute path, a UNC path, or a drive-letter path with a separator.
#[must_use]
pub fn is_absolute_path(path: &str) -> bool {
    if path.starts_with('/') || path.starts_with("\\\\") {
        return true;
    }
    is_windows_drive_path(path) && path.as_bytes().get(2).is_some_and(|&byte| is_separator(byte))
}

/// The directory of an absolute path including its trailing separator, or `None` for a relative path or a path
/// with no directory component.
///
/// This is the base upstream builds its `baseUri` from: `new Uri(directoryName + separator, Absolute)` succeeds
/// only for rooted paths, and relative playlists are not resolved against the process working directory.
pub(crate) fn absolute_base_directory(path: &str) -> Option<String> {
    if !is_absolute_path(path) {
        return None;
    }
    let last_separator = path.as_bytes().iter().rposition(|&byte| is_separator(byte))?;
    Some(path.get(..=last_separator)?.to_string())
}

/// Splits an absolute base directory (ending in a separator) into its root prefix, separator character and
/// directory segments.
fn split_absolute_base(base: &str) -> Option<(String, char, Vec<String>)> {
    let bytes = base.as_bytes();

    let (root_end, separator) = if base.starts_with("\\\\") {
        // UNC path: \\server\share\
        let server_end = base.get(2..)?.find(['/', '\\'])? + 2;
        let share_end = base.get(server_end + 1..)?.find(['/', '\\'])? + server_end + 1;
        let root_end = share_end + 1;
        let separator = *bytes.get(share_end)?;
        (root_end, char::from(separator))
    } else if base.starts_with('/') {
        (1, '/')
    } else if is_windows_drive_path(base) && bytes.get(2).is_some_and(|&byte| is_separator(byte)) {
        (3, char::from(*bytes.get(2)?))
    } else {
        return None;
    };

    let root = base.get(..root_end)?.to_string();
    let remainder = base.get(root_end..)?;
    let segments = remainder
        .split(['/', '\\'])
        .filter(|segment| !segment.is_empty())
        .map(str::to_string)
        .collect();
    Some((root, separator, segments))
}

/// Resolves a relative playlist entry against an absolute base directory (`new Uri(baseUri, relativeUri)` →
/// `LocalPath`).
///
/// Both separator styles are accepted and emitted in the base directory's style. `.` and `..` segments are
/// resolved (clamped at the root), query/fragment suffixes are dropped, and percent escapes are decoded.
/// Returns `None` when the reference is empty or the base is unusable.
pub(crate) fn resolve_relative(base_dir: &str, reference: &str) -> Option<String> {
    let reference_end = reference.find(['?', '#']).unwrap_or(reference.len());
    let reference = reference.get(..reference_end)?;
    if reference.is_empty() {
        return None;
    }

    let (root, separator, mut segments) = split_absolute_base(base_dir)?;
    if reference.starts_with(['/', '\\']) {
        segments.clear();
    }
    for part in reference.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            segment => segments.push(percent_decode(segment)),
        }
    }

    let mut result = String::with_capacity(root.len() + reference.len() + 1);
    result.push_str(&root);
    for (index, segment) in segments.iter().enumerate() {
        if index > 0 {
            result.push(separator);
        }
        result.push_str(segment);
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_path_classification_covers_roots_and_relative_forms() {
        assert!(is_absolute_path("/tmp/song.mp3"));
        assert!(is_absolute_path(r"\\server\share\song.mp3"));
        assert!(is_absolute_path(r"C:\Music\song.mp3"));
        assert!(is_absolute_path("C:/Music/song.mp3"));
        assert!(!is_absolute_path("song.mp3"));
        assert!(!is_absolute_path("folder/song.mp3"));
        assert!(!is_absolute_path("C:relative.mp3"));
        assert!(!is_absolute_path(""));
        assert!(is_windows_drive_path("C|/Media/song.mp3"));
        assert!(!is_windows_drive_path("/tmp/C:/song"));
    }

    #[test]
    fn names_and_extensions_follow_dotnet_rules_across_separator_styles() {
        assert_eq!(
            file_name(r"C:\Music\TestArtist\AwesomeSong.mp3"),
            "AwesomeSong.mp3"
        );
        assert_eq!(file_name("/tmp/media/song.flac"), "song.flac");
        assert_eq!(file_name("song.mp3"), "song.mp3");
        assert_eq!(file_name(r"C:\Music\"), "");
        assert_eq!(extension(r"C:\Music\TestArtist\AwesomeSong.mp3"), ".mp3");
        assert_eq!(extension("/tmp/media/archive.tar.gz"), ".gz");
        assert_eq!(extension("/tmp/media/.bashrc"), ".bashrc");
        assert_eq!(extension("/tmp/media/file."), "");
        assert_eq!(extension("/tmp/media/noext"), "");
        assert_eq!(extension("/tmp/media.dir/song"), "");
    }

    #[test]
    fn relative_resolution_handles_dot_dot_escapes_and_separator_style() {
        assert_eq!(
            resolve_relative("/tmp/playlists/", "song1.mp3").as_deref(),
            Some("/tmp/playlists/song1.mp3")
        );
        assert_eq!(
            resolve_relative("/tmp/playlists/", "sub/song1.mp3").as_deref(),
            Some("/tmp/playlists/sub/song1.mp3")
        );
        assert_eq!(
            resolve_relative("/tmp/playlists/", "../other/song%201.mp3").as_deref(),
            Some("/tmp/other/song 1.mp3")
        );
        assert_eq!(
            resolve_relative("/tmp/playlists/", "../../../../song.mp3").as_deref(),
            Some("/song.mp3")
        );
        assert_eq!(
            resolve_relative(r"C:\Playlists\", r"sub\song1.mp3").as_deref(),
            Some(r"C:\Playlists\sub\song1.mp3")
        );
        assert_eq!(
            resolve_relative(r"C:\Playlists\", "../song1.mp3").as_deref(),
            Some(r"C:\song1.mp3")
        );
        assert_eq!(
            resolve_relative(r"\\server\share\playlists\", "song.mp3").as_deref(),
            Some(r"\\server\share\playlists\song.mp3")
        );
        assert!(resolve_relative("relative/", "song.mp3").is_none());
        assert!(resolve_relative("/tmp/playlists/", "").is_none());
    }

    #[test]
    fn absolute_base_directory_requires_a_rooted_path() {
        assert_eq!(
            absolute_base_directory("/tmp/playlists/test.m3u").as_deref(),
            Some("/tmp/playlists/")
        );
        assert_eq!(absolute_base_directory("/test.m3u").as_deref(), Some("/"));
        assert_eq!(
            absolute_base_directory(r"C:\Playlists\test.m3u").as_deref(),
            Some(r"C:\Playlists\")
        );
        assert_eq!(absolute_base_directory(r"C:\test.m3u").as_deref(), Some(r"C:\"));
        assert!(absolute_base_directory("playlists/test.m3u").is_none());
        assert!(absolute_base_directory("test.m3u").is_none());
        assert!(absolute_base_directory("").is_none());
    }
}
