//! Local-library search (`Screenbox.Core/Services/SearchService.cs`).
//!
//! Two entry points, both pure functions over borrowed snapshots:
//!
//! - [`search_local_library`] — the five ranked category lists behind the search results page.
//! - [`get_suggestions`] — the at-most-10 dropdown rows behind the `AutoSuggestBox`.
//!
//! # Matching
//!
//! Only the display name is searched ([`Named::name`]): not artist/album/genre tags, not paths. A name matches
//! when the query occurs anywhere in it, compared case-insensitively. The result order is the match index
//! (earlier match first), and the sort is **stable**, so equal ranks keep library order — which is exactly
//! upstream's `Select(index).Where(>= 0).OrderBy(index)`, since LINQ's `OrderBy` is stable.
//!
//! There is no result cap and no query guard: `search_local_library("")` matches every item at index 0. The
//! callers trim and check for emptiness (`MainPageViewModel.SubmitSearch`), and the results page does its own
//! `Take(5)` per section.
//!
//! # Deviations
//!
//! - **`StringComparison.CurrentCultureIgnoreCase` → Unicode lowercase folding.** The port compares
//!   `char::to_lowercase` sequences, which agrees with .NET for ASCII and the common Latin/Greek/Cyrillic cases but
//!   differs for culture-specific pairs (Turkish dotless `ı`, `ß`/`SS`). The same deviation is documented for
//!   `LocationIndex` and `helpers::genre`; English tags are identical.
//! - **`IndexOf` returns a UTF-16 code-unit index in .NET, a char index here.** Ranks compare indexes of different
//!   strings, so what matters is that two names whose match starts at the same *character* tie. A byte index would
//!   break that tie for non-ASCII prefixes; a char index keeps it.
//! - **Album/artist tie order.** Upstream iterates `IReadOnlyDictionary.Values` (insertion order for
//!   `Dictionary<,>`, unspecified); the port's [`BTreeMap`] is key order. Because the sort is stable, this only
//!   reorders *equal-rank* albums/artists.
//!
//! # Performance
//!
//! The scan never allocates per item on the ASCII path: [`Query`] is prepared once (one folded pattern for a
//! non-ASCII query) and an ASCII query is matched straight against each name's bytes with `eq_ignore_ascii_case`.
//! A non-ASCII query rejects all-ASCII names without scanning and prefilters the rest on its first character before
//! building a `char` buffer for the few that could match. The P3-B5 benchmark (`examples/search_bench.rs`) records
//! the numbers in `context/performance.md`: 50k songs, p95 under 8 ms for ASCII queries and under 10 ms for
//! non-ASCII ones on the reference machine, inside the 16 ms budget with no prebuilt index.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

use screenbox_core::enums::SearchSuggestionType;
use screenbox_core::models::library::{MusicLibrary, Named, VideosLibrary};
use screenbox_core::models::{SearchResult, SearchSuggestion, SearchSuggestionData};

/// `MaxSuggestionsPerCategory` — how many rows each category may contribute.
pub const MAX_SUGGESTIONS_PER_CATEGORY: usize = 6;

/// `MaxTotalSuggestions` — the dropdown's hard size limit.
pub const MAX_TOTAL_SUGGESTIONS: usize = 10;

/// `IndexWeightFactor` — how much a later start position costs relative to the average word position.
pub const INDEX_WEIGHT_FACTOR: f64 = 0.1;

/// Finds `needle` in `haystack`, ignoring case, returning the **character** index of the first match.
///
/// Convenience wrapper over [`Query`]; the search loops build one [`Query`] per call and reuse it for every name.
#[must_use]
pub fn find_ignore_case(haystack: &str, needle: &str) -> Option<usize> {
    Query::new(needle).find_in(haystack)
}

