//! The Home page: recent media and the context menus on its cards (`HomePageViewModel`).
//!
//! # What the page is
//!
//! A list of recent cards ([`RecentItem`] trait objects: single media, folder/playlist-file collections, playlists,
//! albums, artists) plus a selection and the commands that act on one card or on the selection.
//!
//! Each card kind answers four questions through the trait, so the page never downcasts:
//!
//! - **Can it be played?** A container with no items cannot (an album whose library entry vanished still shows as a
//!   recent card, but has nothing to play); a single-media card always can.
//! - **Play** is a toggle for an active single-media card and a queue replacement for a container.
//! - **Expansion** into queue slots stamps the container's origin, so an album card queues its ordered songs as an
//!   album rather than as loose files.
//! - **Context** answers which album/artist/playlist the card's menu should show.
//!
//! # Recent visibility
//!
//! `ShowRecent` gates the list: when it is off the page stays empty and ignores snapshot updates; turning it on and
//! calling [`HomePageViewModel::on_loaded`] republishes the current snapshot. The page never writes the context; the
//! recent coordinator does.
//!
//! # Play vs. pause
//!
//! Clicking a single-media card toggles play/pause only when that card is active *and* the queue tracks items
//! individually. A track playing inside an album is shown by the album's card, so clicking the recent single card
//! starts it standalone instead of pausing the album. The rule lives on the card
//! (`RecentMediaItemViewModel::is_media_active`); this page reads it through [`RecentItem::is_media_active`].

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::coordinators::{RecentItem, RecentItemFactory, RecentMediaCoordinator};
use crate::factories::MediaViewModelFactory;
use crate::helpers::{CancellationToken, messenger_extensions};
use crate::messages::{PlayMediaMessage, SetQueueMessage};
use crate::messaging::{MessageBus, PropertyChangedMessage};
use crate::models::{QueueSession, StorageItem};
use crate::queue::QueueService;
use crate::services::FilesService;
use crate::state::{GeneralSettingsContext, RecentContext};
use crate::view_models::queue_item::QueueItemViewModel;
use crate::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel, PlaylistViewModel};

/// The recent coordinator operations the page needs (`IRecentMediaCoordinator`).
pub trait RecentActions {
    /// Loads the recent list (`LoadAsync`).
    fn load(&mut self, force: bool);

    /// Loads details for the loaded cards (`LoadDetailsAsync`).
    fn load_details(&self);

    /// Removes one card (`RemoveAsync`).
    fn remove(&mut self, item: &Arc<dyn RecentItem<MediaViewModel>>);

    /// Clears the list (`ClearAsync`).
    fn clear(&mut self);
}

impl<F: RecentItemFactory<Media = MediaViewModel>> RecentActions for RecentMediaCoordinator<F> {
    fn load(&mut self, force: bool) {
        RecentMediaCoordinator::load(self, force);
    }

    fn load_details(&self) {
        RecentMediaCoordinator::load_details(self);
    }

    fn remove(&mut self, item: &Arc<dyn RecentItem<MediaViewModel>>) {
        RecentMediaCoordinator::remove(self, item);
    }

    fn clear(&mut self) {
        RecentMediaCoordinator::clear(self);
    }
}

/// The Home page (`HomePageViewModel`).
pub struct HomePageViewModel {
    recent: Vec<Arc<dyn RecentItem<MediaViewModel>>>,
    selection: crate::view_models::SelectionViewModel,
    context_media: Option<Arc<dyn RecentItem<MediaViewModel>>>,
    recent_context: Rc<RefCell<RecentContext<dyn RecentItem<MediaViewModel>>>>,
    settings: Rc<RefCell<GeneralSettingsContext>>,
    media_factory: Rc<MediaViewModelFactory>,
    files: Option<Rc<dyn FilesService>>,
    queue_service: Option<Rc<QueueService<MediaViewModel>>>,
    bus: Option<Rc<MessageBus>>,
    coordinator: Option<Rc<RefCell<dyn RecentActions>>>,
}

impl HomePageViewModel {
    /// Creates the page (`new HomePageViewModel(...)`).
    #[must_use]
    pub fn new(
        recent_context: Rc<RefCell<RecentContext<dyn RecentItem<MediaViewModel>>>>,
        settings: Rc<RefCell<GeneralSettingsContext>>,
        media_factory: Rc<MediaViewModelFactory>,
        files: Option<Rc<dyn FilesService>>,
        queue_service: Option<Rc<QueueService<MediaViewModel>>>,
        bus: Option<Rc<MessageBus>>,
    ) -> Self {
        let show_recent = settings.borrow_mut().show_recent();
        let snapshot = if show_recent {
            recent_context.borrow().recent().to_vec()
        } else {
            Vec::new()
        };
        let mut page = Self {
            recent: snapshot,
            selection: crate::view_models::SelectionViewModel::new(),
            context_media: None,
            recent_context,
            settings,
            media_factory,
            files,
            queue_service,
            bus,
            coordinator: None,
        };
        page.refresh_source();
        page
    }

