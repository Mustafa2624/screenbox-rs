//! The sliding-window play-queue buffer and its window rule (`PlayQueueBufferManager`, `IPlayQueueBufferManager`).
//!
//! Upstream keeps a `Dictionary<QueueItemViewModel, IPlaybackItem>` of pre-created playback items around the
//! current queue position, so the next item is already opening when the current one ends. The port keeps the same
//! cache and the same window rule, keyed by **slot identity** (`Arc::ptr_eq`), because a queue may hold the same
//! media in two slots and they must buffer independently:
//!
//! | Upstream member | Port |
//! |---|---|
//! | `_bufferedPlaybackItems` (`Dictionary<QueueItemViewModel, IPlaybackItem>`) | `buffered: Vec<(Arc<S>, Arc<dyn PlaybackItem>)>` searched by `Arc::ptr_eq` |
//! | `_mediaBuffer` (`List<QueueItemViewModel>`) | `media_buffer: Vec<Arc<S>>` |
//! | `QueueService.GetMediaBufferIndices` | [`media_buffer_indices`] (a pure function; the queue service must call it) |
//! | `GetOrCreatePlaybackItem` | [`PlayQueueBufferManager::get_or_create_playback_item`] |
//! | `CleanPlaybackItem` / `CleanPlaybackItems` / `Clear` | same names |
//! | `UpdateBuffer` | [`PlayQueueBufferManager::update_buffer`] |
//! | `IPlayerService` | [`PlayerService`], injected as `Rc<dyn PlayerService>` |
//!
//! # The window rule
//!
//! [`media_buffer_indices`] reproduces `QueueService.GetMediaBufferIndices` exactly:
//!
//! ```text
//! currentIndex < 0 or queueCount == 0            -> []
//! start = max(currentIndex - 2, 0)
//! end   = min(currentIndex + 2, queueCount - 1)
//! indices = start..=end
//! if repeatMode == List and indices.Count < bufferSize (5):
//!     start == 0 and end < queueCount - 1        -> append queueCount - 1
//!     start > 0 and end == queueCount - 1        -> insert 0 at the front
//! ```
//!
//! The `List` wrap is asymmetric on purpose: at the start of the queue the last item is appended after the
//! window (`[0, 1, 2, 9]` for a 10-item queue at index 0), and at the end the first item is inserted before it
//! (`[0, 7, 8, 9]` at index 9). In between, the window is exactly the five indices around the current one.
//! The arithmetic is done in signed integers like upstream's `int`, so an out-of-range `current_index` behaves the
//! same way (`QueueSession` documents that the index is allowed to drift).
//!
//! # Failure path
//!
//! When [`PlayerService::create_playback_item`] fails, upstream logs the error and sends
//! `new NotificationMessage(NotificationLevel.Error, NotificationKind.MediaLoadFailed, message:
//! $"{media.Location}{Environment.NewLine}{e.Message}")`. The port broadcasts the same
//! [`NotificationMessage`] (a **message only, no title**; the newline is `\n`) when a sender was injected and
//! returns `None`. Nothing is cached, so a later attempt tries again.
//!
//! # Threading
//!
//! The manager is a UI-thread coordinator: it holds an `Rc<dyn PlayerService>` and a `MessageSender`
//! (`!Send`), and the `MediaPlayer` it is given is `!Send` too. It is deliberately not `Send`.

use std::rc::Rc;
use std::sync::Arc;

use crate::enums::{MediaPlaybackAutoRepeatMode, NotificationKind, NotificationLevel};
use crate::media_source::MediaSource;
use crate::messages::NotificationMessage;
use crate::messaging::MessageSender;
use crate::models::queue::{MediaSlot, QueueSession, QueueSlot};

use super::traits::{MediaPlayer, PlaybackItem, PlayerService};

/// The default window radius plus the current item (`bufferSize = 5` in `GetMediaBufferIndices`).
pub const DEFAULT_BUFFER_SIZE: usize = 5;

