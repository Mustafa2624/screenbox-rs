//! Coordinators: the single-writer owners of application contexts.
//!
//! Each coordinator owns its context, exposes it for reading, and subscribes to the message bus through a guard.

pub mod recent;

pub use recent::{
    MAX_RECENT_ITEMS, RecentDrainReport, RecentItem, RecentItemFactory, RecentLoadJob, RecentLoadOutcome,
    RecentMedia, RecentMediaCoordinator, RecentMediaCoordinatorConfig, RecentMediaCoordinatorSubscriptions,
    RecentPlaylist,
};
