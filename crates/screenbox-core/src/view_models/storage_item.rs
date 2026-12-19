//! A folder or file row in the library/folder views (`StorageItemViewModel`).
//!
//! The row wraps a [`StorageItem`] and, for a file, the canonical media the factory resolved for it, so selecting
//! the row plays the same object the library holds.
//!
//! # What is not here
//!
//! Upstream reads `IStorageItem.DateCreated`; the Linux [`StorageItem`] is a path with no filesystem facts, so the
//! row has no creation date. A page that needs one asks the files service for the file's metadata when it shows the
//! row, which is also where the platform's cost belongs.
//!
//! # Captions
//!
//! A folder's caption is its supported item count; a file's caption is the media's own caption, or the artist, or
//! the formatted duration — the same three-step fallback upstream uses, and the reason the summary probe exists.
//! Both are loaded on demand: a folder listing of a thousand rows must not stat a thousand folders up front.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::helpers::{CancellationToken, humanizer};
use crate::models::library::Named;
use crate::models::{MediaFolder, StorageItem};
use crate::services::{FilesService, SourceMetadataService};
use crate::view_models::MediaViewModel;

/// One row in a storage listing (`StorageItemViewModel`).
pub struct StorageItemViewModel {
    item: StorageItem,
    media: Option<Arc<MediaViewModel>>,
    caption_text: RefCell<String>,
    item_count: RefCell<u32>,
    files: Option<Rc<dyn FilesService>>,
    metadata: Option<Rc<dyn SourceMetadataService>>,
}

impl StorageItemViewModel {
    /// Creates a row (`new StorageItemViewModel(..., storageItem)`).
    ///
    /// A file resolves its canonical media through `media`; a folder has none.
    #[must_use]
    pub fn new(
        files: Option<Rc<dyn FilesService>>,
        metadata: Option<Rc<dyn SourceMetadataService>>,
        media_factory: Option<&crate::factories::MediaViewModelFactory>,
        item: StorageItem,
    ) -> Self {
        let media = item.as_file().and_then(|file| {
            media_factory
                .map(|factory| factory.get_or_create_file(file))
                .transpose()
                .ok()
                .flatten()
        });
        Self {
            item,
            media,
            caption_text: RefCell::new(String::new()),
            item_count: RefCell::new(0),
            files,
            metadata,
        }
    }

    /// Creates a row for a file whose media is already known.
    #[must_use]
    pub fn with_media(
        files: Option<Rc<dyn FilesService>>,
        metadata: Option<Rc<dyn SourceMetadataService>>,
        item: StorageItem,
        media: Option<Arc<MediaViewModel>>,
    ) -> Self {
        Self {
            item,
            media,
            caption_text: RefCell::new(String::new()),
            item_count: RefCell::new(0),
            files,
            metadata,
        }
    }

    /// The underlying item (`StorageItem`).
    #[must_use]
    pub fn storage_item(&self) -> &StorageItem {
        &self.item
    }

    /// The display name (`Name`): the media's name for a file, the item's name otherwise.
    #[must_use]
    pub fn name(&self) -> &str {
        match &self.media {
            Some(media) => media.name(),
            None => self.item.name(),
        }
    }

    /// The location (`Path`): the media's location for a file, the item's path otherwise.
    #[must_use]
    pub fn path(&self) -> &str {
        match &self.media {
            Some(media) => media.location(),
            None => self.item.path(),
        }
    }

    /// Whether the row is a file (`IsFile`).
    #[must_use]
    pub fn is_file(&self) -> bool {
        self.item.is_file()
    }

    /// The canonical media for a file (`Media`), when one was resolved.
    #[must_use]
    pub fn media(&self) -> Option<&Arc<MediaViewModel>> {
        self.media.as_ref()
    }

    /// The caption (`CaptionText`).
    #[must_use]
    pub fn caption_text(&self) -> String {
        self.caption_text.borrow().clone()
    }

    /// The supported item count for a folder (`ItemCount`).
    #[must_use]
    pub fn item_count(&self) -> u32 {
        *self.item_count.borrow()
    }

    /// Loads the caption (`UpdateCaptionAsync`).
    ///
    /// A folder counts its supported items; a file prefers the media's caption, then the summary artist, then the
    /// formatted duration. A service failure leaves the caption empty, which is what the row shows until something
    /// better arrives — upstream logs and keeps the empty string.
    pub fn update_caption(&self) {
        self.update_caption_with(&CancellationToken::new());
    }

    /// [`Self::update_caption`] with a cancellation token.
    pub fn update_caption_with(&self, cancellation_token: &CancellationToken) {
        match &self.item {
            StorageItem::Folder(folder) => {
                let Some(files) = &self.files else {
                    return;
                };
                if folder.path().is_empty() {
                    return;
                }
                if let Ok(count) = files.get_supported_item_count(folder) {
                    *self.item_count.borrow_mut() = u32::try_from(count).unwrap_or(u32::MAX);
                }
            }
            StorageItem::File(_) => {
                let Some(media) = &self.media else {
                    return;
                };
                let caption = media.caption();
                if !caption.is_empty() {
                    *self.caption_text.borrow_mut() = caption.to_string();
                    return;
                }
                let Some(metadata) = &self.metadata else {
                    return;
                };
                let summary = metadata.get_summary_properties(media.source().as_ref(), cancellation_token);
                if let Some(artist) = summary.artist.filter(|artist| !artist.is_empty()) {
                    *self.caption_text.borrow_mut() = artist;
                } else if summary.duration > crate::time::TimeSpan::ZERO {
                    *self.caption_text.borrow_mut() = humanizer::to_duration(summary.duration);
                }
            }
        }
    }

    /// The folder this row wraps, when it is one.
    #[must_use]
    pub fn folder(&self) -> Option<&MediaFolder> {
        self.item.as_folder()
    }
}

impl Named for StorageItemViewModel {
    fn name(&self) -> &str {
        self.name()
    }
}

impl std::fmt::Debug for StorageItemViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StorageItemViewModel")
            .field("name", &self.name())
            .field("path", &self.path())
            .field("is_file", &self.is_file())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Display for StorageItemViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.name())
    }
}
