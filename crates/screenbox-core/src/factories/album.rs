//! `AlbumViewModel` grouping (`AlbumViewModelFactory`).
//!
//! Upstream keeps three dictionaries (album key → album, song → album, plus the unknown placeholder). The port
//! delegates the rules to [`AlbumGrouping`], which the library snapshot builder also uses, and adds the lookups the
//! playlist loader and the album page need.
//!
//! # The key is fixed at construction
//!
//! [`AlbumViewModel::album_key`] is computed from the name and the *constructor's* album artist, so a song added to
//! an album never changes its key. That is what keeps an album's queue origin stable while its display artist is
//! still being derived from its first song.
//!
//! # Identity
//!
//! Songs are keyed by `Arc` pointer, exactly like upstream's reference-keyed dictionary: two handles for the same
//! path are two songs, because the canonical entity for a path is supposed to be shared, not re-created.

use std::sync::Arc;

use crate::library::grouping::AlbumGrouping;
use crate::view_models::{AlbumViewModel, MediaViewModel};

/// Groups songs into albums (`AlbumViewModelFactory`).
pub struct AlbumViewModelFactory {
    grouping: AlbumGrouping<MediaViewModel>,
}

impl AlbumViewModelFactory {
    /// Creates a grouping with a fresh unknown album (`new AlbumViewModelFactory()`).
    #[must_use]
    pub fn new() -> Self {
        Self {
            grouping: AlbumGrouping::new(Arc::new(AlbumViewModel::new("", ""))),
        }
    }

    /// The unknown album placeholder (`UnknownAlbum`).
    #[must_use]
    pub fn unknown_album(&self) -> &Arc<AlbumViewModel> {
        self.grouping.unknown_album()
    }

    /// Adds `song` to its album (`AddSong`).
    ///
    /// Non-music songs and songs that are already grouped are ignored.
    pub fn add_song(&mut self, song: &Arc<MediaViewModel>) {
        self.grouping.add_song(song, &|album, artist| {
            Arc::new(AlbumViewModel::new(album, artist))
        });
    }

    /// The album `song` was grouped into (`SongsToAlbums[song]`).
    #[must_use]
    pub fn album_of(&self, song: &Arc<MediaViewModel>) -> Option<Arc<AlbumViewModel>> {
        self.grouping.album_of(song).cloned()
    }

    /// Every album, keyed by album key (`Albums`).
    #[must_use]
    pub fn albums(&self) -> Vec<(String, Arc<AlbumViewModel>)> {
        self.grouping.albums()
    }

    /// The album with `key`, if any (`Albums[key]`).
    #[must_use]
    pub fn album(&self, key: &str) -> Option<Arc<AlbumViewModel>> {
        self.grouping
            .albums()
            .into_iter()
            .find(|(candidate, _)| candidate == key)
            .map(|(_, album)| album)
    }

    /// Removes `song` from `album` (`Remove`), dropping the album when it has no songs left.
    pub fn remove(&mut self, song: &Arc<MediaViewModel>, album: &Arc<AlbumViewModel>) {
        self.grouping.remove(song, album);
    }

    /// The album key for an album name and artist (`GetAlbumKey`).
    #[must_use]
    pub fn key(album_name: &str, artist_name: &str) -> String {
        crate::library::grouping::album_key(album_name, artist_name)
    }
}

impl Default for AlbumViewModelFactory {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for AlbumViewModelFactory {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AlbumViewModelFactory")
            .field("albums", &self.grouping.albums().len())
            .finish_non_exhaustive()
    }
}
