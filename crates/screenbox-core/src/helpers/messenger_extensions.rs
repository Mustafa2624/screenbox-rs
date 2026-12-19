//! Queue and player helpers on the message bus (`MessengerExtensions`).
//!
//! Upstream writes these as extension methods on `IMessenger`; Rust has no extension methods on a foreign trait, so
//! they are free functions taking `&MessageBus`. Every helper sends the existing message types — no new protocol is
//! introduced — and works with the canonical
//! [`QueueItemViewModel<MediaViewModel>`](crate::view_models::QueueItemViewModel) slot.
//!
//! # The origin rules
//!
//! - [`send_queue_and_play`] toggles play/pause only when the media is already active *and* the active queue has the
//!   same origin as the requested one. A container origin matches by kind and source id; an individual origin (none
//!   or one whose `TrackItemsIndividually` is true) matches when the active queue is also individual. Anything else
//!   starts a new session, so clicking a song from an album while it plays in a folder queue restarts it in the album
//!   queue rather than pausing it.
//! - Shuffle, play-next and add-to-queue stamp the container origin on new slots and leave existing slots' origins
//!   untouched. Individually tracked origins are filtered out by the slot constructor.
//! - Play-next and add-to-queue clear the shuffle backup and the neighboring-files query: the queue is no longer a
//!   permutation of the original order and a rebuilt neighbor list would be stale.

use std::cell::RefCell;
use std::sync::Arc;

use crate::enums::PlaybackCommandKind;
use crate::helpers::{CancellationToken, humanizer};
use crate::messages::{
    ChangeTimeRequestMessage, OsdValue, PlayMediaMessage, PlayerOsdUpdateMessage,
    QueuePlaybackStateRequestMessage, QueueRequestMessage, SetQueueMessage, TogglePlayPauseMessage,
};
use crate::messaging::MessageBus;
use crate::models::{NeighboringFilesQuery, QueueOrigin, QueueSession, ShuffleBackup, StorageItem};
use crate::queue::{DefaultQueueRandom, QueueRandom, QueueService};
use crate::time::TimeSpan;
use crate::view_models::{MediaViewModel, QueueItemViewModel};

/// Shorthand for the canonical queue slot.
pub type MediaQueueItem = QueueItemViewModel<MediaViewModel>;

/// Shorthand for a canonical queue session.
pub type MediaQueueSession = QueueSession<MediaQueueItem>;

/// Plays `queue` starting at `media`, toggling pause when that media is already active in the same origin
/// (`SendQueueAndPlay`).
///
/// `pause_if_exists: false` always sends the session even when the media is active (used by the album/artist
/// container commands, which have already checked their own playback badge).
pub fn send_queue_and_play(
    bus: &MessageBus,
    media: &Arc<MediaViewModel>,
    queue: &[Arc<MediaViewModel>],
    pause_if_exists: bool,
    origin: Option<QueueOrigin>,
) {
    if media.is_media_active() && pause_if_exists {
        let mut same_origin = true;
        if let Some(state) = bus.send_request(QueuePlaybackStateRequestMessage::<MediaViewModel>::new()) {
            let active_origin = state.origin.as_ref();
            same_origin = match origin
                .as_ref()
                .filter(|origin| !origin.track_items_individually())
            {
                Some(origin) => {
                    active_origin.is_some_and(|active| active.matches(origin.kind, &origin.source_id))
                }
                None => active_origin.is_none_or(QueueOrigin::track_items_individually),
            };
        }

        if same_origin {
            bus.broadcast(TogglePlayPauseMessage::new(false));
            return;
        }
    }

    let session = session_with_current(queue, media, origin);
    bus.broadcast(SetQueueMessage::new(session, true));
}

/// Shuffles `items` and plays the shuffled queue (`SendShuffleAndPlay`).
///
/// `origin` is stamped on every slot, the shuffled order is the session's item list, the backup holds the original
/// order, and shuffle mode is on so the queue can be restored.
pub fn send_shuffle_and_play(bus: &MessageBus, items: &[Arc<MediaViewModel>], origin: Option<QueueOrigin>) {
    let mut random = DefaultQueueRandom::new();
    send_shuffle_and_play_with_rng(bus, items, origin, &mut random);
}

