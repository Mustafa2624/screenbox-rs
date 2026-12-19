//! Shell-wide state and the card commands that are not page-specific (`CommonViewModel`).
//!
//! Upstream registers this view model as a **singleton** because it holds three pieces of application state that
//! outlive any page:
//!
//! - **page state**: the frame's per-page navigation state (scroll offset, selected tab) keyed by page type *and*
//!   back-stack depth, so going back to the same page at a different depth restores what that depth showed;
//! - **navigation states**: the string each page writes into `Frame.GetNavigationState`, keyed by page type;
//! - **shell layout**: whether the advanced options are shown, how the navigation view is displayed, and whether the
//!   player chrome is hidden.
//!
//! It also owns the commands that act on a media card from anywhere in the shell ("play next", "add to queue") and
//! the three "open details" commands.
//!
//! # What is not here
//!
//! The layout half is *state only*. Upstream turns `PlayerVisibilityState.Hidden` into a `Thickness` read from
//! `Application.Current.Resources`, which is a XAML lookup; the port exposes [`CommonViewModel::player_visibility`]
//! and [`CommonViewModel::player_hidden`] and lets the shell (P7) pick the margin from its theme resources. The
//! navigation commands go through the [`CommonNavigation`] seam because `NavigationService` is a UI service (P6-B4).
//!
//! # Page state typing
//!
//! Upstream stores `object` and casts at the call site. The port stores `Rc<dyn Any>` and hands back a typed
//! `Rc<T>`, so a wrong page name/depth pair is `None` instead of an invalid cast.

use std::any::Any;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::enums::{NavigationViewDisplayMode, NotificationKind, NotificationLevel, PlayerVisibilityState};
use crate::helpers::{CancellationToken, messenger_extensions};
use crate::messages::{NavigationViewDisplayModeRequestMessage, NotificationMessage};
use crate::messaging::{MessageBus, PropertyChangedMessage};
use crate::models::StorageItem;
use crate::queue::QueueService;
use crate::services::FilesService;
use crate::state::{GeneralSettingsContext, PlayerSettingsContext};
use crate::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel, PlaylistViewModel};

/// The navigation commands the shell offers (`INavigationService.Navigate`).
///
/// Upstream passes a `NavigationMetadata` naming the page to go back to (the music page for an album/artist, the
/// playlists page for a playlist). Recording that back-target belongs to the implementation, which knows the route
/// table; the view model only names the entity.
pub trait CommonNavigation {
    /// Opens an album's details page (`Navigate(typeof(AlbumDetailsPageViewModel), …)`).
    fn navigate_to_album(&self, album: &Arc<AlbumViewModel>);

    /// Opens an artist's details page.
    fn navigate_to_artist(&self, artist: &Arc<ArtistViewModel>);

    /// Opens a playlist's details page.
    fn navigate_to_playlist(&self, playlist: &Arc<PlaylistViewModel>);
}

/// Application-wide shell state (`CommonViewModel`).
pub struct CommonViewModel {
    navigation_states: HashMap<&'static str, &'static str>,
    page_states: HashMap<(String, i32), Rc<dyn Any>>,
    advanced_mode_enabled: bool,
    navigation_view_display_mode: NavigationViewDisplayMode,
    player_visibility: PlayerVisibilityState,
    player_settings: Rc<RefCell<PlayerSettingsContext>>,
    general_settings: Rc<RefCell<GeneralSettingsContext>>,
    files: Option<Rc<dyn FilesService>>,
    queue_service: Option<Rc<QueueService<MediaViewModel>>>,
    navigation: Option<Rc<dyn CommonNavigation>>,
    bus: Option<Rc<MessageBus>>,
}

impl CommonViewModel {
    /// Creates the view model (`new CommonViewModel(...)`).
    ///
    /// The navigation view mode is asked of the shell through
    /// [`NavigationViewDisplayModeRequestMessage`]; an unanswered request leaves it at the default (minimal), which
    /// is what upstream's `Messenger.Send` does when nobody registered for it.
    #[must_use]
    pub fn new(
        player_settings: Rc<RefCell<PlayerSettingsContext>>,
        general_settings: Rc<RefCell<GeneralSettingsContext>>,
        files: Option<Rc<dyn FilesService>>,
        queue_service: Option<Rc<QueueService<MediaViewModel>>>,
        navigation: Option<Rc<dyn CommonNavigation>>,
        bus: Option<Rc<MessageBus>>,
    ) -> Self {
        let advanced_mode_enabled = player_settings.borrow_mut().advanced_mode();
        let navigation_view_display_mode = bus
            .as_ref()
            .and_then(|bus| bus.send_request(NavigationViewDisplayModeRequestMessage::new()))
            .unwrap_or_default();
        Self {
            navigation_states: HashMap::new(),
            page_states: HashMap::new(),
            advanced_mode_enabled,
            navigation_view_display_mode,
            player_visibility: PlayerVisibilityState::default(),
            player_settings,
            general_settings,
            files,
            queue_service,
            navigation,
            bus,
        }
    }

    /// Whether the advanced options are shown (`IsAdvancedModeEnabled`).
    #[must_use]
    pub const fn advanced_mode_enabled(&self) -> bool {
        self.advanced_mode_enabled
    }

    /// How the shell's navigation view is displayed (`NavigationViewDisplayMode`).
    #[must_use]
    pub const fn navigation_view_display_mode(&self) -> NavigationViewDisplayMode {
        self.navigation_view_display_mode
    }

    /// The player's visibility (`PlayerVisibilityState`), from which the shell derives its scroll margins.
    #[must_use]
    pub const fn player_visibility(&self) -> PlayerVisibilityState {
        self.player_visibility
    }

