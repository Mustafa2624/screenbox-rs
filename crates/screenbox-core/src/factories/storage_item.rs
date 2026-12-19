//! `StorageItemViewModel` creation (`StorageItemViewModelFactory`).
//!
//! The factory exists so a folder listing shares one media factory and one pair of services across every row. It
//! holds the same live library lookup as the media factory, so a file that is already indexed shows its canonical
//! metadata in the listing.

use std::rc::Rc;

use crate::models::StorageItem;
use crate::services::{FilesService, SourceMetadataService};
use crate::view_models::StorageItemViewModel;

use super::media::MediaViewModelFactory;

/// Creates storage rows (`StorageItemViewModelFactory`).
pub struct StorageItemViewModelFactory {
    files: Option<Rc<dyn FilesService>>,
    metadata: Option<Rc<dyn SourceMetadataService>>,
    media: Option<Rc<MediaViewModelFactory>>,
}

impl StorageItemViewModelFactory {
    /// Creates the factory.
    #[must_use]
    pub fn new(
        files: Option<Rc<dyn FilesService>>,
        metadata: Option<Rc<dyn SourceMetadataService>>,
        media: Option<Rc<MediaViewModelFactory>>,
    ) -> Self {
        Self {
            files,
            metadata,
            media,
        }
    }

    /// Wraps `item` in a row (`GetInstance`).
    #[must_use]
    pub fn get_instance(&self, item: StorageItem) -> StorageItemViewModel {
        StorageItemViewModel::new(
            self.files.clone(),
            self.metadata.clone(),
            self.media.as_deref(),
            item,
        )
    }

    /// Wraps every item in a listing.
    #[must_use]
    pub fn get_instances(&self, items: impl IntoIterator<Item = StorageItem>) -> Vec<StorageItemViewModel> {
        items.into_iter().map(|item| self.get_instance(item)).collect()
    }
}

impl std::fmt::Debug for StorageItemViewModelFactory {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StorageItemViewModelFactory")
            .field("has_files", &self.files.is_some())
            .field("has_metadata", &self.metadata.is_some())
            .finish_non_exhaustive()
    }
}
