//! Search-suggestion enum.

use super::int_enum::csharp_enum;

csharp_enum! {
    /// What a search suggestion proposes (`Screenbox.Core.Enums.SearchSuggestionType`).
    ///
    /// Never persisted; `None` marks the "search for this text" row. `History` is not a member upstream even though
    /// the phase plan listed it as a possibility — the enum was audited and has no such member.
    pub enum SearchSuggestionType {
        /// No specific entity; the suggestion is the raw query.
        None = 0,
        /// A song.
        Song = 1,
        /// A composer.
        Composer = 2,
        /// A genre.
        Genre = 3,
        /// An album.
        Album = 4,
        /// An artist.
        Artist = 5,
        /// A video.
        Video = 6,
        /// A playlist.
        Playlist = 7,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_types_have_no_history_member() {
        // The phase plan speculated a `History` member; the upstream source has none and the port does not add one.
        assert_eq!(SearchSuggestionType::None.as_i32(), 0);
        assert_eq!(SearchSuggestionType::Playlist.as_i32(), 7);
        assert_eq!(SearchSuggestionType::COUNT, 8);
        assert_eq!(SearchSuggestionType::from_str_exact("History"), None);
    }
}
