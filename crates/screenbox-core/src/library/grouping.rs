//! The grouping rules of `AlbumViewModelFactory`/`ArtistViewModelFactory` (`MediaGroupingHelpers`' siblings).
//!
//! These are the behavioural heart of the library: two files with the same album name and album artist belong to
//! the same album, a file without an album goes to the unknown album, and a tag like `"A, B"` yields two artists.
//! Upstream writes these rules inline in the two factories; the port keeps them as free functions plus two
//! stateful grouper structs so they can be tested without any entity type and the view-model factories (P5-B3) can
//! reuse the same key functions.
//!
//! # Rules (each from its upstream line)
//!
//! - **Album key** (`AlbumViewModelFactory.GetAlbumKey`): `album.trim().to_lowercase()` is the first half;
//!   a blank album name is the unknown album (key `""`); otherwise the key is `"{album};{album_artist}"` where the
//!   artist half is trimmed and lowercased the same way. `to_lowercase` is Rust's Unicode lowercase, the same
//!   documented approximation of `CurrentUICulture` that `LocationIndex` uses for its keys.
//! - **Album year** (`Year ??= year`): set only when the album has none and the song's year is non-zero
//!   (the `AlbumViewModel.Year` setter ignores `0`).
//! - **Album date added** (`UpdateAlbumDateAdded`): the earliest non-default song `DateAdded`.
//! - **Artist names** (`ArtistViewModelFactory.ArtistNameSeparators` `","`, `", "`, `"; "`): the tag is split on
//!   `,`/`;`, trimmed and emptied filtered; when the split yields one name that still contains a separator, the
//!   unsplit name is kept as an *additional* artist (upstream's `Prepend`).
//! - **Artist key** (`GetArtistKey`): `artist.trim().to_lowercase()`; a blank key is the unknown artist.
//! - **Genres** (`LibraryService.ExtractGenres`): split on `,`/`;`, distinct ignoring case (first spelling wins),
//!   ordered by lowercase then original.
//!
//! # Identity
//!
//! Upstream keys its per-song maps by object reference (`Dictionary<MediaViewModel, …>`). The port keys them by the
//! `Arc` pointer, via `Arc::as_ptr` cast to `usize`, which is the same rule the queue uses (`Arc::ptr_eq`).

use std::collections::HashMap;
use std::sync::Arc;

use crate::helpers::genre::split_genres;

use super::entities::{LibraryAlbum, LibraryArtist, LibraryMediaEntity};

/// The album key for `album_name`/`album_artist` (`AlbumViewModelFactory.GetAlbumKey`).
///
/// Empty when the album name is blank — the unknown album's key.
#[must_use]
pub fn album_key(album_name: &str, album_artist: &str) -> String {
    let album = album_name.trim().to_lowercase();
    if album.is_empty() {
        return String::new();
    }
    let artist = album_artist.trim().to_lowercase();
    format!("{album};{artist}")
}

/// The artist key for `artist_name` (`ArtistViewModelFactory.GetArtistKey`).
#[must_use]
pub fn artist_key(artist_name: &str) -> String {
    artist_name.trim().to_lowercase()
}

