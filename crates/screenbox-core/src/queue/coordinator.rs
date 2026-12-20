//! The global play-queue coordinator (`PlayQueueCoordinator`).
//!
//! One instance owns the play queue for the life of the app: it is the only writer of
//! [`PlayQueueContext`], it turns queue mutations into player calls, and it keeps
//! the internal [`QueueSession`] (current index, shuffle backup, neighboring-folder query) in step with the
//! observable item list.
//!
//! # Threading (the one rule that shapes this file)
//!
//! The coordinator is UI-thread confined and single-writer, like every context. Two consequences follow, and they
//! are why this port does not look like the C# class line for line:
//!
//! - **libvlc callbacks never call in.** `MediaEnded`, `MediaFailed` and `PlaybackStateChanged` arrive on a libvlc
//!   native thread. [`PlayerEventSink`] forwards them over a channel ([`std::sync::mpsc`]) and
//!   `PlayQueueCoordinator::drain` applies them on the UI thread. That is ADR-0003's "offload and marshal", made
//!   explicit: the callback only sends, and the advance-to-next call happens on the UI thread, never inside libvlc.
//! - **Nothing is enqueued to a dispatcher.** Upstream wraps its state writes in
//!   `DispatcherQueue.TryExecuteOrEnqueue` because its `CollectionChanged`/`PropertyChanged` handlers can run on
//!   other threads. Here every entry point is already on the UI thread (message handlers, `drain`, the
//!   public methods the view models call), so the writes happen inline and in source order: player item first,
//!   then the observable context, then the messages.
//!
//! # Player ownership
//!
//! The player handle is not owned here. `PlayerContext` publishes it (P4-B4 creates it, P7-B1 attaches the window);
//! the coordinator is told with `on_player_changed`, which `subscribe` wires to the context's
//! `PropertyChangedMessage`. Until a player exists, play requests are *deferred* (`DeferredPlay`) and replayed by
//! `drain` — upstream's `_delayPlay`.
//!
//! # Deliberate deviations
//!
//! | Upstream | Here | Why |
//! |---|---|---|
//! | `CheckSubItemsAsync` awaits `ExpandSubItemsAsync` inside the current-item pipeline | [`expand_sub_items_for`] is a free function the app runs on its blocking pool, and [`PlayQueueCoordinator::apply_expanded_sub_items`] applies the result | the port's `PlaybackItem::expand_sub_items` is synchronous and may block for its whole timeout; doing that on the UI thread would stall the app |
//! | `media.IsAvailable = false` on failure | not set | `IsAvailable` belongs to `MediaViewModel` (P5-B3); [`QueueMedia`] has no such flag |
//! | `_context.Items` also mutated by view models | mutated through [`PlayQueueCoordinator::enqueue`], `remove`, `insert_next` | the coordinator owns the context, so every mutation passes one rebuild path |

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

use crate::collections::CollectionChange;
use crate::enums::{MediaPlaybackAutoRepeatMode, MediaPlaybackState, RecentItemKind};
use crate::helpers::CancellationToken;
use crate::media_source::{ExpandedMediaItem, MediaSource};
use crate::messages::{
    QueueCanNavigateChangedMessage, QueueCurrentItemChangedMessage, QueuePlaybackState,
    QueuePlaybackStateChangedMessage, QueueSessionStartedMessage, RepeatModeChangedMessage,
};
use crate::messaging::{MessageBus, MessageSender, Subscription};
use crate::models::{MediaFile, PlaybackNavigationResult, QueueOrigin, QueueSession, SessionId};
use crate::playback::{
    MediaPlayer, MediaPlayerEvent, MediaPlayerSubscription, PlayQueueBufferManager, PlaybackItem, QueueMedia,
};
use crate::playback_control::PlaybackControlService;
use crate::queue::service::{QueueMediaFactory, QueueService};
use crate::queue::transport::MediaTransportControls;
use crate::state::{PlayQueueContext, PlaybackSettingsContext, PlayerContext};
use crate::time::TimeSpan;
use crate::view_models::QueueItemViewModel;

/// The queue slot type (`QueueItemViewModel` upstream). Slots are shared behind `Arc`; identity is pointer identity.
pub type Slot<M> = QueueItemViewModel<M>;

/// How long [`expand_sub_items_for`] waits for a container's children (upstream's `TimeSpan.FromSeconds(5)`).
pub const SUB_ITEM_TIMEOUT: TimeSpan = TimeSpan::from_millis(5_000);

/// Slot identity, which is `Arc` pointer identity everywhere in the queue (`ReferenceEquals` upstream).
fn same_slot<M: QueueMedia>(left: &Arc<Slot<M>>, right: &Arc<Slot<M>>) -> bool {
    Arc::ptr_eq(left, right)
}

/// A play request that arrived before a player existed (`_delayPlay`).
///
/// Upstream stores a `Func<Task>`; a closure cannot capture `&mut self` here, so the request is recorded as data and
/// replayed by [`PlayQueueCoordinator::drain`].
enum DeferredPlay<M: QueueMedia> {
    /// `ProcessPlayMediaAsync(message)`: play this media, reusing a queue slot when `existing`.
    Media { media: Arc<M>, existing: bool },
    /// `PlayAsync(item, allowExpand)`.
    Item { item: Arc<Slot<M>>, allow_expand: bool },
    /// `SetQueueMessage` with `ShouldPlay` but no player: play whatever became current.
    CurrentItem,
}

impl<M: QueueMedia> fmt::Debug for DeferredPlay<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Media { existing, .. } => formatter
                .debug_struct("DeferredPlay::Media")
                .field("existing", existing)
                .finish(),
            Self::Item { allow_expand, .. } => formatter
                .debug_struct("DeferredPlay::Item")
                .field("allow_expand", allow_expand)
                .finish(),
            Self::CurrentItem => formatter.write_str("DeferredPlay::CurrentItem"),
        }
    }
}

/// One forwarded player event.
///
/// The player handle is deliberately absent: `MediaPlayer` is `!Send` (see [`crate::playback`]), so the channel can
/// only carry the event. A replaced player's bridge is dropped, which closes the old channel, so a stale event
/// cannot reach the new player's state.
type PlayerEventNotice = MediaPlayerEvent;

/// The sending half of the player-event bridge, handed to the libvlc callback thread.
///
/// It is `Send + Sync` (a `Mutex` around an `mpsc::Sender`) because [`MediaPlayer::subscribe`] requires a
/// `Send + Sync` handler; it never touches coordinator state.
#[derive(Clone, Debug)]
pub struct PlayerEventSink {
    sender: Arc<Mutex<Sender<PlayerEventNotice>>>,
    forwarded: Arc<AtomicU64>,
}

impl PlayerEventSink {
    /// How many events have been forwarded so far, for tests and diagnostics.
    #[must_use]
    pub fn forwarded(&self) -> u64 {
        self.forwarded.load(Ordering::Relaxed)
    }

    fn forward(&self, event: PlayerEventNotice) {
        let sender = self.sender.lock().unwrap_or_else(PoisonError::into_inner);
        // A closed channel means the coordinator was dropped; the event is simply lost, as upstream's handler
        // unsubscribing on teardown would.
        if sender.send(event).is_ok() {
            self.forwarded.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// The receiving half: the events a player raised, waiting to be applied on the UI thread.
#[derive(Debug)]
pub struct PlayerEventQueue {
    receiver: Receiver<PlayerEventNotice>,
    /// Keeps the handler registered on the player; dropping the queue unsubscribes.
    _subscription: MediaPlayerSubscription,
}

impl PlayerEventQueue {
    /// Number of events waiting to be drained.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.receiver.try_iter().count()
    }
}

/// Subscribes to the three player events the queue reacts to and returns the two halves of the bridge.
///
/// Only `MediaEnded`, `MediaFailed` and `PlaybackStateChanged` are forwarded: everything else is the player page's
/// business (P7-B10) and would only wake the coordinator for nothing.
#[must_use]
pub fn subscribe_player_events(player: &Arc<dyn MediaPlayer>) -> (PlayerEventSink, PlayerEventQueue) {
    let (sender, receiver) = mpsc::channel();
    let sink = PlayerEventSink {
        sender: Arc::new(Mutex::new(sender)),
        forwarded: Arc::new(AtomicU64::new(0)),
    };
    let handler_sink = sink.clone();
    let subscription = player.subscribe(Arc::new(move |event: MediaPlayerEvent| {
        if matches!(
            event,
            MediaPlayerEvent::MediaEnded
                | MediaPlayerEvent::MediaFailed
                | MediaPlayerEvent::PlaybackStateChanged(_)
        ) {
            handler_sink.forward(event);
        }
    }));
    (
        sink,
        PlayerEventQueue {
            receiver,
            _subscription: subscription,
        },
    )
}

/// Expands a container's children off the UI thread (`ExpandSubItemsAsync`).
///
/// The app calls this on its blocking pool and hands the result to
/// [`PlayQueueCoordinator::apply_expanded_sub_items`]; see the module docs for why it is not inline.
#[must_use]
pub fn expand_sub_items_for(
    playback_item: &dyn PlaybackItem,
    timeout: TimeSpan,
    cancellation_token: &CancellationToken,
) -> Vec<ExpandedMediaItem> {
    playback_item.expand_sub_items(timeout, cancellation_token)
}

/// The last session-started broadcast, so advancing between tracks of one container does not record it twice
/// (`_lastBroadcastSessionId`/`_lastBroadcastEntryId`/`_lastBroadcastOriginKind`).
#[derive(Debug, Default)]
struct LastBroadcast {
    session_id: Option<SessionId>,
    entry_id: Option<String>,
    origin_kind: Option<RecentItemKind>,
}

/// Owns the global play queue for the duration of the app session (`PlayQueueCoordinator`).
///
/// `M` is the canonical media handle (`MediaViewModel` in P5-B3); the slot type is [`Slot<M>`].
pub struct PlayQueueCoordinator<M: QueueMedia> {
    context: PlayQueueContext<Slot<M>>,
    player: Option<Arc<dyn MediaPlayer>>,
    player_events: Option<PlayerEventQueue>,
    player_ready_pending: bool,

    queue_service: QueueService<M>,
    playback_control: PlaybackControlService,
    playback_settings: Rc<RefCell<PlaybackSettingsContext>>,
    transport: Arc<dyn MediaTransportControls>,
    media_factory: Arc<dyn QueueMediaFactory<M>>,
    buffer: PlayQueueBufferManager<Slot<M>>,
    messages: Option<MessageSender>,

    session: QueueSession<Slot<M>>,
    deferred: Option<DeferredPlay<M>>,
    defer_collection_changed: bool,
    last_broadcast: LastBroadcast,
    last_state: Option<QueuePlaybackState<M>>,
}

impl<M: QueueMedia> fmt::Debug for PlayQueueCoordinator<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PlayQueueCoordinator")
            .field("items", &self.context.items().len())
            .field("current_index", &self.context.current_index())
            .field("shuffle_mode", &self.context.shuffle_mode())
            .field("repeat_mode", &self.context.repeat_mode())
            .field("has_player", &self.player.is_some())
            .field("deferred", &self.deferred.is_some())
            .finish_non_exhaustive()
    }
}

/// Everything [`PlayQueueCoordinator::new`] needs, so the call site stays readable.
pub struct PlayQueueCoordinatorConfig<M: QueueMedia> {
    /// The queue context this coordinator is the single writer of.
    pub context: PlayQueueContext<Slot<M>>,
    /// The context the player is published into (`PlayerContext`).
    pub player_context: Rc<RefCell<PlayerContext<dyn MediaPlayer>>>,
    /// Session builders, shuffle and neighboring navigation.
    pub queue_service: QueueService<M>,
    /// The persisted repeat mode.
    pub playback_settings: Rc<RefCell<PlaybackSettingsContext>>,
    /// OS media-transport controls (MPRIS2 in P8-B1, a fake in tests).
    pub transport: Arc<dyn MediaTransportControls>,
    /// Creates the media handle for expanded playlist entries (`MediaViewModelFactory`).
    pub media_factory: Arc<dyn QueueMediaFactory<M>>,
    /// The sliding playback-item window (`PlayQueueBufferManager`).
    pub buffer: PlayQueueBufferManager<Slot<M>>,
    /// The bus, when messages should be sent (`None` in isolated tests).
    pub messages: Option<MessageSender>,
}