/// What the buffer manager needs from a queue slot's media (`MediaViewModel` upstream).
///
/// `MediaViewModel` arrives in P5-B3 and implements this; until then [`MediaSlot<M>`](crate::models::MediaSlot)
/// works for any `M: QueueMedia`, and tests use a small media double.
pub trait QueueMedia: Send + Sync + 'static {
    /// The source to play (`Media.Source`).
    fn source(&self) -> &Arc<dyn MediaSource>;

    /// The libvlc command-line options (`Media.Options`).
    ///
    /// Returned by value because options are read exactly once per playback-item creation and because
    /// [`set_options`](Self::set_options) has to replace them behind a shared reference (a media handle is shared
    /// by every queue slot that plays it, and `UpdateMediaOptionsMessage` mutates it in place).
    fn options(&self) -> Vec<String>;

    /// Replaces the libvlc options (`MediaViewModel.SetOptions`).
    ///
    /// Called by the queue coordinator for `UpdateMediaOptionsMessage`; implementations must make the change
    /// visible to the next [`options`](Self::options) call. The already-created playback items are not updated —
    /// the coordinator evicts the cached ones so the next play picks the new options up.
    fn set_options(&self, options: Vec<String>);

    /// The display location shown in the failure notification (`Media.Location`).
    fn location(&self) -> &str;
}

/// A queue slot the buffer manager can read the media from.
///
/// It is [`QueueSlot`] plus the one accessor upstream's `QueueItemViewModel` has that the session itself does not
/// use: `Media`. Identity is the enclosing `Arc`'s pointer, never a value comparison: slots are compared with
/// `Arc::ptr_eq` everywhere in this module (`ReferenceEquals` upstream).
pub trait BufferQueueSlot: QueueSlot + 'static {
    /// The media this slot plays (`QueueItemViewModel.Media`).
    type Media: QueueMedia;

    /// The media handle; compare with `Arc::ptr_eq`, never by value.
    fn media(&self) -> &Arc<Self::Media>;
}

impl<M: QueueMedia> BufferQueueSlot for MediaSlot<M> {
    type Media = M;

    fn media(&self) -> &Arc<M> {
        MediaSlot::media(self)
    }
}

/// The play-queue window around `current_index` (`QueueService.GetMediaBufferIndices`, `bufferSize = 5`).
///
/// See the module docs for the rule. Callers that must not duplicate it (the queue service) call this function.
#[must_use]
pub fn media_buffer_indices(
    current_index: i32,
    queue_count: usize,
    repeat_mode: MediaPlaybackAutoRepeatMode,
) -> Vec<usize> {
    media_buffer_indices_with_size(current_index, queue_count, repeat_mode, DEFAULT_BUFFER_SIZE)
}

/// [`media_buffer_indices`] with an explicit `bufferSize` (`GetMediaBufferIndices(..., bufferSize)`).
///
/// The size only gates the `List` wrap: the unwrapped window is always `current ± 2`.
#[must_use]
pub fn media_buffer_indices_with_size(
    current_index: i32,
    queue_count: usize,
    repeat_mode: MediaPlaybackAutoRepeatMode,
    buffer_size: usize,
) -> Vec<usize> {
    if current_index < 0 || queue_count == 0 {
        return Vec::new();
    }

    let count = i64::try_from(queue_count).unwrap_or(i64::MAX);
    let current = i64::from(current_index);
    let start = (current - 2).max(0);
    let end = (current + 2).min(count - 1);

    let mut indices = Vec::new();
    let mut index = start;
    while index <= end {
        indices.push(usize::try_from(index).unwrap_or(0));
        index += 1;
    }

    // Wrap-around for list repeat mode.
    if repeat_mode == MediaPlaybackAutoRepeatMode::List && indices.len() < buffer_size {
        if start == 0 && end < count - 1 {
            indices.push(usize::try_from(count - 1).unwrap_or(0));
        }

        if start > 0 && end == count - 1 {
            indices.insert(0, 0);
        }
    }

    indices
}

