//! Broadcast messages that carry a value (`ValueChangedMessage<T>` upstream).
//!
//! All seven are fire-and-forget: upstream sends them with `Send` and ignores the return. The `value` field is
//! `ValueChangedMessage<T>.Value`; the extra fields are the subclass's own properties.
//!
//! Two of them carry a view-model entity, which does not exist until P5-B3, so they are generic over it:
//! [`PlayMediaMessage<M>`] holds the canonical media item and [`QueueCurrentItemChangedMessage<S>`] a queue slot.

use std::sync::Arc;

use crate::enums::MediaPlaybackAutoRepeatMode;
use crate::models::{NeighboringFilesQuery, QueueSession, Size};

/// Asks the player to show a specific aspect ratio (`ChangeAspectRatioMessage`).
///
/// `value` is a crop box in video pixels, or one of the sentinels [`Size::FIT`] (`0, 0`) and [`Size::FILL`]
/// (`NaN, NaN`). The receiver (`PlayerElementViewModel.Receive`) stores it and recomputes the libvlc crop geometry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChangeAspectRatioMessage {
    /// The requested size (`Size`).
    pub value: Size,
}

impl ChangeAspectRatioMessage {
    /// Creates the message (`new ChangeAspectRatioMessage(value)`).
    #[must_use]
    pub const fn new(value: Size) -> Self {
        Self { value }
    }
}

/// Asks the player to play one media item (`PlayMediaMessage`).
///
/// `M` is the canonical media entity (`MediaViewModel` upstream, P5-B3). It travels behind an [`Arc`] because the
/// message is a request to play *that* entity: identity is the payload, not a copy of it (ADR-0004).
///
/// `existing` means "play it from the current queue if it is there" instead of clearing the queue first
/// (`PlayQueueCoordinator.ProcessPlayMediaAsync`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayMediaMessage<M> {
    /// The media to play.
    pub value: Arc<M>,
    /// Whether to reuse the existing queue entry (`Existing`, default `false`).
    pub existing: bool,
}

impl<M> PlayMediaMessage<M> {
    /// Creates the message (`new PlayMediaMessage(value, existing)`).
    #[must_use]
    pub const fn new(value: Arc<M>, existing: bool) -> Self {
        Self { value, existing }
    }

    /// Creates the message for the common case of a fresh play (`new PlayMediaMessage(value)`).
    #[must_use]
    pub const fn play(value: Arc<M>) -> Self {
        Self::new(value, false)
    }
}

/// Reports that the player chrome was shown or hidden (`PlayerControlsVisibilityChangedMessage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerControlsVisibilityChangedMessage {
    /// True while the controls are visible.
    pub value: bool,
}

impl PlayerControlsVisibilityChangedMessage {
    /// Creates the message.
    #[must_use]
    pub const fn new(value: bool) -> Self {
        Self { value }
    }
}

/// Reports that the queue's repeat mode changed (`RepeatModeChangedMessage`).
///
/// The transport controls send this when the OS asks for a repeat change; the coordinator then writes
/// `PlayQueueContext.RepeatMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepeatModeChangedMessage {
    /// The new repeat mode.
    pub value: MediaPlaybackAutoRepeatMode,
}

impl RepeatModeChangedMessage {
    /// Creates the message.
    #[must_use]
    pub const fn new(value: MediaPlaybackAutoRepeatMode) -> Self {
        Self { value }
    }
}

/// Replaces the global play queue with a session snapshot (`SetQueueMessage`).
///
/// `S` is the queue slot type (`QueueItemViewModel` upstream, P5-B3); the snapshot is the session model from
/// [`crate::models::QueueSession`], which the port already has.
#[derive(Debug, Clone)]
pub struct SetQueueMessage<S: crate::models::QueueSlot> {
    /// The new queue contents.
    pub value: QueueSession<S>,
    /// Whether playback should start after the queue is applied (`ShouldPlay`, default `false`).
    pub should_play: bool,
}

impl<S: crate::models::QueueSlot> SetQueueMessage<S> {
    /// Creates the message (`new SetQueueMessage(queue, shouldPlay)`).
    #[must_use]
    pub const fn new(value: QueueSession<S>, should_play: bool) -> Self {
        Self { value, should_play }
    }
}

/// Suppresses or restores automatic position tracking while the user drags the seek bar
/// (`TimeChangeOverrideMessage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeChangeOverrideMessage {
    /// True while the user is scrubbing, so player position updates must not move the bar.
    pub value: bool,
}

impl TimeChangeOverrideMessage {
    /// Creates the message.
    #[must_use]
    pub const fn new(value: bool) -> Self {
        Self { value }
    }
}

/// Reports that the queue's current item changed (`QueueCurrentItemChangedMessage`).
///
/// `value` is the new current slot, or `None` when the queue has none. `neighboring_files_query` is the folder
/// query used to walk to the next/previous file when a single file was opened; it is only attached when the item
/// came from a file-open that created such a query.
#[derive(Debug, Clone)]
pub struct QueueCurrentItemChangedMessage<S> {
    /// The new current slot.
    pub value: Option<Arc<S>>,
    /// The folder query for single-file navigation, when one exists.
    pub neighboring_files_query: Option<Arc<dyn NeighboringFilesQuery>>,
}

impl<S> QueueCurrentItemChangedMessage<S> {
    /// Creates the message with no folder query (`new QueueCurrentItemChangedMessage(value)`).
    #[must_use]
    pub const fn new(value: Option<Arc<S>>) -> Self {
        Self {
            value,
            neighboring_files_query: None,
        }
    }

    /// Creates the message with a folder query (`new QueueCurrentItemChangedMessage(value, query)`).
    #[must_use]
    pub fn with_query(
        value: Option<Arc<S>>,
        neighboring_files_query: Option<Arc<dyn NeighboringFilesQuery>>,
    ) -> Self {
        Self {
            value,
            neighboring_files_query,
        }
    }
}
