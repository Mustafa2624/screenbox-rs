//! A single-media card in Recent Media (`RecentMediaItemViewModel`).
//!
//! The card has its own playback badges, independent of any queue slot, because one media item can be reached from
//! several places at once. It is active only when the media is the current queue item *and* the queue is tracking
//! items individually (no container origin, or an origin whose `TrackItemsIndividually` is true): a song playing
//! inside an album is shown by the album's card, not by a recent single card, which is what makes clicking the recent
//! card start it standalone instead of pausing the album.
//!
//! Identity is the canonical media handle first, with a normalized-location fallback so a card loaded from SQLite
//! matches a live queue item that wraps a different handle for the same path.
//!
//! The badge update is an external binding ([`bind_playback`]) because the message bus is `Rc`-based and UI-thread
//! confined while the card is shared and `Send + Sync`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::enums::RecentItemKind;
use crate::messages::{
    QueuePlaybackState, QueuePlaybackStateChangedMessage, QueuePlaybackStateRequestMessage,
};
use crate::messaging::{MessageBus, Subscription};
use crate::models::library::Named;
use crate::models::{QueueOrigin, normalize_location};
use crate::view_models::media::MediaViewModel;

/// A recent single-media card (`RecentMediaItemViewModel`).
pub struct RecentMediaItemViewModel {
    media: Arc<MediaViewModel>,
    is_media_active: AtomicBool,
    is_playing: AtomicBool,
}

impl RecentMediaItemViewModel {
    /// Wraps `media` in a recent card (`new RecentMediaItemViewModel(media)`).
    #[must_use]
    pub fn new(media: Arc<MediaViewModel>) -> Self {
        Self {
            media,
            is_media_active: AtomicBool::new(false),
            is_playing: AtomicBool::new(false),
        }
    }

    /// The canonical media (`Media`).
    #[must_use]
    pub fn media(&self) -> &Arc<MediaViewModel> {
        &self.media
    }

    /// The display name (`Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        self.media.name()
    }

    /// Whether this card's media is the active item (`IsMediaActive`).
    #[must_use]
    pub fn is_media_active(&self) -> bool {
        self.is_media_active.load(Ordering::Acquire)
    }

    /// Whether this card's media is playing (`IsPlaying`).
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.is_playing.load(Ordering::Acquire)
    }

    /// Applies a queue playback state (`UpdatePlaybackState`).
    pub fn apply_playback_state(&self, state: &QueuePlaybackState<MediaViewModel>) {
        let is_active = !state.session_id.is_empty()
            && state.current_item.is_some()
            && state
                .origin
                .as_ref()
                .is_none_or(QueueOrigin::track_items_individually)
            && state.current_item.as_ref().is_some_and(|current| {
                Arc::ptr_eq(current, &self.media) || {
                    let location = self.media.location();
                    !location.is_empty()
                        && normalize_location(current.location()) == normalize_location(location)
                }
            });
        self.is_media_active.store(is_active, Ordering::Release);
        self.is_playing
            .store(is_active && state.is_playing, Ordering::Release);
    }

    /// The origin a queue started from this card carries (`QueueOrigin.ForSingleMedia`).
    #[must_use]
    pub fn queue_origin(&self) -> QueueOrigin {
        QueueOrigin::single_media(self.media.location(), self.media.name(), self.media.caption())
    }
}

impl std::fmt::Debug for RecentMediaItemViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RecentMediaItemViewModel")
            .field("name", &self.name())
            .field("active", &self.is_media_active())
            .finish_non_exhaustive()
    }
}

impl Named for RecentMediaItemViewModel {
    fn name(&self) -> &str {
        self.name()
    }
}

impl crate::coordinators::RecentMedia for MediaViewModel {
    fn details_loaded(&self) -> bool {
        self.details_loaded()
    }
}

impl crate::coordinators::RecentItem<MediaViewModel> for RecentMediaItemViewModel {
    fn kind(&self) -> RecentItemKind {
        RecentItemKind::SingleMedia
    }

    fn media(&self) -> Option<&Arc<MediaViewModel>> {
        Some(&self.media)
    }

    fn token(&self) -> Option<String> {
        None
    }

    fn set_token(&self, _token: Option<String>) {}

    fn is_media_active(&self) -> bool {
        self.is_media_active()
    }

    fn play_card(&self, bus: &MessageBus) {
        if self.is_media_active() {
            bus.broadcast(crate::messages::TogglePlayPauseMessage::new(false));
        } else {
            bus.broadcast(crate::messages::PlayMediaMessage::new(
                Arc::clone(&self.media),
                false,
            ));
        }
    }

    fn queue_items(&self) -> Vec<Arc<crate::view_models::queue_item::QueueItemViewModel<MediaViewModel>>> {
        vec![Arc::new(crate::view_models::queue_item::QueueItemViewModel::new(
            Arc::clone(&self.media),
            None,
        ))]
    }
}

impl std::fmt::Display for RecentMediaItemViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.media, formatter)
    }
}

/// Subscribes `card` to playback-state changes and syncs its badges immediately (`Register` + request).
///
/// The returned [`Subscription`] keeps the handler alive; dropping it unregisters.
#[must_use]
pub fn bind_playback(bus: &MessageBus, card: &Arc<RecentMediaItemViewModel>) -> Subscription {
    let weak = Arc::downgrade(card);
    let subscription = bus.subscribe(
        move |message: &mut QueuePlaybackStateChangedMessage<MediaViewModel>| {
            if let Some(card) = weak.upgrade() {
                card.apply_playback_state(&message.state);
            }
        },
    );
    if let Some(state) = bus.send_request(QueuePlaybackStateRequestMessage::<MediaViewModel>::new()) {
        card.apply_playback_state(&state);
    }
    subscription
}

/// The kind of recent entry a single-media card is (`IRecentItem.Kind`).
pub const KIND: RecentItemKind = RecentItemKind::SingleMedia;
