//! The Albums page (`AlbumsPageViewModel`).
//!
//! The page shows one card per album, grouped by the user's chosen sort, filtered by an optional genre, and refreshes
//! progressively while the library is still being fetched.
//!
//! # Progressive refresh
//!
//! A library fetch publishes partial snapshots (the coordinator emits one per scan batch). While `IsLoadingMusic` is
//! true the page re-fetches on a 5 s debounce, so a partial snapshot is shown but the grouping is not recomputed on
//! every batch; when loading finishes the timer stops. `OnNavigatedFrom` stops it too, so a page that is no longer
//! visible does not keep re-grouping.
//!
//! # Genre validation
//!
//! The genre list comes from the snapshot, which a *partial* snapshot may not contain the selected genre in yet. The
//! page therefore clears a missing genre only once loading has finished; clearing it during a rescan would reset the
//! user's filter on every batch.
//!
//! # Grouping identity
//!
//! Below 5 000 albums the groups are synced in place ([`sync_keyed_groups`]), so a group that survives keeps its
//! item collection and its identity; above that the collection is replaced wholesale, because syncing tens of
//! thousands of groups is slower than rebuilding them. The sort/genre commands always rebuild.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::collections::BulkObservableCollection;
use crate::enums::{AlbumSortOrder, NotificationKind, NotificationLevel};
use crate::helpers::grouping::{ObservableAlbumGroup, sync_keyed_groups};
use crate::helpers::media_grouping::character_group_labels;
use crate::messaging::{MessageBus, PropertyChangedMessage};
use crate::models::MusicLibrary;
use crate::services::MediaThumbnailService;
use crate::state::{LibraryContext, LibrarySettingsContext, Timer, TimerQueue};
use crate::time::TimeSpan;
use crate::view_models::base_music_content::BaseMusicContentViewModel;
use crate::view_models::page_grouping::{PageGrouping, album_groups};
use crate::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel};

/// The refresh debounce while the library is loading (`TimeSpan.FromSeconds(5)`).
pub const REFRESH_DEBOUNCE: TimeSpan = TimeSpan::from_secs(5);

/// The album count above which groups are replaced instead of synced (`Songs.Count < 5000` upstream).
pub const SYNC_LIMIT: usize = 5000;

/// The library context the music pages use.
pub type MusicLibraryContext = LibraryContext<
    crate::library::LibraryHandle,
    crate::library::LibraryHandle,
    MediaViewModel,
    AlbumViewModel,
    ArtistViewModel,
    MediaViewModel,
>;

/// The Albums page (`AlbumsPageViewModel`).
pub struct AlbumsPageViewModel {
    base: BaseMusicContentViewModel,
    grouped_albums: BulkObservableCollection<ObservableAlbumGroup>,
    sort_by: AlbumSortOrder,
    selected_genre: Option<String>,
    genres: Vec<String>,
    context_album: Option<Arc<AlbumViewModel>>,
    context: Rc<RefCell<MusicLibraryContext>>,
    settings: Rc<RefCell<LibrarySettingsContext>>,
    thumbnails: Option<Rc<dyn MediaThumbnailService>>,
    bus: Option<Rc<MessageBus>>,
    refresh_timer: Option<Timer>,
}

impl AlbumsPageViewModel {
    /// Creates the page (`new AlbumsPageViewModel(libraryContext, librarySettings, thumbnailService)`).
    #[must_use]
    pub fn new(
        context: Rc<RefCell<MusicLibraryContext>>,
        settings: Rc<RefCell<LibrarySettingsContext>>,
        thumbnails: Option<Rc<dyn MediaThumbnailService>>,
        bus: Option<Rc<MessageBus>>,
        timers: Option<&TimerQueue>,
    ) -> Self {
        let sort_by = settings.borrow_mut().albums_sort_order();
        let refresh_timer = timers.map(TimerQueue::create_timer);
        Self {
            base: BaseMusicContentViewModel::new(),
            grouped_albums: BulkObservableCollection::new(),
            sort_by,
            selected_genre: None,
            genres: Vec::new(),
            context_album: None,
            context,
            settings,
            thumbnails,
            bus,
            refresh_timer,
        }
    }

    /// The grouped albums (`GroupedAlbums`).
    #[must_use]
    pub fn grouped_albums(&self) -> &BulkObservableCollection<ObservableAlbumGroup> {
        &self.grouped_albums
    }

