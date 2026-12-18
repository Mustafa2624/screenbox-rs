//! Local-library search (`SearchService.cs`, P3-B5).
//!
//! There is no `SearchServiceTests.cs` upstream, so these cases are derived from the branches of
//! `SearchLocalLibrary`, `GetSuggestions` and `GetRanking`, plus the upstream call-shape helpers. The port has no
//! upstream test names to mirror here.

use std::collections::BTreeMap;
use std::sync::Arc;

use screenbox_core::enums::SearchSuggestionType;
use screenbox_core::models::SearchSuggestionData;
use screenbox_core::models::library::{MusicLibrary, Named, VideosLibrary};
use screenbox_media::search::{
    MAX_SUGGESTIONS_PER_CATEGORY, MAX_TOTAL_SUGGESTIONS, find_ignore_case, get_ranking, get_suggestions,
    search_library, search_local_library, suggestions_for_library,
};

/// A test entity carrying only the display name search reads.
#[derive(Debug, PartialEq, Eq)]
struct Item {
    name: String,
    /// Distinguishes items with the same name so assertions can identify which handle came back.
    id: u32,
}

impl Item {
    fn new(id: u32, name: &str) -> Arc<Self> {
        Arc::new(Self {
            name: name.to_string(),
            id,
        })
    }
}

impl Named for Item {
    fn name(&self) -> &str {
        &self.name
    }
}

type Inputs = (
    Vec<Arc<Item>>,
    Vec<Arc<Item>>,
    BTreeMap<String, Arc<Item>>,
    BTreeMap<String, Arc<Item>>,
    Vec<Arc<Item>>,
);

fn empty_inputs() -> Inputs {
    (
        Vec::new(),
        Vec::new(),
        BTreeMap::new(),
        BTreeMap::new(),
        Vec::new(),
    )
}

fn ids(items: &[Arc<Item>]) -> Vec<u32> {
    items.iter().map(|item| item.id).collect()
}

fn run(query: &str, inputs: &Inputs) -> screenbox_core::models::SearchResult<Item, Item, Item, Item> {
    let (songs, videos, artists, albums, playlists) = inputs;
    search_local_library(query, songs, videos, artists, albums, playlists)
}

fn suggest(
    query: &str,
    inputs: &Inputs,
) -> Vec<screenbox_core::models::SearchSuggestion<Item, Item, Item, Item>> {
    let (songs, videos, artists, albums, playlists) = inputs;
    get_suggestions(query, songs, videos, artists, albums, playlists)
}

// ---------------------------------------------------------------- find_ignore_case

#[test]
fn find_ignore_case_matches_first_occurrence_char_index() {
    assert_eq!(find_ignore_case("Midnight City", "night"), Some(3));
    assert_eq!(find_ignore_case("night night", "NIGHT"), Some(0));
    assert_eq!(find_ignore_case("abc", "abc"), Some(0));
    assert_eq!(find_ignore_case("abc", "abcd"), None);
    assert_eq!(find_ignore_case("abc", "x"), None);
}

#[test]
fn find_ignore_case_empty_needle_matches_at_zero() {
    assert_eq!(find_ignore_case("anything", ""), Some(0));
    assert_eq!(find_ignore_case("", ""), Some(0));
    assert_eq!(find_ignore_case("", "a"), None);
}

#[test]
fn find_ignore_case_reports_char_index_for_multibyte_prefixes() {
    // "é" is two bytes in UTF-8, one char; the index is the char index, not the byte offset.
    assert_eq!(find_ignore_case("éclair", "clair"), Some(1));
    assert_eq!(find_ignore_case("東京タワー", "タワー"), Some(2));
    // Case folding works outside ASCII too.
    assert_eq!(find_ignore_case("ÜBER", "über"), Some(0));
}

#[test]
fn find_ignore_case_non_ascii_haystack_with_ascii_needle() {
    assert_eq!(find_ignore_case("Café del Mar", "DEL"), Some(5));
    assert_eq!(find_ignore_case("Café del Mar", "café"), Some(0));
}

