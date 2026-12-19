//! Domain core for the Screenbox Linux port.
//!
//! This crate holds the engine-neutral half of the application: models, enums, messages, state containers,
//! contracts (traits) for playback, media sources and services, coordinator logic, and view-model state.
//!
//! It deliberately depends on **no** UI, database, libvlc or operating-system crate. Everything that talks to the
//! outside world is expressed as a trait here and implemented in `screenbox-media`, `screenbox-db`, `screenbox-vlc`
//! or `screenbox-app`. `scripts/check-deps.sh` enforces that rule.

#![forbid(unsafe_code)]

pub mod collections;
pub mod coordinators;
pub mod dispatch;
pub mod enums;
pub mod factories;
pub mod helpers;
pub mod library;
pub mod media_source;
pub mod messages;
pub mod messaging;
pub mod models;
pub mod playback;
pub mod playback_control;
pub mod queue;
pub mod runtime;
pub mod services;
pub mod settings;
pub mod state;
pub mod testing;
pub mod time;
pub mod view_models;

/// Crate-wide result type. Domain code never panics on bad input; it returns [`Error`].
pub type Result<T, E = Error> = core::result::Result<T, E>;

/// Errors produced by domain logic.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A value failed validation (empty title, negative duration, ...).
    #[error("invalid value: {0}")]
    Invalid(String),
    /// A referenced entity does not exist.
    #[error("not found: {0}")]
    NotFound(String),
    /// The operation is not supported by the current backend.
    #[error("unsupported: {0}")]
    Unsupported(String),
}