/// [`send_shuffle_and_play`] with an injected generator, so a test can pin the permutation.
pub fn send_shuffle_and_play_with_rng(
    bus: &MessageBus,
    items: &[Arc<MediaViewModel>],
    origin: Option<QueueOrigin>,
    random: &mut dyn QueueRandom,
) {
    if items.is_empty() {
        return;
    }
    let original_items: Vec<Arc<MediaQueueItem>> = items
        .iter()
        .map(|item| Arc::new(QueueItemViewModel::new(Arc::clone(item), origin.clone())))
        .collect();
    let mut shuffled_items = original_items.clone();
    // Fisher-Yates, `random.Next(n + 1)` for n from len-1 down to 1: exactly upstream's loop.
    for n in (1..shuffled_items.len()).rev() {
        let k = random.next_index(n + 1);
        shuffled_items.swap(k, n);
    }

    let mut session = QueueSession::with_current_index(0, shuffled_items, None);
    session.set_shuffle_mode(true);
    session.set_shuffle_backup(Some(ShuffleBackup::new(original_items)));
    bus.broadcast(SetQueueMessage::new(session, true));
}

/// Plays one media item on its own or inserts it after the current slot (`SendPlayNext(MediaViewModel)`).
///
/// With an empty queue this asks the queue coordinator to play the item; otherwise the item is inserted after the
/// current slot and the queue is replaced without starting playback.
pub fn send_play_next_media(bus: &MessageBus, media: &Arc<MediaViewModel>) {
    match request_queue(bus) {
        Some(mut queue) if !queue.is_empty() => {
            let slot = Arc::new(QueueItemViewModel::new(Arc::clone(media), None));
            let index = next_insert_index(&queue);
            queue.items_mut().insert(index, slot);
            queue.set_shuffle_backup(None);
            queue.set_neighboring_files_query(None);
            bus.broadcast(SetQueueMessage::new(queue, false));
        }
        _ => {
            bus.broadcast(PlayMediaMessage::play(Arc::clone(media)));
        }
    }
}

/// [`send_play_next_media`] for a list (`SendPlayNext(items, origin)`), wrapping the media first.
pub fn send_play_next_media_list(
    bus: &MessageBus,
    items: &[Arc<MediaViewModel>],
    origin: Option<QueueOrigin>,
) {
    if items.is_empty() {
        return;
    }
    let slots = items
        .iter()
        .map(|item| Arc::new(QueueItemViewModel::new(Arc::clone(item), origin.clone())))
        .collect();
    send_play_next_slots(bus, slots);
}

/// Inserts ready-made slots after the current slot (`SendPlayNext(IReadOnlyList<QueueItemViewModel>)`).
///
/// An empty queue queues all items and starts playback; otherwise the slots are inserted in order at
/// `min(currentIndex + 1, count)` and playback is not restarted.
pub fn send_play_next_slots(bus: &MessageBus, items: Vec<Arc<MediaQueueItem>>) {
    if items.is_empty() {
        return;
    }
    match request_queue(bus) {
        Some(mut queue) if !queue.is_empty() => {
            let insert_index = next_insert_index(&queue);
            for (offset, item) in items.into_iter().enumerate() {
                let index = insert_index + offset;
                if index <= queue.items().len() {
                    queue.items_mut().insert(index, item);
                } else {
                    queue.items_mut().push(item);
                }
            }
            queue.set_shuffle_backup(None);
            queue.set_neighboring_files_query(None);
            bus.broadcast(SetQueueMessage::new(queue, false));
        }
        _ => {
            let updated = QueueSession::with_current_index(0, items, None);
            bus.broadcast(SetQueueMessage::new(updated, true));
        }
    }
}