    /// Attaches the coordinator the load/remove commands drive.
    #[must_use]
    pub fn with_coordinator(mut self, coordinator: Rc<RefCell<dyn RecentActions>>) -> Self {
        self.coordinator = Some(coordinator);
        self
    }

    /// The recent cards (`Recent`).
    #[must_use]
    pub fn recent(&self) -> &[Arc<dyn RecentItem<MediaViewModel>>] {
        &self.recent
    }

    /// The selection (`Selection`).
    #[must_use]
    pub fn selection(&self) -> &crate::view_models::SelectionViewModel {
        &self.selection
    }

    /// The selection, mutably, so the page can select programmatically.
    #[must_use]
    pub fn selection_mut(&mut self) -> &mut crate::view_models::SelectionViewModel {
        &mut self.selection
    }

    /// The card the context menu was opened on (`ContextMedia`).
    #[must_use]
    pub fn context_media(&self) -> Option<&Arc<dyn RecentItem<MediaViewModel>>> {
        self.context_media.as_ref()
    }

    /// Sets `ContextMedia`.
    pub fn set_context_media(&mut self, media: Option<Arc<dyn RecentItem<MediaViewModel>>>) {
        self.context_media = media;
    }

    /// The album the context menu shows (`ContextAlbum`).
    #[must_use]
    pub fn context_album(&self) -> Option<Arc<AlbumViewModel>> {
        let media = self.context_media.as_ref()?;
        if let Some(album) = Arc::clone(media).to_album() {
            return album.has_songs().then_some(album);
        }
        media.media().and_then(|media| media.album())
    }

    /// The artist the context menu shows (`ContextArtist`).
    #[must_use]
    pub fn context_artist(&self) -> Option<Arc<ArtistViewModel>> {
        let media = self.context_media.as_ref()?;
        if let Some(artist) = Arc::clone(media).to_artist() {
            return artist.has_songs().then_some(artist);
        }
        if let Some(album) = Arc::clone(media).to_album() {
            return album.related_songs().first().and_then(|song| song.main_artist());
        }
        media.media().and_then(|media| media.main_artist())
    }

    /// The playlist the context menu shows (`ContextPlaylist`).
    #[must_use]
    pub fn context_playlist(&self) -> Option<Arc<PlaylistViewModel>> {
        let media = self.context_media.as_ref()?;
        let playlist = Arc::clone(media).to_playlist()?;
        playlist.has_items().then_some(playlist)
    }

    /// Republished the recent snapshot (`OnLoaded`).
    ///
    /// With `ShowRecent` off it clears the list; otherwise it reloads the snapshot, asks the coordinator to refresh
    /// and then loads details for the cards that lack them.
    pub fn on_loaded(&mut self) {
        if !self.settings.borrow_mut().show_recent() {
            self.recent.clear();
            self.refresh_source();
            return;
        }
        self.sync_from_context();
        if let Some(coordinator) = &self.coordinator {
            coordinator.borrow_mut().load(false);
            coordinator.borrow().load_details();
        }
        self.sync_from_context();
    }

    /// Handles a recent snapshot broadcast (`Receive(PropertyChangedMessage<IReadOnlyList<IRecentItem>>)`).
    pub fn receive_recent_changed(
        &mut self,
        message: &PropertyChangedMessage<Vec<Arc<dyn RecentItem<MediaViewModel>>>>,
    ) {
        if message.sender != self.recent_context.borrow().id() {
            return;
        }
        if !self.settings.borrow_mut().show_recent() {
            return;
        }
        self.recent = message.new.clone();
        self.refresh_source();
    }

    /// Opens a URL by creating media for it and playing it (`OpenUrl`).
    pub fn open_url(&self, url: &str) {
        let Ok(media) = self.media_factory.create_uri(url) else {
            return;
        };
        if let Some(bus) = &self.bus {
            bus.broadcast(PlayMediaMessage::play(media));
        }
    }

    /// Plays a card (`PlayAsync`).
    pub fn play(&self, item: &Arc<dyn RecentItem<MediaViewModel>>) {
        if !item.can_play() {
            return;
        }
        if let Some(bus) = &self.bus {
            item.play_card(bus);
        }
    }

    /// Queues a card after the current item (`PlayNextAsync`).
    pub fn play_next(&self, item: &Arc<dyn RecentItem<MediaViewModel>>) {
        let items = item.queue_items();
        if items.is_empty() {
            return;
        }
        if let Some(bus) = &self.bus {
            messenger_extensions::send_play_next_slots(bus, items);
        }
    }

    /// Appends a card to the queue (`AddToQueueAsync`).
    pub fn add_to_queue(&self, item: &Arc<dyn RecentItem<MediaViewModel>>) {
        let items = item.queue_items();
        if items.is_empty() {
            return;
        }
        if let Some(bus) = &self.bus {
            messenger_extensions::send_add_to_queue_slots(bus, items);
        }
    }

    /// Removes a card (`RemoveAsync`).
    pub fn remove(&mut self, item: &Arc<dyn RecentItem<MediaViewModel>>) {
        if let Some(coordinator) = &self.coordinator {
            coordinator.borrow_mut().remove(item);
        }
    }