#[test]
fn find_ignore_case_non_ascii_needle() {
    // A non-ASCII query folds once and matches case-insensitively in a non-ASCII name.
    assert_eq!(find_ignore_case("Café del Mar", "É"), Some(3));
    assert_eq!(find_ignore_case("café del mar", "CAFÉ"), Some(0));
    assert_eq!(find_ignore_case("東京タワー", "タワ"), Some(2));
    assert_eq!(find_ignore_case("Café del Mar", "thé"), None);
    // A query longer than the name is rejected without a full scan.
    assert_eq!(find_ignore_case("é", "éé"), None);
}

#[test]
fn query_reuses_folding_across_names() {
    let query = screenbox_media::search::Query::new("über");
    assert_eq!(query.text(), "über");
    assert!(!query.is_blank());
    assert!(!query.contains_space());
    assert_eq!(query.find_in("Über Alles"), Some(0));
    assert_eq!(query.find_in("Alles Über"), Some(6));
    assert_eq!(query.find_in("nope"), None);

    let blank = screenbox_media::search::Query::new("  \t ");
    assert!(blank.is_blank());

    let spaced = screenbox_media::search::Query::new("a b");
    assert!(spaced.contains_space());
}

// ---------------------------------------------------------------- SearchLocalLibrary

#[test]
fn search_matches_only_display_name_ignoring_case() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(1, "Midnight City"));
    inputs.0.push(Item::new(2, "Noon"));
    let result = run("MIDNIGHT", &inputs);
    assert_eq!(ids(&result.songs), vec![1]);
    assert_eq!(result.query, "MIDNIGHT");
    assert!(result.has_items());
}

#[test]
fn search_sorts_by_match_index_and_keeps_library_order_on_ties() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(1, "xxabc"));
    inputs.0.push(Item::new(2, "abc xx"));
    inputs.0.push(Item::new(3, "xabc"));
    inputs.0.push(Item::new(4, "abc"));
    inputs.0.push(Item::new(5, "abc abc"));
    let result = run("abc", &inputs);
    // Index 0: items 2, 4, 5 in library order; index 1: item 3; index 2: item 1.
    assert_eq!(ids(&result.songs), vec![2, 4, 5, 3, 1]);
}

#[test]
fn search_covers_every_category() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(10, "blue song"));
    inputs.1.push(Item::new(20, "blue video"));
    inputs.2.insert("a".into(), Item::new(30, "blue artist"));
    inputs.3.insert("a".into(), Item::new(40, "blue album"));
    inputs.4.push(Item::new(50, "blue playlist"));
    let result = run("blue", &inputs);
    assert_eq!(ids(&result.songs), vec![10]);
    assert_eq!(ids(&result.videos), vec![20]);
    assert_eq!(ids(&result.artists), vec![30]);
    assert_eq!(ids(&result.albums), vec![40]);
    assert_eq!(ids(&result.playlists), vec![50]);
    assert!(result.has_items());
}

#[test]
fn search_does_not_cross_categories() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(1, "blue song"));
    let result = run("blue", &inputs);
    assert_eq!(ids(&result.songs), vec![1]);
    assert!(result.videos.is_empty());
    assert!(result.artists.is_empty());
    assert!(result.albums.is_empty());
    assert!(result.playlists.is_empty());
}

#[test]
fn search_has_no_result_cap() {
    let mut inputs = empty_inputs();
    for id in 0..20 {
        inputs.0.push(Item::new(id, &format!("match {id}")));
    }
    let result = run("match", &inputs);
    assert_eq!(result.songs.len(), 20);
}

#[test]
fn search_empty_query_matches_everything_in_order() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(1, "b"));
    inputs.0.push(Item::new(2, "a"));
    let result = run("", &inputs);
    assert_eq!(ids(&result.songs), vec![1, 2]);
    assert_eq!(result.query, "");
}