impl<M: QueueMedia> PlayQueueCoordinator<M> {
    /// Creates the coordinator (`new PlayQueueCoordinator(...)`).
    ///
    /// The context starts empty and takes its repeat mode from the persisted setting, exactly as upstream's
    /// constructor does.
    pub fn new(config: PlayQueueCoordinatorConfig<M>) -> Self {
        let PlayQueueCoordinatorConfig {
            mut context,
            player_context,
            queue_service,
            playback_settings,
            transport,
            media_factory,
            buffer,
            messages,
        } = config;

        let repeat_mode = playback_settings.borrow_mut().repeat_mode();
        context.set_repeat_mode(repeat_mode);

        let mut session = QueueSession::new(Vec::new(), None);
        session.set_session_id(SessionId::EMPTY);

        let player = player_context.borrow().media_player().cloned();
        let mut coordinator = Self {
            context,
            player: None,
            player_events: None,
            player_ready_pending: false,
            queue_service,
            playback_control: PlaybackControlService::new(),
            playback_settings,
            transport,
            media_factory,
            buffer,
            messages,
            session,
            deferred: None,
            defer_collection_changed: false,
            last_broadcast: LastBroadcast::default(),
            last_state: None,
        };
        if player.is_some() {
            coordinator.on_player_changed(player);
        }
        coordinator
    }

    // -----------------------------------------------------------------------
    // Accessors
    // -----------------------------------------------------------------------

    /// The queue state this coordinator writes (`PlayQueueContext`).
    #[must_use]
    pub const fn context(&self) -> &PlayQueueContext<Slot<M>> {
        &self.context
    }

    /// The internal session model (`_queueSession`).
    #[must_use]
    pub const fn session(&self) -> &QueueSession<Slot<M>> {
        &self.session
    }

    /// The current player, once one exists.
    #[must_use]
    pub fn player(&self) -> Option<&Arc<dyn MediaPlayer>> {
        self.player.as_ref()
    }

    /// The playback-item buffer (`PlayQueueBufferManager`).
    #[must_use]
    pub const fn buffer(&self) -> &PlayQueueBufferManager<Slot<M>> {
        &self.buffer
    }

    // -----------------------------------------------------------------------
    // Player lifecycle
    // -----------------------------------------------------------------------

    /// Reacts to the player being created or replaced (`PropertyChangedMessage<IMediaPlayer?>`).
    ///
    /// The event bridge of the previous player is dropped first, so its queued events can no longer be applied.
    /// Deferred play requests are *not* replayed here: [`Self::drain`] does that, which is upstream's
    /// `TryEnqueue(ProcessMediaPlayerReadyAsync)` — a safe point after every other subscriber has seen the change.
    pub fn on_player_changed(&mut self, player: Option<Arc<dyn MediaPlayer>>) {
        if self.player.is_some() {
            self.player_events = None;
            self.buffer.clear();
        }
        self.player = player;
        self.player_ready_pending = self.player.is_some();
        if let Some(player) = &self.player {
            let (_sink, queue) = subscribe_player_events(player);
            // The sink stays alive inside the handler the player holds; the queue is what we drain.
            self.player_events = Some(queue);
        }
    }

    /// Applies queued player events and any deferred work, in arrival order (`ProcessMediaPlayerReadyAsync`).
    ///
    /// The app calls this once per UI frame (or from its event loop); tests call it after emitting player events.
    /// Returns how many items of work were applied.
    pub fn drain(&mut self) -> usize {
        let mut applied = 0;

        if self.player_ready_pending {
            self.player_ready_pending = false;
            self.process_media_player_ready();
            applied += 1;
        }

        while let Some(event) = self.next_player_event() {
            self.apply_player_event(event);
            applied += 1;
        }

        applied
    }

    /// Takes the next queued player notice, if one is waiting.
    fn next_player_event(&self) -> Option<PlayerEventNotice> {
        self.player_events
            .as_ref()
            .and_then(|queue| queue.receiver.try_recv().ok())
    }

    fn process_media_player_ready(&mut self) {
        if self.player.is_none() {
            return;
        }

        if let Some(deferred) = self.deferred.take() {
            match deferred {
                DeferredPlay::Media { media, existing } => self.play_media(media, existing),
                DeferredPlay::Item { item, allow_expand } => self.play_item(item, allow_expand),
                DeferredPlay::CurrentItem => {
                    if let Some(current) = self.context.current_item().cloned() {
                        self.set_current_item(Some(current), true);
                    }
                }
            }
        }

        let needs_item = self
            .player
            .as_ref()
            .is_some_and(|player| player.playback_item().is_none());
        if needs_item && let Some(current) = self.context.current_item().cloned() {
            self.set_current_item(Some(current), false);
        }
    }

    fn apply_player_event(&mut self, event: PlayerEventNotice) {
        match event {
            MediaPlayerEvent::MediaFailed => self.on_media_failed(),
            MediaPlayerEvent::PlaybackStateChanged(state) => self.on_playback_state_changed(state),
            MediaPlayerEvent::MediaEnded => self.on_end_reached(),
            _ => {}
        }
    }

    fn on_media_failed(&mut self) {
        self.context.set_is_playing(false);
        if let Some(current) = self.context.current_item() {
            current.set_is_playing(false);
        }
        self.broadcast_playback_state();
    }

    fn on_playback_state_changed(&mut self, state: MediaPlaybackState) {
        // A stale "playing" notice from a cleared queue must not resurrect `IsPlaying`: the flag describes the
        // current item, so it is only true while one exists.
        let is_playing = state == MediaPlaybackState::Playing && self.context.current_item().is_some();
        self.context.set_is_playing(is_playing);
        if let Some(current) = self.context.current_item() {
            current.set_is_playing(is_playing);
        }
        self.broadcast_playback_state();
    }

    /// Advances when the current item ends (`OnEndReached`).
    ///
    /// This already runs on the UI thread (see the module docs), so it calls the player directly — upstream's
    /// `Task.Run` exists only to escape libvlc's callback thread.
    fn on_end_reached(&mut self) {
        let repeat_mode = self.context.repeat_mode();
        if let Some(result) = self
            .playback_control
            .handle_media_ended(&self.session, repeat_mode)
        {
            self.apply_navigation_result(result);
        } else if repeat_mode == MediaPlaybackAutoRepeatMode::Track
            && let Some(player) = &self.player
        {
            player.set_position(TimeSpan::ZERO);
        }
    }

    // -----------------------------------------------------------------------
    // Message handlers
    // -----------------------------------------------------------------------

    /// Handles `PlayMediaMessage`: play one media item, clearing the queue unless `existing` (`Receive`).
    pub fn receive_play_media(&mut self, media: Arc<M>, existing: bool) {
        self.play_media(media, existing);
    }

    fn play_media(&mut self, media: Arc<M>, existing: bool) {
        if self.player.is_none() {
            self.deferred = Some(DeferredPlay::Media { media, existing });
            return;
        }

        if existing
            && let Some(item) = self
                .context
                .items()
                .iter()
                .find(|slot| Arc::ptr_eq(slot.media(), &media))
                .cloned()
        {
            self.play_item(item, true);
            return;
        }

        self.clear_queue();
        let session = self.queue_service.parse_media(&media);
        self.apply_queue_snapshot(session, true);
    }

    /// Handles `SetQueueMessage`: replace the queue with `session` (`Receive`).
    ///
    /// The session is adopted as given — upstream does not clone it, and neither does the port; the caller must not
    /// keep mutating it.
    pub fn receive_set_queue(&mut self, session: QueueSession<Slot<M>>, should_play: bool) {
        let has_current = session.current_item().is_some();
        let should_play = should_play && has_current;
        let has_player = self.player.is_some();

        self.apply_queue_snapshot(session, should_play && has_player);

        if should_play && !has_player {
            self.deferred = Some(DeferredPlay::CurrentItem);
        }
    }

    /// Handles `ClearQueueMessage` (`Receive`).
    pub fn receive_clear_queue(&mut self) {
        self.clear();
    }

    /// Handles `UpdateMediaOptionsMessage`: store the options and evict stale buffered items (`Receive`).
    ///
    /// The media handle is shared by every slot that plays it, so the options are replaced in place and every
    /// pre-buffered playback item for it is dropped — except the current slot's, which is playing with the old
    /// options and would otherwise be torn down mid-playback.
    pub fn receive_update_media_options(&mut self, media: Arc<M>, options: &str) {
        // `MediaViewModel.SetOptions`: keep only `:option` tokens and do nothing when the list is unchanged.
        let parsed: Vec<String> = options
            .split_whitespace()
            .filter(|option| option.starts_with(':') && option.len() > 1)
            .map(str::to_owned)
            .collect();
        if media.options() == parsed {
            return;
        }
        media.set_options(parsed);
        let current = self.context.current_item().cloned();
        self.buffer.clean_playback_items(&media, current.as_ref());
    }

    /// Answers `QueueRequestMessage` with a snapshot copy (`Receive`).
    #[must_use]
    pub fn queue_snapshot(&self) -> QueueSession<Slot<M>> {
        QueueSession::copy_of(&self.session)
    }

    /// Answers `QueuePlaybackStateRequestMessage` (`Receive`).
    #[must_use]
    pub fn playback_state(&self) -> QueuePlaybackState<M> {
        QueuePlaybackState::new(
            self.context.active_session_id(),
            self.context.active_origin().cloned(),
            self.context.current_item().map(|slot| Arc::clone(slot.media())),
            self.context.is_playing(),
        )
    }

    // -----------------------------------------------------------------------
    // Context property changes
    // -----------------------------------------------------------------------

    /// Writes `ShuffleMode` and applies it (`OnContextPropertyChanged` → `HandleShuffleModeChanged`).
    pub fn set_shuffle_mode(&mut self, value: bool) {
        if self.context.set_shuffle_mode(value) {
            self.handle_shuffle_mode_changed();
        }
    }

    /// Writes `RepeatMode` and applies it (`OnContextPropertyChanged` → `HandleRepeatModeChanged`).
    pub fn set_repeat_mode(&mut self, value: MediaPlaybackAutoRepeatMode) {
        if self.context.set_repeat_mode(value) {
            self.handle_repeat_mode_changed();
        }
    }

    /// Applies the shuffle mode currently on the context (`HandleShuffleModeChanged`).
    ///
    /// Public because a view model may write [`PlayQueueContext::set_shuffle_mode`] directly and then call this;
    /// [`Self::set_shuffle_mode`] does both.
    pub fn handle_shuffle_mode_changed(&mut self) {
        let value = self.context.shuffle_mode();
        if self.session.shuffle_mode() == value {
            return;
        }

        let playlist = if value {
            self.queue_service
                .shuffle(&self.session, Some(self.context.current_index()))
        } else if self.session.can_restore_from_shuffle() {
            self.queue_service
                .restore_from_shuffle(&self.session)
                .unwrap_or_else(|| self.session_without_shuffle())
        } else {
            self.session_without_shuffle()
        };

        self.apply_queue_snapshot(playlist, false);
    }

    fn session_without_shuffle(&self) -> QueueSession<Slot<M>> {
        let mut copy = QueueSession::copy_of(&self.session);
        copy.set_shuffle_mode(false);
        copy.set_shuffle_backup(None);
        copy
    }

    /// Applies the repeat mode currently on the context (`HandleRepeatModeChanged`).
    pub fn handle_repeat_mode_changed(&mut self) {
        let value = self.context.repeat_mode();
        self.broadcast(RepeatModeChangedMessage::new(value));
        self.transport.set_auto_repeat_mode(value);
        self.playback_settings.borrow_mut().set_repeat_mode(value);
        self.raise_can_navigate_changed();
    }

    // -----------------------------------------------------------------------
    // Navigation
    // -----------------------------------------------------------------------

