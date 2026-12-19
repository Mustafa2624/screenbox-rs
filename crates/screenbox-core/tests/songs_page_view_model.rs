//! The Songs page (`SongsPageViewModelTests`).

mod support;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use screenbox_core::enums::SongSortOrder;
use screenbox_core::models::MusicLibrary;
use screenbox_core::state::{LibraryContext, LibrarySettingsContext};
use screenbox_core::testing::MemorySettingsStorage;
use screenbox_core::view_models::albums_page::MusicLibraryContext;
use screenbox_core::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel, SongsPageViewModel};

fn music(
    songs: Vec<Arc<MediaViewModel>>,
    genres: Vec<String>,
) -> MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel> {
    MusicLibrary::new(
        songs,
        BTreeMap::new(),
        BTreeMap::new(),
        genres,
        Arc::new(AlbumViewModel::new("", "")),
        Arc::new(ArtistViewModel::new("")),
    )
}

fn library() -> Rc<RefCell<MusicLibraryContext>> {
    Rc::new(RefCell::new(LibraryContext::with_libraries(
        None,
        music(Vec::new(), Vec::new()),
        screenbox_core::models::VideosLibrary::empty(),
    )))
}

fn settings() -> Rc<RefCell<LibrarySettingsContext>> {
    Rc::new(RefCell::new(LibrarySettingsContext::new(
        MemorySettingsStorage::new(),
        None,
    )))
}

fn page(
    library: &Rc<RefCell<MusicLibraryContext>>,
    settings: &Rc<RefCell<LibrarySettingsContext>>,
) -> SongsPageViewModel {
    SongsPageViewModel::new(Rc::clone(library), Rc::clone(settings), None, None)
}

#[test]
fn constructor_initializes_sort_by_from_settings() {
    let library = library();
    let settings = settings();
    settings.borrow_mut().set_songs_sort_order(SongSortOrder::Artist);

    let page = page(&library, &settings);

    assert_eq!(page.sort_by(), SongSortOrder::Artist);
    assert_eq!(page.selected_genre(), None);
}

#[test]
fn sort_by_when_changed_updates_persistent_settings() {
    let library = library();
    let settings = settings();
    settings.borrow_mut().set_songs_sort_order(SongSortOrder::Title);
    let mut page = page(&library, &settings);

    page.set_sort_by(SongSortOrder::Album);

    assert_eq!(settings.borrow_mut().songs_sort_order(), SongSortOrder::Album);
}

#[test]
fn set_sort_by_command_updates_sort_by_and_settings() {
    let library = library();
    let settings = settings();
    settings.borrow_mut().set_songs_sort_order(SongSortOrder::Title);
    let mut page = page(&library, &settings);

    page.set_sort_by_command(SongSortOrder::DateAdded);

    assert_eq!(page.sort_by(), SongSortOrder::DateAdded);
    assert_eq!(settings.borrow_mut().songs_sort_order(), SongSortOrder::DateAdded);
}

#[test]
fn set_genre_command_updates_selected_genre() {
    let library = library();
    let settings = settings();
    let mut page = page(&library, &settings);

    page.set_genre_command(Some("Rock".to_string()));
    assert_eq!(page.selected_genre(), Some("Rock"));

    page.set_genre_command(Some(String::new()));
    assert_eq!(page.selected_genre(), Some(""));

    page.set_genre_command(None);
    assert_eq!(page.selected_genre(), None);
}

#[test]
fn fetch_songs_when_filtered_by_genre_filters_songs_and_grouped_songs() {
    let song1 = support::music_media("Song A", "Rock");
    let song2 = support::music_media("Song B", "Pop; Rock");
    let song3 = support::music_media("Song C", "");

    let snapshot = music(
        vec![song1, song2, song3],
        vec!["Pop".to_string(), "Rock".to_string()],
    );
    let library = Rc::new(RefCell::new(LibraryContext::with_libraries(
        None,
        snapshot,
        screenbox_core::models::VideosLibrary::empty(),
    )));
    let settings = settings();
    let mut page = page(&library, &settings);

    page.fetch_songs();
    assert_eq!(page.songs().len(), 3);
    assert!(page.genres().iter().any(|genre| genre == "Pop"));
    assert!(page.genres().iter().any(|genre| genre == "Rock"));

    page.set_selected_genre(Some("Rock".to_string()));
    assert_eq!(page.songs().len(), 2);
    assert!(page.songs().iter().any(|song| song.name() == "Song A"));
    assert!(page.songs().iter().any(|song| song.name() == "Song B"));

    page.set_selected_genre(Some("Pop".to_string()));
    assert_eq!(page.songs().len(), 1);
    assert_eq!(page.songs()[0].name(), "Song B");

    page.set_selected_genre(Some(String::new()));
    assert_eq!(page.songs().len(), 1);
    assert_eq!(page.songs()[0].name(), "Song C");

    page.set_selected_genre(None);
    assert_eq!(page.songs().len(), 3);
}

#[test]
fn fetch_songs_updates_songs_and_grouped_songs() {
    let library = library();
    let settings = settings();
    let mut page = page(&library, &settings);

    assert!(page.songs().is_empty());
    assert!(page.grouped_songs().is_empty());

    let song = support::music_media("Song A", "Rock");
    let snapshot = music(vec![Arc::clone(&song)], vec!["Rock".to_string()]);
    library.borrow_mut().set_music(snapshot);
    page.fetch_songs();

    assert_eq!(page.songs().len(), 1);
    assert!(!page.grouped_songs().is_empty());
    assert!(
        page.grouped_songs()
            .iter()
            .flat_map(|group| group.to_vec())
            .any(|candidate| Arc::ptr_eq(&candidate, &song))
    );
}

#[test]
fn fetch_songs_while_loading_a_partial_snapshot_does_not_reset_a_missing_genre() {
    let library = library();
    library.borrow_mut().set_is_loading_music(true);
    library.borrow_mut().set_music(music(
        vec![support::music_media("Song A", "Pop")],
        vec!["Pop".to_string()],
    ));
    let settings = settings();
    let mut page = page(&library, &settings);
    page.set_selected_genre(Some("Jazz".to_string()));

    page.fetch_songs();

    // During a partial rescan, SelectedGenre must not be cleared even if not in the partial snapshot.
    assert_eq!(page.selected_genre(), Some("Jazz"));
}

#[test]
fn fetch_songs_when_loading_complete_resets_a_missing_genre() {
    let library = library();
    library.borrow_mut().set_is_loading_music(false);
    library.borrow_mut().set_music(music(
        vec![support::music_media("Song A", "Pop")],
        vec!["Pop".to_string()],
    ));
    let settings = settings();
    let mut page = page(&library, &settings);
    page.set_selected_genre(Some("Jazz".to_string()));

    page.fetch_songs();

    // Once loading has finished, a genre not present in the library must be reset to null.
    assert_eq!(page.selected_genre(), None);
}
