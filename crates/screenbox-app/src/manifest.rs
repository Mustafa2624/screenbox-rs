//! File-type associations and app identity, extracted from the upstream `Package.appxmanifest`.
//!
//! `build.rs` parses `resources/Package.appxmanifest` into two artefacts: a committed `resources/manifest.json`
//! (for packaging scripts and review) and the typed tables included here (so the binary needs no JSON parser).
//!
//! This module is the single source of truth for "which files can Screenbox open". P2-B2 uses it to decide whether
//! a path is supported, and P8-B2 turns [`EXTENSIONS`] into the `MimeType=` line of `screenbox.desktop`.
//!
//! Upstream declares 47 associations covering 59 extensions. Two further associations are **commented out** in the
//! source (`.dvr-ms` and `.wpl`), so they are correctly absent: `grep` counts 49, the parser sees 47.

#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/manifest_generated.rs"));

/// How the app should treat a file type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaKind {
    /// Audio: shown in the music library, with track metadata.
    Audio,
    /// Video: shown in the video library, with a video surface.
    Video,
    /// Playlist: parsed and expanded into a play queue.
    Playlist,
}

impl MediaKind {
    /// Parse the `media_kind` string from the generated table.
    fn from_generated(value: &str) -> Self {
        match value {
            "audio" => Self::Audio,
            "playlist" => Self::Playlist,
            _ => Self::Video,
        }
    }
}

/// One file-type association: a display name plus the extensions that share it.
#[derive(Debug, Clone, Copy)]
pub struct Association {
    /// Stable identifier from the manifest, e.g. `matroskavideo`.
    pub name: &'static str,
    /// `ManifestResources.resw` key for the localized display name.
    pub display_name_key: &'static str,
    /// Whether the association groups audio, video or playlists.
    pub kind: MediaKind,
    /// Extensions (with leading dot) and their MIME types.
    pub file_types: &'static [(&'static str, &'static str)],
}

/// App identity, for `.desktop` generation and window titles.
///
/// Only the short name is read at this stage (`--print-manifest`); the rest is consumed by P8-B2 (`.desktop`
/// generation) and P7-B1 (window title), so it is part of the extraction contract already.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct AppInfo {
    /// Package identity name, `Screenbox`.
    pub identity_name: &'static str,
    /// Resource key for the display name, `FriendlyAppDisplayName` (`"Screenbox Media Player"`).
    pub display_name_key: &'static str,
    /// Resource key for the short name, `AppShortName` (`"Screenbox"`).
    pub short_name_key: &'static str,
    /// Resource key for the description.
    pub description_key: &'static str,
}

/// App identity as declared upstream.
pub const APP: AppInfo = AppInfo {
    identity_name: APP_INFO.identity_name,
    display_name_key: APP_INFO.display_name_key,
    short_name_key: APP_INFO.short_name_key,
    description_key: APP_INFO.description_key,
};

/// Number of associations the manifest declares (47, not the 49 that a raw `grep` finds).
pub const ASSOCIATION_COUNT: usize = ASSOCIATIONS.len();

/// Number of distinct extensions across all associations (59).
pub const EXTENSION_COUNT: usize = EXTENSIONS.len();

/// Every association, in manifest order.
///
/// The generated table already stores `(extension, mime)` pairs as `'static` slices, so this is a cheap map with no
/// allocation and nothing to cache.
pub fn associations() -> impl Iterator<Item = Association> + 'static {
    ASSOCIATIONS.iter().map(|generated| Association {
        name: generated.name,
        display_name_key: generated.display_name_key,
        kind: MediaKind::from_generated(generated.media_kind),
        file_types: generated.file_types,
    })
}

