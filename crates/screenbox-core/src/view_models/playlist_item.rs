//! One entry of a user playlist (`PlaylistItemViewModel`).
//!
//! The entry is a *wrapper identity*: a playlist may hold the same song twice, and removing one of those entries must
//! remove exactly that one. Upstream gets this from reference equality of two `PlaylistItemViewModel` objects, so the
//! port gives every wrapper a unique id and compares ids. Cloning a wrapper copies the id (a clone is the same entry);
//! wrapping the same [`MediaViewModel`] twice produces two ids.
//!
//! Playback badges are not on the entry: a playlist row shows the canonical media's badges, and the queue slot owns
//! the per-slot ones.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::models::library::Named;
use crate::view_models::media::MediaViewModel;

static NEXT_ENTRY_ID: AtomicU64 = AtomicU64::new(1);

/// One playlist entry (`PlaylistItemViewModel`).
#[derive(Clone, Debug)]
pub struct PlaylistItemViewModel {
    id: u64,
    media: Arc<MediaViewModel>,
}

impl PlaylistItemViewModel {
    /// Wraps `media` in a new entry (`new PlaylistItemViewModel(media)`).
    #[must_use]
    pub fn new(media: Arc<MediaViewModel>) -> Self {
        Self {
            id: NEXT_ENTRY_ID.fetch_add(1, Ordering::Relaxed),
            media,
        }
    }

    /// The canonical media this entry plays (`Media`).
    #[must_use]
    pub fn media(&self) -> &Arc<MediaViewModel> {
        &self.media
    }

    /// The entry's wrapper identity.
    ///
    /// Two entries are equal only when they are the same wrapper; two wrappers over one media are distinct.
    #[must_use]
    pub const fn entry_id(&self) -> u64 {
        self.id
    }

    /// The display name (`Media.Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        self.media.name()
    }

    /// The list subtitle (`Media.Caption`).
    #[must_use]
    pub fn caption(&self) -> &str {
        self.media.caption()
    }

    /// The canonical media as a record source, for persistence (`RawMediaRecordDto::from_media`).
    #[must_use]
    pub fn as_record_source(&self) -> &MediaViewModel {
        self.media.as_ref()
    }
}

impl PartialEq for PlaylistItemViewModel {
    /// Wrapper identity, not media equality.
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for PlaylistItemViewModel {}

impl Named for PlaylistItemViewModel {
    fn name(&self) -> &str {
        self.media.name()
    }
}

impl std::fmt::Display for PlaylistItemViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.media, formatter)
    }
}
