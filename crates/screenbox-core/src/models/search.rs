//! Search result and suggestion models, ported from `Screenbox.Core/Models/{SearchResult,SearchSuggestion}.cs`.
//!
//! Upstream's `SearchSuggestion.Data` is an `object?` that the UI type-switches on. The port replaces the
//! downcast chain with [`SearchSuggestionData`], which says the same thing at the type level: a suggestion
//! either carries one of the four entity kinds or nothing.
//!
//! Both types are generic over the entity handles because the concrete ones (`MediaViewModel`,
//! `AlbumViewModel`, `ArtistViewModel`, `PlaylistViewModel`) arrive in P5-B3. Songs and videos share one type
//! parameter: upstream declares two lists but both hold `MediaViewModel`.

use std::sync::Arc;

use crate::enums::SearchSuggestionType;

/// The result of one search query (`SearchResult`).
///
/// `S` is the media entity (songs and videos), `A` the artist, `B` the album and `P` the playlist. The lists
/// are already ranked by the search service; this type only groups them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult<S, A, B, P> {
    /// The text the results were produced for.
    pub query: String,
    /// Matching songs, best first.
    pub songs: Vec<Arc<S>>,
    /// Matching videos, best first.
    pub videos: Vec<Arc<S>>,
    /// Matching artists, best first.
    pub artists: Vec<Arc<A>>,
    /// Matching albums, best first.
    pub albums: Vec<Arc<B>>,
    /// Matching playlists, best first.
    pub playlists: Vec<Arc<P>>,
}

impl<S, A, B, P> SearchResult<S, A, B, P> {
    /// Creates a result from its parts (`new SearchResult(query, songs, videos, artists, albums, playlists)`).
    #[must_use]
    pub fn new(
        query: impl Into<String>,
        songs: Vec<Arc<S>>,
        videos: Vec<Arc<S>>,
        artists: Vec<Arc<A>>,
        albums: Vec<Arc<B>>,
        playlists: Vec<Arc<P>>,
    ) -> Self {
        Self {
            query: query.into(),
            songs,
            videos,
            artists,
            albums,
            playlists,
        }
    }

    /// True when any category matched (`HasItems`).
    #[must_use]
    pub fn has_items(&self) -> bool {
        !self.songs.is_empty()
            || !self.videos.is_empty()
            || !self.artists.is_empty()
            || !self.albums.is_empty()
            || !self.playlists.is_empty()
    }
}

/// What a suggestion carries, replacing upstream's `object? Data` type-switch
/// (`MainPageViewModel.SelectSuggestion`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchSuggestionData<S, A, B, P> {
    /// A song or video; the UI plays it.
    Media(Arc<S>),
    /// An artist; the UI navigates to the artist page.
    Artist(Arc<A>),
    /// An album; the UI navigates to the album page.
    Album(Arc<B>),
    /// A playlist; the UI navigates to the playlist page.
    Playlist(Arc<P>),
}

/// One search suggestion (`SearchSuggestion`).
///
/// The `None` suggestion type carries no data: it means "search for the typed text", which the UI handles by
/// navigating to the full results page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchSuggestion<S, A, B, P> {
    /// What kind of suggestion this is.
    pub kind: SearchSuggestionType,
    /// The text to show in the dropdown.
    pub text: String,
    /// The entity the suggestion refers to, if any.
    pub data: Option<SearchSuggestionData<S, A, B, P>>,
}

impl<S, A, B, P> SearchSuggestion<S, A, B, P> {
    /// A suggestion with no attached entity (`new SearchSuggestion(type, text)`).
    #[must_use]
    pub fn text_only(kind: SearchSuggestionType, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
            data: None,
        }
    }

    /// A suggestion that carries an entity (`new SearchSuggestion(type, text, data)`).
    #[must_use]
    pub fn with_data(
        kind: SearchSuggestionType,
        text: impl Into<String>,
        data: SearchSuggestionData<S, A, B, P>,
    ) -> Self {
        Self {
            kind,
            text: text.into(),
            data: Some(data),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handle<T>(value: T) -> Arc<T> {
        Arc::new(value)
    }

    type Result = SearchResult<String, u32, u32, u32>;
    type Suggestion = SearchSuggestion<String, u32, u32, u32>;

    #[test]
    fn has_items_covers_every_category() {
        let empty = Result::new("q", Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        assert!(!empty.has_items());

        let with_playlist = Result::new(
            "q",
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![handle(7_u32)],
        );
        assert!(with_playlist.has_items());

        let with_video = Result::new(
            "q",
            Vec::new(),
            vec![handle("clip".to_string())],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        assert!(with_video.has_items());
        assert_eq!(with_video.query, "q");
    }

    #[test]
    fn suggestion_without_data_marks_a_plain_query() {
        let suggestion = Suggestion::text_only(SearchSuggestionType::None, "midnight");
        assert_eq!(suggestion.kind, SearchSuggestionType::None);
        assert_eq!(suggestion.text, "midnight");
        assert!(suggestion.data.is_none());
    }

    #[test]
    fn suggestion_data_distinguishes_entity_kinds() {
        let media = handle("Midnight City".to_string());
        let song = Suggestion::with_data(
            SearchSuggestionType::Song,
            "Midnight City",
            SearchSuggestionData::Media(Arc::clone(&media)),
        );
        match song.data {
            Some(SearchSuggestionData::Media(found)) => assert!(Arc::ptr_eq(&found, &media)),
            other => panic!("expected a media suggestion, got {other:?}"),
        }

        let album = Suggestion::with_data(
            SearchSuggestionType::Album,
            "Hurry Up",
            SearchSuggestionData::Album(handle(1_u32)),
        );
        assert!(matches!(album.data, Some(SearchSuggestionData::Album(_))));

        let artist = Suggestion::with_data(
            SearchSuggestionType::Artist,
            "M83",
            SearchSuggestionData::Artist(handle(2_u32)),
        );
        assert!(matches!(artist.data, Some(SearchSuggestionData::Artist(_))));

        let playlist = Suggestion::with_data(
            SearchSuggestionType::Playlist,
            "Synthwave",
            SearchSuggestionData::Playlist(handle(3_u32)),
        );
        assert!(matches!(playlist.data, Some(SearchSuggestionData::Playlist(_))));
    }
}