/// The MIME type claimed for `extension` (case-insensitive, leading dot optional), if any.
///
/// The lookup helpers below are the query surface P2-B2 (file support) and P8-B2 (desktop MIME handling) build on;
/// nothing in P0-B5 calls them outside tests yet.
#[allow(dead_code)]
#[must_use]
pub fn mime_for_extension(extension: &str) -> Option<&'static str> {
    let normalized = normalize_extension(extension);
    EXTENSIONS
        .binary_search_by_key(&normalized.as_str(), |(candidate, _, _)| *candidate)
        .ok()
        .map(|index| EXTENSIONS[index].1)
}

/// The association owning `extension`, if any.
#[allow(dead_code)]
#[must_use]
pub fn association_for_extension(extension: &str) -> Option<&'static str> {
    let normalized = normalize_extension(extension);
    EXTENSIONS
        .binary_search_by_key(&normalized.as_str(), |(candidate, _, _)| *candidate)
        .ok()
        .map(|index| EXTENSIONS[index].2)
}

/// How the app should treat `extension`, if the manifest claims it.
#[allow(dead_code)]
#[must_use]
pub fn kind_for_extension(extension: &str) -> Option<MediaKind> {
    let association = association_for_extension(extension)?;
    ASSOCIATIONS
        .iter()
        .find(|candidate| candidate.name == association)
        .map(|candidate| MediaKind::from_generated(candidate.media_kind))
}

/// Whether the manifest claims `extension`.
#[allow(dead_code)]
#[must_use]
pub fn is_supported(extension: &str) -> bool {
    mime_for_extension(extension).is_some()
}

/// Lowercase `extension` and ensure exactly one leading dot.
#[allow(dead_code)]
fn normalize_extension(extension: &str) -> String {
    let trimmed = extension.trim();
    let without_dot = trimmed.strip_prefix('.').unwrap_or(trimmed);
    let mut normalized = String::with_capacity(without_dot.len() + 1);
    normalized.push('.');
    normalized.push_str(&without_dot.to_ascii_lowercase());
    normalized
}