    /// Opens the folder picker and plays what was chosen (`OpenFolderAsync`).
    ///
    /// # Errors
    ///
    /// Returns the picker error; an empty selection is `Ok(())`.
    pub fn open_folder(&self) -> Result<(), crate::services::FileServiceError> {
        let (Some(files), Some(queue_service), Some(bus)) = (
            self.files.as_ref(),
            self.queue_service.as_ref(),
            self.bus.as_ref(),
        ) else {
            return Ok(());
        };
        let Some(folder) = files.pick_folder()? else {
            return Ok(());
        };
        let enqueue_all = self.settings.borrow_mut().enqueue_all_files_in_folder();
        messenger_extensions::play_files(
            bus,
            queue_service,
            &[StorageItem::Folder(folder)],
            enqueue_all,
            None,
            &CancellationToken::new(),
        );
        Ok(())
    }

    /// Plays the selected cards (`PlaySelectedAsync`).
    pub fn play_selected(&mut self) {
        let selected = self
            .selection
            .get_selected_items::<Arc<dyn RecentItem<MediaViewModel>>>();
        self.selection.disable_selection_mode();
        match selected.len() {
            0 => {}
            1 => self.play(&selected[0]),
            _ => {
                let items = self.resolve_selected_queue_items(&selected);
                if !items.is_empty()
                    && let Some(bus) = &self.bus
                {
                    let session = QueueSession::with_current_index(0, items, None);
                    bus.broadcast(SetQueueMessage::new(session, true));
                }
            }
        }
    }

    /// Queues the selected cards after the current item (`PlaySelectedNextAsync`).
    pub fn play_selected_next(&mut self) {
        let selected = self
            .selection
            .get_selected_items::<Arc<dyn RecentItem<MediaViewModel>>>();
        self.selection.disable_selection_mode();
        let items = self.resolve_selected_queue_items(&selected);
        if !items.is_empty()
            && let Some(bus) = &self.bus
        {
            messenger_extensions::send_play_next_slots(bus, items);
        }
    }

    /// Appends the selected cards to the queue (`AddSelectedToQueueAsync`).
    pub fn add_selected_to_queue(&mut self) {
        let selected = self
            .selection
            .get_selected_items::<Arc<dyn RecentItem<MediaViewModel>>>();
        self.selection.disable_selection_mode();
        let items = self.resolve_selected_queue_items(&selected);
        if !items.is_empty()
            && let Some(bus) = &self.bus
        {
            messenger_extensions::send_add_to_queue_slots(bus, items);
        }
    }

    /// Removes the selected cards (`RemoveSelectedAsync`).
    pub fn remove_selected(&mut self) {
        let selected = self
            .selection
            .get_selected_items::<Arc<dyn RecentItem<MediaViewModel>>>();
        for item in &selected {
            if let Some(coordinator) = &self.coordinator {
                coordinator.borrow_mut().remove(item);
            }
        }
        self.selection.disable_selection_mode();
    }

    /// Whether the selection holds anything (`HasSelection`).
    #[must_use]
    pub fn has_selection(&self) -> bool {
        !self.selection.selected_ranges().is_empty()
    }

    fn refresh_source(&mut self) {
        let items = self.recent.clone();
        let source = Rc::new(RecentSelectionSource { items });
        self.selection.set_items_source(Some(source));
    }

    fn sync_from_context(&mut self) {
        if !self.settings.borrow_mut().show_recent() {
            return;
        }
        self.recent = self.recent_context.borrow().recent().to_vec();
        self.refresh_source();
    }

    fn resolve_selected_queue_items(
        &self,
        selected: &[Arc<dyn RecentItem<MediaViewModel>>],
    ) -> Vec<Arc<QueueItemViewModel<MediaViewModel>>> {
        selected.iter().flat_map(|item| item.queue_items()).collect()
    }
}

impl std::fmt::Debug for HomePageViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HomePageViewModel")
            .field("recent", &self.recent.len())
            .field("selected", &self.selection.selected_count())
            .finish_non_exhaustive()
    }
}

/// The selection source over the recent trait objects, comparing by handle identity.
struct RecentSelectionSource {
    items: Vec<Arc<dyn RecentItem<MediaViewModel>>>,
}

impl crate::view_models::SelectionSource for RecentSelectionSource {
    fn len(&self) -> usize {
        self.items.len()
    }

    fn item(&self, index: usize) -> Option<Rc<dyn std::any::Any>> {
        self.items
            .get(index)
            .map(|item| Rc::new(Arc::clone(item)) as Rc<dyn std::any::Any>)
    }

    fn position_of(&self, item: &dyn std::any::Any) -> Option<usize> {
        let item = item.downcast_ref::<Arc<dyn RecentItem<MediaViewModel>>>()?;
        self.items
            .iter()
            .position(|candidate| std::ptr::eq(Arc::as_ptr(candidate), Arc::as_ptr(item)))
    }
}
