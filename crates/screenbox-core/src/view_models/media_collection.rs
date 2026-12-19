//! A live shortcut to a folder or playlist file in Recent Media (`MediaCollectionViewModel`).
//!
//! The card is a *handle to a source path*, not a list of media: it resolves the folder or playlist into a live queue
//! only when it is played, so a folder whose contents changed since it was recorded plays what is there now.
//!
//! Playback badges are active only when the queue's origin is a media-collection origin whose source path matches this
//! card's. Anything else — a single-media origin, another folder, an album — leaves both badges off.
//!
//! The queue service is an `Rc<QueueService>` (the service is thread-confined like the bus) and optional, because the
//! recent coordinator creates cards for display before the play queue is wired in tests.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::enums::RecentItemKind;
use crate::messages::{
    QueuePlaybackState, QueuePlaybackStateChangedMessage, QueuePlaybackStateRequestMessage, SetQueueMessage,
    TogglePlayPauseMessage,
};
use crate::messaging::{MessageBus, Subscription};
use crate::models::library::Named;
use crate::models::{QueueOrigin, QueueSession};
use crate::queue::QueueService;
use crate::view_models::media::MediaViewModel;

use super::queue_item::QueueItemViewModel;

/// A recent folder or playlist-file card (`MediaCollectionViewModel`).
pub struct MediaCollectionViewModel {
    name: String,
    source_path: String,
    token: RefCell<Option<String>>,
    is_playlist_file: bool,
    queue_service: Option<Rc<QueueService<MediaViewModel>>>,
    is_playing: AtomicBool,
    is_queue_active: AtomicBool,
}

impl MediaCollectionViewModel {
    /// Creates the card (`new MediaCollectionViewModel(name, sourcePath, queueService, token)`).
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        source_path: impl Into<String>,
        queue_service: Option<Rc<QueueService<MediaViewModel>>>,
        token: Option<String>,
    ) -> Self {
        let source_path = source_path.into();
        Self {
            name: name.into(),
            is_playlist_file: QueueService::<MediaViewModel>::is_playlist_origin_path(&source_path),
            source_path,
            token: RefCell::new(token),
            queue_service,
            is_playing: AtomicBool::new(false),
            is_queue_active: AtomicBool::new(false),
        }
    }

    /// The display name (`Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The folder path or playlist URL (`SourcePath`).
    #[must_use]
    pub fn source_path(&self) -> &str {
        &self.source_path
    }

    /// The platform access token (`Token`).
    #[must_use]
    pub fn token(&self) -> Option<String> {
        self.token.borrow().clone()
    }

    /// Replaces the token (`Token = value`).
    pub fn set_token(&self, token: Option<String>) {
        *self.token.borrow_mut() = token;
    }

    /// Whether the source is a playlist file or URL rather than a folder (`IsPlaylistFile`).
    #[must_use]
    pub fn is_playlist_file(&self) -> bool {
        self.is_playlist_file
    }

    /// Whether this card's queue is the active one (`IsQueueActive`).
    #[must_use]
    pub fn is_queue_active(&self) -> bool {
        self.is_queue_active.load(Ordering::Acquire)
    }

    /// Whether this card is playing (`IsPlaying`).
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
                .is_some_and(|origin| origin.matches(RecentItemKind::MediaCollection, &self.source_path));
        self.is_queue_active.store(is_active, Ordering::Release);
        self.is_playing
            .store(is_active && state.is_playing, Ordering::Release);
    }

    /// Plays the collection, or toggles pause when it is already the active queue (`PlayAsync`).
    pub fn play(&self, bus: &MessageBus) {
        if self.is_queue_active() {
            bus.broadcast(TogglePlayPauseMessage::new(false));
            return;
        }

        let Some(session) = self.resolve_live_session() else {
            return;
        };
        if session.is_empty() {
            return;
        }
        let mut session = session;
        session.set_origin(Some(&self.queue_origin()));
        bus.broadcast(SetQueueMessage::new(session, true));
    }

    /// Resolves the live session and returns its media (`GetPlayableItemsAsync`).
    ///
    /// An empty or unresolvable collection yields an empty list, which is what makes a recent folder card with no
    /// playable files unavailable rather than an error.
    #[must_use]
    pub fn get_playable_items(&self) -> Vec<Arc<MediaViewModel>> {
        self.resolve_live_session()
            .filter(|session| !session.is_empty())
            .map(|session| {
                session
                    .items()
                    .iter()
                    .map(|slot| Arc::clone(slot.media()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The origin a queue started from this card carries (`QueueOrigin.ForMediaCollection`).
    #[must_use]
    pub fn queue_origin(&self) -> QueueOrigin {
        QueueOrigin::media_collection(self.name.clone(), Some(&self.source_path), self.token())
    }

    fn resolve_live_session(&self) -> Option<QueueSession<QueueItemViewModel<MediaViewModel>>> {
        let queue_service = self.queue_service.as_ref()?;
        queue_service.try_resolve_collection_queue(
            &self.source_path,
            self.token().as_deref(),
            &crate::helpers::CancellationToken::new(),
        )
    }
}

impl std::fmt::Debug for MediaCollectionViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MediaCollectionViewModel")
            .field("name", &self.name)
            .field("source_path", &self.source_path)
            .field("playlist_file", &self.is_playlist_file)
            .finish_non_exhaustive()
    }
}

impl Named for MediaCollectionViewModel {
    fn name(&self) -> &str {
        &self.name
    }
}

impl crate::coordinators::RecentItem<MediaViewModel> for MediaCollectionViewModel {
    fn kind(&self) -> RecentItemKind {
        RecentItemKind::MediaCollection
    }

    fn media(&self) -> Option<&Arc<MediaViewModel>> {
        None
    }

    fn token(&self) -> Option<String> {
        self.token()
    }

    fn set_token(&self, token: Option<String>) {
        self.set_token(token);
    }

    fn to_collection(self: Arc<Self>) -> Option<Arc<MediaCollectionViewModel>> {
        Some(self)
    }

    fn queue_items(&self) -> Vec<Arc<QueueItemViewModel<MediaViewModel>>> {
        let origin = self.queue_origin();
        self.get_playable_items()
            .into_iter()
            .map(|media| Arc::new(QueueItemViewModel::new(media, Some(origin.clone()))))
            .collect()
    }
}

/// Subscribes `card` to playback-state changes and syncs its badges immediately (`Register` + request).
///
/// The returned [`Subscription`] keeps the handler alive; dropping it unregisters.
#[must_use]
pub fn bind_playback(bus: &MessageBus, card: &Arc<MediaCollectionViewModel>) -> Subscription {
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

/// The kind of recent entry a media-collection card is (`IRecentItem.Kind`).
pub const KIND: RecentItemKind = RecentItemKind::MediaCollection;