/// A query prepared for repeated matching: the text plus, for a non-ASCII query, its folded characters.
///
/// Folding once per query is what keeps the scan allocation-free per item. An ASCII query is matched straight
/// against the name's bytes; a non-ASCII query compares against a `char` buffer built once, so a 50k-song scan
/// allocates one small buffer plus one per *matching* name (a non-ASCII name has to be collected to index its
/// chars). A first-character prefilter (`haystack.contains`) keeps the collecting path off names that cannot
/// match.
///
/// Matching is per-character lowercase folding, which approximates .NET's `StringComparison.CurrentCultureIgnoreCase`
/// (see the module docs for the divergences).
#[derive(Debug, Clone)]
pub struct Query<'a> {
    text: &'a str,
    folded: Option<Vec<char>>,
    /// UTF-8 spellings of the first folded character in its lower/upper forms, used as a substring prefilter.
    first_variants: Vec<String>,
}

impl<'a> Query<'a> {
    /// Prepares `text` for matching.
    #[must_use]
    pub fn new(text: &'a str) -> Self {
        if text.is_ascii() {
            return Self {
                text,
                folded: None,
                first_variants: Vec::new(),
            };
        }

        let folded: Vec<char> = text.chars().map(fold_char).collect();
        let mut first_variants = Vec::new();
        if let Some(&first) = folded.first() {
            for variant in [first, first.to_uppercase().next().unwrap_or(first)] {
                let spelling = variant.to_string();
                if !first_variants.contains(&spelling) {
                    first_variants.push(spelling);
                }
            }
        }
        Self {
            text,
            folded: Some(folded),
            first_variants,
        }
    }

    /// The query as written.
    #[must_use]
    pub const fn text(&self) -> &'a str {
        self.text
    }

    /// True when the query is empty or only whitespace (`string.IsNullOrWhiteSpace`).
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// True when the query contains a space, which selects the plain-index ranking branch.
    #[must_use]
    pub fn contains_space(&self) -> bool {
        self.text.contains(' ')
    }

    /// The character index of the first occurrence of the query in `haystack`.
    ///
    /// `Some(0)` for an empty query. Matching an ASCII query against a non-ASCII haystack compares bytes, which is
    /// sound because a non-ASCII byte can never equal an ASCII byte, so a match can only start on a character
    /// boundary; only the resulting byte offset is converted to a char index.
    #[must_use]
    pub fn find_in(&self, haystack: &str) -> Option<usize> {
        if self.text.is_empty() {
            return Some(0);
        }

        match &self.folded {
            None => {
                let offset = find_bytes_ignore_ascii_case(haystack.as_bytes(), self.text.as_bytes())?;
                if haystack.is_ascii() {
                    Some(offset)
                } else {
                    Some(haystack[..offset].chars().count())
                }
            }
            Some(pattern) => {
                if pattern.is_empty() {
                    return Some(0);
                }
                // A non-ASCII pattern has at least one non-ASCII char, which an all-ASCII name cannot contain.
                if haystack.is_ascii() {
                    return None;
                }
                if haystack.chars().count() < pattern.len() {
                    return None;
                }
                // Cheap prefilter: the first character must occur in some case spelling.
                if !self
                    .first_variants
                    .iter()
                    .any(|variant| haystack.contains(variant.as_str()))
                {
                    return None;
                }
                let hay: Vec<char> = haystack.chars().map(fold_char).collect();
                if pattern.len() > hay.len() {
                    return None;
                }
                hay.windows(pattern.len())
                    .position(|window| window == pattern.as_slice())
            }
        }
    }
}

/// Byte offset of the first ASCII-case-insensitive occurrence of `pattern` in `hay`.
fn find_bytes_ignore_ascii_case(hay: &[u8], pattern: &[u8]) -> Option<usize> {
    if pattern.is_empty() {
        return Some(0);
    }
    if pattern.len() > hay.len() {
        return None;
    }
    let first = pattern[0];
    let last_start = hay.len() - pattern.len();
    let mut offset = 0;
    while offset <= last_start {
        if hay[offset].eq_ignore_ascii_case(&first)
            && hay[offset..offset + pattern.len()].eq_ignore_ascii_case(pattern)
        {
            return Some(offset);
        }
        offset += 1;
    }
    None
}

