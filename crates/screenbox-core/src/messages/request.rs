//! Request messages: the sender asks a question and reads one answer (`RequestMessage<T>` upstream).
//!
//! Upstream's `messenger.Send(new QueueRequestMessage())` returns the message itself and the caller reads
//! `.Response`. The port returns `Option<Response>` from [`MessageBus::send_request`], so "nobody answered" is
//! `None` rather than a default value — upstream's `HasReceivedResponse` in type form.
//!
//! [`MessageBus::send_request`]: crate::messaging::MessageBus::send_request

use crate::enums::NavigationViewDisplayMode;
use crate::models::{PositionChangedResult, QueueSession, SessionId};
use crate::time::TimeSpan;

/// Asks the player to change its playback rate (`ChangePlaybackRateRequestMessage`).
///
/// The reply is the rate the player settled on after clamping, so the sender can show what actually happened.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChangePlaybackRateRequestMessage {
    /// The requested rate (`Value`).
    pub value: f64,
    response: Option<f64>,
}

impl ChangePlaybackRateRequestMessage {
    /// Creates the request.
    #[must_use]
    pub const fn new(value: f64) -> Self {
        Self {
            value,
            response: None,
        }
    }
}

/// Asks the seek bar to move playback position (`ChangeTimeRequestMessage`).
///
/// `value` is the target position, or a delta when `is_offset` is set. `debounce` asks the receiver to coalesce
/// rapid requests (a wheel-detent seek) instead of seeking on every message; a drag-to-scrub gesture passes
/// `false` once the user lets go.
///
/// The reply is the [`PositionChangedResult`] with old/new/original positions and the duration, so the sender can
/// format a status line without querying the player again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeTimeRequestMessage {
    /// Target position, or the delta when `is_offset`.
    pub value: TimeSpan,
    /// Whether `value` is relative to the current position (`IsOffset`).
    pub is_offset: bool,
    /// Whether the receiver should debounce (`Debounce`, default `true`).
    pub debounce: bool,
    response: Option<PositionChangedResult>,
}

impl ChangeTimeRequestMessage {
    /// Creates the request (`new ChangeTimeRequestMessage(value, isOffset, debounce)`).
    #[must_use]
    pub const fn new(value: TimeSpan, is_offset: bool, debounce: bool) -> Self {
        Self {
            value,
            is_offset,
            debounce,
            response: None,
        }
    }

    /// Creates the default request for an absolute seek (`new ChangeTimeRequestMessage(value)`).
    #[must_use]
    pub const fn absolute(value: TimeSpan) -> Self {
        Self::new(value, false, true)
    }

    /// Creates a relative seek (`new ChangeTimeRequestMessage(value, true)`).
    #[must_use]
    pub const fn offset(value: TimeSpan) -> Self {
        Self::new(value, true, true)
    }
}

/// Asks the volume view model to change the volume (`ChangeVolumeRequestMessage`).
///
/// The reply is the clamped volume, which the OSD then displays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeVolumeRequestMessage {
    /// The new volume, or the delta when `is_offset`.
    pub value: i32,
    /// Whether `value` is relative to the current volume (`IsOffset`, default `false`).
    pub is_offset: bool,
    response: Option<i32>,
}

impl ChangeVolumeRequestMessage {
    /// Creates the request (`new ChangeVolumeRequestMessage(value, offset)`).
    #[must_use]
    pub const fn new(value: i32, is_offset: bool) -> Self {
        Self {
            value,
            is_offset,
            response: None,
        }
    }

    /// Creates an absolute-volume request (`new ChangeVolumeRequestMessage(value)`).
    #[must_use]
    pub const fn absolute(value: i32) -> Self {
        Self::new(value, false)
    }

    /// Creates a relative-volume request.
    #[must_use]
    pub const fn offset(value: i32) -> Self {
        Self::new(value, true)
    }
}

/// Asks the shell how its navigation view is currently displayed
/// (`NavigationViewDisplayModeRequestMessage`).
///
/// The player page uses the answer to decide whether the shell still shows labels, which affects the space
/// available for video.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NavigationViewDisplayModeRequestMessage {
    response: Option<NavigationViewDisplayMode>,
}

impl NavigationViewDisplayModeRequestMessage {
    /// Creates the request.
    #[must_use]
    pub const fn new() -> Self {
        Self { response: None }
    }
}

