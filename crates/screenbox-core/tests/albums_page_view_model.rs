//! The Albums page (`AlbumsPageViewModelTests`).

mod support;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use screenbox_core::enums::AlbumSortOrder;
use screenbox_core::models::MusicLibrary;
use screenbox_core::state::{LibraryContext, LibrarySettingsContext};
use screenbox_core::testing::MemorySettingsStorage;
use screenbox_core::view_models::albums_page::MusicLibraryContext;
use screenbox_core::view_models::{AlbumViewModel, AlbumsPageViewModel, ArtistViewModel, MediaViewModel};

fn music(
    songs: Vec<Arc<MediaViewModel>>,
    albums: BTreeMap<String, Arc<AlbumViewModel>>,
    genres: Vec<String>,
) -> MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel> {
    MusicLibrary::new(
        songs,
        albums,
        BTreeMap::new(),
        genres,
        Arc::new(AlbumViewModel::new("", "")),
        Arc::new(ArtistViewModel::new("")),
    )
}

fn library() -> Rc<RefCell<MusicLibraryContext>> {
    Rc::new(RefCell::new(LibraryContext::with_libraries(
        None,
        music(Vec::new(), BTreeMap::new(), Vec::new()),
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
) -> AlbumsPageViewModel {
    AlbumsPageViewModel::new(Rc::clone(library), Rc::clone(settings), None, None, None)
}

fn group_items(page: &AlbumsPageViewModel) -> Vec<Arc<AlbumViewModel>> {
    page.grouped_albums()
        .iter()
        .flat_map(|group| group.to_vec())
        .collect()
}

#[test]
fn constructor_initializes_sort_by_from_settings() {
    let library = library();
    let settings = settings();
    settings.borrow_mut().set_albums_sort_order(AlbumSortOrder::Year);

    let page = page(&library, &settings);

    assert_eq!(page.sort_by(), AlbumSortOrder::Year);
    assert_eq!(page.selected_genre(), None);
}

#[test]
fn sort_by_when_changed_updates_persistent_settings() {
    let library = library();
    let settings = settings();
    settings.borrow_mut().set_albums_sort_order(AlbumSortOrder::Title);
    let mut page = page(&library, &settings);

    page.set_sort_by(AlbumSortOrder::Artist);

    assert_eq!(settings.borrow_mut().albums_sort_order(), AlbumSortOrder::Artist);
}

#[test]
fn set_sort_by_command_updates_sort_by_and_settings() {
    let library = library();
    let settings = settings();
    settings.borrow_mut().set_albums_sort_order(AlbumSortOrder::Title);
    let mut page = page(&library, &settings);

    page.set_sort_by_command(AlbumSortOrder::DateAdded);

    assert_eq!(page.sort_by(), AlbumSortOrder::DateAdded);
    assert_eq!(
        settings.borrow_mut().albums_sort_order(),
        AlbumSortOrder::DateAdded
    );
}

#[test]
fn set_genre_command_updates_selected_genre() {
    let library = library();
    let settings = settings();
    let mut page = page(&library, &settings);

    page.set_genre_command(Some("Jazz".to_string()));
    assert_eq!(page.selected_genre(), Some("Jazz"));

    page.set_genre_command(Some(String::new()));
    assert_eq!(page.selected_genre(), Some(""));

    page.set_genre_command(None);
    assert_eq!(page.selected_genre(), None);
}

#[test]
fn fetch_albums_when_filtered_by_genre_filters_albums_and_songs() {
    let song1 = support::music_media("Song 1", "Rock");
    let album1 = Arc::new(AlbumViewModel::new("Album Rock", "Artist 1"));
    album1.add_related_song(Arc::clone(&song1));

    let song2 = support::music_media("Song 2", "Jazz, Blues");
    let album2 = Arc::new(AlbumViewModel::new("Album Jazz", "Artist 2"));
    album2.add_related_song(Arc::clone(&song2));

    let song3 = support::music_media("Song 3", "");
    let album3 = Arc::new(AlbumViewModel::new("Album Unknown", "Artist 3"));
    album3.add_related_song(Arc::clone(&song3));

    let mut albums = BTreeMap::new();
    albums.insert("Album Rock".to_string(), Arc::clone(&album1));
    albums.insert("Album Jazz".to_string(), Arc::clone(&album2));
    albums.insert("Album Unknown".to_string(), Arc::clone(&album3));
    let snapshot = music(
        vec![song1, song2, song3],
        albums,
        vec!["Blues".to_string(), "Jazz".to_string(), "Rock".to_string()],
    );
    let library = Rc::new(RefCell::new(LibraryContext::with_libraries(
        None,
        snapshot,
        screenbox_core::models::VideosLibrary::empty(),
    )));
    let settings = settings();
    let mut page = page(&library, &settings);

    page.fetch_albums();
    assert_eq!(page.songs().len(), 3);
    assert!(page.genres().iter().any(|genre| genre == "Jazz"));
    assert!(page.genres().iter().any(|genre| genre == "Rock"));
    assert_eq!(group_items(&page).len(), 3);

    page.set_selected_genre(Some("Rock".to_string()));
    assert_eq!(page.songs().len(), 1);
    assert_eq!(group_items(&page).len(), 1);
    assert_eq!(group_items(&page)[0].name(), "Album Rock");

    page.set_selected_genre(Some("Blues".to_string()));
    assert_eq!(page.songs().len(), 1);
    assert_eq!(group_items(&page).len(), 1);
    assert_eq!(group_items(&page)[0].name(), "Album Jazz");

    page.set_selected_genre(Some(String::new()));
    assert_eq!(page.songs().len(), 1);
    assert_eq!(group_items(&page).len(), 1);
    assert_eq!(group_items(&page)[0].name(), "Album Unknown");

    page.set_selected_genre(None);
    assert_eq!(page.songs().len(), 3);
    assert_eq!(group_items(&page).len(), 3);
}

#[test]
fn fetch_albums_updates_grouped_albums() {
    let library = library();
    let settings = settings();
    let mut page = page(&library, &settings);

    assert!(page.grouped_albums().is_empty());

    let album = Arc::new(AlbumViewModel::new("Album A", "Artist A"));
    let mut albums = BTreeMap::new();
    albums.insert("Album A".to_string(), Arc::clone(&album));
    let snapshot = music(Vec::new(), albums, Vec::new());
    library.borrow_mut().set_music(snapshot);

    page.fetch_albums();

    assert!(!page.grouped_albums().is_empty());
    assert!(
        group_items(&page)
            .iter()
            .any(|candidate| Arc::ptr_eq(candidate, &album))
    );
}

#[test]
fn fetch_albums_while_loading_a_partial_snapshot_does_not_reset_a_missing_genre() {
    let library = library();
    library.borrow_mut().set_is_loading_music(true);
    library
        .borrow_mut()
        .set_music(music(Vec::new(), BTreeMap::new(), vec!["Pop".to_string()]));
    let settings = settings();
    let mut page = page(&library, &settings);
    page.set_selected_genre(Some("Jazz".to_string()));

    page.fetch_albums();

    // During a partial rescan, SelectedGenre must not be cleared even if not in the partial snapshot.
    assert_eq!(page.selected_genre(), Some("Jazz"));
}

#[test]
fn fetch_albums_when_loading_complete_resets_a_missing_genre() {
    let library = library();
    library.borrow_mut().set_is_loading_music(false);
    library
        .borrow_mut()
        .set_music(music(Vec::new(), BTreeMap::new(), vec!["Pop".to_string()]));
    let settings = settings();
    let mut page = page(&library, &settings);
    page.set_selected_genre(Some("Jazz".to_string()));

    page.fetch_albums();

    // Once loading has finished, a genre not present in the library must be reset to null.
    assert_eq!(page.selected_genre(), None);
}
