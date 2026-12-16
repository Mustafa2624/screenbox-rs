//! SQLite persistence for the Screenbox Linux port.
//!
//! Owns the database schema, startup recovery, the library cache, playlists, recent media and playback progress.
//! Uses bundled SQLite through `rusqlite` so the on-disk format and SQL behaviour do not depend on the host's
//! system library version.

#![forbid(unsafe_code)]

pub mod cache;
pub mod playlists;
pub mod progress;
pub mod recent;
pub mod schema;
