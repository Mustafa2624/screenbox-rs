//! Media discovery and filesystem integration for the Screenbox Linux port.
//!
//! Covers XDG-aware path handling, media-source expansion, metadata probing, thumbnail extraction, playlist
//! collages, subtitle discovery and search indexing. All of it is I/O-bound and is expected to run on the blocking
//! pool, never on the UI thread.

#![forbid(unsafe_code)]

pub mod files;
pub mod library;
pub mod metadata;
pub mod playlist_thumbnails;
pub mod search;
pub mod sources;
pub mod subtitles;
pub mod thumbnails;

#[cfg(test)]
mod test_support;
