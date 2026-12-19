//! `ArtistViewModel` grouping (`ArtistViewModelFactory`).
//!
//! The rules (split on `,`/`;`, trim, drop empties, unknown placeholder for a blank tag) live in
//! [`ArtistGrouping`] so the library snapshot builder and the playlist loader agree. This type adds the lookups
//! upstream's factory exposes and the `parse_artists` helper used by the artist page.
//!
//! A song may belong to several artists; the per-song list preserves tag order and never contains the same artist
//! twice, which is what the album/artist pages rely on when they walk a song's artists.

use std::sync::Arc;

use crate::library::grouping::ArtistGrouping;
use crate::view_models::{ArtistViewModel, MediaViewModel};

/// Groups songs into artists (`ArtistViewModelFactory`).
pub struct ArtistViewModelFactory {
    grouping: ArtistGrouping<MediaViewModel>,
}

impl ArtistViewModelFactory {
    /// Creates a grouping with a fresh unknown artist (`new ArtistViewModelFactory()`).
    #[must_use]
    pub fn new() -> Self {
        Self {
            grouping: ArtistGrouping::new(Arc::new(ArtistViewModel::new(""))),
        }
    }

    /// The unknown artist placeholder (`UnknownArtist`).
    #[must_use]
    pub fn unknown_artist(&self) -> &Arc<ArtistViewModel> {
        self.grouping.unknown_artist()
    }

    /// Adds `song` to every artist its tag names (`AddSong`).
    pub fn add_song(&mut self, song: &Arc<MediaViewModel>) {
        self.grouping
            .add_song(song, &|artist| Arc::new(ArtistViewModel::new(artist)));
    }

    /// The artists `song` was grouped under (`SongsToArtists[song]`).
    #[must_use]
    pub fn artists_of(&self, song: &Arc<MediaViewModel>) -> Vec<Arc<ArtistViewModel>> {
        self.grouping
            .artists_of(song)
            .map(<[Arc<ArtistViewModel>]>::to_vec)
            .unwrap_or_default()
    }

    /// Every artist, keyed by artist key (`Artists`).
    #[must_use]
    pub fn artists(&self) -> Vec<(String, Arc<ArtistViewModel>)> {
        self.grouping.artists()
    }

    /// The artist with `key`, if any (`Artists[key]`).
    #[must_use]
    pub fn artist(&self, key: &str) -> Option<Arc<ArtistViewModel>> {
        self.grouping
            .artists()
            .into_iter()
            .find(|(candidate, _)| candidate == key)
            .map(|(_, artist)| artist)
    }

    /// The existing artists named by `tag`, with the unknown placeholder for anything not seen yet
    /// (`ParseArtists`).
    #[must_use]
    pub fn parse_artists(&self, tag: &str) -> Vec<Arc<ArtistViewModel>> {
        self.grouping.parse_artists(tag)
    }

    /// Removes `song` from `artists` (`Remove`), dropping any artist left with no songs.
    pub fn remove(&mut self, song: &Arc<MediaViewModel>, artists: &[Arc<ArtistViewModel>]) {
        self.grouping.remove(song, artists);
    }

    /// The artist key for a name (`GetArtistKey`).
    #[must_use]
    pub fn key(name: &str) -> String {
        crate::library::grouping::artist_key(name)
    }
}

impl Default for ArtistViewModelFactory {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for ArtistViewModelFactory {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ArtistViewModelFactory")
            .field("artists", &self.grouping.artists().len())
            .finish_non_exhaustive()
    }
}