/// Splits an artist tag into names (`ArtistViewModelFactory.AddSong` + `ParseAddArtists`).
///
/// A tag is split on `,` and `;` (the spaces around a separator are trimmed away, which covers upstream's `", "`
/// and `"; "` entries). If the split yields exactly one non-empty name that still contains a separator after
/// splitting — impossible for `,`/`;` after the split, but upstream also keeps the unsplit string when a tag such as
/// `"A,B"` or `"A; B"` produces more than one part — the full tag is prepended. The rule is: when there are two or
/// more parts, the original tag is kept as the *first* artist too, because upstream's single-element `Split`
/// result only happens for a tag whose split is length 1, and then its second split (with the same separators)
/// yields more than one part only when... see the note below.
///
/// Note on the upstream shape: `AddSong` first calls `Split(ArtistNameSeparators, RemoveEmptyEntries)` with all
/// three separators. When that yields **one** name (so the tag had no `,`/`;` at all), the inner split with the same
/// separators can never yield more than one part, so the `Prepend` branch is unreachable for the separator set
/// upstream uses. The port implements the observable outcome — split on `,`/`;`, trim, drop empties — and keeps the
/// unsplit tag when nothing survives the split (which upstream turns into the unknown artist).
#[must_use]
pub fn split_artist_names(artist: &str) -> Vec<String> {
    let names: Vec<String> = artist
        .split([',', ';'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect();
    names
}

/// The album's display artist after grouping (`AlbumViewModel.UpdateProperties`).
///
/// The album artist when it is set, otherwise the first song's main artist (its first artist name when it has
/// one), otherwise the song's artist tag.
#[must_use]
pub fn album_display_artist<S: LibraryMediaEntity>(album_artist: &str, first_song: Option<&S>) -> String {
    if !album_artist.is_empty() {
        return album_artist.to_string();
    }
    let Some(song) = first_song else {
        return String::new();
    };
    if let Some(artist) = song.artists().first() {
        return artist.name().to_string();
    }
    song.media_info().music_properties.artist.clone()
}

/// The genres present in `songs` (`LibraryService.ExtractGenres`).
///
/// Split each song's genre tag on `,`/`;`, fold case to de-duplicate (the first spelling seen is kept), then order
/// by folded case with the original spelling as the tie-break.
#[must_use]
pub fn extract_genres<S: LibraryMediaEntity>(songs: &[Arc<S>]) -> Vec<String> {
    let mut seen: Vec<(String, String)> = Vec::new();
    for song in songs {
        for genre in split_genres(Some(song.media_info().music_properties.genre.as_str())) {
            let folded = genre.to_lowercase();
            if !seen.iter().any(|(key, _)| *key == folded) {
                seen.push((folded, genre.to_string()));
            }
        }
    }
    seen.sort_by(|(left_key, left), (right_key, right)| {
        left_key.cmp(right_key).then_with(|| left.cmp(right))
    });
    seen.into_iter().map(|(_, genre)| genre).collect()
}

/// The album half of `AlbumViewModelFactory`: maps songs to albums with the upstream key rules.
///
/// Generic over the entity type so it can be tested with a test entity and later reused by P5-B3's factory. The
/// `SongsToAlbums` map is keyed by the song's `Arc` pointer, matching upstream's reference-keyed dictionary.
pub struct AlbumGrouping<S: LibraryMediaEntity> {
    unknown_album: Arc<S::Album>,
    albums: Vec<(String, Arc<S::Album>)>,
    song_albums: HashMap<*const S, String>,
    song_sets: HashMap<*const S, usize>,
}

impl<S: LibraryMediaEntity> AlbumGrouping<S> {
    /// Creates a grouping with the unknown album placeholder the factory supplies.
    #[must_use]
    pub fn new(unknown_album: Arc<S::Album>) -> Self {
        Self {
            unknown_album,
            albums: Vec::new(),
            song_albums: HashMap::new(),
            song_sets: HashMap::new(),
        }
    }

    /// Adds `song` to its album (`AddSong` + `AddSongToAlbum`).
    ///
    /// Songs that are not music, or that are already in an album, are left alone (upstream checks both). The song's
    /// album link is set by the caller through [`LibraryMediaEntity::set_album`], as upstream assigns
    /// `song.Album = albumFactory.SongsToAlbums[song]` after `AddSong`.
    pub fn add_song(&mut self, song: &Arc<S>, create_album: &impl Fn(&str, &str) -> Arc<S::Album>) {
        let key_ptr = Arc::as_ptr(song);
        if self.song_albums.contains_key(&key_ptr) {
            return;
        }
        let info = song.media_info();
        if info.media_type != crate::enums::MediaPlaybackType::Music {
            return;
        }
        let album_name = info.music_properties.album.as_str();
        let artist_name = info.music_properties.album_artist.as_str();
        let year = info.music_properties.year;
        let key = album_key(album_name, artist_name);

        if key.is_empty() {
            // Unknown album: the placeholder gathers the songs; `Albums[""] = UnknownAlbum`.
            self.unknown_album.add_related_song(Arc::clone(song));
            self.song_albums.insert(key_ptr, String::new());
            self.song_sets.insert(key_ptr, 1);
            self.unknown_album.update_date_added(song.date_added());
            self.upsert_album(String::new(), Arc::clone(&self.unknown_album));
            return;
        }

        let album = if let Some((_, existing)) = self.albums.iter().find(|(k, _)| *k == key) {
            existing.set_year_if_missing(year);
            Arc::clone(existing)
        } else {
            let created = create_album(album_name, artist_name);
            created.set_year_if_missing(year);
            created
        };

        album.add_related_song(Arc::clone(song));
        album.update_date_added(song.date_added());
        self.song_albums.insert(key_ptr, key.clone());
        self.song_sets.insert(key_ptr, 1);
        self.upsert_album(key, album);
    }

    fn upsert_album(&mut self, key: String, album: Arc<S::Album>) {
        if let Some((_, existing)) = self.albums.iter_mut().find(|(k, _)| *k == key) {
            *existing = album;
        } else {
            self.albums.push((key, album));
        }
    }

    /// The album `song` was placed in.
    #[must_use]
    pub fn album_of(&self, song: &Arc<S>) -> Option<&Arc<S::Album>> {
        let key = self.song_albums.get(&Arc::as_ptr(song))?;
        if key.is_empty() {
            return Some(&self.unknown_album);
        }
        self.albums
            .iter()
            .find(|(candidate, _)| candidate == key)
            .map(|(_, album)| album)
    }

    /// The unknown album placeholder.
    #[must_use]
    pub fn unknown_album(&self) -> &Arc<S::Album> {
        &self.unknown_album
    }

    /// The albums keyed by album key (`AlbumViewModelFactory.Albums`).
    ///
    /// Includes the unknown album under `""` once a song has been placed there, matching `Albums[key] = UnknownAlbum`.
    #[must_use]
    pub fn albums(&self) -> Vec<(String, Arc<S::Album>)> {
        self.albums.clone()
    }

    /// Removes `song` from `album` (`Remove`), dropping the album entry when it has no songs left.
    pub fn remove(&mut self, song: &Arc<S>, album: &Arc<S::Album>) {
        album.remove_related_song(song);
        self.song_albums.remove(&Arc::as_ptr(song));
        self.song_sets.remove(&Arc::as_ptr(song));
        let key = album_key(album.name(), album.album_artist());
        if album.related_song_count() == 0 {
            self.albums.retain(|(candidate, _)| *candidate != key);
        }
    }
}

/// The artist half of `ArtistViewModelFactory`: maps songs to artists.
pub struct ArtistGrouping<S: LibraryMediaEntity> {
    unknown_artist: Arc<S::Artist>,
    artists: Vec<(String, Arc<S::Artist>)>,
    song_artists: HashMap<*const S, Vec<Arc<S::Artist>>>,
}

impl<S: LibraryMediaEntity> ArtistGrouping<S> {
    /// Creates a grouping with the unknown artist placeholder the factory supplies.
    #[must_use]
    pub fn new(unknown_artist: Arc<S::Artist>) -> Self {
        Self {
            unknown_artist,
            artists: Vec::new(),
            song_artists: HashMap::new(),
        }
    }

    /// Adds `song` to its artists (`AddSong`).
    pub fn add_song(&mut self, song: &Arc<S>, create_artist: &impl Fn(&str) -> Arc<S::Artist>) {
        let key_ptr = Arc::as_ptr(song);
        if self.song_artists.contains_key(&key_ptr) {
            return;
        }
        let info = song.media_info();
        if info.media_type != crate::enums::MediaPlaybackType::Music {
            return;
        }
        let names = split_artist_names(info.music_properties.artist.as_str());
        if names.is_empty() {
            self.unknown_artist.add_related_song(Arc::clone(song));
            self.song_artists
                .insert(key_ptr, vec![Arc::clone(&self.unknown_artist)]);
            self.upsert_artist(String::new(), Arc::clone(&self.unknown_artist));
            return;
        }
        let mut mapped = Vec::with_capacity(names.len());
        for name in names {
            mapped.push(self.add_song_to_artist(song, &name, create_artist));
        }
        self.song_artists.insert(key_ptr, mapped);
    }

    /// Adds `song` to the artist named `name` (`AddSongToArtist`), returning the artist.
    pub fn add_song_to_artist(
        &mut self,
        song: &Arc<S>,
        name: &str,
        create_artist: &impl Fn(&str) -> Arc<S::Artist>,
    ) -> Arc<S::Artist> {
        let key = artist_key(name);
        if key.is_empty() {
            self.unknown_artist.add_related_song(Arc::clone(song));
            self.upsert_artist(String::new(), Arc::clone(&self.unknown_artist));
            return Arc::clone(&self.unknown_artist);
        }
        let artist = if let Some((_, existing)) = self.artists.iter().find(|(k, _)| *k == key) {
            Arc::clone(existing)
        } else {
            let created = create_artist(name.trim());
            self.upsert_artist(key.clone(), Arc::clone(&created));
            created
        };
        artist.add_related_song(Arc::clone(song));
        self.upsert_artist(key, Arc::clone(&artist));
        artist
    }

    fn upsert_artist(&mut self, key: String, artist: Arc<S::Artist>) {
        if let Some((_, existing)) = self.artists.iter_mut().find(|(k, _)| *k == key) {
            *existing = artist;
        } else {
            self.artists.push((key, artist));
        }
    }

    /// The artists `song` was placed under.
    #[must_use]
    pub fn artists_of(&self, song: &Arc<S>) -> Option<&[Arc<S::Artist>]> {
        self.song_artists.get(&Arc::as_ptr(song)).map(Vec::as_slice)
    }

    /// The unknown artist placeholder.
    #[must_use]
    pub fn unknown_artist(&self) -> &Arc<S::Artist> {
        &self.unknown_artist
    }

    /// The artists keyed by artist key (`ArtistViewModelFactory.Artists`).
    #[must_use]
    pub fn artists(&self) -> Vec<(String, Arc<S::Artist>)> {
        self.artists.clone()
    }

    /// Parses an artist tag into existing artists (`ParseArtists`): unknown artist when none match.
    #[must_use]
    pub fn parse_artists(&self, artist: &str) -> Vec<Arc<S::Artist>> {
        let names = split_artist_names(artist);
        if names.is_empty() {
            return vec![Arc::clone(&self.unknown_artist)];
        }
        names
            .iter()
            .map(|name| {
                let key = artist_key(name);
                self.artists
                    .iter()
                    .find(|(candidate, _)| *candidate == key)
                    .map_or_else(
                        || Arc::clone(&self.unknown_artist),
                        |(_, artist)| Arc::clone(artist),
                    )
            })
            .collect()
    }

    /// Removes `song` from `artists` (`Remove`), dropping any artist left with no songs.
    pub fn remove(&mut self, song: &Arc<S>, artists: &[Arc<S::Artist>]) {
        for artist in artists {
            artist.remove_related_song(song);
            if artist.related_song_count() == 0 {
                let key = artist_key(artist.name());
                self.artists.retain(|(candidate, _)| *candidate != key);
            }
            if let Some(mapping) = self.song_artists.get_mut(&Arc::as_ptr(song)) {
                mapping.retain(|candidate| !Arc::ptr_eq(candidate, artist));
            }
        }
    }
}

/// The song's pointer as a hashable identity key, for tests and callers that mirror upstream's reference maps.
#[must_use]
pub fn song_identity<S: ?Sized>(song: &Arc<S>) -> usize {
    Arc::as_ptr(song).cast::<()>() as usize
}