#[test]
fn search_no_match_returns_empty_lists() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(1, "Midnight City"));
    let result = run("zzz", &inputs);
    assert!(!result.has_items());
    assert_eq!(result.query, "zzz");
}

#[test]
fn search_artist_and_album_tie_order_is_map_key_order() {
    let mut inputs = empty_inputs();
    inputs.2.insert("b".into(), Item::new(1, "x band"));
    inputs.2.insert("a".into(), Item::new(2, "x artist"));
    inputs.3.insert("z".into(), Item::new(3, "x record"));
    inputs.3.insert("m".into(), Item::new(4, "x disk"));
    let result = run("x", &inputs);
    // Documented deviation: BTreeMap iterates in key order, not insertion. The sort is stable so equal ranks
    // follow that order.
    assert_eq!(ids(&result.artists), vec![2, 1]);
    assert_eq!(ids(&result.albums), vec![4, 3]);
}

#[test]
fn search_library_helper_reads_the_snapshots() {
    let song = Item::new(1, "alpha song");
    let album = Item::new(2, "alpha album");
    let artist = Item::new(3, "alpha artist");
    let video = Item::new(4, "alpha video");
    let playlist = Item::new(5, "alpha playlist");

    let mut albums = BTreeMap::new();
    albums.insert("album".into(), Arc::clone(&album));
    let mut artists = BTreeMap::new();
    artists.insert("artist".into(), Arc::clone(&artist));
    let music = MusicLibrary::new(
        vec![Arc::clone(&song)],
        albums,
        artists,
        Vec::new(),
        Item::new(90, "unknown album"),
        Item::new(91, "unknown artist"),
    );
    let videos = VideosLibrary::new(vec![Arc::clone(&video)]);
    let playlists = vec![Arc::clone(&playlist)];

    let result = search_library("alpha", &music, &videos, &playlists);
    assert_eq!(ids(&result.songs), vec![1]);
    assert_eq!(ids(&result.videos), vec![4]);
    assert_eq!(ids(&result.artists), vec![3]);
    assert_eq!(ids(&result.albums), vec![2]);
    assert_eq!(ids(&result.playlists), vec![5]);
}

// ---------------------------------------------------------------- GetSuggestions

#[test]
fn suggestions_blank_query_is_empty() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(1, "Midnight City"));
    assert!(suggest("", &inputs).is_empty());
    assert!(suggest("   ", &inputs).is_empty());
    assert!(suggest("\t\n", &inputs).is_empty());
}

#[test]
fn suggestions_trim_the_query_and_carry_it_in_the_none_fallback() {
    let inputs = empty_inputs();
    let rows = suggest("  nothing  ", &inputs);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, SearchSuggestionType::None);
    assert_eq!(rows[0].text, "nothing");
    assert!(rows[0].data.is_none());
}

#[test]
fn suggestions_cap_each_category_at_six() {
    let mut inputs = empty_inputs();
    // Eight matching songs; only the first six (by match index then library order) become candidates.
    for id in 0..8 {
        inputs.0.push(Item::new(id, &format!("hit {id}")));
    }
    let rows = suggest("hit", &inputs);
    assert_eq!(rows.len(), MAX_SUGGESTIONS_PER_CATEGORY);
    let ids_in_rows: Vec<u32> = rows
        .iter()
        .map(|row| match &row.data {
            Some(SearchSuggestionData::Media(item)) => item.id,
            other => panic!("expected media, got {other:?}"),
        })
        .collect();
    // Ids 0..6 are the six candidates; 6 and 7 were dropped by the per-category cap.
    assert_eq!(ids_in_rows, vec![0, 1, 2, 3, 4, 5]);
}