/// Appends one item to the queue, or plays it on its own when the queue is empty (`SendAddToQueue(media)`).
pub fn send_add_to_queue_media_single(bus: &MessageBus, media: &Arc<MediaViewModel>) {
    match request_queue(bus) {
        Some(mut queue) if !queue.is_empty() => {
            queue
                .items_mut()
                .push(Arc::new(QueueItemViewModel::new(Arc::clone(media), None)));
            queue.set_shuffle_backup(None);
            queue.set_neighboring_files_query(None);
            bus.broadcast(SetQueueMessage::new(queue, false));
        }
        _ => {
            bus.broadcast(PlayMediaMessage::play(Arc::clone(media)));
        }
    }
}

/// [`send_add_to_queue_media_single`] for a list (`SendAddToQueue(items, origin)`), wrapping the media first.
pub fn send_add_to_queue_media(bus: &MessageBus, items: &[Arc<MediaViewModel>], origin: Option<QueueOrigin>) {
    if items.is_empty() {
        return;
    }
    let slots = items
        .iter()
        .map(|item| Arc::new(QueueItemViewModel::new(Arc::clone(item), origin.clone())))
        .collect();
    send_add_to_queue_slots(bus, slots);
}

/// Appends ready-made slots (`SendAddToQueue(IReadOnlyList<QueueItemViewModel>)`).
pub fn send_add_to_queue_slots(bus: &MessageBus, items: Vec<Arc<MediaQueueItem>>) {
    if items.is_empty() {
        return;
    }
    match request_queue(bus) {
        Some(mut queue) if !queue.is_empty() => {
            queue.items_mut().extend(items);
            queue.set_shuffle_backup(None);
            queue.set_neighboring_files_query(None);
            bus.broadcast(SetQueueMessage::new(queue, false));
        }
        _ => {
            let updated = QueueSession::with_current_index(0, items, None);
            bus.broadcast(SetQueueMessage::new(updated, true));
        }
    }
}

/// Shows the position/duration on-screen display (`SendPositionStatus`).
///
/// `extra` is the optional delta text (`"+0:05"`); a leading `-` announces a rewind, anything else fast-forward.
pub fn send_position_status(
    bus: &MessageBus,
    position: TimeSpan,
    duration: TimeSpan,
    extra: &str,
    show_badge: bool,
) {
    let has_extra = !extra.is_empty();
    let kind = if has_extra && extra.starts_with('-') {
        PlaybackCommandKind::Rewind
    } else {
        PlaybackCommandKind::FastForward
    };

    let mut text = format!(
        "{} / {}",
        humanizer::to_duration(position),
        humanizer::to_duration(duration)
    );
    if has_extra {
        text.push_str(" (");
        text.push_str(extra);
        text.push(')');
    }

    let mut message = PlayerOsdUpdateMessage::new(kind, OsdValue::Text(text));
    message.has_message = true;
    message.has_badge = has_extra && show_badge;
    bus.broadcast(message);
}

/// Seeks by `amount` and reports the result on-screen (`SendSeekWithStatus`).
pub fn send_seek_with_status(bus: &MessageBus, amount: TimeSpan) {
    let Some(result) = bus.send_request(ChangeTimeRequestMessage::new(amount, true, false)) else {
        return;
    };
    let offset = result.new_position - result.original_position;
    let extra = if offset.ticks() >= 0 {
        format!("+{}", humanizer::to_duration(offset))
    } else {
        humanizer::to_duration(offset)
    };
    send_position_status(bus, result.new_position, result.natural_duration, &extra, true);
}

/// The in-flight file-playback operation (`s_playFilesCts` upstream).
struct ActivePlayFiles {
    generation: u64,
    token: CancellationToken,
}

