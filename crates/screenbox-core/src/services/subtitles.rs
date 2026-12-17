//! External subtitle discovery and preferred-track selection (`ISubtitleService`, P2-B4).
//!
//! Upstream's `SubtitleService` does two unrelated jobs, and the port keeps them together because callers use them
//! together: when a video starts, the picker finds the subtitle files sitting next to it, then picks the one whose
//! language the user prefers.
//!
//! | Upstream | Port |
//! |---|---|
//! | `FindSubtitlesForFileAsync(StorageFile, StorageFileQueryResult?, CancellationToken)` | [`SubtitleService::find_subtitles_for_file`] |
//! | `FindPreferredSubtitleIndex(IReadOnlyList<SubtitleTrack>, string)` | [`SubtitleService::find_preferred_subtitle_index`] |
//! | `static MatchSubtitleFileNames(string, IReadOnlyList<string>)` | [`match_subtitle_file_names`] |
//! | `TokenizeFileName` | [`tokenize_file_name`] |
//!
//! # Why the matching rules live in `screenbox-core`
//!
//! The interesting part of subtitle discovery is not the directory read, it is the *name* rule: Windows Search
//! cannot be used, so the port reproduces upstream's two-pass token match in pure code. Keeping it here means it is
//! testable without a filesystem and reusable by the queue when it decides whether a newly dropped file is a
//! subtitle for the current video.
//!
//! The rule, verified against `SubtitleService.MatchSubtitleCandidates`:
//!
//! 1. Split the video's name (without extension) on spaces and the punctuation `. _ - [ ] ( ) { } , ; " '`.
//! 2. **Strict pass:** every token must appear in order, with anything between them (`^Iron.*Man.*2008.*$`).
//! 3. **Fallback pass**, only when the strict pass finds nothing and there is more than one token: drop the last
//!    token and keep at most three (`^Iron.*Man.*$`). A missing year still finds the subtitles.
//!
//! Both passes only consider files whose extension is a supported subtitle type, and both are case-insensitive.
//!
//! # Deviation: a failed directory read
//!
//! Upstream catches the enumeration exception, logs it and returns an empty list. The port has the same shape
//! ([`SubtitleService::find_subtitles_for_file`] returns a `Vec`, never an error) but no logger in the core: the
//! `screenbox-media` implementation logs.

use crate::helpers::CancellationToken;
use crate::media_source::path;
use crate::models::MediaFile;

/// Characters that separate the tokens of a file name (`TokenSeparators`).
///
/// Note what is *not* here: `+`, `&`, `#`. Upstream keeps them inside tokens, so `Iron.Man.2008.Director's.Cut`
/// tokenizes to `Iron`, `Man`, `2008`, `Directors`, `Cut`.
const TOKEN_SEPARATORS: &[char] = &[
    ' ', '.', '_', '-', '[', ']', '(', ')', '{', '}', ',', ';', '"', '\'',
];

/// How many neighbouring files a query returns at most (`GetFilesAsync(0, 50)`).
pub const MAX_NEIGHBORING_FILES: usize = 50;

/// How many tokens the fallback pass keeps (`Math.Min(tokens.Length - 1, 3)`).
const FALLBACK_TOKEN_LIMIT: usize = 3;

/// The two language fields a preferred-track decision reads (`MediaTrack.LanguageTag` and `MediaTrack.Language`).
///
/// A borrowed view rather than the playback track type: `screenbox-core` does not own `SubtitleTrack` until P4-B2,
/// and the decision only needs these two strings. P4-B2 builds these from its track list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SubtitleLanguage<'a> {
    /// The BCP-47 tag (`LanguageTag`), e.g. `"en"`.
    pub language_tag: &'a str,
    /// The display name (`Language`), e.g. `"English"`.
    pub language: &'a str,
}