/// Manages the sliding window of playback items around the current play position (`PlayQueueBufferManager`).
///
/// See the module docs for the mapping to upstream and the window rule. Disposing the manager (explicitly with
/// [`dispose`](Self::dispose) or by dropping it) disposes every cached item and turns the remaining calls into
/// no-ops.
pub struct PlayQueueBufferManager<S: BufferQueueSlot> {
    player_service: Rc<dyn PlayerService>,
    messages: Option<MessageSender>,
    buffered: Vec<(Arc<S>, Arc<dyn PlaybackItem>)>,
    media_buffer: Vec<Arc<S>>,
    disposed: bool,
}

impl<S: BufferQueueSlot> PlayQueueBufferManager<S> {
    /// Creates an empty manager (`new PlayQueueBufferManager(playerService, queueService, logger, messenger)`).
    ///
    /// Upstream also takes `IQueueService`; the only member it uses is `GetMediaBufferIndices`, which is the pure
    /// [`media_buffer_indices`] function here, so there is nothing to inject. `messages` is the bus sender used
    /// for failure notifications; without one, failures are only logged.
    #[must_use]
    pub fn new(player_service: Rc<dyn PlayerService>, messages: Option<MessageSender>) -> Self {
        Self {
            player_service,
            messages,
            buffered: Vec::new(),
            media_buffer: Vec::new(),
            disposed: false,
        }
    }

    /// The queue items currently in the active window (`BufferedItems`).
    #[must_use]
    pub fn buffered_items(&self) -> &[Arc<S>] {
        &self.media_buffer
    }

    /// Whether [`dispose`](Self::dispose) has run (`_isDisposed`).
    #[must_use]
    pub fn is_disposed(&self) -> bool {
        self.disposed
    }

    /// An already buffered playback item for `queue_item`, without creating one (`TryGetPlaybackItem`).
    #[must_use]
    pub fn try_get_playback_item(&self, queue_item: &Arc<S>) -> Option<Arc<dyn PlaybackItem>> {
        if self.disposed {
            return None;
        }
        self.find_by_slot(queue_item)
    }

    /// An already buffered playback item for the first slot in buffer order whose media is `media` by identity
    /// (`TryGetPlaybackItem(MediaViewModel)`).
    #[must_use]
    pub fn try_get_playback_item_by_media(&self, media: &Arc<S::Media>) -> Option<Arc<dyn PlaybackItem>> {
        if self.disposed {
            return None;
        }
        self.buffered
            .iter()
            .find(|(slot, _)| Arc::ptr_eq(slot.media(), media))
            .map(|(_, item)| Arc::clone(item))
    }

    /// Returns the buffered item for `queue_item`, creating it through the player service when it is not cached
    /// (`GetOrCreatePlaybackItem`).
    ///
    /// `None` when the manager is disposed, `player` is `None`, or creation failed (a
    /// [`NotificationMessage`] is broadcast in that last case when a sender was injected).
    pub fn get_or_create_playback_item(
        &mut self,
        player: Option<&dyn MediaPlayer>,
        queue_item: &Arc<S>,
    ) -> Option<Arc<dyn PlaybackItem>> {
        if self.disposed {
            return None;
        }
        let player = player?;

        if let Some(item) = self.find_by_slot(queue_item) {
            return Some(item);
        }

        let media = queue_item.media();
        let options = media.options();
        match self
            .player_service
            .create_playback_item(player, media.source(), &options)
        {
            Ok(item) => {
                self.buffered.push((Arc::clone(queue_item), Arc::clone(&item)));
                Some(item)
            }
            Err(error) => {
                tracing::error!(
                    error = %error,
                    location = %media.location(),
                    "Failed to create playback item."
                );
                if let Some(sender) = &self.messages {
                    let message = format!("{}\n{}", media.location(), error);
                    let _ = sender.broadcast(NotificationMessage::with_text(
                        NotificationLevel::Error,
                        NotificationKind::MediaLoadFailed,
                        message,
                    ));
                }
                None
            }
        }
    }