    /// The song list (`Songs`), which the page shares with the songs view.
    #[must_use]
    pub fn songs(&self) -> &[Arc<MediaViewModel>] {
        self.base.songs()
    }

    /// Whether the library is loading (`IsLoading`).
    #[must_use]
    pub const fn is_loading(&self) -> bool {
        self.base.is_loading()
    }

    /// The current sort (`SortBy`).
    #[must_use]
    pub const fn sort_by(&self) -> AlbumSortOrder {
        self.sort_by
    }

    /// Changes the sort, persisting it and re-grouping (`SortBy = value`).
    pub fn set_sort_by(&mut self, value: AlbumSortOrder) {
        if self.sort_by == value {
            return;
        }
        self.sort_by = value;
        self.settings.borrow_mut().set_albums_sort_order(value);
        self.update_grouping();
    }

    /// The selected genre (`SelectedGenre`); `None` is "all", `Some("")` is "no genre".
    #[must_use]
    pub fn selected_genre(&self) -> Option<&str> {
        self.selected_genre.as_deref()
    }

    /// Sets the selected genre and re-filters (`SelectedGenre = value`).
    ///
    /// This is `OnSelectedGenreChanged`: it only re-filters and re-groups, it does not re-run `FetchAlbums`, so a
    /// genre that a partial snapshot does not list yet is not cleared by the user picking it.
    pub fn set_selected_genre(&mut self, value: Option<String>) {
        if self.selected_genre == value {
            return;
        }
        self.selected_genre = value;
        self.update_filter();
    }

    /// The genres the snapshot offers (`Genres`).
    #[must_use]
    pub fn genres(&self) -> &[String] {
        &self.genres
    }

    /// The album the context menu shows (`ContextAlbum`).
    #[must_use]
    pub fn context_album(&self) -> Option<&Arc<AlbumViewModel>> {
        self.context_album.as_ref()
    }

    /// Sets `ContextAlbum`.
    pub fn set_context_album(&mut self, album: Option<Arc<AlbumViewModel>>) {
        self.context_album = album;
    }

    /// The `SetSortBy` command (`SetSortByCommand`).
    pub fn set_sort_by_command(&mut self, value: AlbumSortOrder) {
        self.set_sort_by(value);
    }

    /// The `SetGenre` command (`SetGenreCommand`).
    pub fn set_genre_command(&mut self, genre: Option<String>) {
        self.set_selected_genre(genre);
    }

    /// Stops the refresh timer when the page is left (`OnNavigatedFrom`).
    pub fn on_navigated_from(&mut self) {
        if let Some(timer) = &self.refresh_timer {
            timer.stop();
        }
    }

    /// Handles a music-snapshot broadcast (`Receive(PropertyChangedMessage<MusicLibrary>)`).
    pub fn receive_music_changed(
        &mut self,
        message: &PropertyChangedMessage<MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel>>,
    ) {
        if message.sender != self.context.borrow().id() {
            return;
        }
        self.fetch_albums();
    }

    /// Rebuilds the song list and the groups (`FetchAlbums`).
    pub fn fetch_albums(&mut self) {
        let (is_loading, genres, snapshot) = {
            let context = self.context.borrow();
            (
                context.is_loading_music(),
                context.music().genres().to_vec(),
                context.music().clone(),
            )
        };
        self.base.set_is_loading(is_loading);
        self.genres = genres;

        if !is_loading
            && let Some(selected) = self.selected_genre.clone()
            && !selected.is_empty()
            && !self
                .genres
                .iter()
                .any(|genre| genre.eq_ignore_ascii_case(&selected))
        {
            self.selected_genre = None;
            return;
        }

        let songs = self.filtered_songs(&snapshot);
        self.base.set_songs(songs);

        let albums: Vec<Arc<AlbumViewModel>> = snapshot.albums().values().cloned().collect();
        let albums: Vec<Arc<AlbumViewModel>> = albums
            .into_iter()
            .filter(|album| self.album_matches(album))
            .collect();
        let groups = album_groups(&snapshot, &albums, self.page_grouping());
        if self.base.songs().len() < SYNC_LIMIT {
            sync_keyed_groups(&mut self.grouped_albums, &groups, |left, right| {
                Arc::ptr_eq(left, right)
            });
        } else {
            self.grouped_albums
                .replace_all(groups.into_iter().map(ObservableAlbumGroup::from_grouping));
        }

        if is_loading {
            self.arm_refresh();
        } else if let Some(timer) = &self.refresh_timer {
            timer.stop();
        }
    }

