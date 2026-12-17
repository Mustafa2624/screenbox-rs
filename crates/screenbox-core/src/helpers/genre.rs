//! Genre tag splitting and matching (`Screenbox.Core/Helpers/GenreHelpers.cs`).
//!
//! `MusicInfo.Genre` is a single string even when the file carries several genres, because upstream joins
//! multi-value tags with `", "` while reading them. Both the genre list on the songs page and the genre filter use
//! these two functions to get individual values back out.
//!
//! # Case-insensitivity
//!
//! Upstream compares with `StringComparison.CurrentCultureIgnoreCase`, i.e. the *current UI culture's* casing
//! rules. That has two effects a Rust comparison cannot reproduce without ICU: Turkish dotless-`i` casing, and
//! culture-specific collation of composed characters. The port uses Unicode default case folding
//! (`str::to_lowercase`), which is what the C# `OrdinalIgnoreCase` comparison would do, and documents the
//! difference here. For the English-only UI this batch targets, the two agree on every genre tag in practice.

/// The delimiters that separate genres inside one tag value (`GenreDelimiters`).
pub const GENRE_DELIMITERS: [char; 2] = [',', ';'];

/// Splits a genre tag into individual, trimmed, non-empty genres (`GenreHelpers.SplitGenres`).
///
/// Returns an empty vector for `None`, `""` and whitespace-only input.
#[must_use]
pub fn split_genres(genre: Option<&str>) -> Vec<&str> {
    let Some(genre) = genre else {
        return Vec::new();
    };
    if genre.trim().is_empty() {
        return Vec::new();
    }

    genre
        .split(GENRE_DELIMITERS)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

/// Whether a genre tag contains `target` (`GenreHelpers.MatchesGenre`).
///
/// A tag without a delimiter is compared whole (after trimming); a tag with several genres matches when any part
/// equals `target`. `target` itself is not trimmed, matching upstream.
#[must_use]
pub fn matches_genre(genre_property: Option<&str>, target: &str) -> bool {
    let Some(genre_property) = genre_property else {
        return false;
    };
    if genre_property.trim().is_empty() {
        return false;
    }

    if !genre_property.contains(GENRE_DELIMITERS) {
        return equals_ignore_case(genre_property.trim(), target);
    }

    split_genres(Some(genre_property))
        .into_iter()
        .any(|part| equals_ignore_case(part, target))
}

fn equals_ignore_case(left: &str, right: &str) -> bool {
    // `str::eq_ignore_ascii_case` would mangle non-ASCII tags (a genre is free text), so fold first. Allocations
    // only happen when a string actually contains non-ASCII uppercase text; ASCII compares cheaply first.
    left == right || left.to_lowercase() == right.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_genres_of_null_or_whitespace_is_empty() {
        assert!(split_genres(None).is_empty());
        assert!(split_genres(Some("")).is_empty());
        assert!(split_genres(Some("   ")).is_empty());
    }

    #[test]
    fn split_genres_of_a_single_genre_trims_it() {
        assert_eq!(split_genres(Some("  Rock  ")), ["Rock"]);
    }

    #[test]
    fn split_genres_handles_commas_semicolons_and_empty_entries() {
        let result = split_genres(Some("Pop, Rock ; Alternative ; ; Ambient"));

        assert_eq!(result.len(), 4);
        for expected in ["Pop", "Rock", "Alternative", "Ambient"] {
            assert!(result.contains(&expected), "missing {expected} in {result:?}");
        }
    }

    #[test]
    fn a_single_genre_matches_case_insensitively() {
        assert!(matches_genre(Some("Rock"), "rock"));
        assert!(matches_genre(Some("ROCK"), "Rock"));
        assert!(!matches_genre(Some("Pop"), "Rock"));
        assert!(!matches_genre(None, "Rock"));
        assert!(!matches_genre(Some(""), "Rock"));
    }

    #[test]
    fn a_multi_genre_tag_matches_any_part() {
        assert!(matches_genre(Some("Rock, Pop"), "Rock"));
        assert!(matches_genre(Some("Rock, Pop"), "pop"));
        assert!(matches_genre(Some("Soundtrack; Classical"), "Classical"));
        assert!(!matches_genre(Some("Soundtrack; Classical"), "Jazz"));
    }

    #[test]
    fn non_ascii_genres_match_case_insensitively() {
        assert!(matches_genre(Some("Música"), "música"));
        assert!(matches_genre(Some("ÉLECTRO, Pop"), "électro"));
    }
}