    /// Whether the player chrome is hidden (`ScrollBarMargin == 0` upstream).
    #[must_use]
    pub const fn player_hidden(&self) -> bool {
        matches!(self.player_visibility, PlayerVisibilityState::Hidden)
    }

    /// The page-type → navigation-state table (`NavigationStates`).
    #[must_use]
    pub const fn navigation_states(&self) -> &HashMap<&'static str, &'static str> {
        &self.navigation_states
    }

    /// Records a page's navigation state (`NavigationStates[type] = state`).
    pub fn set_navigation_state(&mut self, page: &'static str, state: &'static str) {
        self.navigation_states.insert(page, state);
    }

    /// Saves a page's state for a back-stack depth (`SavePageState`).
    pub fn save_page_state<T: Any + 'static>(&mut self, page: &str, back_stack_depth: i32, state: Rc<T>) {
        self.page_states
            .insert((page.to_string(), back_stack_depth), state);
    }

    /// Reads a page's state for a back-stack depth (`TryGetPageState`); `None` when nothing was saved or the stored
    /// value is another type.
    #[must_use]
    pub fn try_get_page_state<T: Any + 'static>(&self, page: &str, back_stack_depth: i32) -> Option<Rc<T>> {
        let stored = self.page_states.get(&(page.to_string(), back_stack_depth))?;
        Rc::clone(stored).downcast::<T>().ok()
    }

    /// Drops a saved page state, e.g. when its page is popped for good.
    pub fn remove_page_state(&mut self, page: &str, back_stack_depth: i32) {
        self.page_states.remove(&(page.to_string(), back_stack_depth));
    }

    /// Handles `SettingChangedMessage<PlayerSettingsContext, bool>` (`AdvancedMode`).
    pub fn receive_setting_changed(
        &mut self,
        message: &crate::messages::SettingChangedMessage<PlayerSettingsContext, bool>,
    ) {
        if message.property_name == "AdvancedMode" {
            self.advanced_mode_enabled = self.player_settings.borrow_mut().advanced_mode();
        }
    }

    /// Handles `PropertyChangedMessage<NavigationViewDisplayMode>`.
    pub fn receive_navigation_view_display_mode(
        &mut self,
        message: &PropertyChangedMessage<NavigationViewDisplayMode>,
    ) {
        self.navigation_view_display_mode = message.new;
    }

    /// Handles `PropertyChangedMessage<PlayerVisibilityState>`.
    pub fn receive_player_visibility(&mut self, message: &PropertyChangedMessage<PlayerVisibilityState>) {
        self.player_visibility = message.new;
    }

    /// Queues a card's media after the current item (`PlayNext`).
    pub fn play_next(&self, media: &Arc<MediaViewModel>) {
        if let Some(bus) = &self.bus {
            messenger_extensions::send_play_next_media(bus, media);
        }
    }

    /// Appends a card's media to the queue (`AddToQueue`).
    pub fn add_to_queue(&self, media: &Arc<MediaViewModel>) {
        if let Some(bus) = &self.bus {
            messenger_extensions::send_add_to_queue_media_single(bus, media);
        }
    }

    /// Opens an album's details page (`OpenAlbum`).
    pub fn open_album(&self, album: &Arc<AlbumViewModel>) {
        if let Some(navigation) = &self.navigation {
            navigation.navigate_to_album(album);
        }
    }

    /// Opens an artist's details page (`OpenArtist`).
    pub fn open_artist(&self, artist: &Arc<ArtistViewModel>) {
        if let Some(navigation) = &self.navigation {
            navigation.navigate_to_artist(artist);
        }
    }

    /// Opens a playlist's details page (`OpenPlaylist`).
    pub fn open_playlist(&self, playlist: &Arc<PlaylistViewModel>) {
        if let Some(navigation) = &self.navigation {
            navigation.navigate_to_playlist(playlist);
        }
    }

    /// Asks for one or more media files and plays them (`OpenFilesAsync`).
    ///
    /// A cancelled picker is a no-op. A picker failure becomes the `FileOpenFailed` notification, exactly like
    /// upstream's catch block.
    ///
    /// # Errors
    ///
    /// Returns the picker error after notifying; `Ok(())` when nothing was chosen or playback started.
    pub fn open_files(&self) -> Result<(), crate::services::FileServiceError> {
        let Some(files) = &self.files else {
            return Ok(());
        };
        match files.pick_multiple_files(&[]) {
            Ok(Some(selected)) if !selected.is_empty() => {
                let (Some(queue_service), Some(bus)) = (self.queue_service.as_ref(), self.bus.as_ref())
                else {
                    return Ok(());
                };
                let items: Vec<StorageItem> = selected.into_iter().map(StorageItem::File).collect();
                let enqueue_all = self.general_settings.borrow_mut().enqueue_all_files_in_folder();
                messenger_extensions::play_files(
                    bus,
                    queue_service,
                    &items,
                    enqueue_all,
                    None,
                    &CancellationToken::new(),
                );
                Ok(())
            }
            Ok(_) => Ok(()),
            Err(error) => {
                if let Some(bus) = &self.bus {
                    bus.broadcast(NotificationMessage::with_text(
                        NotificationLevel::Error,
                        NotificationKind::FileOpenFailed,
                        error.to_string(),
                    ));
                }
                Err(error)
            }
        }
    }
}

impl std::fmt::Debug for CommonViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CommonViewModel")
            .field("advanced_mode", &self.advanced_mode_enabled)
            .field("navigation_mode", &self.navigation_view_display_mode)
            .field("player_hidden", &self.player_hidden())
            .field("page_states", &self.page_states.len())
            .finish_non_exhaustive()
    }
}