    /// Disposes and removes the cached item for `queue_item` (`CleanPlaybackItem`).
    ///
    /// The slot stays in the window list until the next [`update_buffer`](Self::update_buffer).
    pub fn clean_playback_item(&mut self, queue_item: &Arc<S>) {
        if let Some(index) = self.index_of_slot(queue_item) {
            let (_, item) = self.buffered.remove(index);
            item.dispose();
        }
    }

    /// Disposes and removes every cached item whose slot's media is `media` by identity, except `exclude`
    /// (`CleanPlaybackItems(media, exclude)`).
    pub fn clean_playback_items(&mut self, media: &Arc<S::Media>, exclude: Option<&Arc<S>>) {
        let mut kept = Vec::with_capacity(self.buffered.len());
        for (slot, item) in self.buffered.drain(..) {
            let same_media = Arc::ptr_eq(slot.media(), media);
            let excluded = exclude.is_some_and(|exclude| Arc::ptr_eq(&slot, exclude));
            if same_media && !excluded {
                item.dispose();
            } else {
                kept.push((slot, item));
            }
        }
        self.buffered = kept;
    }

    /// Disposes every cached item and resets the window (`Clear`).
    pub fn clear(&mut self) {
        for (_, item) in self.buffered.drain(..) {
            item.dispose();
        }
        self.media_buffer.clear();
    }

    /// Recomputes the window around the session's current index, evicts what slid out, and pre-creates what slid
    /// in when `player` is `Some` (`UpdateBuffer`).
    ///
    /// A disposed manager does nothing.
    pub fn update_buffer(
        &mut self,
        player: Option<&dyn MediaPlayer>,
        session: &QueueSession<S>,
        repeat_mode: MediaPlaybackAutoRepeatMode,
    ) {
        if self.disposed {
            return;
        }

        let indices = media_buffer_indices(session.current_index(), session.items().len(), repeat_mode);
        let new_buffer: Vec<Arc<S>> = indices
            .iter()
            .filter_map(|&index| session.items().get(index).cloned())
            .collect();

        let to_clean: Vec<Arc<S>> = self
            .media_buffer
            .iter()
            .filter(|slot| !new_buffer.iter().any(|candidate| Arc::ptr_eq(candidate, slot)))
            .cloned()
            .collect();
        for slot in to_clean {
            self.clean_playback_item(&slot);
        }

        if let Some(player) = player {
            for slot in &new_buffer {
                let _ = self.get_or_create_playback_item(Some(player), slot);
            }
        }

        self.media_buffer = new_buffer;
    }

    /// Marks the manager disposed and disposes every cached item (`Dispose`); idempotent.
    pub fn dispose(&mut self) {
        if self.disposed {
            return;
        }
        self.disposed = true;
        self.clear();
    }

    fn index_of_slot(&self, queue_item: &Arc<S>) -> Option<usize> {
        self.buffered
            .iter()
            .position(|(slot, _)| Arc::ptr_eq(slot, queue_item))
    }

    fn find_by_slot(&self, queue_item: &Arc<S>) -> Option<Arc<dyn PlaybackItem>> {
        self.buffered
            .iter()
            .find(|(slot, _)| Arc::ptr_eq(slot, queue_item))
            .map(|(_, item)| Arc::clone(item))
    }
}

impl<S: BufferQueueSlot> Drop for PlayQueueBufferManager<S> {
    /// Releases the cached items if the manager was dropped without [`dispose`](Self::dispose).
    fn drop(&mut self) {
        self.dispose();
    }
}

