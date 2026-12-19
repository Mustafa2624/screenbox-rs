//! The Songs page (`SongsPageViewModel`).
//!
//! One row per song, grouped by the chosen sort, filtered by genre, refreshed progressively while the library is
//! still being fetched. It shares the song list and the shuffle command with the albums page through
//! [`BaseMusicContentViewModel`]; what differs is the grouping (it can also group by album) and the click command,
//! which queues the whole list with the library-queue origin so each song is recorded individually.
//!
//! The genre-validation and progressive-refresh rules are the same as the albums page and documented there; the
//! difference worth stating is that the songs page groups the *filtered song list* rather than albums, so its
//! album/artist groups only contain the songs that pass the filter.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::collections::BulkObservableCollection;
use crate::enums::SongSortOrder;
use crate::helpers::grouping::{ObservableMediaGroup, sync_keyed_groups};
use crate::helpers::messenger_extensions;
use crate::messaging::{MessageBus, PropertyChangedMessage};
use crate::models::{MusicLibrary, QueueOrigin};
use crate::state::{LibrarySettingsContext, Timer, TimerQueue};
use crate::time::TimeSpan;
use crate::view_models::albums_page::{MusicLibraryContext, SYNC_LIMIT};
use crate::view_models::base_music_content::BaseMusicContentViewModel;
use crate::view_models::page_grouping::{PageGrouping, song_groups};
use crate::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel};

/// The refresh debounce while the library is loading (`TimeSpan.FromSeconds(5)`).
pub const REFRESH_DEBOUNCE: TimeSpan = TimeSpan::from_secs(5);

/// The Songs page (`SongsPageViewModel`).
pub struct SongsPageViewModel {
    base: BaseMusicContentViewModel,
    grouped_songs: BulkObservableCollection<ObservableMediaGroup>,
    sort_by: SongSortOrder,
    selected_genre: Option<String>,
    genres: Vec<String>,
    context_media: Option<Arc<MediaViewModel>>,
    context: Rc<RefCell<MusicLibraryContext>>,
    settings: Rc<RefCell<LibrarySettingsContext>>,
    bus: Option<Rc<MessageBus>>,
    refresh_timer: Option<Timer>,
}

impl SongsPageViewModel {
    /// Creates the page (`new SongsPageViewModel(libraryContext, librarySettings)`).
    #[must_use]
    pub fn new(
        context: Rc<RefCell<MusicLibraryContext>>,
        settings: Rc<RefCell<LibrarySettingsContext>>,
        bus: Option<Rc<MessageBus>>,
        timers: Option<&TimerQueue>,
    ) -> Self {
        let sort_by = settings.borrow_mut().songs_sort_order();
        let refresh_timer = timers.map(TimerQueue::create_timer);
        Self {
            base: BaseMusicContentViewModel::new(),
            grouped_songs: BulkObservableCollection::new(),
            sort_by,
            selected_genre: None,
            genres: Vec::new(),
            context_media: None,
            context,
            settings,
            bus,
            refresh_timer,
        }
    }

    /// The grouped songs (`GroupedSongs`).
    #[must_use]
    pub fn grouped_songs(&self) -> &BulkObservableCollection<ObservableMediaGroup> {
        &self.grouped_songs
    }

    /// The song list (`Songs`).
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
    pub const fn sort_by(&self) -> SongSortOrder {
        self.sort_by
    }

    /// Changes the sort, persisting it and re-grouping (`SortBy = value`).
    pub fn set_sort_by(&mut self, value: SongSortOrder) {
        if self.sort_by == value {
            return;
        }
        self.sort_by = value;
        self.settings.borrow_mut().set_songs_sort_order(value);
        self.update_grouping();
    }

    /// The selected genre (`SelectedGenre`).
    #[must_use]
    pub fn selected_genre(&self) -> Option<&str> {
        self.selected_genre.as_deref()
    }

    /// Sets the selected genre and re-filters (`SelectedGenre = value`).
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

    /// The song the context menu shows (`ContextMedia`).
    #[must_use]
    pub fn context_media(&self) -> Option<&Arc<MediaViewModel>> {
        self.context_media.as_ref()
    }

