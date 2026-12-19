//! Play-queue core: session building, shuffle bookkeeping and the queue coordinator.
//!
//! Module map:
//!
//! | Module | Contents |
//! |---|---|
//! | [`service`] | [`QueueService`] — session builders, playlist expansion, neighboring-folder merge, shuffle/restore |
//! | [`coordinator`] | [`PlayQueueCoordinator`] — the single writer of `PlayQueueContext` |
//! | [`transport`] | [`MediaTransportControls`] — the seam MPRIS2 plugs into in P8-B1 |
//!
//! The session, slot and origin models themselves live in [`crate::models::queue`] (P1-B1) and the observable state in
//! [`crate::state::PlayQueueContext`] (P1-B2); this module is the logic that drives them.

pub mod coordinator;
pub mod service;
pub mod transport;

pub use coordinator::{
    CoordinatorSubscriptions, PlayQueueCoordinator, PlayQueueCoordinatorConfig, PlayerEventQueue,
    PlayerEventSink, SUB_ITEM_TIMEOUT, Slot, expand_sub_items_for, subscribe_player_events,
};
pub use service::{
    DefaultQueueRandom, MAX_QUEUE_SIZE, QueueMediaFactory, QueueRandom, QueueService, QueueSettings,
    QueueSlotItem, StaticQueueSettings,
};
pub use transport::{MediaTransportControls, NoopTransportControls, TransportButton, TransportDisplay};