impl<S: BufferQueueSlot> std::fmt::Debug for PlayQueueBufferManager<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayQueueBufferManager")
            .field("buffered", &self.buffered.len())
            .field("buffered_items", &self.media_buffer.len())
            .field("disposed", &self.disposed)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_the_five_indices_around_the_current_one() {
        // QueueServiceTests: index 3 in a 10-item queue.
        assert_eq!(
            media_buffer_indices(3, 10, MediaPlaybackAutoRepeatMode::None),
            [1, 2, 3, 4, 5]
        );
        assert_eq!(
            media_buffer_indices(0, 10, MediaPlaybackAutoRepeatMode::None),
            [0, 1, 2]
        );
        assert_eq!(
            media_buffer_indices(9, 10, MediaPlaybackAutoRepeatMode::None),
            [7, 8, 9]
        );
        assert_eq!(
            media_buffer_indices(2, 5, MediaPlaybackAutoRepeatMode::None),
            [0, 1, 2, 3, 4]
        );
    }

    #[test]
    fn negative_index_or_empty_queue_produces_nothing() {
        assert!(media_buffer_indices(-1, 10, MediaPlaybackAutoRepeatMode::None).is_empty());
        assert!(media_buffer_indices(0, 0, MediaPlaybackAutoRepeatMode::List).is_empty());
    }

    #[test]
    fn list_repeat_appends_the_last_item_near_the_start() {
        assert_eq!(
            media_buffer_indices(0, 10, MediaPlaybackAutoRepeatMode::List),
            [0, 1, 2, 9]
        );
        assert_eq!(
            media_buffer_indices(1, 10, MediaPlaybackAutoRepeatMode::List),
            [0, 1, 2, 3, 9]
        );
        // A full window already has five entries, so nothing is appended.
        assert_eq!(
            media_buffer_indices(2, 10, MediaPlaybackAutoRepeatMode::List),
            [0, 1, 2, 3, 4]
        );
    }

    #[test]
    fn list_repeat_prepends_the_first_item_near_the_end() {
        assert_eq!(
            media_buffer_indices(9, 10, MediaPlaybackAutoRepeatMode::List),
            [0, 7, 8, 9]
        );
        assert_eq!(
            media_buffer_indices(8, 10, MediaPlaybackAutoRepeatMode::List),
            [0, 6, 7, 8, 9]
        );
        assert_eq!(
            media_buffer_indices(7, 10, MediaPlaybackAutoRepeatMode::List),
            [5, 6, 7, 8, 9]
        );
    }

    #[test]
    fn track_repeat_never_wraps() {
        assert_eq!(
            media_buffer_indices(0, 10, MediaPlaybackAutoRepeatMode::Track),
            [0, 1, 2]
        );
        assert_eq!(
            media_buffer_indices(9, 10, MediaPlaybackAutoRepeatMode::Track),
            [7, 8, 9]
        );
    }

    #[test]
    fn short_queues_are_not_padded_with_themselves() {
        // A two-item queue at index 0: start 0, end 1 == queueCount - 1, so no append.
        assert_eq!(
            media_buffer_indices(0, 2, MediaPlaybackAutoRepeatMode::List),
            [0, 1]
        );
        assert_eq!(
            media_buffer_indices(1, 2, MediaPlaybackAutoRepeatMode::List),
            [0, 1]
        );
        assert_eq!(media_buffer_indices(0, 1, MediaPlaybackAutoRepeatMode::List), [0]);
    }

    #[test]
    fn an_explicit_buffer_size_only_gates_the_wrap() {
        // The wrap is added only while the window has fewer entries than `bufferSize`: at size 4 the three-entry
        // window at index 0 still wraps, at size 3 it does not, and at size 3 the four-entry window at index 1
        // counts as full.
        assert_eq!(
            media_buffer_indices_with_size(0, 10, MediaPlaybackAutoRepeatMode::List, 4),
            [0, 1, 2, 9]
        );
        assert_eq!(
            media_buffer_indices_with_size(0, 10, MediaPlaybackAutoRepeatMode::List, 3),
            [0, 1, 2]
        );
        assert_eq!(
            media_buffer_indices_with_size(1, 10, MediaPlaybackAutoRepeatMode::List, 3),
            [0, 1, 2, 3]
        );
    }

    #[test]
    fn an_out_of_range_index_keeps_the_integer_arithmetic() {
        // currentIndex 8 in a 5-item queue: the window [6, 4] is empty, but the List wrap rule still prepends 0,
        // exactly as the upstream arithmetic does.
        assert!(media_buffer_indices(8, 5, MediaPlaybackAutoRepeatMode::None).is_empty());
        assert_eq!(media_buffer_indices(8, 5, MediaPlaybackAutoRepeatMode::List), [0]);
    }
}