    /// Whether "next" is available (`CanNext`).
    #[must_use]
    pub fn can_next(&self) -> bool {
        self.playback_control
            .can_next(&self.session, self.context.repeat_mode())
    }

    /// Whether "previous" is available (`CanPrevious`).
    #[must_use]
    pub fn can_previous(&self) -> bool {
        self.playback_control.can_previous(&self.session)
    }

    /// Advances to the next item, crossing into the neighboring folder for a single file (`NextAsync`).
    pub fn next(&mut self) {
        let current_file = self.current_file();
        let result = self.playback_control.get_next_async(
            &self.session,
            self.context.repeat_mode(),
            current_file.as_ref(),
            &self.queue_service,
        );
        if let Some(result) = result {
            self.apply_navigation_result(result);
        }
    }

    /// Goes back, restarting the current item when it is past five seconds (`PreviousAsync`).
    pub fn previous(&mut self) {
        let Some(player) = self.player.clone() else {
            return;
        };

        if player.playback_state() == MediaPlaybackState::Playing
            && player.position() > TimeSpan::from_millis(5_000)
        {
            player.set_position(TimeSpan::ZERO);
            return;
        }

        let current_file = self.current_file();
        let result = self.playback_control.get_previous_async(
            &self.session,
            self.context.repeat_mode(),
            current_file.as_ref(),
            &self.queue_service,
        );
        match result {
            Some(result) => self.apply_navigation_result(result),
            None => player.set_position(TimeSpan::ZERO),
        }
    }

    fn current_file(&self) -> Option<MediaFile> {
        let slot = self.context.current_item()?;
        let source = slot.media().source();
        let file = source.as_file()?;
        self.queue_service.files().resolve_file(file)
    }

    fn apply_navigation_result(&mut self, result: PlaybackNavigationResult<Slot<M>>) {
        match result.updated_queue() {
            Some(queue) => {
                let queue = QueueSession::copy_of(queue);
                self.apply_queue_snapshot(queue, true);
            }
            None => {
                let next = Arc::clone(result.next_item());
                self.play_item(next, true);
            }
        }
    }

    /// Clears the queue and stops playback (`Clear`).
    pub fn clear(&mut self) {
        self.deferred = None;
        self.clear_queue();
        self.set_current_item(None, false);
    }

    // -----------------------------------------------------------------------
    // Queue mutation
    // -----------------------------------------------------------------------

    /// Plays `item`, expanding it first when its source is expandable (`PlayAsync`).
    pub fn play_item(&mut self, item: Arc<Slot<M>>, allow_expand: bool) {
        if self.player.is_none() {
            self.deferred = Some(DeferredPlay::Item { item, allow_expand });
            return;
        }

        if allow_expand && item.media().source().as_expandable().is_some() {
            let source = Arc::clone(item.media().source());
            self.expand_and_play(item, source);
            return;
        }

        self.set_current_item(Some(item), true);
    }

    /// Inserts `items` at `insert_index`, or appends when it is negative or past the end (`Enqueue`).
    pub fn enqueue(&mut self, items: Vec<Arc<Slot<M>>>, insert_index: Option<i32>) {
        let mut index = insert_index.unwrap_or(-1);
        for item in items {
            let position = usize::try_from(index)
                .ok()
                .filter(|index| *index < self.context.items().len());
            let position = match position {
                Some(position) => {
                    index += 1;
                    position
                }
                None => self.context.items().len(),
            };
            self.context.items_mut().insert(position, Arc::clone(&item));
            self.on_collection_changed(CollectionChange::Insert {
                index: position,
                items: vec![item],
            });
        }
    }

    /// Removes `item`, stopping playback first when it is current (`Remove`).
    pub fn remove(&mut self, item: &Arc<Slot<M>>) {
        if self
            .context
            .current_item()
            .is_some_and(|current| Arc::ptr_eq(current, item))
        {
            self.set_current_item(None, false);
        }

        self.buffer.clean_playback_item(item);

        if let Some(index) = self.context.items().index_of_by(item, same_slot) {
            self.context.items_mut().remove_by(item, same_slot);
            self.on_collection_changed(CollectionChange::Remove {
                index,
                items: vec![Arc::clone(item)],
            });
        }
    }

    /// Inserts `media` right after the current item (`InsertNext`).
    pub fn insert_next(&mut self, media: Arc<M>) {
        let position = usize::try_from(self.context.current_index() + 1).unwrap_or(0);
        let item = Arc::new(QueueItemViewModel::new(media, None));
        self.context.items_mut().insert(position, Arc::clone(&item));
        self.on_collection_changed(CollectionChange::Insert {
            index: position,
            items: vec![item],
        });
    }

    /// Re-loads the current item from scratch (`ResetCurrentItem`).
    pub fn reset_current_item(&mut self) {
        let item = self.context.current_item().cloned();
        self.set_current_item(None, false);
        if let Some(item) = &item {
            self.buffer.clean_playback_item(item);
        }
        self.set_current_item(item, false);
    }

    // -----------------------------------------------------------------------
    // Current item
    // -----------------------------------------------------------------------

    /// Sets the current slot and applies every side effect (`SetCurrentItem`).
    ///
    /// Order matters and matches the source: the player's playback item is assigned first, then the observable
    /// context, then playback starts, then the current-item pipeline runs — so a listener that reacts to
    /// `CurrentItem` already sees the loaded item and the right index.
    fn set_current_item(&mut self, value: Option<Arc<Slot<M>>>, should_play: bool) {
        let player = self.player.clone();

        if let Some(player) = &player {
            let item = value.as_ref().and_then(|slot| {
                self.buffer
                    .get_or_create_playback_item(Some(player.as_ref()), slot)
            });
            player.set_playback_item(item);
        }

        if let Some(previous) = self.context.current_item().cloned()
            && !value.as_ref().is_some_and(|next| Arc::ptr_eq(&previous, next))
        {
            previous.set_is_media_active(false);
            previous.set_is_playing(false);
        }

        match &value {
            Some(slot) => {
                slot.set_is_media_active(true);
                let index = self
                    .context
                    .items()
                    .index_of_by(slot, same_slot)
                    .and_then(|index| i32::try_from(index).ok())
                    .unwrap_or(-1);
                self.context.set_current_index(index);
                self.session.set_current_index(index);
            }
            None => {
                self.context.set_current_index(-1);
                self.session.set_current_index(-1);
                if self.context.items().is_empty() {
                    self.context.set_active_session_id(SessionId::EMPTY);
                }
            }
        }

        let origin = value.as_ref().and_then(|slot| slot.origin().cloned());
        self.context.set_active_origin(origin);

        let is_playing = player
            .as_ref()
            .is_some_and(|player| player.playback_state() == MediaPlaybackState::Playing)
            && value.is_some();
        self.context.set_is_playing(is_playing);
        if let Some(slot) = &value {
            slot.set_is_playing(is_playing);
        }

        self.context.set_current_item(value.clone());
        self.broadcast_playback_state();

        if should_play
            && value.is_some()
            && let Some(player) = &self.player
        {
            player.play();
        }

        self.process_current_item_changed(value);
    }

    /// The pipeline that runs after the current item changes (`ProcessCurrentItemChangedAsync`).
    fn process_current_item_changed(&mut self, value: Option<Arc<Slot<M>>>) {
        let query = self.session.neighboring_files_query().cloned();
        self.broadcast(QueueCurrentItemChangedMessage::with_query(value.clone(), query));
        self.raise_can_navigate_changed();

        let Some(value) = value else {
            self.transport.close_playback();
            return;
        };

        if self
            .context
            .current_item()
            .is_none_or(|current| !Arc::ptr_eq(current, &value))
        {
            return;
        }
        self.broadcast_session_started(&value, None);

        self.buffer
            .update_buffer(self.player.as_deref(), &self.session, self.context.repeat_mode());

        let display = crate::queue::transport::TransportDisplay::new(
            value.media().location(),
            value.media().source().name(),
            "",
        );
        self.transport.update_display(Some(&display));
    }

    // -----------------------------------------------------------------------
    // Queue snapshot
    // -----------------------------------------------------------------------

    /// Replaces the observable queue and current item with `playlist` (`ApplyQueueSnapshot`).
    ///
    /// Small queues are diffed in place so the view keeps its selection; large ones are replaced with a single
    /// reset, because a per-item diff of thousands of rows costs more than a rebuild.
    fn apply_queue_snapshot(&mut self, playlist: QueueSession<Slot<M>>, should_play: bool) {
        self.defer_collection_changed = true;
        self.session = playlist;

        let empty = self.session.is_empty();
        let session_id = self.session.session_id();
        self.context
            .set_active_session_id(if empty { SessionId::EMPTY } else { session_id });
        let shuffle = self.session.shuffle_mode();
        self.context.set_shuffle_mode(shuffle);

        let items = self.session.items().to_vec();
        if self.context.items().len() < 200 && items.len() < 200 {
            self.context.items_mut().sync_items_by(&items, same_slot);
        } else {
            self.context.replace_items(items.iter().cloned());
        }

        let current = self.session.current_item().cloned();
        let unchanged = match (self.context.current_item(), &current) {
            (Some(previous), Some(next)) => Arc::ptr_eq(previous, next),
            (None, None) => true,
            _ => false,
        };

        self.set_current_item(current.clone(), should_play);
        self.defer_collection_changed = false;

        if unchanged {
            if let Some(active) = &current {
                self.broadcast_session_started(active, None);
            }
            self.raise_can_navigate_changed();
        }
    }

    fn clear_queue(&mut self) {
        self.buffer.clear();

        self.defer_collection_changed = true;
        self.context.items_mut().clear();
        let mut empty = QueueSession::new(Vec::new(), None);
        empty.set_session_id(SessionId::EMPTY);
        self.session = empty;
        self.context.set_active_session_id(SessionId::EMPTY);
        self.context.set_active_origin(None);
        self.context.set_is_playing(false);
        self.last_broadcast = LastBroadcast::default();
        self.context.set_shuffle_mode(false);
        self.broadcast_playback_state();
        self.raise_can_navigate_changed();
        self.defer_collection_changed = false;
    }

    /// Rebuilds the session after an item-list mutation (`OnCollectionChanged`).
    fn on_collection_changed(&mut self, change: CollectionChange<Arc<Slot<M>>>) {
        if self.defer_collection_changed {
            return;
        }

        if self.context.items().is_empty() {
            self.context.set_current_index(-1);
            let mut empty = QueueSession::new(Vec::new(), None);
            empty.set_session_id(SessionId::EMPTY);
            self.session = empty;
            self.context.set_active_session_id(SessionId::EMPTY);
            self.context.set_active_origin(None);
            self.last_broadcast = LastBroadcast::default();
            self.raise_can_navigate_changed();
            self.broadcast_playback_state();
            return;
        }

        let index = self
            .context
            .current_item()
            .and_then(|current| self.context.items().index_of_by(current, same_slot))
            .and_then(|index| i32::try_from(index).ok())
            .unwrap_or(-1);
        self.context.set_current_index(index);

        // A manual queue edit detaches from single-file neighboring navigation, so removing down to one item does
        // not leave "next" enabled through a stale folder query.
        let items = self.context.items().to_vec();
        let mut session = QueueSession::with_current_index(index, items, Some(&self.session));
        session.set_neighboring_files_query(None);
        self.session = session;

        if self.session.session_id().is_empty() || self.context.active_session_id().is_empty() {
            if self.session.session_id().is_empty() {
                self.session.set_session_id(SessionId::new());
            }
            let session_id = self.session.session_id();
            self.context.set_active_session_id(session_id);
            let origin = self
                .context
                .current_item()
                .and_then(|slot| slot.origin().cloned());
            self.context.set_active_origin(origin);
            self.broadcast_playback_state();
        }

        self.raise_can_navigate_changed();
        self.queue_service
            .update_shuffle_backup(&mut self.session, &change);
    }

    // -----------------------------------------------------------------------
    // Expansion
    // -----------------------------------------------------------------------