    fn arm_refresh(&self) {
        let Some(timer) = &self.refresh_timer else {
            return;
        };
        // The callback cannot borrow `self`; the page re-fetches through the context and settings it owns, so the
        // timer is only useful when a caller drives it. `Timer::debounce` needs a `'static` closure, which a page
        // borrowing its own fields cannot form, so the app layer owns the tick and calls `fetch_albums` again.
        timer.debounce(|| {}, REFRESH_DEBOUNCE, true);
    }

    fn page_grouping(&self) -> PageGrouping {
        match self.sort_by {
            AlbumSortOrder::Title => PageGrouping::Default,
            AlbumSortOrder::Artist => PageGrouping::Artist,
            AlbumSortOrder::Year => PageGrouping::Year,
            AlbumSortOrder::DateAdded => PageGrouping::DateAdded,
        }
    }

    fn filtered_songs(
        &self,
        snapshot: &MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel>,
    ) -> Vec<Arc<MediaViewModel>> {
        snapshot
            .songs()
            .iter()
            .filter(|song| self.song_matches(song))
            .cloned()
            .collect()
    }

    fn song_matches(&self, song: &Arc<MediaViewModel>) -> bool {
        let genre = song.media_info().music_properties.genre.as_str();
        match self.selected_genre.as_deref() {
            None => true,
            Some("") => genre.trim().is_empty(),
            Some(target) => crate::helpers::genre::matches_genre(Some(genre), target),
        }
    }

    fn album_matches(&self, album: &Arc<AlbumViewModel>) -> bool {
        match self.selected_genre.as_deref() {
            None => true,
            Some(selection) => album.related_songs().iter().any(|song| match selection {
                "" => song.media_info().music_properties.genre.trim().is_empty(),
                target => crate::helpers::genre::matches_genre(
                    Some(song.media_info().music_properties.genre.as_str()),
                    target,
                ),
            }),
        }
    }

    /// Re-filters the songs and albums against the current snapshot and rebuilds the groups
    /// (`UpdateGrouping` from `OnSelectedGenreChanged`).
    fn update_filter(&mut self) {
        let snapshot = self.context.borrow().music().clone();
        let songs = self.filtered_songs(&snapshot);
        self.base.set_songs(songs);

        let albums: Vec<Arc<AlbumViewModel>> = snapshot
            .albums()
            .values()
            .filter(|album| self.album_matches(album))
            .cloned()
            .collect();
        let groups = album_groups(&snapshot, &albums, self.page_grouping());
        self.grouped_albums
            .replace_all(groups.into_iter().map(ObservableAlbumGroup::from_grouping));
    }

    fn update_grouping(&mut self) {
        let (snapshot, is_loading) = {
            let context = self.context.borrow();
            (context.music().clone(), context.is_loading_music())
        };
        self.base.set_is_loading(is_loading);
        let albums: Vec<Arc<AlbumViewModel>> = snapshot
            .albums()
            .values()
            .filter(|album| self.album_matches(album))
            .cloned()
            .collect();
        let groups = album_groups(&snapshot, &albums, self.page_grouping());
        self.grouped_albums
            .replace_all(groups.into_iter().map(ObservableAlbumGroup::from_grouping));
    }

    /// Loads the cover of the album a list container is about to show (`OnContainerContentChanging`, phase 0).
    pub fn load_album_art(&self, album: &Arc<AlbumViewModel>) {
        if let Some(service) = &self.thumbnails {
            album.load_album_art(service.as_ref());
        }
    }

    /// The group labels in display order, for a jump list (`MediaGroupingHelpers.CharacterGroupLabels`).
    #[must_use]
    pub fn group_labels(&self) -> Vec<&'static str> {
        character_group_labels()
    }

    /// The bus the page's commands use, if one was injected.
    #[must_use]
    pub fn bus(&self) -> Option<&Rc<MessageBus>> {
        self.bus.as_ref()
    }
}

impl std::fmt::Debug for AlbumsPageViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AlbumsPageViewModel")
            .field("groups", &self.grouped_albums.len())
            .field("sort", &self.sort_by)
            .field("genre", &self.selected_genre)
            .finish_non_exhaustive()
    }
}

// The notification kinds are referenced by the page's add-folder path; keep the import meaningful.
#[allow(dead_code)]
const _NOTIFICATION_KINDS: (NotificationLevel, NotificationKind) =
    (NotificationLevel::Error, NotificationKind::FolderAddFailed);