/// The first lowercase character of `c` (`char::to_lowercase`'s first element), used to fold into a `char` buffer.
fn fold_char(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// `GetRanking(text, query)` — the suggestion rank; lower sorts first.
///
/// - blank `text` or `query` → `-1`.
/// - the query contains a space, or does not occur in `text` → the match index as an `f64`.
/// - otherwise `index * 0.1 + average(word index)` over the space-separated words of `text` that contain the
///   query. The average is over at least one word: the query has no space, so the matched substring lies inside one
///   split segment (the fallback below only exists so the function is total).
///
/// Upstream returns the *negative* index when the query is absent (`IndexOf` returns `-1`, `-2`, …); the port
/// returns `-1` because [`Query::find_in`] reports absence without an index. The branch is unreachable from
/// [`get_suggestions`] — every candidate matched already — so the difference cannot be observed.
#[must_use]
pub fn get_ranking(text: &str, query: &str) -> f64 {
    rank_with_query(text, &Query::new(query))
}

/// [`get_ranking`] with an already prepared query (the hot path inside [`get_suggestions`]).
#[must_use]
pub fn rank_with_query(text: &str, query: &Query<'_>) -> f64 {
    if text.trim().is_empty() || query.is_blank() {
        return -1.0;
    }

    let Some(index) = query.find_in(text) else {
        return -1.0;
    };
    if query.contains_space() {
        return index as f64;
    }

    let mut sum = 0_usize;
    let mut count = 0_usize;
    for word in text.split(' ').filter(|word| !word.is_empty()) {
        if let Some(word_index) = query.find_in(word) {
            sum += word_index;
            count += 1;
        }
    }

    let word_rank = if count == 0 {
        // Unreachable for a space-free query that matched, kept so the rank is always defined.
        index as f64
    } else {
        sum as f64 / count as f64
    };
    index as f64 * INDEX_WEIGHT_FACTOR + word_rank
}

/// Ranks `items` by match index, stably, keeping only the ones that contain `query`.
fn ranked<T: Named>(items: impl Iterator<Item = Arc<T>>, query: &Query<'_>) -> Vec<Arc<T>> {
    let mut matched: Vec<(usize, Arc<T>)> = items
        .filter_map(|item| query.find_in(item.name()).map(|index| (index, item)))
        .collect();
    // `sort_by_key` is stable, matching LINQ's `OrderBy`.
    matched.sort_by_key(|(index, _)| *index);
    matched.into_iter().map(|(_, item)| item).collect()
}

/// `SearchService.SearchLocalLibrary(query)`.
///
/// `songs` and `videos` share the `S` parameter because [`SearchResult`] stores both as `Vec<Arc<S>>` and upstream
/// has one `MediaViewModel` for both; P5-B3 passes `music.songs()` and `videos.videos()` of the same entity type.
#[must_use]
pub fn search_local_library<S, A, B, P>(
    query: &str,
    songs: &[Arc<S>],
    videos: &[Arc<S>],
    artists: &BTreeMap<String, Arc<A>>,
    albums: &BTreeMap<String, Arc<B>>,
    playlists: &[Arc<P>],
) -> SearchResult<S, A, B, P>
where
    S: Named,
    A: Named,
    B: Named,
    P: Named,
{
    let prepared = Query::new(query);
    SearchResult::new(
        query,
        ranked(songs.iter().cloned(), &prepared),
        ranked(videos.iter().cloned(), &prepared),
        ranked(artists.values().cloned(), &prepared),
        ranked(albums.values().cloned(), &prepared),
        ranked(playlists.iter().cloned(), &prepared),
    )
}

/// [`search_local_library`] over the library snapshots, in upstream's call shape.
#[must_use]
pub fn search_library<S, Album, Artist, P>(
    query: &str,
    music: &MusicLibrary<S, Album, Artist>,
    videos: &VideosLibrary<S>,
    playlists: &[Arc<P>],
) -> SearchResult<S, Artist, Album, P>
where
    S: Named,
    Album: Named,
    Artist: Named,
    P: Named,
{
    search_local_library(
        query,
        music.songs(),
        videos.videos(),
        music.artists(),
        music.albums(),
        playlists,
    )
}

/// `SearchService.GetSuggestions(query)`.
///
/// At most [`MAX_SUGGESTIONS_PER_CATEGORY`] rows per category, ranked by [`get_ranking`], then the best
/// [`MAX_TOTAL_SUGGESTIONS`]. No match yields a single `None` row carrying the trimmed query (the UI's
/// "search for this text" entry). A blank query yields nothing at all.
#[must_use]
pub fn get_suggestions<S, A, B, P>(
    query: &str,
    songs: &[Arc<S>],
    videos: &[Arc<S>],
    artists: &BTreeMap<String, Arc<A>>,
    albums: &BTreeMap<String, Arc<B>>,
    playlists: &[Arc<P>],
) -> Vec<SearchSuggestion<S, A, B, P>>
where
    S: Named,
    A: Named,
    B: Named,
    P: Named,
{
    if query.trim().is_empty() {
        return Vec::new();
    }

    let query_text = query.trim();
    let result = search_local_library(query_text, songs, videos, artists, albums, playlists);

    let mut candidates: Vec<SearchSuggestion<S, A, B, P>> = Vec::new();
    candidates.extend(
        result
            .songs
            .iter()
            .take(MAX_SUGGESTIONS_PER_CATEGORY)
            .map(|item| {
                SearchSuggestion::with_data(
                    SearchSuggestionType::Song,
                    item.name(),
                    SearchSuggestionData::Media(Arc::clone(item)),
                )
            }),
    );
    candidates.extend(
        result
            .videos
            .iter()
            .take(MAX_SUGGESTIONS_PER_CATEGORY)
            .map(|item| {
                SearchSuggestion::with_data(
                    SearchSuggestionType::Video,
                    item.name(),
                    SearchSuggestionData::Media(Arc::clone(item)),
                )
            }),
    );
    candidates.extend(
        result
            .artists
            .iter()
            .take(MAX_SUGGESTIONS_PER_CATEGORY)
            .map(|item| {
                SearchSuggestion::with_data(
                    SearchSuggestionType::Artist,
                    item.name(),
                    SearchSuggestionData::Artist(Arc::clone(item)),
                )
            }),
    );
    candidates.extend(
        result
            .albums
            .iter()
            .take(MAX_SUGGESTIONS_PER_CATEGORY)
            .map(|item| {
                SearchSuggestion::with_data(
                    SearchSuggestionType::Album,
                    item.name(),
                    SearchSuggestionData::Album(Arc::clone(item)),
                )
            }),
    );
    candidates.extend(
        result
            .playlists
            .iter()
            .take(MAX_SUGGESTIONS_PER_CATEGORY)
            .map(|item| {
                SearchSuggestion::with_data(
                    SearchSuggestionType::Playlist,
                    item.name(),
                    SearchSuggestionData::Playlist(Arc::clone(item)),
                )
            }),
    );

    let prepared = Query::new(query_text);
    let mut ranked_candidates: Vec<(f64, SearchSuggestion<S, A, B, P>)> = candidates
        .into_iter()
        .map(|candidate| (rank_with_query(&candidate.text, &prepared), candidate))
        .collect();
    // Stable, like LINQ's `OrderBy`: equal ranks keep the category order (songs, videos, artists, albums,
    // playlists) and, inside a category, the library order.
    ranked_candidates.sort_by(|(left, _), (right, _)| left.partial_cmp(right).unwrap_or(Ordering::Equal));
    ranked_candidates.truncate(MAX_TOTAL_SUGGESTIONS);

    if ranked_candidates.is_empty() {
        return vec![SearchSuggestion::text_only(
            SearchSuggestionType::None,
            query_text,
        )];
    }
    ranked_candidates
        .into_iter()
        .map(|(_, candidate)| candidate)
        .collect()
}

/// [`get_suggestions`] over the library snapshots.
#[must_use]
pub fn suggestions_for_library<S, Album, Artist, P>(
    query: &str,
    music: &MusicLibrary<S, Album, Artist>,
    videos: &VideosLibrary<S>,
    playlists: &[Arc<P>],
) -> Vec<SearchSuggestion<S, Artist, Album, P>>
where
    S: Named,
    Album: Named,
    Artist: Named,
    P: Named,
{
    get_suggestions(
        query,
        music.songs(),
        videos.videos(),
        music.artists(),
        music.albums(),
        playlists,
    )
}
