//! View-model state that the queue and pages bind to.
//!
//! The port keeps view models in the core crate while they are pure state (no widget, no platform handle). A page
//! that draws them lives in `screenbox-ui` / `screenbox-app` and only reads them.

pub mod queue_item;

pub use queue_item::QueueItemViewModel;