impl<'a> SubtitleLanguage<'a> {
    /// Creates the view from its two strings.
    #[must_use]
    pub const fn new(language_tag: &'a str, language: &'a str) -> Self {
        Self {
            language_tag,
            language,
        }
    }
}

impl<'a> From<(&'a str, &'a str)> for SubtitleLanguage<'a> {
    fn from((language_tag, language): (&'a str, &'a str)) -> Self {
        Self::new(language_tag, language)
    }
}

/// Discovers external subtitle files and resolves preferred subtitle tracks (`ISubtitleService`).
///
/// The Linux implementation is `FileSubtitleService` in `screenbox-media`, built on
/// [`FilesService`](super::FilesService) and a [`NeighboringFilesQuery`](crate::models::NeighboringFilesQuery).
pub trait SubtitleService: Send + Sync + 'static {
    /// Finds external subtitle files that belong to `file` (`FindSubtitlesForFileAsync`).
    ///
    /// `neighboring` is the query the queue already built for the video's folder; when it is `Some`, only that
    /// query is searched, which is upstream's fast path (the folder listing is already in memory). When it is
    /// `None`, the implementation builds a query filtered to subtitle extensions and the name pattern.
    ///
    /// Returns an empty vector — never an error — for a cancelled token, a name with no tokens, an unreadable
    /// folder, or no matches.
    fn find_subtitles_for_file(
        &self,
        file: &MediaFile,
        neighboring: Option<&dyn crate::models::NeighboringFilesQuery>,
        cancellation_token: &CancellationToken,
    ) -> Vec<MediaFile>;

    /// Picks the subtitle track matching the user's preference (`FindPreferredSubtitleIndex`).
    ///
    /// `preferred_languages` is the stored `Values/SubtitleLanguage` value: a comma-separated list of tags and/or
    /// names, most preferred first, e.g. `"en,English,fr"`. Each preference is tried against every track's tag
    /// first and then its display name, so a preference list saved on one machine still matches a track whose
    /// language arrived as a display name.
    ///
    /// Returns `None` where upstream returns `-1`:
    ///
    /// - no tracks, or no preferences;
    /// - exactly one track is a special case — it is selected even when its language does not match, because a
    ///   video with a single subtitle should show it rather than nothing;
    /// - otherwise the index of the first track matching the highest-priority preference.
    fn find_preferred_subtitle_index(
        &self,
        tracks: &[SubtitleLanguage<'_>],
        preferred_languages: &str,
    ) -> Option<usize> {
        if tracks.is_empty() || preferred_languages.is_empty() {
            return None;
        }
        // One subtitle and a persistent preference: show it. Upstream selects index 0 unconditionally here, which
        // is why a video with a single French subtitle still shows it for an English-only preference list.
        if tracks.len() == 1 {
            return Some(0);
        }
        for preference in preferred_languages.split(',').filter(|part| !part.is_empty()) {
            for (index, track) in tracks.iter().enumerate() {
                // Tag first (exact, case-sensitive: BCP-47 tags are lower-case by convention), then the display
                // name case-insensitively. Upstream uses `StringComparison.CurrentCultureIgnoreCase`; the port
                // lower-cases both sides, which is the Unicode-aware equivalent for the languages that ship.
                if preference == track.language_tag
                    || preference.to_lowercase() == track.language.to_lowercase()
                {
                    return Some(index);
                }
            }
        }
        None
    }
}

/// Splits a file name into its comparison tokens (`TokenizeFileName`).
///
/// The extension is dropped first, then the stem is split on `TOKEN_SEPARATORS` with empty entries removed.
/// `Iron.Man.2008.mkv` → `["Iron", "Man", "2008"]`; `1920x1080.mp4` → `["1920x1080"]`.
#[must_use]
pub fn tokenize_file_name(file_name: &str) -> Vec<String> {
    let name = path::file_name(file_name);
    let extension_len = path::extension(name).len();
    let stem = name.get(..name.len().saturating_sub(extension_len)).unwrap_or("");
    stem.split(TOKEN_SEPARATORS)
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect()
}

