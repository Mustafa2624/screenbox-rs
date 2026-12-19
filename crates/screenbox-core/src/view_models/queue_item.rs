//! View-model state for one play-queue slot (`QueueItemViewModel`).
//!
//! Upstream's `QueueItemViewModel` is a thin observable wrapper around a `MediaViewModel` plus a container
//! [`QueueOrigin`] and two playback badges (`IsMediaActive`, `IsPlaying`). The port keeps exactly that shape:
//!
//! - the media handle is generic (`M: QueueMedia`), because the canonical media view model lands in P5-B3;
//! - the origin is the data half already modelled by [`QueueOrigin`];
//! - the two badges are [`AtomicBool`]s, because slots are shared behind `Arc` (upstream mutates the object in place,
//!   which Rust cannot do through a shared reference) and because recent-media view models read the badge from other
//!   threads.
//!
//! Slot identity is `Arc` pointer identity, which is why the badges are interior-mutable rather than `&mut self`
//! state: replacing a slot to flip a flag would break `IndexOf`-style lookups and duplicate-slot removal.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::models::QueueOrigin;
use crate::models::queue::QueueSlot;
use crate::playback::{BufferQueueSlot, QueueMedia};

/// One slot in the play queue (`QueueItemViewModel`).
///
/// Construct with [`Self::new`]; wrap in `Arc` and let [`QueueSession`](crate::models::QueueSession) hold it.
#[derive(Debug)]
pub struct QueueItemViewModel<M: QueueMedia> {
    media: Arc<M>,
    origin: Option<QueueOrigin>,
    is_media_active: AtomicBool,
    is_playing: AtomicBool,
}

impl<M: QueueMedia> QueueItemViewModel<M> {
    /// Creates a slot, keeping the origin only when it is a container origin
    /// (`QueueItemViewModel(media, origin)`).
    ///
    /// An individually tracked origin is dropped here, exactly as upstream does: such items are recorded one by one
    /// and must not look like they came from a container.
    #[must_use]
    pub fn new(media: Arc<M>, origin: Option<QueueOrigin>) -> Self {
        Self {
            media,
            origin: origin.as_ref().and_then(QueueOrigin::container_origin),
            is_media_active: AtomicBool::new(false),
            is_playing: AtomicBool::new(false),
        }
    }

    /// The media this slot plays (`Media`).
    #[must_use]
    pub fn media(&self) -> &Arc<M> {
        &self.media
    }

    /// The container origin stamped on this slot (`Origin`), if any.
    #[must_use]
    pub fn origin(&self) -> Option<&QueueOrigin> {
        self.origin.as_ref()
    }

    /// True while this slot is the queue's current item (`IsMediaActive`).
    #[must_use]
    pub fn is_media_active(&self) -> bool {
        self.is_media_active.load(Ordering::Acquire)
    }

    /// Sets [`Self::is_media_active`].
    pub fn set_is_media_active(&self, value: bool) {
        self.is_media_active.store(value, Ordering::Release);
    }

    /// True while this slot's media is playing (`IsPlaying`).
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.is_playing.load(Ordering::Acquire)
    }

    /// Sets [`Self::is_playing`].
    pub fn set_is_playing(&self, value: bool) {
        self.is_playing.store(value, Ordering::Release);
    }
}

impl<M: QueueMedia> QueueSlot for QueueItemViewModel<M> {
    fn origin(&self) -> Option<&QueueOrigin> {
        self.origin.as_ref()
    }

    fn set_origin(&mut self, origin: Option<QueueOrigin>) {
        self.origin = origin;
    }
}

impl<M: QueueMedia> BufferQueueSlot for QueueItemViewModel<M> {
    type Media = M;

    fn media(&self) -> &Arc<M> {
        &self.media
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::RecentItemKind;
    use crate::media_source::UriMediaSource;
    use crate::testing::TestMedia;

    fn media(name: &str) -> Arc<TestMedia> {
        let source = UriMediaSource::new(format!("https://example.com/{name}.mp3")).expect("uri source");
        Arc::new(TestMedia::new(Arc::new(source)))
    }

    #[test]
    fn container_origin_is_kept_and_individual_origin_is_dropped() {
        let album = QueueOrigin::album("album-a", "Album A", "Artist A");
        let slot = QueueItemViewModel::new(media("song1"), Some(album.clone()));
        assert_eq!(slot.origin(), Some(&album));

        let single = QueueOrigin::single_media("https://example.com/song1.mp3", "song1", "");
        let slot = QueueItemViewModel::new(media("song1"), Some(single));
        assert!(slot.origin().is_none());
    }

    #[test]
    fn playback_badges_are_independent_and_interior_mutable() {
        let slot = QueueItemViewModel::new(media("song1"), None);
        assert!(!slot.is_media_active());
        assert!(!slot.is_playing());

        slot.set_is_media_active(true);
        assert!(slot.is_media_active());
        assert!(!slot.is_playing());

        slot.set_is_playing(true);
        assert!(slot.is_playing());

        // A shared handle sees the same badges, which is what recent-item view models rely on.
        let shared = Arc::new(slot);
        let clone = Arc::clone(&shared);
        clone.set_is_playing(false);
        assert!(!shared.is_playing());
    }

    #[test]
    fn origin_kinds_round_trip_through_the_slot_trait() {
        let mut slot = QueueItemViewModel::new(media("song1"), None);
        assert!(QueueSlot::origin(&slot).is_none());
        let origin = QueueOrigin::playlist("playlist-1", "Roadtrip");
        slot.set_origin(Some(origin.clone()));
        assert_eq!(QueueSlot::origin(&slot), Some(&origin));
        assert_eq!(origin.kind, RecentItemKind::Playlist);
    }
}