#[test]
fn suggestions_cap_total_at_ten_across_categories() {
    let mut inputs = empty_inputs();
    for id in 0..6 {
        inputs.0.push(Item::new(id, &format!("hit song {id}")));
        inputs.1.push(Item::new(100 + id, &format!("hit video {id}")));
    }
    let rows = suggest("hit", &inputs);
    assert_eq!(rows.len(), MAX_TOTAL_SUGGESTIONS);
    let kinds: Vec<SearchSuggestionType> = rows.iter().map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        vec![
            SearchSuggestionType::Song,
            SearchSuggestionType::Song,
            SearchSuggestionType::Song,
            SearchSuggestionType::Song,
            SearchSuggestionType::Song,
            SearchSuggestionType::Song,
            SearchSuggestionType::Video,
            SearchSuggestionType::Video,
            SearchSuggestionType::Video,
            SearchSuggestionType::Video,
        ]
    );
    // Equal ranks (all start at index 0 with the word at 0) keep category order, so the last two videos
    // are the ones the total cap drops.
    let video_ids: Vec<u32> = rows[6..]
        .iter()
        .map(|row| match &row.data {
            Some(SearchSuggestionData::Media(item)) => item.id,
            other => panic!("expected media, got {other:?}"),
        })
        .collect();
    assert_eq!(video_ids, vec![100, 101, 102, 103]);
}

#[test]
fn suggestions_use_one_rank_per_category_order_on_equal_ranks() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(1, "same"));
    inputs.1.push(Item::new(2, "same"));
    inputs.2.insert("a".into(), Item::new(3, "same"));
    inputs.3.insert("a".into(), Item::new(4, "same"));
    inputs.4.push(Item::new(5, "same"));
    let rows = suggest("same", &inputs);
    let kinds: Vec<SearchSuggestionType> = rows.iter().map(|row| row.kind).collect();
    // Stable sort on equal rank keeps candidate order: songs, videos, artists, albums, playlists.
    assert_eq!(
        kinds,
        vec![
            SearchSuggestionType::Song,
            SearchSuggestionType::Video,
            SearchSuggestionType::Artist,
            SearchSuggestionType::Album,
            SearchSuggestionType::Playlist,
        ]
    );
}

#[test]
fn suggestions_carry_the_matching_entity_and_its_text() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(1, "Midnight City"));
    inputs.1.push(Item::new(2, "Midnight Video"));
    inputs.2.insert("a".into(), Item::new(3, "Midnight Artist"));
    inputs.3.insert("a".into(), Item::new(4, "Midnight Album"));
    inputs.4.push(Item::new(5, "Midnight Playlist"));
    let rows = suggest("midnight", &inputs);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0].text, "Midnight City");
    assert!(matches!(rows[0].data, Some(SearchSuggestionData::Media(ref item)) if item.id == 1));
    assert_eq!(rows[1].text, "Midnight Video");
    assert!(matches!(rows[1].data, Some(SearchSuggestionData::Media(ref item)) if item.id == 2));
    assert_eq!(rows[2].text, "Midnight Artist");
    assert!(matches!(rows[2].data, Some(SearchSuggestionData::Artist(ref item)) if item.id == 3));
    assert_eq!(rows[3].text, "Midnight Album");
    assert!(matches!(rows[3].data, Some(SearchSuggestionData::Album(ref item)) if item.id == 4));
    assert_eq!(rows[4].text, "Midnight Playlist");
    assert!(matches!(rows[4].data, Some(SearchSuggestionData::Playlist(ref item)) if item.id == 5));
}

#[test]
fn suggestions_suggestions_for_library_reads_snapshots() {
    let music = MusicLibrary::new(
        vec![Item::new(1, "alpha song")],
        BTreeMap::new(),
        BTreeMap::new(),
        Vec::new(),
        Item::new(90, "unknown album"),
        Item::new(91, "unknown artist"),
    );
    let videos = VideosLibrary::new(Vec::new());
    let playlists: Vec<Arc<Item>> = Vec::new();
    let rows = suggestions_for_library("alpha", &music, &videos, &playlists);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, SearchSuggestionType::Song);
}

// ---------------------------------------------------------------- GetRanking

