//! Shell search wiring: the mapping from `screenbox_media::search` suggestions to the
//! `AutoSuggestBox` rows (glyph, accessible name), and the selection/submission decisions of
//! `MainPageViewModel` (`Screenbox.Core/ViewModels/MainPageViewModel.cs:178-243`).
//!
//! The search service itself lives in `screenbox-media` (`get_suggestions` / `search_library`); this
//! module converts its results to the UI's `Suggestion` and implements the upstream template
//! rules: `GlyphConverter.ToSearchSuggestionGlyph` and
//! `ItemLabelHelper.FormatAccessibleSearchSuggestionName`.

use screenbox_core::enums::SearchSuggestionType;
use screenbox_i18n::{Key, lookup};
use screenbox_ui::icons::Icon;
use screenbox_ui::widgets::input::Suggestion;

/// The category glyph for a suggestion (`GlyphConverter.ToSearchSuggestionGlyph`):
/// Song = Audio (E8D6), Album = MusicAlbum (E93C), Artist = Contact (E77B), Video = Movies (E8B2),
/// Playlist = Playlist (F00A8), everything else has none.
#[must_use]
pub const fn suggestion_icon(kind: SearchSuggestionType) -> Option<Icon> {
    match kind {
        SearchSuggestionType::Song => Some(Icon::Audio),
        SearchSuggestionType::Album => Some(Icon::MusicAlbum),
        SearchSuggestionType::Artist => Some(Icon::Contact),
        SearchSuggestionType::Video => Some(Icon::Movies),
        SearchSuggestionType::Playlist => Some(Icon::Playlist),
        SearchSuggestionType::None | SearchSuggestionType::Composer | SearchSuggestionType::Genre => None,
    }
}

/// `ItemLabelHelper.FormatAccessibleSearchSuggestionName`: a localized category prefix for Song
/// (`Song`), Album (`PropertyAlbum` = "Album"), Artist (`Artist`) and Video (`Video`), joined with a
/// space before the suggestion text; every other kind uses the text alone.
#[must_use]
pub fn accessible_name(kind: SearchSuggestionType, text: &str) -> String {
    let prefix = match kind {
        SearchSuggestionType::Song => Some(lookup(Key::Song)),
        SearchSuggestionType::Album => Some(lookup(Key::PropertyAlbum)),
        SearchSuggestionType::Artist => Some(lookup(Key::Artist)),
        SearchSuggestionType::Video => Some(lookup(Key::Video)),
        _ => None,
    };
    match prefix {
        Some(prefix) => format!("{prefix} {text}"),
        None => text.to_owned(),
    }
}

/// Builds the UI row for a search suggestion.
#[must_use]
pub fn to_suggestion(kind: SearchSuggestionType, text: &str) -> Suggestion {
    let mut suggestion = Suggestion::new(text).accessible_name(accessible_name(kind, text));
    if let Some(icon) = suggestion_icon(kind) {
        suggestion = suggestion.icon(icon);
    }
    suggestion
}

/// The five-way result of choosing a suggestion (`MainPageViewModel.SelectSuggestion`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuggestionTarget {
    /// A song or video: play the media (`PlayMediaMessage`; P7-B10 player).
    PlayMedia,
    /// An album: navigate `AlbumDetailsPage` with a plain entity parameter.
    AlbumDetails,
    /// An artist: navigate `ArtistDetailsPage` with a plain entity parameter.
    ArtistDetails,
    /// A playlist: navigate `PlaylistDetailsPage` with a plain entity parameter.
    PlaylistDetails,
    /// A text-only suggestion (`None`) or no data: nothing to navigate (`SelectSuggestion` returns).
    Nothing,
}

/// Maps a suggestion type to the action taken when it is chosen.
#[must_use]
pub const fn suggestion_target(kind: SearchSuggestionType) -> SuggestionTarget {
    match kind {
        SearchSuggestionType::Song | SearchSuggestionType::Video => SuggestionTarget::PlayMedia,
        SearchSuggestionType::Album => SuggestionTarget::AlbumDetails,
        SearchSuggestionType::Artist => SuggestionTarget::ArtistDetails,
        SearchSuggestionType::Playlist => SuggestionTarget::PlaylistDetails,
        SearchSuggestionType::None | SearchSuggestionType::Composer | SearchSuggestionType::Genre => {
            SuggestionTarget::Nothing
        }
    }
}

/// `MainPageViewModel.SubmitSearch`: the trimmed query when non-empty; an empty or
/// whitespace-only query does not navigate at all.
#[must_use]
pub fn submit_query(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// A query-submitted decision: either the chosen suggestion or the raw query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// A suggestion index was chosen: `SelectSuggestion`.
    Chosen(usize),
    /// No suggestion was chosen: `SubmitSearch` with the typed text.
    Search,
}

/// `NavViewSearchBox_OnQuerySubmitted`: a chosen suggestion wins over the raw query.
#[must_use]
pub const fn submit_outcome(chosen: Option<usize>) -> SubmitOutcome {
    match chosen {
        Some(index) => SubmitOutcome::Chosen(index),
        None => SubmitOutcome::Search,
    }
}

/// `UpdateSearchSuggestions` collection update contract: the new list replaces the old one in
/// place (stable order, no clear/add-all), so an equal list produces no change at all.
#[must_use]
pub fn replace_in_place(current: &mut Vec<Suggestion>, new: Vec<Suggestion>) -> bool {
    if current == &new {
        return false;
    }
    let old_len = current.len();
    let new_len = new.len();
    for (index, item) in new.into_iter().enumerate() {
        if index < old_len {
            if current[index] != item {
                current[index] = item;
            }
        } else {
            current.push(item);
        }
    }
    current.truncate(new_len);
    true
}