thread_local! {
    /// Upstream keeps a single static `CancellationTokenSource`; the bus and its callers are thread-confined, so a
    /// thread-local holds the same one-at-a-time state without shared mutable memory.
    static PLAY_FILES: RefCell<Option<ActivePlayFiles>> = const { RefCell::new(None) };
    static PLAY_FILES_GENERATION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Builds a queue from `files` and sends it to play (`PlayFilesAsync`).
///
/// A newer call supersedes an older one: the older token is cancelled and its work stops. When a single file was
/// chosen and `enqueue_all_files_in_folder` is on, the folder is expanded after the single-file queue is sent; the
/// expanded queue replaces the active queue only when it still holds that same single item, which is the race guard
/// upstream applies.
pub fn play_files(
    bus: &MessageBus,
    queue_service: &QueueService<MediaViewModel>,
    files: &[StorageItem],
    enqueue_all_files_in_folder: bool,
    neighboring_query: Option<Arc<dyn NeighboringFilesQuery>>,
    cancellation_token: &CancellationToken,
) {
    let generation = PLAY_FILES_GENERATION.with(|cell| {
        let next = cell.get().wrapping_add(1);
        cell.set(next);
        next
    });

    let previous = PLAY_FILES.with(|slot| {
        slot.borrow_mut().replace(ActivePlayFiles {
            generation,
            token: cancellation_token.clone(),
        })
    });
    if let Some(previous) = previous {
        previous.token.cancel();
    }

    play_files_inner(
        bus,
        queue_service,
        files,
        enqueue_all_files_in_folder,
        neighboring_query,
        cancellation_token,
    );

    PLAY_FILES.with(|slot| {
        let mut current = slot.borrow_mut();
        if current
            .as_ref()
            .is_some_and(|active| active.generation == generation)
        {
            *current = None;
        }
    });
}

fn play_files_inner(
    bus: &MessageBus,
    queue_service: &QueueService<MediaViewModel>,
    files: &[StorageItem],
    enqueue_all_files_in_folder: bool,
    neighboring_query: Option<Arc<dyn NeighboringFilesQuery>>,
    token: &CancellationToken,
) {
    let Some(queue) = queue_service.try_create_queue(files, neighboring_query, token) else {
        return;
    };
    if queue.is_empty() || token.is_cancelled() {
        return;
    }

    bus.broadcast(SetQueueMessage::new(queue.clone(), true));

    if queue.items().len() == 1 && enqueue_all_files_in_folder && queue.neighboring_files_query().is_some() {
        // Best effort: single-file playback is already active, so a failed expansion must not surface.
        let updated = queue_service.add_neighboring_files(queue.clone(), token);
        if updated.items().len() > 1
            && !token.is_cancelled()
            && let Some(current) = request_queue(bus)
        {
            let same_item = current.items().len() == 1
                && match (current.current_item(), queue.current_item()) {
                    (Some(current_slot), Some(queue_slot)) => {
                        Arc::ptr_eq(current_slot.media(), queue_slot.media())
                    }
                    _ => false,
                };
            if same_item {
                bus.broadcast(SetQueueMessage::new(updated, false));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Internals
// ---------------------------------------------------------------------------

fn request_queue(bus: &MessageBus) -> Option<MediaQueueSession> {
    bus.send_request(QueueRequestMessage::<MediaQueueItem>::new())
}

fn next_insert_index(queue: &MediaQueueSession) -> usize {
    let count = queue.items().len();
    let candidate = queue.current_index().saturating_add(1);
    usize::try_from(candidate).unwrap_or(0).min(count)
}

/// Wraps `queue` with `origin` and selects the slot holding `media` (`QueueSession(current, items, origin)`).
fn session_with_current(
    queue: &[Arc<MediaViewModel>],
    media: &Arc<MediaViewModel>,
    origin: Option<QueueOrigin>,
) -> MediaQueueSession {
    let slots: Vec<Arc<MediaQueueItem>> = queue
        .iter()
        .map(|item| Arc::new(QueueItemViewModel::new(Arc::clone(item), origin.clone())))
        .collect();
    let current = slots
        .iter()
        .find(|slot| Arc::ptr_eq(slot.media(), media))
        .cloned();
    match current {
        Some(slot) => QueueSession::from_current_item(&slot, slots, None),
        None => QueueSession::with_current_index(0, slots, None),
    }
}
