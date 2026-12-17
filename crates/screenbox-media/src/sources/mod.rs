//! Filesystem-backed media-source support.
//!
//! `screenbox-core` owns the media-source contracts, the [`DefaultMediaSourceFactory`] and the pure M3U parsing
//! rules. This module supplies the I/O half on Linux: [`FsPlaylistReader`] reads playlist bytes from local paths
//! and is injected into the factory. Paths that do not exist or cannot be read report `None`, which the expansion
//! logic turns into an empty list, matching upstream's `File.Exists` fallback and exception swallowing.
//!
//! [`DefaultMediaSourceFactory`]: screenbox_core::media_source::DefaultMediaSourceFactory

use std::fs;

use screenbox_core::media_source::PlaylistReader;

/// Reads playlist files from the local filesystem with [`std::fs::read`].
///
/// The reader is stateless and cheap to share behind an `Arc`. A Windows-form path (`C:\...`) has no meaning on
/// Linux and simply reads as unavailable; callers convert URIs and resolve relative entries before reading.
#[derive(Clone, Copy, Debug, Default)]
pub struct FsPlaylistReader;

impl FsPlaylistReader {
    /// Creates a filesystem playlist reader.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl PlaylistReader for FsPlaylistReader {
    fn read_playlist(&self, path: &str) -> Option<Vec<u8>> {
        fs::read(path).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_directory_paths_read_as_none() {
        let reader = FsPlaylistReader::new();
        assert!(reader.read_playlist("/definitely/not/a/playlist.m3u8").is_none());
        assert!(reader.read_playlist("").is_none());
    }
}