/// Whether the pane should close after a search submission (`MainPageViewModel.QuerySubmitted`:
/// `if (IsPaneOpen && displayMode != Expanded) IsPaneOpen = false`).
#[must_use]
pub const fn closes_pane_on_submit(pane_open: bool, expanded: bool) -> bool {
    pane_open && !expanded
}

/// Whether a search box text change comes from user input (`TextChanged` only calls
/// `UpdateSearchSuggestions` for `AutoSuggestionBoxTextChangeReason.UserInput`). Choosing a
/// suggestion sets the text directly and sends no user-input change.
#[must_use]
pub const fn changed_by_user_input(chosen_this_frame: bool) -> bool {
    !chosen_this_frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_match_to_search_suggestion_glyph() {
        assert_eq!(suggestion_icon(SearchSuggestionType::Song), Some(Icon::Audio));
        assert_eq!(
            suggestion_icon(SearchSuggestionType::Album),
            Some(Icon::MusicAlbum)
        );
        assert_eq!(suggestion_icon(SearchSuggestionType::Artist), Some(Icon::Contact));
        assert_eq!(suggestion_icon(SearchSuggestionType::Video), Some(Icon::Movies));
        assert_eq!(
            suggestion_icon(SearchSuggestionType::Playlist),
            Some(Icon::Playlist)
        );
        assert_eq!(suggestion_icon(SearchSuggestionType::None), None);
        assert_eq!(suggestion_icon(SearchSuggestionType::Composer), None);
        assert_eq!(suggestion_icon(SearchSuggestionType::Genre), None);
    }

    #[test]
    fn accessible_names_match_item_label_helper() {
        assert_eq!(
            accessible_name(SearchSuggestionType::Song, "Sintel"),
            "Song Sintel"
        );
        assert_eq!(
            accessible_name(SearchSuggestionType::Album, "Abbey Road"),
            "Album Abbey Road"
        );
        assert_eq!(
            accessible_name(SearchSuggestionType::Artist, "Beatles"),
            "Artist Beatles"
        );
        assert_eq!(
            accessible_name(SearchSuggestionType::Video, "Big Buck Bunny"),
            "Video Big Buck Bunny"
        );
        assert_eq!(
            accessible_name(SearchSuggestionType::Playlist, "Favourites"),
            "Favourites"
        );
        assert_eq!(
            accessible_name(SearchSuggestionType::None, "beethoven"),
            "beethoven"
        );
    }

    #[test]
    fn rows_carry_the_category_glyph_and_text() {
        let row = to_suggestion(SearchSuggestionType::Album, "Abbey Road");
        assert_eq!(row.text, "Abbey Road");
        assert_eq!(row.icon, Some(Icon::MusicAlbum));
        let text_only = to_suggestion(SearchSuggestionType::None, "beethoven");
        assert_eq!(text_only.icon, None);
    }

    #[test]
    fn selecting_a_suggestion_targets_the_main_page_view_model_actions() {
        assert_eq!(
            suggestion_target(SearchSuggestionType::Song),
            SuggestionTarget::PlayMedia
        );
        assert_eq!(
            suggestion_target(SearchSuggestionType::Video),
            SuggestionTarget::PlayMedia
        );
        assert_eq!(
            suggestion_target(SearchSuggestionType::Album),
            SuggestionTarget::AlbumDetails
        );
        assert_eq!(
            suggestion_target(SearchSuggestionType::Artist),
            SuggestionTarget::ArtistDetails
        );
        assert_eq!(
            suggestion_target(SearchSuggestionType::Playlist),
            SuggestionTarget::PlaylistDetails
        );
        assert_eq!(
            suggestion_target(SearchSuggestionType::None),
            SuggestionTarget::Nothing
        );
    }

    #[test]
    fn submit_trims_and_rejects_blank_queries() {
        assert_eq!(submit_query("  beethoven  "), Some("beethoven".to_owned()));
        assert_eq!(submit_query("   "), None);
        assert_eq!(submit_query(""), None);
        assert_eq!(submit_outcome(Some(2)), SubmitOutcome::Chosen(2));
        assert_eq!(submit_outcome(None), SubmitOutcome::Search);
    }

    #[test]
    fn suggestion_collection_updates_in_place() {
        let mut current = vec![
            to_suggestion(SearchSuggestionType::Song, "A"),
            to_suggestion(SearchSuggestionType::Album, "B"),
        ];
        let same = current.clone();
        assert!(!replace_in_place(&mut current, same.clone()));
        let changed = vec![to_suggestion(SearchSuggestionType::Song, "A")];
        assert!(replace_in_place(&mut current, changed));
        assert_eq!(current, same[..1].to_vec());
        let grown = vec![
            to_suggestion(SearchSuggestionType::Song, "A"),
            to_suggestion(SearchSuggestionType::Album, "B"),
            to_suggestion(SearchSuggestionType::Artist, "C"),
        ];
        assert!(replace_in_place(&mut current, grown.clone()));
        assert_eq!(current, grown);
        assert!(replace_in_place(&mut current, Vec::new()));
        assert!(current.is_empty());
    }

    #[test]
    fn pane_closes_on_submit_only_outside_expanded_mode() {
        assert!(closes_pane_on_submit(true, false));
        assert!(!closes_pane_on_submit(false, false));
        assert!(!closes_pane_on_submit(true, true));
    }

    #[test]
    fn choosing_a_suggestion_is_not_a_user_input_change() {
        assert!(changed_by_user_input(false));
        assert!(!changed_by_user_input(true));
    }
}