#[test]
fn ranking_blank_text_or_query_is_minus_one() {
    assert_eq!(get_ranking("", "a"), -1.0);
    assert_eq!(get_ranking("   ", "a"), -1.0);
    assert_eq!(get_ranking("abc", ""), -1.0);
    assert_eq!(get_ranking("abc", "   "), -1.0);
}

#[test]
fn ranking_with_a_space_in_the_query_is_the_match_index() {
    // The query contains a space → the word-rank branch is skipped, and the plain index is returned.
    assert_eq!(get_ranking("foo bar baz", "bar baz"), 4.0);
    assert_eq!(get_ranking("foo bar baz", "foo bar"), 0.0);
}

#[test]
fn ranking_a_space_free_query_uses_index_times_point_one_plus_average_word_index() {
    // "Rise" starts the second word at char 4: index = 4, word rank = 0 → 0.4.
    let rise = get_ranking("Sun Rise", "rise");
    assert!((rise - 0.4).abs() < 1e-9, "got {rise}");

    // A match inside the only word: index 2, word rank 2 → 2.2.
    let inside = get_ranking("abRise", "rise");
    assert!((inside - 2.2).abs() < 1e-9, "got {inside}");

    // The same query in a later word ranks worse than an earlier word.
    assert!(get_ranking("Sun Rise", "rise") < get_ranking("Sun Shine Rise", "rise"));
}

#[test]
fn ranking_averages_over_every_matching_word() {
    // Both words contain "on": "one" at 0, "song" at 1 → average 0.5; index 0 → 0.5.
    let rank = get_ranking("one song", "on");
    assert!((rank - 0.5).abs() < 1e-9, "got {rank}");
}

#[test]
fn ranking_of_an_absent_query_is_minus_one() {
    // Upstream returns IndexOf's -1 here; the port has no index for absence and documents -1.
    assert_eq!(get_ranking("Sun Rise", "xyz"), -1.0);
}

#[test]
fn ranking_ignores_case() {
    let lower = get_ranking("Sun Rise", "rise");
    let upper = get_ranking("Sun Rise", "RISE");
    assert!((lower - upper).abs() < 1e-9);
}

// ---------------------------------------------------------------- suggestion ordering

#[test]
fn suggestions_rank_early_matches_before_later_matches() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(1, "xx hit")); // index 3, word starts at 0 → 0.3
    inputs.0.push(Item::new(2, "hit xx")); // index 0, word starts at 0 → 0.0
    inputs.0.push(Item::new(3, "xhit")); // index 1, the only word matches at 1 → 1.1
    let rows = suggest("hit", &inputs);
    let got: Vec<u32> = rows
        .iter()
        .map(|row| match &row.data {
            Some(SearchSuggestionData::Media(item)) => item.id,
            other => panic!("expected media, got {other:?}"),
        })
        .collect();
    // The word-start match in "xx hit" (index 3, rank 0.3) beats the mid-word match in "xhit" (index 1,
    // rank 1.1): the average word index contributes more than the 0.1-weighted start offset.
    assert_eq!(got, vec![2, 1, 3]);
}

#[test]
fn suggestions_prefer_a_word_start_over_a_mid_word_match() {
    let mut inputs = empty_inputs();
    inputs.0.push(Item::new(1, "abhit")); // index 2, word rank 2 → 2.2
    inputs.0.push(Item::new(2, "hit ab")); // index 0, word rank 0 → 0.0
    inputs.0.push(Item::new(3, "ab hit")); // index 3, word rank 0 → 0.3
    let rows = suggest("hit", &inputs);
    let got: Vec<u32> = rows
        .iter()
        .map(|row| match &row.data {
            Some(SearchSuggestionData::Media(item)) => item.id,
            other => panic!("expected media, got {other:?}"),
        })
        .collect();
    // The word-start match at index 3 (rank 0.3) beats the mid-word match at index 2 (rank 2.2).
    assert_eq!(got, vec![2, 3, 1]);
}