/// The `*`-joined pattern upstream puts in `ApplicationSearchFilter` for the strict pass.
///
/// `["Iron", "Man", "2008"]` → `"Iron*Man*2008*"`. The trailing `*` lets the extension and any extra words match,
/// so `Iron.Man.2008.1080p.BluRay.srt` is found too.
#[must_use]
pub fn subtitle_name_pattern(tokens: &[String]) -> String {
    let mut pattern = String::with_capacity(tokens.iter().map(|token| token.len() + 1).sum());
    for token in tokens {
        pattern.push_str(token);
        pattern.push('*');
    }
    pattern
}

/// The tokens the fallback pass uses: all but the last, at most three (`tokens.Take(Math.Min(len - 1, 3))`).
#[must_use]
pub fn fallback_tokens(tokens: &[String]) -> &[String] {
    let count = tokens.len().saturating_sub(1).min(FALLBACK_TOKEN_LIMIT);
    tokens.get(..count).unwrap_or(&[])
}

/// Ports `SubtitleService.MatchSubtitleFileNames`: filters candidate file names to subtitles for `source_file_name`.
///
/// Candidate names are returned in their original order. Only files whose extension is a supported subtitle type
/// are considered, and both passes are case-insensitive.
#[must_use]
pub fn match_subtitle_file_names(source_file_name: &str, candidate_file_names: &[String]) -> Vec<String> {
    let tokens = tokenize_file_name(source_file_name);
    if tokens.is_empty() || candidate_file_names.is_empty() {
        return Vec::new();
    }
    let matches = matching_indices(
        &tokens,
        candidate_file_names.len(),
        |index| &candidate_file_names[index],
        |index| crate::helpers::files::is_supported_subtitle(path::extension(&candidate_file_names[index])),
    );
    matches
        .into_iter()
        .filter_map(|index| candidate_file_names.get(index).cloned())
        .collect()
}

/// Filters `candidates` to the subtitle files that belong to `source_file_name` (`MatchSubtitleCandidates`).
///
/// This is the `StorageFile` form of [`match_subtitle_file_names`]; the service uses it on a neighbouring-file
/// query, where the files are already filtered to playable formats but not necessarily to subtitles.
#[must_use]
pub fn match_subtitle_files(source_file_name: &str, candidates: &[MediaFile]) -> Vec<MediaFile> {
    let tokens = tokenize_file_name(source_file_name);
    if tokens.is_empty() || candidates.is_empty() {
        return Vec::new();
    }
    let matches = matching_indices(
        &tokens,
        candidates.len(),
        |index| candidates[index].name(),
        |index| candidates[index].is_supported_subtitle(),
    );
    matches
        .into_iter()
        .filter_map(|index| candidates.get(index).cloned())
        .collect()
}

/// Runs the strict pass and, when it finds nothing, the fallback pass; returns matching candidate indices.
fn matching_indices<'a>(
    tokens: &[String],
    count: usize,
    name_at: impl Fn(usize) -> &'a str,
    is_subtitle_at: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let strict = (0..count)
        .filter(|&index| is_subtitle_at(index) && skeleton_matches(tokens, name_at(index)))
        .collect::<Vec<_>>();
    if !strict.is_empty() || tokens.len() <= 1 {
        return strict;
    }
    let fallback = fallback_tokens(tokens);
    if fallback.is_empty() {
        return strict;
    }
    (0..count)
        .filter(|&index| is_subtitle_at(index) && skeleton_matches(fallback, name_at(index)))
        .collect()
}

/// True when every token appears in `name`, in order and case-insensitively (`^a.*b.*c.*$`).
///
/// The match is a forward scan with no backtracking, so a pathological name cannot make it exponential: each token
/// starts after the previous one ended, which is exactly what `.*` between anchored literals means for an
/// existence test.
fn skeleton_matches(tokens: &[String], name: &str) -> bool {
    let mut position = 0_usize;
    for token in tokens {
        let Some(found) = find_ignore_ascii_case(name, token, position) else {
            return false;
        };
        position = found + token.len();
    }
    true
}

