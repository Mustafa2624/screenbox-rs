//! The Music page shell (`MusicPageViewModel`).
//!
//! The page itself only shows a header, an "add folder" action and the content of whichever music sub-page is
//! selected. It therefore watches the library snapshot to decide whether it has content, and it exposes whether a
//! storage library exists at all (with none, "add folder" is unavailable).
//!
//! # Adding a folder
//!
//! Upstream calls `StorageLibrary.RequestAddFolderAsync()`, which opens the platform picker and mutates the OS
//! library. The port's folder list lives in [`LibraryFoldersStorage`](crate::library::LibraryFoldersStorage) and the
//! picker lives in the app, so the page calls a [`MusicFolderActions`] seam. A failure becomes the
//! `FolderAddFailed` notification, exactly like upstream's catch block.

use std::cell::RefCell;
use std::rc::Rc;

use crate::enums::{NotificationKind, NotificationLevel};
use crate::messages::NotificationMessage;
use crate::messaging::MessageBus;
use crate::state::LibraryContext;
use crate::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel};

/// The shared music library context the Music page reads.
pub type MusicPageContext = Rc<
    RefCell<
        LibraryContext<
            crate::library::LibraryHandle,
            crate::library::LibraryHandle,
            MediaViewModel,
            AlbumViewModel,
            ArtistViewModel,
            MediaViewModel,
        >,
    >,
>;

/// Requests a new music folder from the platform (`StorageLibrary.RequestAddFolderAsync`).
pub trait MusicFolderActions {
    /// Opens the folder picker and adds the chosen folder.
    ///
    /// # Errors
    ///
    /// Returns the user-facing message for the failure notification.
    fn request_add_folder(&self) -> Result<(), String>;
}

/// The Music page shell (`MusicPageViewModel`).
pub struct MusicPageViewModel {
    context: MusicPageContext,
    folders: Option<Rc<dyn MusicFolderActions>>,
    bus: Option<Rc<MessageBus>>,
    has_content: bool,
}

impl MusicPageViewModel {
    /// Creates the page with content assumed present (`new MusicPageViewModel(libraryContext)`).
    ///
    /// Upstream starts `HasContent = true` so the empty-state panel does not flash before the first snapshot.
    #[must_use]
    pub fn new(
        context: MusicPageContext,
        folders: Option<Rc<dyn MusicFolderActions>>,
        bus: Option<Rc<MessageBus>>,
    ) -> Self {
        Self {
            context,
            folders,
            bus,
            has_content: true,
        }
    }

    /// Whether the page has content to show (`HasContent`).
    #[must_use]
    pub const fn has_content(&self) -> bool {
        self.has_content
    }

    /// Whether a music storage library exists, so "add folder" can run (`LibraryLoaded`).
    #[must_use]
    pub fn library_loaded(&self) -> bool {
        self.context.borrow().music_storage_library().is_some()
    }

    /// Recomputes `HasContent` from the snapshot and the loading flag (`UpdateSongs`).
    pub fn update_songs(&mut self) {
        let context = self.context.borrow();
        self.has_content = !context.music().songs().is_empty() || context.is_loading_music();
    }

    /// Adds a folder, reporting a failure as a notification (`AddFolderAsync`).
    pub fn add_folder(&mut self) {
        let Some(folders) = &self.folders else {
            return;
        };
        if let Err(message) = folders.request_add_folder()
            && let Some(bus) = &self.bus
        {
            bus.broadcast(NotificationMessage::with_text(
                NotificationLevel::Error,
                NotificationKind::FolderAddFailed,
                message,
            ));
        }
        self.update_songs();
    }
}

impl std::fmt::Debug for MusicPageViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MusicPageViewModel")
            .field("has_content", &self.has_content)
            .finish_non_exhaustive()
    }
}