    /// Sets `ContextMedia`.
    pub fn set_context_media(&mut self, media: Option<Arc<MediaViewModel>>) {
        self.context_media = media;
    }

    /// The `SetSortBy` command (`SetSortByCommand`).
    pub fn set_sort_by_command(&mut self, value: SongSortOrder) {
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
        self.fetch_songs();
    }

    /// Rebuilds the song list and the groups (`FetchSongs`).
    pub fn fetch_songs(&mut self) {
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

        let songs: Vec<Arc<MediaViewModel>> = snapshot
            .songs()
            .iter()
            .filter(|song| self.song_matches(song))
            .cloned()
            .collect();
        self.base.set_songs(songs.clone());

        let groups = song_groups(&snapshot, &songs, self.page_grouping());
        if songs.len() < SYNC_LIMIT {
            sync_keyed_groups(&mut self.grouped_songs, &groups, |left, right| {
                Arc::ptr_eq(left, right)
            });
        } else {
            self.grouped_songs
                .replace_all(groups.into_iter().map(ObservableMediaGroup::from_grouping));
        }

        if is_loading {
            if let Some(timer) = &self.refresh_timer {
                timer.debounce(|| {}, REFRESH_DEBOUNCE, true);
            }
        } else if let Some(timer) = &self.refresh_timer {
            timer.stop();
        }
    }

    /// Re-filters the songs against the current snapshot and rebuilds the groups
    /// (`UpdateGrouping` from `OnSelectedGenreChanged`).
    fn update_filter(&mut self) {
        let snapshot = self.context.borrow().music().clone();
        let songs: Vec<Arc<MediaViewModel>> = snapshot
            .songs()
            .iter()
            .filter(|song| self.song_matches(song))
            .cloned()
            .collect();
        self.base.set_songs(songs.clone());

        let groups = song_groups(&snapshot, &songs, self.page_grouping());
        self.grouped_songs
            .replace_all(groups.into_iter().map(ObservableMediaGroup::from_grouping));
    }

    /// Plays a song from the list, queueing the whole list (`Play`).
    ///
    /// The origin is a library queue, so the clicked song and its neighbours are recorded individually rather than
    /// as one container.
    pub fn play(&self, media: &Arc<MediaViewModel>) {
        if self.base.songs().is_empty() {
            return;
        }
        let Some(bus) = &self.bus else {
            return;
        };
        let origin = QueueOrigin::library_queue(media.location(), media.name(), media.caption());
        messenger_extensions::send_queue_and_play(bus, media, self.base.songs(), true, Some(origin));
    }

    /// Shuffles and plays the list (`ShuffleAndPlayCommand`).
    pub fn shuffle_and_play(&self) {
        if let Some(bus) = &self.bus {
            self.base.shuffle_and_play(bus);
        }
    }

    fn page_grouping(&self) -> PageGrouping {
        match self.sort_by {
            SongSortOrder::Title => PageGrouping::Default,
            SongSortOrder::Album => PageGrouping::Album,
            SongSortOrder::Artist => PageGrouping::Artist,
            SongSortOrder::Year => PageGrouping::Year,
            SongSortOrder::DateAdded => PageGrouping::DateAdded,
        }
    }

    fn song_matches(&self, song: &Arc<MediaViewModel>) -> bool {
        let genre = song.media_info().music_properties.genre.as_str();
        match self.selected_genre.as_deref() {
            None => true,
            Some("") => genre.trim().is_empty(),
            Some(target) => crate::helpers::genre::matches_genre(Some(genre), target),
        }
    }

    fn update_grouping(&mut self) {
        let (snapshot, is_loading) = {
            let context = self.context.borrow();
            (context.music().clone(), context.is_loading_music())
        };
        self.base.set_is_loading(is_loading);
        let songs = self.base.songs().to_vec();
        let groups = song_groups(&snapshot, &songs, self.page_grouping());
        self.grouped_songs
            .replace_all(groups.into_iter().map(ObservableMediaGroup::from_grouping));
    }
}

impl std::fmt::Debug for SongsPageViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SongsPageViewModel")
            .field("groups", &self.grouped_songs.len())
            .field("sort", &self.sort_by)
            .field("genre", &self.selected_genre)
            .finish_non_exhaustive()
    }
}