/// The byte index of `needle` in `haystack` at or after `from`, ASCII case-insensitively.
fn find_ignore_ascii_case(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let haystack = haystack.get(from..)?.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
        .map(|offset| from + offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn tokenizing_drops_the_extension_and_every_separator() {
        assert_eq!(tokenize_file_name("Iron.Man.2008.mkv"), ["Iron", "Man", "2008"]);
        assert_eq!(
            tokenize_file_name("Iron Man 2008 (1080p) [Directors Cut].mp4"),
            ["Iron", "Man", "2008", "1080p", "Directors", "Cut"]
        );
        assert_eq!(tokenize_file_name("1920x1080.mp4"), ["1920x1080"]);
        assert_eq!(tokenize_file_name("no-extension"), ["no", "extension"]);
        assert!(tokenize_file_name(".hidden").is_empty());
        assert!(tokenize_file_name("   .mp4").is_empty());
        assert!(tokenize_file_name("").is_empty());
    }

    #[test]
    fn patterns_join_tokens_with_wildcards() {
        assert_eq!(
            subtitle_name_pattern(&names(&["Iron", "Man", "2008"])),
            "Iron*Man*2008*"
        );
        assert_eq!(subtitle_name_pattern(&[]), "");
        assert_eq!(fallback_tokens(&names(&["Iron", "Man", "2008"])), ["Iron", "Man"]);
        assert_eq!(
            fallback_tokens(&names(&["a", "b", "c", "d", "e"])),
            ["a", "b", "c"]
        );
        assert!(fallback_tokens(&names(&["a"])).is_empty());
        assert!(fallback_tokens(&[]).is_empty());
    }

    #[test]
    fn strict_skeleton_match_finds_only_related_subtitles() {
        let candidates = names(&[
            "Iron.Man.2008.en.srt",
            "Iron Man 2008 (1080p).fr.ass",
            "Iron.Man.2008.mp4",
            "Other.Movie.2008.srt",
        ]);
        let matches = match_subtitle_file_names("Iron.Man.2008.mkv", &candidates);
        assert_eq!(matches.len(), 2);
        assert!(matches.contains(&"Iron.Man.2008.en.srt".to_string()));
        assert!(matches.contains(&"Iron Man 2008 (1080p).fr.ass".to_string()));
    }

    #[test]
    fn strict_failure_falls_back_to_partial_tokens() {
        let candidates = names(&["Iron.Man.en.srt", "Something.Else.srt"]);
        let matches = match_subtitle_file_names("Iron.Man.2008.mkv", &candidates);
        assert_eq!(matches, ["Iron.Man.en.srt"]);
    }

    #[test]
    fn a_single_token_name_has_no_fallback() {
        // `1920x1080.mp4` has one token: a file named `1920x1080.srt` matches, nothing else does.
        let candidates = names(&["1920x1080.srt", "1080p.srt", "1920.srt"]);
        assert_eq!(
            match_subtitle_file_names("1920x1080.mp4", &candidates),
            ["1920x1080.srt"]
        );
    }

    #[test]
    fn matching_is_case_insensitive_and_ignores_non_subtitle_extensions() {
        let candidates = names(&[
            "IRON.MAN.2008.EN.SRT",
            "iron.man.2008.en.nfo",
            "iron.man.2008.en.vtt",
        ]);
        let matches = match_subtitle_file_names("iron.man.2008.mkv", &candidates);
        assert_eq!(matches, ["IRON.MAN.2008.EN.SRT", "iron.man.2008.en.vtt"]);
    }

    #[test]
    fn tokens_must_appear_in_order() {
        let candidates = names(&["Man.Iron.2008.srt", "Iron.Man.2008.srt"]);
        assert_eq!(
            match_subtitle_file_names("Iron.Man.2008.mkv", &candidates),
            ["Iron.Man.2008.srt"]
        );
    }

    #[test]
    fn no_tokens_or_no_candidates_match_nothing() {
        assert!(match_subtitle_file_names(".mp4", &names(&["a.srt"])).is_empty());
        assert!(match_subtitle_file_names("Iron.Man.mkv", &[]).is_empty());
    }

    #[test]
    fn media_file_matching_uses_the_same_rules() {
        let candidates = [
            MediaFile::new("/movies/Iron.Man.2008.en.srt"),
            MediaFile::new("/movies/Iron.Man.2008.mkv"),
            MediaFile::new("/movies/Iron.Man.srt"),
        ];
        // The strict pass already found a subtitle, so the shorter name is not considered: upstream only falls
        // back when the strict query comes back empty.
        let matches = match_subtitle_files("Iron.Man.2008.mkv", &candidates);
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].name(), "Iron.Man.2008.en.srt");

        // With the year absent from every candidate, the fallback pass picks up `Iron.Man.srt`.
        let loose = match_subtitle_files("Iron.Man.2008.mkv", &candidates[2..]);
        assert_eq!(loose.len(), 1);
        assert_eq!(loose[0].name(), "Iron.Man.srt");
    }

    /// A service with only the default `find_preferred_subtitle_index` implementation.
    struct StubService;

    impl SubtitleService for StubService {
        fn find_subtitles_for_file(
            &self,
            _file: &MediaFile,
            _neighboring: Option<&dyn crate::models::NeighboringFilesQuery>,
            _cancellation_token: &CancellationToken,
        ) -> Vec<MediaFile> {
            Vec::new()
        }
    }

    #[test]
    fn no_tracks_or_no_preferences_means_no_selection() {
        let service = StubService;
        let tracks = [SubtitleLanguage::new("en", "English")];
        assert_eq!(service.find_preferred_subtitle_index(&[], "en"), None);
        assert_eq!(service.find_preferred_subtitle_index(&tracks, ""), None);
    }

    #[test]
    fn a_single_track_is_selected_even_when_the_language_differs() {
        let service = StubService;
        let tracks = [SubtitleLanguage::new("ja", "Japanese")];
        assert_eq!(
            service.find_preferred_subtitle_index(&tracks, "en,English"),
            Some(0)
        );
    }

    #[test]
    fn the_highest_priority_preference_wins() {
        let service = StubService;
        let tracks = [
            SubtitleLanguage::new("fr", "French"),
            SubtitleLanguage::new("es", "Spanish"),
            SubtitleLanguage::new("en", "English"),
        ];
        assert_eq!(service.find_preferred_subtitle_index(&tracks, "es,en"), Some(1));
        assert_eq!(service.find_preferred_subtitle_index(&tracks, "en,es"), Some(2));
        assert_eq!(service.find_preferred_subtitle_index(&tracks, "de,ja"), None);
    }

    #[test]
    fn a_display_name_preference_matches_case_insensitively() {
        let service = StubService;
        let tracks = [
            SubtitleLanguage::new("", "Forced"),
            SubtitleLanguage::new("pt", "Português"),
        ];
        assert_eq!(service.find_preferred_subtitle_index(&tracks, "forced"), Some(0));
        // Unicode case folding, not ASCII: `Português` matches `português`.
        assert_eq!(
            service.find_preferred_subtitle_index(&tracks, "português"),
            Some(1)
        );
    }

    #[test]
    fn empty_preference_entries_are_skipped() {
        let service = StubService;
        let tracks = [
            SubtitleLanguage::new("fr", "French"),
            SubtitleLanguage::new("en", "English"),
        ];
        assert_eq!(service.find_preferred_subtitle_index(&tracks, ",,en,"), Some(1));
    }
}