/// Every MIME type, sorted and deduplicated — the value for `MimeType=` in a desktop entry.
#[must_use]
pub fn mime_types() -> Vec<&'static str> {
    let mut types: Vec<&'static str> = EXTENSIONS.iter().map(|(_, mime, _)| *mime).collect();
    types.sort_unstable();
    types.dedup();
    types
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_match_the_manifest() {
        // 47 associations / 59 extensions: two associations in the source are commented out.
        assert_eq!(ASSOCIATION_COUNT, 47);
        assert_eq!(EXTENSION_COUNT, 59);
    }

    #[test]
    fn commented_out_associations_are_absent() {
        // `.dvr-ms` and `.wpl` exist in the file only inside `<!-- ... -->`.
        assert!(!is_supported(".dvr-ms"));
        assert!(!is_supported(".wpl"));
    }

    #[test]
    fn lookups_are_case_and_dot_insensitive() {
        assert_eq!(mime_for_extension(".mp4"), Some("video/mp4"));
        assert_eq!(mime_for_extension("mp4"), Some("video/mp4"));
        assert_eq!(mime_for_extension(".MP4"), Some("video/mp4"));
        assert_eq!(mime_for_extension("MP4"), Some("video/mp4"));
        assert_eq!(mime_for_extension(".nope"), None);
        assert_eq!(mime_for_extension(""), None);
    }

    #[test]
    fn kinds_are_classified() {
        assert_eq!(kind_for_extension(".mp4"), Some(MediaKind::Video));
        assert_eq!(kind_for_extension(".mp3"), Some(MediaKind::Audio));
        assert_eq!(kind_for_extension(".m3u"), Some(MediaKind::Playlist));
        assert_eq!(kind_for_extension(".m3u8"), Some(MediaKind::Playlist));
        assert_eq!(kind_for_extension(".m4b"), Some(MediaKind::Audio));
        // `.vob` has no ContentType upstream; its icon is a video icon.
        assert_eq!(kind_for_extension(".vob"), Some(MediaKind::Video));
        assert_eq!(kind_for_extension(".ape"), Some(MediaKind::Audio));
    }

    #[test]
    fn every_extension_is_sorted_unique_and_has_a_mime() {
        assert!(EXTENSIONS.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for (extension, mime, association) in EXTENSIONS {
            assert!(extension.starts_with('.'), "{extension} lacks a dot");
            assert_eq!(
                *extension,
                extension.to_ascii_lowercase(),
                "{extension} is not lowercase"
            );
            assert!(!mime.is_empty(), "{extension} has no MIME type");
            assert!(mime.contains('/'), "{mime} is not a MIME type");
            assert!(!association.is_empty());
        }
    }

    #[test]
    fn every_association_has_at_least_one_file_type() {
        for association in ASSOCIATIONS {
            assert!(
                !association.file_types.is_empty(),
                "{} has no file types",
                association.name
            );
            assert!(
                !association.display_name_key.is_empty(),
                "{} has no display key",
                association.name
            );
        }
    }

    #[test]
    fn mime_type_list_is_sorted_and_unique() {
        let types = mime_types();
        assert!(types.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            types.len() > 30,
            "expected a broad MIME list, got {}",
            types.len()
        );
    }

    #[test]
    fn documented_fallbacks_cover_the_manifests_gaps() {
        // These four have no ContentType upstream; the build supplies a documented fallback.
        assert_eq!(mime_for_extension(".ape"), Some("audio/x-ape"));
        assert_eq!(mime_for_extension(".nist"), Some("audio/x-nist"));
        assert_eq!(mime_for_extension(".vob"), Some("video/mpeg"));
        assert_eq!(mime_for_extension(".wtv"), Some("video/x-ms-wtv"));
    }

    #[test]
    fn associations_expose_their_file_types() {
        let all: Vec<Association> = associations().collect();
        assert_eq!(all.len(), ASSOCIATION_COUNT);
        let total: usize = all.iter().map(|association| association.file_types.len()).sum();
        assert_eq!(total, EXTENSION_COUNT);
        let mp4 = all
            .iter()
            .find(|association| association.name == "mp4")
            .expect("mp4 association");
        assert!(mp4.file_types.contains(&(".mp4", "video/mp4")));
        assert_eq!(mp4.kind, MediaKind::Video);
        // Repeated calls return the same slice (no per-call allocation).
        let again = associations()
            .find(|association| association.name == "mp4")
            .unwrap();
        assert!(std::ptr::eq(mp4.file_types, again.file_types));
    }

    #[test]
    fn app_identity_comes_from_the_manifest() {
        assert_eq!(APP.identity_name, "Screenbox");
        assert_eq!(APP.display_name_key, "FriendlyAppDisplayName");
        assert_eq!(APP.short_name_key, "AppShortName");
    }

    #[test]
    fn manifest_display_keys_resolve_in_the_string_table() {
        for association in ASSOCIATIONS {
            assert!(
                screenbox_i18n::from_key_name(association.display_name_key).is_some(),
                "{} references missing string key {}",
                association.name,
                association.display_name_key
            );
        }
        for key in [APP.display_name_key, APP.short_name_key, APP.description_key] {
            assert!(
                screenbox_i18n::from_key_name(key).is_some(),
                "{key} is not a string key"
            );
        }
    }
}

/// The window title: the app's short name from `ManifestResources.resw` (`AppShortName`,
/// "Screenbox"). The E2E harness focuses windows by this exact title.
#[must_use]
pub fn window_title() -> String {
    screenbox_i18n::from_key_name(APP.short_name_key).map_or_else(
        || "Screenbox".to_string(),
        |key| screenbox_i18n::lookup(key).to_string(),
    )
}

#[cfg(test)]
mod window_title_tests {
    use super::*;

    #[test]
    fn window_title_matches_the_manifest_short_name() {
        assert_eq!(window_title(), "Screenbox");
    }
}