/// Asks the coordinator for the current queue as a session snapshot (`QueueRequestMessage`).
///
/// `S` is the queue slot type. The reply is a *copy*: the coordinator builds a fresh [`QueueSession`] sharing the
/// slot handles, so the caller can edit its item list without touching the live queue.
#[derive(Debug, Clone)]
pub struct QueueRequestMessage<S: crate::models::QueueSlot> {
    /// The slot type, so the request's reply type is inferable.
    pub slot: core::marker::PhantomData<S>,
    response: Option<QueueSession<S>>,
}

impl<S: crate::models::QueueSlot> Default for QueueRequestMessage<S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<S: crate::models::QueueSlot> QueueRequestMessage<S> {
    /// Creates the request.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slot: core::marker::PhantomData,
            response: None,
        }
    }
}

/// A snapshot of the active queue session and its playback state (`QueuePlaybackState` upstream record).
#[derive(Debug, PartialEq, Eq)]
pub struct QueuePlaybackState<M> {
    /// The active session id, or [`SessionId::EMPTY`] when the queue is cleared.
    pub session_id: SessionId,
    /// The active session's origin metadata.
    pub origin: Option<crate::models::QueueOrigin>,
    /// The current media item, if any.
    pub current_item: Option<std::sync::Arc<M>>,
    /// Whether the current item is playing.
    pub is_playing: bool,
}

impl<M> Clone for QueuePlaybackState<M> {
    /// The current item is an `Arc`, so cloning the snapshot does not require `M: Clone`.
    fn clone(&self) -> Self {
        Self {
            session_id: self.session_id,
            origin: self.origin.clone(),
            current_item: self.current_item.clone(),
            is_playing: self.is_playing,
        }
    }
}

impl<M> QueuePlaybackState<M> {
    /// Creates the snapshot.
    #[must_use]
    pub const fn new(
        session_id: SessionId,
        origin: Option<crate::models::QueueOrigin>,
        current_item: Option<std::sync::Arc<M>>,
        is_playing: bool,
    ) -> Self {
        Self {
            session_id,
            origin,
            current_item,
            is_playing,
        }
    }
}

/// Asks the coordinator for the current queue playback state on demand
/// (`QueuePlaybackStateRequestMessage`).
#[derive(Debug, Clone)]
pub struct QueuePlaybackStateRequestMessage<M> {
    /// The media entity type, so the reply type is inferable.
    pub media: core::marker::PhantomData<M>,
    response: Option<QueuePlaybackState<M>>,
}

impl<M> Default for QueuePlaybackStateRequestMessage<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M> QueuePlaybackStateRequestMessage<M> {
    /// Creates the request.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            media: core::marker::PhantomData,
            response: None,
        }
    }
}

impl crate::messaging::RequestMessage for ChangePlaybackRateRequestMessage {
    type Response = f64;

    fn set_response(&mut self, value: Self::Response) {
        self.response = Some(value);
    }

    fn take_response(&mut self) -> Option<Self::Response> {
        self.response.take()
    }
}

impl crate::messaging::RequestMessage for ChangeTimeRequestMessage {
    type Response = PositionChangedResult;

    fn set_response(&mut self, value: Self::Response) {
        self.response = Some(value);
    }

    fn take_response(&mut self) -> Option<Self::Response> {
        self.response.take()
    }
}

impl crate::messaging::RequestMessage for ChangeVolumeRequestMessage {
    type Response = i32;

    fn set_response(&mut self, value: Self::Response) {
        self.response = Some(value);
    }

    fn take_response(&mut self) -> Option<Self::Response> {
        self.response.take()
    }
}

impl crate::messaging::RequestMessage for NavigationViewDisplayModeRequestMessage {
    type Response = NavigationViewDisplayMode;

    fn set_response(&mut self, value: Self::Response) {
        self.response = Some(value);
    }

    fn take_response(&mut self) -> Option<Self::Response> {
        self.response.take()
    }
}

impl<S: crate::models::QueueSlot + 'static> crate::messaging::RequestMessage for QueueRequestMessage<S> {
    type Response = QueueSession<S>;

    fn set_response(&mut self, value: Self::Response) {
        self.response = Some(value);
    }

    fn take_response(&mut self) -> Option<Self::Response> {
        self.response.take()
    }
}

impl<M: 'static> crate::messaging::RequestMessage for QueuePlaybackStateRequestMessage<M> {
    type Response = QueuePlaybackState<M>;

    fn set_response(&mut self, value: Self::Response) {
        self.response = Some(value);
    }

    fn take_response(&mut self) -> Option<Self::Response> {
        self.response.take()
    }
}