    /// Replaces an expandable placeholder with its children and plays the first one (`ExpandAndPlayAsync`).
    fn expand_and_play(&mut self, placeholder: Arc<Slot<M>>, source: Arc<dyn MediaSource>) {
        let Some(expandable) = source.as_expandable() else {
            self.play_item(placeholder, false);
            return;
        };

        let expanded = expandable.expand(&CancellationToken::new()).unwrap_or_default();
        if expanded.is_empty() {
            tracing::info!(
                location = %placeholder.media().location(),
                "expandable media source yielded no items; playing it directly"
            );
            self.play_item(placeholder, false);
            return;
        }

        let origin = self.expanded_origin(&placeholder, expanded.len());
        let replacements = self.items_for_expanded(&expanded, origin);

        let should_auto_play = self
            .context
            .current_item()
            .is_none_or(|current| Arc::ptr_eq(current, &placeholder));

        if self.replace_item_in_queue(&placeholder, &replacements) {
            if should_auto_play && let Some(first) = replacements.first().cloned() {
                self.play_item(first, true);
            }
        } else {
            tracing::info!(
                location = %placeholder.media().location(),
                "placeholder left the queue while expanding; aborting playback"
            );
        }
    }

    /// Applies children discovered by [`expand_sub_items_for`] (`CheckSubItemsAsync`'s deferred half).
    ///
    /// `replaced_entry_id` is the recent entry this upgrade supersedes; upstream computes it from the last
    /// broadcast so the single-media entry is replaced instead of duplicated.
    pub fn apply_expanded_sub_items(&mut self, item: &Arc<Slot<M>>, sub_items: Vec<ExpandedMediaItem>) {
        if sub_items.is_empty() {
            return;
        }
        if self
            .context
            .current_item()
            .is_none_or(|current| !Arc::ptr_eq(current, item))
        {
            return;
        }

        let origin = self.expanded_origin(item, sub_items.len());
        let replacements = self.items_for_expanded(&sub_items, origin.clone());

        if !self.replace_item_in_queue(item, &replacements) {
            return;
        }

        let upgraded_from_single = origin
            .as_ref()
            .is_some_and(|origin| !origin.track_items_individually())
            && item.origin().is_none();
        if upgraded_from_single && let Some(first) = replacements.first().cloned() {
            let session_id = self.session.session_id();
            let replaced_entry_id = if self.last_broadcast.session_id == Some(session_id)
                && self.last_broadcast.origin_kind == Some(RecentItemKind::SingleMedia)
            {
                self.last_broadcast.entry_id.clone()
            } else {
                None
            };
            self.broadcast_session_started(&first, replaced_entry_id);
        }

        if let Some(first) = replacements.first().cloned() {
            self.set_current_item(Some(first), true);
        }
    }

    fn expanded_origin(&self, item: &Arc<Slot<M>>, count: usize) -> Option<QueueOrigin> {
        item.origin().cloned().or_else(|| {
            (count > 1).then(|| {
                QueueOrigin::media_collection(
                    item.media().source().name(),
                    Some(item.media().location()),
                    None,
                )
            })
        })
    }

    fn items_for_expanded(
        &self,
        items: &[ExpandedMediaItem],
        origin: Option<QueueOrigin>,
    ) -> Vec<Arc<Slot<M>>> {
        items
            .iter()
            .map(|item| {
                let media = self.media_factory.create_expanded(item);
                Arc::new(QueueItemViewModel::new(media, origin.clone()))
            })
            .collect()
    }

    /// Replaces `target` with `replacements` in place (`ReplaceItemInQueue`).
    fn replace_item_in_queue(&mut self, target: &Arc<Slot<M>>, replacements: &[Arc<Slot<M>>]) -> bool {
        let Some(index) = self.context.items().index_of_by(target, same_slot) else {
            return false;
        };

        self.defer_collection_changed = true;
        self.context.items_mut().remove_at(index);
        for (offset, replacement) in replacements.iter().enumerate() {
            self.context
                .items_mut()
                .insert(index + offset, Arc::clone(replacement));
        }

        if let Some(backup) = self.session.shuffle_backup_mut() {
            if let Some(backup_index) = backup.index_of(target) {
                backup.original_items_mut().remove(backup_index);
                for (offset, replacement) in replacements.iter().enumerate() {
                    backup
                        .original_items_mut()
                        .insert(backup_index + offset, Arc::clone(replacement));
                }
            } else {
                self.session.set_shuffle_backup(None);
            }
        }

        let current_index = self
            .context
            .current_item()
            .and_then(|current| self.context.items().index_of_by(current, same_slot))
            .and_then(|index| i32::try_from(index).ok())
            .unwrap_or(-1);
        self.context.set_current_index(current_index);

        let items = self.context.items().to_vec();
        let session = QueueSession::with_current_index(current_index, items, Some(&self.session));
        self.session = session;
        self.defer_collection_changed = false;

        self.raise_can_navigate_changed();
        true
    }

    // -----------------------------------------------------------------------
    // Broadcasting
    // -----------------------------------------------------------------------

    fn broadcast<Msg: 'static>(&self, message: Msg) {
        if let Some(messages) = &self.messages {
            let _ = messages.broadcast(message);
        }
    }

    fn raise_can_navigate_changed(&mut self) {
        let next = self.can_next();
        let previous = self.can_previous();
        self.transport.set_is_next_enabled(next);
        self.transport.set_is_previous_enabled(previous);
        self.broadcast(QueueCanNavigateChangedMessage);
    }

    fn broadcast_playback_state(&mut self) {
        let state = self.playback_state();
        let changed = match &self.last_state {
            Some(previous) => {
                previous.session_id != state.session_id
                    || previous.origin != state.origin
                    || previous.is_playing != state.is_playing
                    || match (&previous.current_item, &state.current_item) {
                        (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
                        (None, None) => false,
                        _ => true,
                    }
            }
            None => true,
        };
        if changed {
            self.last_state = Some(QueuePlaybackState::new(
                state.session_id,
                state.origin.clone(),
                state.current_item.clone(),
                state.is_playing,
            ));
            self.broadcast(QueuePlaybackStateChangedMessage::new(state));
        }
    }

    /// Records that `item`'s session started, skipping repeats within one container (`BroadcastSessionStarted`).
    fn broadcast_session_started(&mut self, item: &Arc<Slot<M>>, replaced_entry_id: Option<String>) {
        let effective_origin = match item.origin() {
            Some(origin) if !origin.track_items_individually() => origin.clone(),
            _ => QueueOrigin::single_media(item.media().location(), item.media().source().name(), ""),
        };
        let entry_id = effective_origin.entry_id();

        if replaced_entry_id.is_none()
            && self.last_broadcast.session_id == Some(self.session.session_id())
            && self.last_broadcast.entry_id.as_deref() == Some(entry_id.as_str())
        {
            return;
        }

        self.last_broadcast = LastBroadcast {
            session_id: Some(self.session.session_id()),
            entry_id: Some(entry_id),
            origin_kind: Some(effective_origin.kind),
        };

        let media = if effective_origin.kind == RecentItemKind::SingleMedia {
            Some(Arc::clone(item.media()))
        } else {
            None
        };
        self.broadcast(QueueSessionStartedMessage::new(
            effective_origin,
            media,
            replaced_entry_id,
        ));
    }

    // -----------------------------------------------------------------------
    // Bus wiring
    // -----------------------------------------------------------------------

    /// Wires the coordinator's message handlers onto `bus` (`Messenger.Register<…>`).
    ///
    /// The returned [`CoordinatorSubscriptions`] unregisters them on drop, which is what the app's teardown needs.
    /// `PlayerContext`'s `PropertyChangedMessage` is included, so the composition root only has to call this.
    #[must_use]
    pub fn subscribe(this: &Rc<RefCell<Self>>, bus: &Rc<MessageBus>) -> CoordinatorSubscriptions {
        let mut subscriptions = Vec::new();

        let coordinator = Rc::clone(this);
        subscriptions.push(
            bus.subscribe(move |message: &mut crate::messages::PlayMediaMessage<M>| {
                coordinator
                    .borrow_mut()
                    .receive_play_media(Arc::clone(&message.value), message.existing);
            }),
        );

        let coordinator = Rc::clone(this);
        subscriptions.push(
            bus.subscribe(move |message: &mut crate::messages::SetQueueMessage<Slot<M>>| {
                let session = std::mem::replace(&mut message.value, QueueSession::new(Vec::new(), None));
                coordinator
                    .borrow_mut()
                    .receive_set_queue(session, message.should_play);
            }),
        );

        let coordinator = Rc::clone(this);
        subscriptions.push(
            bus.subscribe(move |_message: &mut crate::messages::ClearQueueMessage| {
                coordinator.borrow_mut().receive_clear_queue();
            }),
        );

        let coordinator = Rc::clone(this);
        subscriptions.push(bus.subscribe(
            move |message: &mut crate::messages::UpdateMediaOptionsMessage<M>| {
                coordinator
                    .borrow_mut()
                    .receive_update_media_options(Arc::clone(&message.media), &message.options);
            },
        ));

        let coordinator = Rc::clone(this);
        subscriptions.push(bus.subscribe(
            move |message: &mut crate::messages::QueueRequestMessage<Slot<M>>| {
                let snapshot = coordinator.borrow().queue_snapshot();
                crate::messaging::RequestMessage::set_response(message, snapshot);
            },
        ));

        let coordinator = Rc::clone(this);
        subscriptions.push(bus.subscribe(
            move |message: &mut crate::messages::QueuePlaybackStateRequestMessage<M>| {
                let state = coordinator.borrow().playback_state();
                crate::messaging::RequestMessage::set_response(message, state);
            },
        ));

        let coordinator = Rc::clone(this);
        subscriptions.push(bus.subscribe(
            move |message: &mut crate::messaging::PropertyChangedMessage<Option<Arc<dyn MediaPlayer>>>| {
                coordinator.borrow_mut().on_player_changed(message.new.clone());
            },
        ));

        CoordinatorSubscriptions { subscriptions }
    }
}

/// Keeps the coordinator's bus subscriptions alive; dropping it unregisters them.
#[derive(Debug)]
pub struct CoordinatorSubscriptions {
    subscriptions: Vec<Subscription>,
}

impl CoordinatorSubscriptions {
    /// How many message types are wired.
    #[must_use]
    pub fn len(&self) -> usize {
        self.subscriptions.len()
    }

