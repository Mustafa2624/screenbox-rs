//! The entity seam between the library pipeline and the view models.
//!
//! `MusicLibrary<S, A, R>` is generic over its entities, and the concrete types (`MediaViewModel`,
//! `AlbumViewModel`, `ArtistViewModel`) arrive in P5-B3. The pipeline therefore works through three traits plus a
//! factory:
//!
//! - [`LibraryMediaEntity`] is what a song or a video must expose: a location (for the snapshot's index), a display
//!   name, its metadata, when it was added, and the album/artist links the grouping pass sets.
//! - [`LibraryAlbum`]/[`LibraryArtist`] are the grouping targets: name, key-relevant fields, and their related-song
//!   list, which the grouping pass appends to.
//! - [`LibraryEntityFactory`] creates them, including the two unknown placeholders that must stay the same handle
//!   for the life of a snapshot.
//!
//! # Why `set_album`/`set_artists` rather than returning a new entity
//!
//! Upstream mutates the canonical entity (`song.Album = albumFactory.SongsToAlbums[song]`). ADR-0004 says a canonical
//! media entity is never cloned, so the port does the same thing through interior mutability: the entity is shared
//! as `Arc` and the grouping pass writes its links. The traits are `Send + Sync` because a scan job runs on a worker
//! thread and hands its finished snapshot to the UI thread.
//!
//! [`MediaInfo`]: crate::models::MediaInfo

use std::sync::Arc;

use crate::models::MediaInfo;
use crate::models::library::{Located, Named};
use crate::time::DateTimeOffset;

/// A song or video entity the library pipeline can build a snapshot from.
///
/// The supertraits are not incidental: [`Located`] drives `MusicLibrary::find_song_by_location`,
/// [`Named`] drives search, and `Send + Sync` is what lets a fetch job run off the UI thread.
pub trait LibraryMediaEntity: Located + Named + Send + Sync + 'static {
    /// The parsed metadata (`MediaViewModel.MediaInfo`).
    fn media_info(&self) -> &MediaInfo;

    /// When the item entered the library (`MediaViewModel.DateAdded`).
    fn date_added(&self) -> DateTimeOffset;

    /// Sets the album the item belongs to (`MediaViewModel.Album`).
    fn set_album(&self, album: Option<Arc<Self::Album>>);

    /// Replaces the artists the item belongs to (`MediaViewModel.Artists`).
    fn set_artists(&self, artists: Vec<Arc<Self::Artist>>);

    /// The album the item belongs to, when the grouping pass has run.
    fn album(&self) -> Option<Arc<Self::Album>>;

    /// The artists the item belongs to, in tag order.
    fn artists(&self) -> Vec<Arc<Self::Artist>>;

    /// The album entity type (`AlbumViewModel`).
    type Album: LibraryAlbum<Self>;

    /// The artist entity type (`ArtistViewModel`).
    type Artist: LibraryArtist<Self>;
}

/// An album entity the grouping pass fills (`AlbumViewModel`).
///
/// The key rules (`GetAlbumKey`) are pure functions in [`super::grouping`]; the trait only has to expose the fields
/// they read and the related-song list they append to.
pub trait LibraryAlbum<S: ?Sized>: Send + Sync + 'static {
    /// The album name (`AlbumViewModel.Name`); may be empty for the unknown album.
    fn name(&self) -> &str;

    /// The album artist (`AlbumViewModel.ArtistName`/the private `_albumArtist`).
    fn album_artist(&self) -> &str;

    /// The release year (`AlbumViewModel.Year`); `None` when unknown.
    fn year(&self) -> Option<u32>;

    /// Records the year the first time it is known (`Year ??= year`).
    fn set_year_if_missing(&self, year: u32);

    /// When the album entered the library, used for "recently added" ordering (`AlbumViewModel.DateAdded`).
    fn date_added(&self) -> DateTimeOffset;

    /// Moves `date_added` earlier when `candidate` is earlier (`UpdateAlbumDateAdded`).
    fn update_date_added(&self, candidate: DateTimeOffset);

    /// Appends a song to the album (`RelatedSongs.Add`).
    fn add_related_song(&self, song: Arc<S>);

    /// Removes a song from the album (`RelatedSongs.Remove`).
    fn remove_related_song(&self, song: &Arc<S>);

    /// How many songs the album has (`RelatedSongs.Count`).
    fn related_song_count(&self) -> usize;

    /// Recomputes the album's display artist after its songs changed (`UpdateProperties`).
    ///
    /// Upstream picks the first song's `MainArtist`, falling back to its artist tag; the caller passes the value the
    /// album should show so the trait stays free of the entity's own accessors.
    fn set_display_artist(&self, artist: Option<&str>);
}

/// An artist entity the grouping pass fills (`ArtistViewModel`).
pub trait LibraryArtist<S: ?Sized>: Send + Sync + 'static {
    /// The artist name (`ArtistViewModel.Name`); may be empty for the unknown artist.
    fn name(&self) -> &str;

    /// Appends a song to the artist (`RelatedSongs.Add`).
    fn add_related_song(&self, song: Arc<S>);

    /// Removes a song from the artist (`RelatedSongs.Remove`).
    fn remove_related_song(&self, song: &Arc<S>);

    /// How many songs the artist has (`RelatedSongs.Count`).
    fn related_song_count(&self) -> usize;
}

/// Creates the entities a library snapshot is made of (`MediaViewModelFactory` + the two grouping factories).
///
/// One factory instance is used per fetch, which is how upstream gets fresh grouping state for every scan
/// (`new AlbumViewModelFactory()` inside `FetchMusicAsync`).
pub trait LibraryEntityFactory: Send + Sync + 'static {
    /// The song/video entity type (`MediaViewModel`).
    type Song: LibraryMediaEntity<Album = Self::Album, Artist = Self::Artist>;
    /// The album entity type (`AlbumViewModel`).
    type Album: LibraryAlbum<Self::Song>;
    /// The artist entity type (`ArtistViewModel`).
    type Artist: LibraryArtist<Self::Song>;
    /// The video entity type; the same canonical type as [`Self::Song`] upstream.
    type Video: LibraryMediaEntity<Album = Self::Album, Artist = Self::Artist>;

    /// Creates a song from a scanned record, including its metadata (`new MediaViewModel(source, mediaInfo)`).
    fn create_song(&self, record: &super::records::LibrarySongRecord) -> Arc<Self::Song>;

    /// Creates a video from a scanned record.
    fn create_video(&self, record: &super::records::LibraryVideoRecord) -> Arc<Self::Video>;

    /// Creates an album (`new AlbumViewModel(album, artist)`).
    fn create_album(&self, album: &str, album_artist: &str) -> Arc<Self::Album>;

    /// Creates an artist (`new ArtistViewModel(artist)`).
    fn create_artist(&self, artist: &str) -> Arc<Self::Artist>;

    /// The album placeholder for songs with no album tag (`AlbumViewModelFactory.UnknownAlbum`).
    ///
    /// Must return the same handle on every call: callers compare against
    /// `MusicLibrary::unknown_album()` by identity.
    fn unknown_album(&self) -> Arc<Self::Album>;

    /// The artist placeholder for songs with no artist tag (`ArtistViewModelFactory.UnknownArtist`).
    fn unknown_artist(&self) -> Arc<Self::Artist>;
}