    /// Whether nothing is wired.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.subscriptions.is_empty()
    }

    /// Unregisters every handler now instead of at drop.
    pub fn unsubscribe(self) {
        for subscription in self.subscriptions {
            subscription.unsubscribe();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::enums::{MediaPlaybackType, RecentItemKind};
    use crate::helpers::CancellationToken;
    use crate::media_source::{
        ExpandableMediaSource, ExpandedMediaItem, MediaSource, MediaSourceError, UriMediaSource,
    };
    use crate::messages::{
        ClearQueueMessage, PlayMediaMessage, QueuePlaybackStateRequestMessage, QueueRequestMessage,
        SetQueueMessage, UpdateMediaOptionsMessage,
    };
    use crate::messaging::MessageBus;
    use crate::models::{MediaFolder, NeighboringFilesQuery, StorageItem};
    use crate::playback::PlayerService;
    use crate::queue::transport::TransportDisplay;
    use crate::queue::{DefaultQueueRandom, QueueSettings, StaticQueueSettings};
    use crate::services::{FileServiceError, FilesService, PickerLocationId, QueryOptions, SnapshotSource};
    use crate::state::{GeneralSettingsContext, PlayQueueContext, PlaybackSettingsContext, PlayerContext};
    use crate::testing::{MemorySettingsStorage, TestMedia, TestMediaPlayer, TestPlayerService};

    // -----------------------------------------------------------------------
    // Doubles
    // -----------------------------------------------------------------------

    #[derive(Default)]
    struct MediaFactory {
        created: Mutex<Vec<Arc<TestMedia>>>,
    }

    impl QueueMediaFactory<TestMedia> for MediaFactory {
        fn create(&self, source: Arc<dyn MediaSource>) -> Arc<TestMedia> {
            let media = Arc::new(TestMedia::new(source));
            self.created.lock().unwrap().push(Arc::clone(&media));
            media
        }

        fn create_expanded(&self, item: &ExpandedMediaItem) -> Arc<TestMedia> {
            self.create(Arc::clone(&item.source))
        }

        fn get_or_create_file(&self, file: &MediaFile) -> Result<Arc<TestMedia>, MediaSourceError> {
            use crate::media_source::MediaSourceFactory as _;
            let reader: Arc<dyn crate::media_source::PlaylistReader> =
                Arc::new(crate::testing::MemoryPlaylistReader::new());
            let factory = crate::media_source::DefaultMediaSourceFactory::new(reader);
            let source = factory.create(file.path())?;
            Ok(self.create(source))
        }

        fn get_or_create_uri(&self, uri: &str) -> Result<Arc<TestMedia>, MediaSourceError> {
            use crate::media_source::MediaSourceFactory as _;
            let reader: Arc<dyn crate::media_source::PlaylistReader> =
                Arc::new(crate::testing::MemoryPlaylistReader::new());
            let factory = crate::media_source::DefaultMediaSourceFactory::new(reader);
            let source = factory.create_uri(uri)?;
            Ok(self.create(source))
        }
    }

    #[derive(Debug)]
    struct Query {
        files: Vec<MediaFile>,
    }

    impl NeighboringFilesQuery for Query {
        fn index_of(&self, file: &MediaFile) -> Option<usize> {
            self.files.iter().position(|candidate| candidate == file)
        }

        fn len(&self) -> usize {
            self.files.len()
        }

        fn files_in_range(&self, start: usize, end: usize) -> Vec<MediaFile> {
            self.files
                .iter()
                .skip(start)
                .take(end.saturating_sub(start))
                .cloned()
                .collect()
        }
    }

    #[derive(Default)]
    struct Files {
        folder_items: Mutex<Vec<String>>,
        neighbors: Mutex<Vec<String>>,
        recent_calls: Mutex<Vec<String>>,
        next: Mutex<Option<String>>,
        previous: Mutex<Option<String>>,
    }

    impl Files {
        fn with_folder(items: &[&str]) -> Self {
            let files = Self::default();
            files
                .folder_items
                .lock()
                .unwrap()
                .extend(items.iter().map(|s| (*s).to_string()));
            files
        }

        fn with_neighbors(items: &[&str]) -> Self {
            let files = Self::default();
            files
                .neighbors
                .lock()
                .unwrap()
                .extend(items.iter().map(|s| (*s).to_string()));
            files
        }
    }

    impl FilesService for Files {
        fn get_neighboring_files_query(
            &self,
            _file: &MediaFile,
            _options: Option<&QueryOptions>,
        ) -> Option<Arc<dyn NeighboringFilesQuery>> {
            let files = self.neighbors.lock().unwrap().clone();
            if files.is_empty() {
                return None;
            }
            Some(Arc::new(Query {
                files: files.into_iter().map(MediaFile::new).collect(),
            }))
        }

        fn get_next_file(
            &self,
            _current: &MediaFile,
            _query: &dyn NeighboringFilesQuery,
        ) -> Option<MediaFile> {
            self.next.lock().unwrap().clone().map(MediaFile::new)
        }

        fn get_previous_file(
            &self,
            _current: &MediaFile,
            _query: &dyn NeighboringFilesQuery,
        ) -> Option<MediaFile> {
            self.previous.lock().unwrap().clone().map(MediaFile::new)
        }

        fn get_supported_items(&self, _folder: &MediaFolder) -> Result<Vec<StorageItem>, FileServiceError> {
            Ok(self
                .folder_items
                .lock()
                .unwrap()
                .iter()
                .map(|path| StorageItem::File(MediaFile::new(path)))
                .collect())
        }

        fn pick_file(&self, _formats: &[&str]) -> Result<Option<MediaFile>, FileServiceError> {
            Ok(None)
        }

        fn pick_multiple_files(&self, _formats: &[&str]) -> Result<Option<Vec<MediaFile>>, FileServiceError> {
            Ok(None)
        }

        fn pick_save_file(
            &self,
            _suggested_file_name: &str,
            _file_types: &[(String, Vec<String>)],
            _start_location: PickerLocationId,
        ) -> Result<Option<MediaFile>, FileServiceError> {
            Ok(None)
        }

        fn pick_folder(&self) -> Result<Option<MediaFolder>, FileServiceError> {
            Ok(None)
        }

        fn open_file_location(&self, _path: &str) -> Result<(), FileServiceError> {
            Ok(())
        }

        fn open_folder(&self, _folder: &MediaFolder) -> Result<(), FileServiceError> {
            Ok(())
        }

        fn open_with(&self, _file: &MediaFile) -> Result<(), FileServiceError> {
            Ok(())
        }

        fn add_to_recent(&self, item: &StorageItem) -> Option<String> {
            let path = match item {
                StorageItem::File(file) => file.path().to_string(),
                StorageItem::Folder(folder) => folder.path().to_string(),
            };
            self.recent_calls.lock().unwrap().push(path.clone());
            Some(path)
        }

        fn get_frame_capture_folder(&self, _token: &str) -> Result<MediaFolder, FileServiceError> {
            Ok(MediaFolder::new("/tmp/captures"))
        }

        fn set_frame_capture_folder(
            &self,
            folder: &MediaFolder,
            _previous_token: Option<&str>,
        ) -> Result<String, FileServiceError> {
            Ok(folder.path().to_string())
        }

        fn save_snapshot(
            &self,
            _player: &dyn SnapshotSource,
            _frame_capture_folder_token: &str,
            _cancellation_token: &CancellationToken,
        ) -> Result<MediaFile, FileServiceError> {
            Err(FileServiceError::Unsupported("snapshot".to_string()))
        }

        fn try_get_file_from_path(&self, path: &str) -> Option<MediaFile> {
            (!path.is_empty()).then(|| MediaFile::new(path))
        }

        fn try_get_folder_from_path(&self, path: &str) -> Option<MediaFolder> {
            (!path.is_empty()).then(|| MediaFolder::new(path))
        }

        fn try_get_file_from_token(&self, token: Option<&str>) -> Option<MediaFile> {
            token.map(MediaFile::new)
        }

        fn try_get_folder_from_token(&self, token: Option<&str>) -> Option<MediaFolder> {
            token.map(MediaFolder::new)
        }
    }

    #[derive(Default)]
    struct RecordingTransport {
        next: AtomicBool,
        previous: AtomicBool,
        repeat: AtomicU8,
        displays: Mutex<Vec<Option<TransportDisplay>>>,
        closed: AtomicBool,
    }

    impl MediaTransportControls for RecordingTransport {
        fn set_is_next_enabled(&self, enabled: bool) {
            self.next.store(enabled, Ordering::Release);
        }

        fn set_is_previous_enabled(&self, enabled: bool) {
            self.previous.store(enabled, Ordering::Release);
        }

        fn set_auto_repeat_mode(&self, mode: MediaPlaybackAutoRepeatMode) {
            self.repeat.store(mode.as_i32() as u8, Ordering::Release);
        }

        fn update_display(&self, display: Option<&TransportDisplay>) {
            self.displays.lock().unwrap().push(display.cloned());
        }

        fn update_playback_position(&self, _p: i64, _s: i64, _e: i64) {}

        fn update_playback_status(&self, _state: MediaPlaybackState) {}

        fn close_playback(&self) {
            self.closed.store(true, Ordering::Release);
        }
    }

    #[derive(Debug)]
    struct Expandable {
        location: String,
        children: Vec<String>,
    }

    impl std::fmt::Display for Expandable {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str(&self.location)
        }
    }

    impl MediaSource for Expandable {
        fn location(&self) -> &str {
            &self.location
        }

        fn name(&self) -> &str {
            "list.m3u"
        }

        fn media_type(&self) -> MediaPlaybackType {
            MediaPlaybackType::Playlist
        }

        fn as_expandable(&self) -> Option<&dyn ExpandableMediaSource> {
            Some(self)
        }
    }

    impl ExpandableMediaSource for Expandable {
        fn expand(
            &self,
            _cancellation_token: &CancellationToken,
        ) -> Result<Vec<ExpandedMediaItem>, MediaSourceError> {
            Ok(self
                .children
                .iter()
                .map(|url| ExpandedMediaItem {
                    source: Arc::new(UriMediaSource::new(url.clone()).expect("uri")),
                    title: None,
                    duration: None,
                })
                .collect())
        }
    }

    // -----------------------------------------------------------------------
    // Harness
    // -----------------------------------------------------------------------

    type Queue = PlayQueueCoordinator<TestMedia>;

    struct Harness {
        factory: Arc<MediaFactory>,
        files: Arc<Files>,
        settings: Rc<RefCell<PlaybackSettingsContext>>,
        player_context: Rc<RefCell<PlayerContext<dyn MediaPlayer>>>,
        transport: Arc<RecordingTransport>,
        bus: Rc<MessageBus>,
        queue_service: QueueService<TestMedia>,
        coordinator: Rc<RefCell<Queue>>,
        subscriptions: Option<CoordinatorSubscriptions>,
        player: Option<Arc<TestMediaPlayer>>,
        bus_events: Rc<RefCell<Vec<String>>>,
        listeners: Vec<crate::messaging::Subscription>,
    }

    impl Harness {
        fn new(files: Files) -> Self {
            let storage = MemorySettingsStorage::new();
            let bus = Rc::new(MessageBus::new());
            let factory = Arc::new(MediaFactory::default());
            let files = Arc::new(files);
            let mut general = GeneralSettingsContext::new(storage.clone(), Some(Rc::clone(&bus)));
            general.set_show_recent(true);
            let settings = Rc::new(RefCell::new(PlaybackSettingsContext::new(
                storage,
                Some(Rc::clone(&bus)),
            )));
            let queue_service = QueueService::new(
                Arc::clone(&factory) as Arc<dyn QueueMediaFactory<TestMedia>>,
                Arc::clone(&files) as Arc<dyn FilesService>,
                Some(Arc::new(StaticQueueSettings { show_recent: true }) as Arc<dyn QueueSettings>),
            );
            let player_context: Rc<RefCell<PlayerContext<dyn MediaPlayer>>> =
                Rc::new(RefCell::new(PlayerContext::new(Some(Rc::clone(&bus)))));
            let transport = Arc::new(RecordingTransport::default());
            let buffer = PlayQueueBufferManager::new(
                Rc::new(TestPlayerService::creating_test_items()) as Rc<dyn PlayerService>,
                Some(bus.sender()),
            );
            let coordinator = Rc::new(RefCell::new(Queue::new(PlayQueueCoordinatorConfig {
                context: PlayQueueContext::new(),
                player_context: Rc::clone(&player_context),
                queue_service: queue_service.clone(),
                playback_settings: Rc::clone(&settings),
                transport: Arc::clone(&transport) as Arc<dyn MediaTransportControls>,
                media_factory: Arc::clone(&factory) as Arc<dyn QueueMediaFactory<TestMedia>>,
                buffer,
                messages: Some(bus.sender()),
            })));
            let subscriptions = Some(Queue::subscribe(&coordinator, &bus));

            let bus_events = Rc::new(RefCell::new(Vec::new()));
            let mut listeners = Vec::new();
            let log = Rc::clone(&bus_events);
            listeners.push(
                bus.subscribe(move |message: &mut QueueSessionStartedMessage<TestMedia>| {
                    log.borrow_mut()
                        .push(format!("started:{}", message.origin.entry_id()));
                }),
            );
            let log = Rc::clone(&bus_events);
            listeners.push(bus.subscribe(
                move |_message: &mut crate::messages::QueueCanNavigateChangedMessage| {
                    log.borrow_mut().push("can-navigate".to_string());
                },
            ));
            let log = Rc::clone(&bus_events);
            listeners.push(bus.subscribe(
                move |message: &mut crate::messages::QueuePlaybackStateChangedMessage<TestMedia>| {
                    log.borrow_mut()
                        .push(format!("state:{}", message.state.is_playing));
                },
            ));

            Self {
                factory,
                files,
                settings,
                player_context,
                transport,
                bus,
                queue_service,
                coordinator,
                subscriptions,
                player: None,
                bus_events,
                listeners,
            }
        }

        fn coordinator(&self) -> std::cell::Ref<'_, Queue> {
            self.coordinator.borrow()
        }

        fn coordinator_mut(&self) -> std::cell::RefMut<'_, Queue> {
            self.coordinator.borrow_mut()
        }

        fn attach_player(&mut self) -> Arc<TestMediaPlayer> {
            let player = Arc::new(TestMediaPlayer::new());
            self.player = Some(Arc::clone(&player));
            let erased: Arc<dyn MediaPlayer> = player.clone();
            self.player_context.borrow_mut().set_media_player(Some(erased));
            self.coordinator.borrow_mut().drain();
            player
        }

        fn drain(&mut self) -> usize {
            self.coordinator.borrow_mut().drain()
        }

        fn media(&self, url: &str) -> Arc<TestMedia> {
            self.factory
                .create(Arc::new(UriMediaSource::new(url.to_string()).expect("uri")))
        }

        fn slot(&self, url: &str, origin: Option<QueueOrigin>) -> Arc<Slot<TestMedia>> {
            Arc::new(QueueItemViewModel::new(self.media(url), origin))
        }

        fn set_queue(&self, session: QueueSession<Slot<TestMedia>>, should_play: bool) {
            self.bus.broadcast(SetQueueMessage::new(session, should_play));
        }

        fn play_media(&self, media: Arc<TestMedia>, existing: bool) {
            self.bus.broadcast(PlayMediaMessage::new(media, existing));
        }

        fn current(&self) -> Option<Arc<Slot<TestMedia>>> {
            self.coordinator.borrow().context().current_item().cloned()
        }

        fn items(&self) -> Vec<Arc<Slot<TestMedia>>> {
            self.coordinator.borrow().context().items().as_slice().to_vec()
        }

        fn origins(&self) -> Vec<Option<QueueOrigin>> {
            self.items().iter().map(|slot| slot.origin().cloned()).collect()
        }

        fn locations(&self) -> Vec<String> {
            self.items()
                .iter()
                .map(|slot| slot.media().location().to_string())
                .collect()
        }

        fn events(&self) -> Vec<String> {
            self.bus_events.borrow().clone()
        }
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            if let Some(subscriptions) = self.subscriptions.take() {
                subscriptions.unsubscribe();
            }
            for listener in self.listeners.drain(..) {
                listener.unsubscribe();
            }
        }
    }

    // -----------------------------------------------------------------------
    // QueueService: parsing, shuffle, neighbors
    // -----------------------------------------------------------------------

    fn queue_service(files: Files) -> QueueService<TestMedia> {
        let factory = Arc::new(MediaFactory::default());
        QueueService::new(
            factory as Arc<dyn QueueMediaFactory<TestMedia>>,
            Arc::new(files) as Arc<dyn FilesService>,
            Some(Arc::new(StaticQueueSettings { show_recent: true }) as Arc<dyn QueueSettings>),
        )
    }

    fn media(factory: &Arc<MediaFactory>, url: &str) -> Arc<TestMedia> {
        factory.create(Arc::new(UriMediaSource::new(url.to_string()).expect("uri")))
    }

    #[test]
    fn parse_media_expands_a_playlist_into_its_children() {
        let service = queue_service(Files::default());
        let factory = Arc::new(MediaFactory::default());
        let source: Arc<dyn MediaSource> = Arc::new(Expandable {
            location: "/music/list.m3u".to_string(),
            children: vec![
                "https://example.com/1.mp3".to_string(),
                "https://example.com/2.mp3".to_string(),
            ],
        });
        let media = factory.create(source);

        let session = service.parse_media(&media);
        assert_eq!(session.items().len(), 2);
        assert_eq!(session.current_index(), 0);
        assert_eq!(
            session.current_item().expect("current").media().location(),
            "https://example.com/1.mp3"
        );
        assert_eq!(
            session
                .current_item()
                .and_then(|slot| slot.origin())
                .map(|o| o.kind),
            Some(RecentItemKind::MediaCollection),
            "a multi-item expansion is a container origin"
        );
    }

    #[test]
    fn parse_media_with_no_children_falls_back_to_a_single_item() {
        let service = queue_service(Files::default());
        let factory = Arc::new(MediaFactory::default());
        let source: Arc<dyn MediaSource> = Arc::new(Expandable {
            location: "/music/empty.m3u".to_string(),
            children: Vec::new(),
        });
        let media = factory.create(source);

        let session = service.parse_media(&media);
        assert_eq!(session.items().len(), 1);
        assert_eq!(session.current_index(), 0);
        assert!(Arc::ptr_eq(
            session.current_item().expect("current").media(),
            &media
        ));
    }

    #[test]
    fn parse_uri_creates_a_single_item_queue() {
        let service = queue_service(Files::default());
        let session = service
            .parse_uri("https://example.com/stream.mp3")
            .expect("session");
        assert_eq!(session.items().len(), 1);
        assert_eq!(session.current_index(), 0);
        assert_eq!(
            session.current_item().expect("current").media().location(),
            "https://example.com/stream.mp3"
        );
    }

    #[test]
    fn shuffle_keeps_the_current_item_first_and_restores_the_original_order() {
        let service = queue_service(Files::default());
        let factory = Arc::new(MediaFactory::default());
        let a = media(&factory, "https://example.com/a.mp3");
        let b = media(&factory, "https://example.com/b.mp3");
        let c = media(&factory, "https://example.com/c.mp3");
        let items = vec![
            Arc::new(QueueItemViewModel::new(Arc::clone(&a), None)),
            Arc::new(QueueItemViewModel::new(Arc::clone(&b), None)),
            Arc::new(QueueItemViewModel::new(Arc::clone(&c), None)),
        ];
        let session = QueueSession::with_current_index(0, items, None);

        let shuffled = service.shuffle_with_rng(&session, Some(0), &mut DefaultQueueRandom::seeded(0x5eed));
        assert!(shuffled.shuffle_mode());
        assert!(shuffled.can_restore_from_shuffle());
        assert_eq!(shuffled.current_index(), 0);
        assert!(Arc::ptr_eq(shuffled.current_item().expect("current").media(), &a));
        assert_eq!(
            shuffled.items().len(),
            3,
            "shuffle is a permutation, never a loss"
        );

        let restored = service.restore_from_shuffle(&shuffled).expect("restorable");
        assert!(!restored.shuffle_mode());
        assert!(!restored.can_restore_from_shuffle());
        let order: Vec<&Arc<TestMedia>> = restored.items().iter().map(|slot| slot.media()).collect();
        assert!(Arc::ptr_eq(order[0], &a));
        assert!(Arc::ptr_eq(order[1], &b));
        assert!(Arc::ptr_eq(order[2], &c));
    }

    #[test]
    fn shuffle_never_loses_or_duplicates_a_slot() {
        let service = queue_service(Files::default());
        let factory = Arc::new(MediaFactory::default());
        let items: Vec<Arc<Slot<TestMedia>>> = (0..25)
            .map(|index| {
                Arc::new(QueueItemViewModel::new(
                    media(&factory, &format!("https://example.com/{index}.mp3")),
                    None,
                ))
            })
            .collect();
        let session = QueueSession::with_current_index(7, items.clone(), None);

        for seed in [1_u64, 2, 3, 0xdead_beef] {
            let shuffled = service.shuffle_with_rng(&session, Some(7), &mut DefaultQueueRandom::seeded(seed));
            assert_eq!(shuffled.items().len(), items.len());
            for original in &items {
                let count = shuffled
                    .items()
                    .iter()
                    .filter(|candidate| Arc::ptr_eq(candidate, original))
                    .count();
                assert_eq!(count, 1, "every slot appears exactly once");
            }
        }
    }

    #[test]
    fn removing_while_shuffled_drops_the_slot_on_restore() {
        let service = queue_service(Files::default());
        let factory = Arc::new(MediaFactory::default());
        let items: Vec<Arc<Slot<TestMedia>>> = (0..3)
            .map(|index| {
                Arc::new(QueueItemViewModel::new(
                    media(&factory, &format!("https://example.com/{index}.mp3")),
                    None,
                ))
            })
            .collect();
        let session = QueueSession::with_current_index(0, items.clone(), None);
        let mut shuffled = service.shuffle_with_rng(&session, Some(0), &mut DefaultQueueRandom::seeded(9));

        let removed = Arc::clone(&items[1]);
        service.update_shuffle_backup(
            &mut shuffled,
            &CollectionChange::Remove {
                index: 1,
                items: vec![Arc::clone(&removed)],
            },
        );

        let restored = service.restore_from_shuffle(&shuffled).expect("restorable");
        assert_eq!(restored.items().len(), 2);
        assert!(!restored.items().iter().any(|slot| Arc::ptr_eq(slot, &removed)));
    }

    #[test]
    fn replacing_while_shuffled_swaps_the_slot_in_the_backup() {
        let service = queue_service(Files::default());
        let factory = Arc::new(MediaFactory::default());
        let items: Vec<Arc<Slot<TestMedia>>> = (0..2)
            .map(|index| {
                Arc::new(QueueItemViewModel::new(
                    media(&factory, &format!("https://example.com/{index}.mp3")),
                    None,
                ))
            })
            .collect();
        let session = QueueSession::with_current_index(0, items.clone(), None);
        let mut shuffled = service.shuffle_with_rng(&session, None, &mut DefaultQueueRandom::seeded(3));

        let replacement = Arc::new(QueueItemViewModel::new(
            media(&factory, "https://example.com/replaced.mp3"),
            None,
        ));
        service.update_shuffle_backup(
            &mut shuffled,
            &CollectionChange::Replace {
                index: 0,
                old: Arc::clone(&items[0]),
                new: Arc::clone(&replacement),
            },
        );

        let restored = service.restore_from_shuffle(&shuffled).expect("restorable");
        assert!(
            restored
                .items()
                .iter()
                .any(|slot| Arc::ptr_eq(slot, &replacement))
        );
        assert!(!restored.items().iter().any(|slot| Arc::ptr_eq(slot, &items[0])));
    }

    #[test]
    fn reset_while_shuffled_clears_the_backup() {
        let service = queue_service(Files::default());
        let factory = Arc::new(MediaFactory::default());
        let items: Vec<Arc<Slot<TestMedia>>> = (0..2)
            .map(|index| {
                Arc::new(QueueItemViewModel::new(
                    media(&factory, &format!("https://example.com/{index}.mp3")),
                    None,
                ))
            })
            .collect();
        let session = QueueSession::with_current_index(0, items, None);
        let mut shuffled = service.shuffle_with_rng(&session, None, &mut DefaultQueueRandom::seeded(4));
        service.update_shuffle_backup(&mut shuffled, &CollectionChange::Reset);
        assert!(!shuffled.can_restore_from_shuffle());
    }

    #[test]
    fn buffer_indices_are_the_five_around_the_current_item() {
        let service = queue_service(Files::default());
        let indices = service.get_media_buffer_indices(3, 10, MediaPlaybackAutoRepeatMode::None, 5);
        assert_eq!(indices, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn a_single_file_queue_carries_its_neighboring_query() {
        let files = Files::with_neighbors(&["/music/a.mp3", "/music/b.mp3"]);
        let service = queue_service(files);
        let session = service
            .try_create_queue(
                &[StorageItem::File(MediaFile::new("/music/a.mp3"))],
                None,
                &CancellationToken::new(),
            )
            .expect("queue");
        assert_eq!(session.items().len(), 1);
        assert!(session.neighboring_files_query().is_some());
        assert!(
            session.current_item().and_then(|slot| slot.origin()).is_none(),
            "a single file is tracked individually"
        );
    }

    #[test]
    fn a_folder_queue_gets_a_container_origin_and_walks_every_file() {
        let files = Files::with_folder(&["/music/a.mp3", "/music/b.mp3"]);
        let service = queue_service(files);
        let session = service
            .try_create_queue(
                &[StorageItem::Folder(MediaFolder::new("/music"))],
                None,
                &CancellationToken::new(),
            )
            .expect("queue");
        assert_eq!(session.items().len(), 2);
        let origin = session
            .current_item()
            .and_then(|slot| slot.origin())
            .expect("origin");
        assert_eq!(origin.kind, RecentItemKind::MediaCollection);
        assert_eq!(origin.source_id, "/music");
    }

    #[test]
    fn add_neighboring_files_keeps_the_current_slot_identity() {
        let files = Files::with_neighbors(&["/music/a.mp3", "/music/b.mp3"]);
        let service = queue_service(files);
        let session = service
            .try_create_queue(
                &[StorageItem::File(MediaFile::new("/music/a.mp3"))],
                None,
                &CancellationToken::new(),
            )
            .expect("queue");
        let current = session.current_item().cloned().expect("current");

        let expanded = service.add_neighboring_files(session, &CancellationToken::new());
        assert_eq!(expanded.items().len(), 2);
        let kept = expanded
            .items()
            .iter()
            .find(|slot| slot.media().location() == "/music/a.mp3")
            .expect("current file is present");
        assert!(
            Arc::ptr_eq(kept, &current),
            "the playing slot survives the rebuild"
        );
        assert_eq!(expanded.current_index(), 0);
    }

    #[test]
    fn is_playlist_origin_path_separates_folders_playlists_and_uris() {
        assert!(QueueService::<TestMedia>::is_playlist_origin_path(
            "/music/list.m3u"
        ));
        assert!(QueueService::<TestMedia>::is_playlist_origin_path(
            "https://example.com/stream"
        ));
        assert!(!QueueService::<TestMedia>::is_playlist_origin_path("/music"));
        assert!(!QueueService::<TestMedia>::is_playlist_origin_path(""));
    }

    // -----------------------------------------------------------------------
    // Coordinator: message handling
    // -----------------------------------------------------------------------

    #[test]
    fn a_play_request_without_a_player_is_replayed_when_one_arrives() {
        let mut harness = Harness::new(Files::default());
        let media = harness.media("https://example.com/song.mp3");
        harness.play_media(Arc::clone(&media), false);
        assert!(harness.coordinator().player().is_none());
        assert!(harness.items().is_empty());

        let player = harness.attach_player();
        assert_eq!(harness.items().len(), 1);
        assert_eq!(
            harness.current().expect("current").media().location(),
            media.location()
        );
        assert!(
            player.playback_item().is_some(),
            "the playback item is loaded before play"
        );
        assert_eq!(player.playback_state(), MediaPlaybackState::Playing);
    }

    #[test]
    fn play_existing_reuses_the_queue_slot_instead_of_clearing() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let first = harness.slot("https://example.com/a.mp3", None);
        let second = harness.slot("https://example.com/b.mp3", None);
        let session =
            QueueSession::with_current_index(0, vec![Arc::clone(&first), Arc::clone(&second)], None);
        harness.set_queue(session, true);

        let media = Arc::clone(second.media());
        harness.play_media(media, true);

        assert_eq!(harness.items().len(), 2, "the queue is not cleared");
        let current = harness.current().expect("current");
        assert!(Arc::ptr_eq(&current, &second));
    }

    #[test]
    fn set_queue_without_a_player_plays_the_current_item_once_it_exists() {
        let mut harness = Harness::new(Files::default());
        let slot = harness.slot("https://example.com/a.mp3", None);
        let session = QueueSession::with_current_index(0, vec![slot], None);
        harness.set_queue(session, true);
        assert_eq!(harness.items().len(), 1);
        assert!(harness.current().is_some());

        let player = harness.attach_player();
        assert_eq!(player.playback_state(), MediaPlaybackState::Playing);
    }

    #[test]
    fn set_queue_without_should_play_does_not_start_playback() {
        let mut harness = Harness::new(Files::default());
        let slot = harness.slot("https://example.com/a.mp3", None);
        harness.set_queue(QueueSession::with_current_index(0, vec![slot], None), false);
        let player = harness.attach_player();
        assert_eq!(player.playback_state(), MediaPlaybackState::None);
    }

    #[test]
    fn clearing_the_queue_resets_the_session_and_stops_playback() {
        let mut harness = Harness::new(Files::default());
        let player = harness.attach_player();
        let slot = harness.slot("https://example.com/a.mp3", None);
        harness.set_queue(QueueSession::with_current_index(0, vec![slot], None), true);
        assert_eq!(player.playback_state(), MediaPlaybackState::Playing);

        harness.bus.broadcast(ClearQueueMessage);
        harness.drain();

        assert!(harness.items().is_empty());
        assert!(harness.current().is_none());
        let coordinator = harness.coordinator();
        assert!(coordinator.session().is_empty());
        assert!(coordinator.context().active_session_id().is_empty());
        assert!(!coordinator.context().is_playing());
    }

    #[test]
    fn queue_and_state_requests_are_answered() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let slot = harness.slot("https://example.com/a.mp3", None);
        harness.set_queue(QueueSession::with_current_index(0, vec![slot], None), true);

        let snapshot = harness
            .bus
            .send_request(QueueRequestMessage::<Slot<TestMedia>>::new())
            .expect("answered");
        assert_eq!(snapshot.items().len(), 1);

        let state = harness
            .bus
            .send_request(QueuePlaybackStateRequestMessage::<TestMedia>::new())
            .expect("answered");
        assert!(state.current_item.is_some());
        assert!(!state.session_id.is_empty());
    }

    // -----------------------------------------------------------------------
    // Coordinator: current item, origins, navigation
    // -----------------------------------------------------------------------

    #[test]
    fn per_item_container_origins_survive_shuffle_enqueue_and_remove() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let album = QueueOrigin::album("album-a", "Album A", "Artist A");
        let a = harness.slot("https://example.com/1.mp3", Some(album.clone()));
        let b = harness.slot("https://example.com/2.mp3", Some(album.clone()));
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );
        assert_eq!(harness.origins(), vec![Some(album.clone()), Some(album.clone())]);

        let extra = harness.slot("https://example.com/3.mp3", Some(album.clone()));
        harness.coordinator_mut().enqueue(vec![Arc::clone(&extra)], None);
        assert_eq!(harness.origins().last(), Some(&Some(album.clone())));

        harness.coordinator_mut().remove(&b);
        assert_eq!(harness.items().len(), 2);
        assert!(harness.items().iter().all(|slot| slot.origin() == Some(&album)));
    }

    #[test]
    fn a_container_origin_is_broadcast_once_per_session_and_per_track_individually() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let album = QueueOrigin::album("album-a", "Album A", "Artist A");
        let a = harness.slot("https://example.com/1.mp3", Some(album.clone()));
        let b = harness.slot("https://example.com/2.mp3", Some(album.clone()));
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );
        let started: Vec<String> = harness
            .events()
            .into_iter()
            .filter(|event| event.starts_with("started:"))
            .collect();
        assert_eq!(
            started,
            vec![format!("started:{}", album.entry_id())],
            "one broadcast for the container, not one per track"
        );

        harness.coordinator_mut().next();
        harness.drain();
        let started: Vec<String> = harness
            .events()
            .into_iter()
            .filter(|event| event.starts_with("started:"))
            .collect();
        assert_eq!(
            started.len(),
            1,
            "advancing inside the same container does not record it again"
        );
    }

    #[test]
    fn individual_origins_are_dropped_by_the_slot() {
        let harness = Harness::new(Files::default());
        let single = QueueOrigin::single_media("https://example.com/a.mp3", "A", "");
        let slot = harness.slot("https://example.com/a.mp3", Some(single));
        assert!(slot.origin().is_none());
    }

    #[test]
    fn can_next_and_can_previous_follow_the_session_and_repeat_mode() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        let b = harness.slot("https://example.com/2.mp3", None);
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );
        assert!(harness.coordinator().can_next());
        assert!(harness.coordinator().can_previous());

        harness.coordinator_mut().next();
        harness.drain();
        assert!(!harness.coordinator().can_next(), "at the end, without repeat");
        assert!(harness.coordinator().can_previous());

        harness
            .coordinator_mut()
            .set_repeat_mode(MediaPlaybackAutoRepeatMode::List);
        assert!(harness.coordinator().can_next());
        assert!(harness.transport.next.load(Ordering::Acquire));
    }

    #[test]
    fn previous_restarts_the_item_when_past_five_seconds() {
        let mut harness = Harness::new(Files::default());
        let player = harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        let b = harness.slot("https://example.com/2.mp3", None);
        harness.set_queue(
            QueueSession::with_current_index(1, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );
        player.set_position_and_notify(TimeSpan::from_millis(6_000));

        harness.coordinator_mut().previous();
        harness.drain();

        assert_eq!(player.position(), TimeSpan::ZERO);
        let current = harness.current().expect("current");
        assert!(Arc::ptr_eq(&current, &b), "the item is restarted, not changed");
    }

    #[test]
    fn media_ended_advances_and_list_repeat_wraps() {
        let mut harness = Harness::new(Files::default());
        let player = harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        let b = harness.slot("https://example.com/2.mp3", None);
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );

        player.emit(MediaPlayerEvent::MediaEnded);
        harness.drain();
        let current = harness.current().expect("current");
        assert!(Arc::ptr_eq(&current, &b));

        player.emit(MediaPlayerEvent::MediaEnded);
        harness.drain();
        let current = harness.current().expect("current");
        assert!(
            Arc::ptr_eq(&current, &b),
            "no repeat at the end: playback stops where it is"
        );

        harness
            .coordinator_mut()
            .set_repeat_mode(MediaPlaybackAutoRepeatMode::List);
        player.emit(MediaPlayerEvent::MediaEnded);
        harness.drain();
        let current = harness.current().expect("current");
        assert!(Arc::ptr_eq(&current, &a), "list repeat wraps to the first item");
    }

    #[test]
    fn track_repeat_restarts_the_current_item_instead_of_advancing() {
        let mut harness = Harness::new(Files::default());
        let player = harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        let b = harness.slot("https://example.com/2.mp3", None);
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );
        harness
            .coordinator_mut()
            .set_repeat_mode(MediaPlaybackAutoRepeatMode::Track);
        player.set_position_and_notify(TimeSpan::from_millis(3_000));

        player.emit(MediaPlayerEvent::MediaEnded);
        harness.drain();

        let current = harness.current().expect("current");
        assert!(Arc::ptr_eq(&current, &a));
        assert_eq!(player.position(), TimeSpan::ZERO);
    }

    #[test]
    fn playback_state_and_failures_update_the_context() {
        let mut harness = Harness::new(Files::default());
        let player = harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        harness.set_queue(QueueSession::with_current_index(0, vec![a], None), true);

        player.set_state(MediaPlaybackState::Paused);
        harness.drain();
        assert!(!harness.coordinator().context().is_playing());

        player.set_state(MediaPlaybackState::Playing);
        harness.drain();
        assert!(harness.coordinator().context().is_playing());

        player.emit(MediaPlayerEvent::MediaFailed);
        harness.drain();
        assert!(!harness.coordinator().context().is_playing());
        let current = harness.current().expect("current");
        assert!(!current.is_playing());
    }

    #[test]
    fn shuffle_mode_permutes_and_restores_through_the_context() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let items: Vec<Arc<Slot<TestMedia>>> = (0..5)
            .map(|index| harness.slot(&format!("https://example.com/{index}.mp3"), None))
            .collect();
        let current = Arc::clone(&items[2]);
        harness.set_queue(QueueSession::with_current_index(2, items.clone(), None), true);

        harness.coordinator_mut().set_shuffle_mode(true);
        assert!(harness.coordinator().context().shuffle_mode());
        assert_eq!(harness.items().len(), 5);
        assert!(
            Arc::ptr_eq(&harness.current().expect("current"), &current),
            "shuffling keeps the active item at the front"
        );
        assert!(harness.coordinator().session().can_restore_from_shuffle());

        harness.coordinator_mut().set_shuffle_mode(false);
        assert!(!harness.coordinator().context().shuffle_mode());
        let order: Vec<String> = harness.locations();
        assert_eq!(
            order,
            (0..5)
                .map(|index| format!("https://example.com/{index}.mp3"))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn repeat_mode_changes_reach_settings_messages_and_the_transport() {
        let harness = Harness::new(Files::default());
        harness
            .coordinator_mut()
            .set_repeat_mode(MediaPlaybackAutoRepeatMode::List);
        assert_eq!(
            harness.transport.repeat.load(Ordering::Acquire),
            MediaPlaybackAutoRepeatMode::List.as_i32() as u8
        );
        assert_eq!(
            harness.settings.borrow_mut().repeat_mode(),
            MediaPlaybackAutoRepeatMode::List,
            "the choice is persisted"
        );
        assert!(
            harness.events().iter().any(|event| event == "can-navigate"),
            "navigation availability is re-announced"
        );
    }

    #[test]
    fn remove_stops_the_current_item_and_cleans_its_playback_item() {
        let mut harness = Harness::new(Files::default());
        let player = harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        let b = harness.slot("https://example.com/2.mp3", None);
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );
        assert!(player.playback_item().is_some());

        harness.coordinator_mut().remove(&a);
        harness.drain();

        assert_eq!(harness.items().len(), 1);
        assert!(harness.current().is_none());
        assert!(player.playback_item().is_none());
        assert!(harness.transport.closed.load(Ordering::Acquire));
    }

    #[test]
    fn removing_down_to_one_item_drops_the_neighboring_query() {
        let files = Files::with_neighbors(&["/music/a.mp3", "/music/b.mp3"]);
        let mut harness = Harness::new(files);
        harness.attach_player();
        let session = harness
            .queue_service
            .try_create_queue(
                &[StorageItem::File(MediaFile::new("/music/a.mp3"))],
                None,
                &CancellationToken::new(),
            )
            .expect("queue");
        let expanded = harness
            .queue_service
            .add_neighboring_files(session, &CancellationToken::new());
        assert_eq!(expanded.items().len(), 2);
        harness.set_queue(expanded, true);
        assert!(
            harness
                .coordinator()
                .session()
                .neighboring_files_query()
                .is_some()
        );

        let first = harness.items()[0].clone();
        harness.coordinator_mut().remove(&first);
        assert!(
            harness
                .coordinator()
                .session()
                .neighboring_files_query()
                .is_none(),
            "a manual edit detaches single-file navigation"
        );
        assert!(!harness.coordinator().can_next());
    }

    #[test]
    fn insert_next_places_the_item_after_the_current_one() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        let b = harness.slot("https://example.com/2.mp3", None);
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );

        let extra = harness.media("https://example.com/extra.mp3");
        harness.coordinator_mut().insert_next(extra);
        let locations = harness.locations();
        assert_eq!(
            locations,
            vec![
                "https://example.com/1.mp3".to_string(),
                "https://example.com/extra.mp3".to_string(),
                "https://example.com/2.mp3".to_string(),
            ]
        );
    }

    #[test]
    fn enqueue_at_an_index_inserts_in_order_and_appends_when_out_of_range() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        let b = harness.slot("https://example.com/2.mp3", None);
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );

        let x = harness.slot("https://example.com/x.mp3", None);
        let y = harness.slot("https://example.com/y.mp3", None);
        harness.coordinator_mut().enqueue(vec![x, y], Some(1));
        assert_eq!(
            harness.locations(),
            vec![
                "https://example.com/1.mp3".to_string(),
                "https://example.com/x.mp3".to_string(),
                "https://example.com/y.mp3".to_string(),
                "https://example.com/2.mp3".to_string(),
            ]
        );

        let z = harness.slot("https://example.com/z.mp3", None);
        harness.coordinator_mut().enqueue(vec![z], Some(99));
        assert_eq!(harness.locations().last().unwrap(), "https://example.com/z.mp3");
    }

    #[test]
    fn reset_current_item_reloads_the_playback_item() {
        let mut harness = Harness::new(Files::default());
        let player = harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        harness.set_queue(QueueSession::with_current_index(0, vec![a], None), true);
        let first = player.playback_item().expect("loaded");

        harness.coordinator_mut().reset_current_item();
        harness.drain();
        let second = player.playback_item().expect("reloaded");
        assert!(!Arc::ptr_eq(&first, &second), "the item is rebuilt, not reused");
    }

    #[test]
    fn update_media_options_parses_options_and_evicts_stale_buffered_items() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        let b = harness.slot("https://example.com/2.mp3", None);
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );

        let media = Arc::clone(b.media());
        harness.bus.broadcast(UpdateMediaOptionsMessage::new(
            Arc::clone(&media),
            "x :sub-track=1 :audio-filter=norm",
        ));
        assert_eq!(media.options(), vec![":sub-track=1", ":audio-filter=norm"]);

        // A second identical message is a no-op (upstream compares the parsed list first).
        harness.bus.broadcast(UpdateMediaOptionsMessage::new(
            Arc::clone(&media),
            ":sub-track=1 :audio-filter=norm",
        ));
        assert_eq!(media.options().len(), 2);
    }

    // -----------------------------------------------------------------------
    // Coordinator: expansion
    // -----------------------------------------------------------------------

    #[test]
    fn playing_an_expandable_placeholder_replaces_it_with_its_children() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let source: Arc<dyn MediaSource> = Arc::new(Expandable {
            location: "/music/list.m3u".to_string(),
            children: vec![
                "https://example.com/1.mp3".to_string(),
                "https://example.com/2.mp3".to_string(),
            ],
        });
        let placeholder = Arc::new(QueueItemViewModel::new(harness.factory.create(source), None));
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&placeholder)], None),
            true,
        );

        harness
            .coordinator_mut()
            .play_item(Arc::clone(&placeholder), true);
        harness.drain();

        let locations = harness.locations();
        assert_eq!(
            locations,
            vec![
                "https://example.com/1.mp3".to_string(),
                "https://example.com/2.mp3".to_string()
            ]
        );
        let current = harness.current().expect("current");
        assert_eq!(current.media().location(), "https://example.com/1.mp3");
        let origin = current.origin().cloned().expect("container origin");
        assert_eq!(origin.kind, RecentItemKind::MediaCollection);
        assert!(!origin.track_items_individually());
    }

    #[test]
    fn expanded_sub_items_upgrade_a_standalone_item_and_replace_its_recent_entry() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let slot = harness.slot("https://example.com/movie.mp4", None);
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&slot)], None),
            true,
        );

        let children = vec![
            ExpandedMediaItem {
                source: Arc::new(
                    UriMediaSource::new("https://example.com/ch1.mp4".to_string()).expect("uri"),
                ),
                title: None,
                duration: None,
            },
            ExpandedMediaItem {
                source: Arc::new(
                    UriMediaSource::new("https://example.com/ch2.mp4".to_string()).expect("uri"),
                ),
                title: None,
                duration: None,
            },
        ];
        harness
            .coordinator_mut()
            .apply_expanded_sub_items(&slot, children);
        harness.drain();

        assert_eq!(harness.items().len(), 2);
        let origin = harness
            .current()
            .expect("current")
            .origin()
            .cloned()
            .expect("upgraded to a container");
        assert_eq!(origin.kind, RecentItemKind::MediaCollection);

        let starts: Vec<String> = harness
            .events()
            .into_iter()
            .filter(|event| event.starts_with("started:"))
            .collect();
        assert_eq!(starts.len(), 2, "the standalone entry, then the container");
    }

    #[test]
    fn expanded_sub_items_are_ignored_when_the_item_is_no_longer_current() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let a = harness.slot("https://example.com/a.mp4", None);
        let b = harness.slot("https://example.com/b.mp4", None);
        harness.set_queue(
            QueueSession::with_current_index(1, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );

        let children = vec![ExpandedMediaItem {
            source: Arc::new(UriMediaSource::new("https://example.com/ch1.mp4".to_string()).expect("uri")),
            title: None,
            duration: None,
        }];
        harness.coordinator_mut().apply_expanded_sub_items(&a, children);
        assert_eq!(harness.items().len(), 2);
    }

    // -----------------------------------------------------------------------
    // Coordinator: transport controls
    // -----------------------------------------------------------------------

    #[test]
    fn transport_display_and_navigation_flags_follow_the_current_item() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        let b = harness.slot("https://example.com/2.mp3", None);
        harness.set_queue(
            QueueSession::with_current_index(0, vec![Arc::clone(&a), Arc::clone(&b)], None),
            true,
        );

        let displays = harness.transport.displays.lock().unwrap().clone();
        let last = displays
            .last()
            .expect("a display update")
            .as_ref()
            .expect("a value");
        assert_eq!(last.location, "https://example.com/1.mp3");
        assert!(harness.transport.next.load(Ordering::Acquire));
        assert!(harness.transport.previous.load(Ordering::Acquire));
    }

    #[test]
    fn closing_the_queue_closes_the_transport_session() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        harness.set_queue(QueueSession::with_current_index(0, vec![a], None), true);
        harness.coordinator_mut().clear();
        assert!(harness.transport.closed.load(Ordering::Acquire));
    }

    // -----------------------------------------------------------------------
    // Coordinator: long mutation loop
    // -----------------------------------------------------------------------

    #[test]
    fn a_thousand_queue_operations_keep_the_session_and_context_consistent() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();

        let base: Vec<Arc<Slot<TestMedia>>> = (0..10)
            .map(|index| harness.slot(&format!("https://example.com/base{index}.mp3"), None))
            .collect();
        harness.set_queue(QueueSession::with_current_index(0, base.clone(), None), true);

        for round in 0..100 {
            let extra = harness.slot(&format!("https://example.com/extra{round}.mp3"), None);
            harness
                .coordinator_mut()
                .enqueue(vec![Arc::clone(&extra)], Some(1));
            assert_eq!(
                harness.coordinator().context().items().len(),
                harness.coordinator().session().items().len()
            );

            harness.coordinator_mut().remove(&extra);
            assert_eq!(harness.items().len(), base.len());

            harness.coordinator_mut().next();
            harness.drain();
            let context = harness.coordinator();
            assert_eq!(
                context.context().current_index(),
                context.session().current_index()
            );
            assert!(
                context
                    .context()
                    .current_item()
                    .is_some_and(|slot| slot.is_media_active()),
                "the current slot is flagged active"
            );
        }

        assert_eq!(harness.items().len(), base.len());
        let active = harness
            .items()
            .iter()
            .filter(|slot| slot.is_media_active())
            .count();
        assert_eq!(active, 1, "exactly one slot is active after every mutation");
    }

    #[test]
    fn a_replaced_player_rebuilds_the_playback_item_and_drops_stale_events() {
        let mut harness = Harness::new(Files::default());
        let first = harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        harness.set_queue(QueueSession::with_current_index(0, vec![a], None), true);
        assert!(first.playback_item().is_some());

        let second = Arc::new(TestMediaPlayer::new());
        let erased: Arc<dyn MediaPlayer> = second.clone();
        harness.player_context.borrow_mut().set_media_player(Some(erased));
        harness.drain();

        assert!(second.playback_item().is_some(), "the new player is loaded");
        assert_eq!(second.playback_state(), MediaPlaybackState::None);

        // An event from the replaced player no longer reaches the coordinator.
        first.emit(MediaPlayerEvent::MediaEnded);
        assert_eq!(harness.drain(), 0);
    }

    #[test]
    fn a_coordinator_without_a_bus_still_tracks_state() {
        let mut harness = Harness::new(Files::default());
        harness.attach_player();
        let a = harness.slot("https://example.com/1.mp3", None);
        harness.set_queue(QueueSession::with_current_index(0, vec![a], None), true);
        assert_eq!(harness.coordinator().context().items().len(), 1);
        assert!(!harness.coordinator().queue_snapshot().is_empty());
        drop(harness.files.recent_calls.lock().unwrap());
    }
}
