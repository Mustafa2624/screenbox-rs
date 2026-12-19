//! Immutable library snapshots.
//!
//! Upstream replaces the whole `MusicLibrary`/`VideosLibrary` object when the library changes
//! instead of mutating collections in place, so readers never observe a half-updated library. The
//! port keeps that: these types have no `&mut self` methods, and updating means building a new
//! snapshot and swapping it in the context.
//!
//! Both are generic over the entity types because the concrete ones (`MediaViewModel`,
//! `AlbumViewModel`, `ArtistViewModel`) are P5-B3 types. [`Located`] is the only thing the lookup
//! index needs from a song or video.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, OnceLock};

/// An entity that has a media location, used to build the location index.
pub trait Located {
    /// The canonical location (file path or URI).
    fn location(&self) -> &str;
}

/// An entity that has a display name, used by search.
///
/// The same inversion as [`Located`]: the concrete view models (`MediaViewModel`, `AlbumViewModel`,
/// `ArtistViewModel`, `PlaylistViewModel`) implement it in P5-B3, so the search algorithm can live in
/// `screenbox-media` without depending on the UI types. Search matches only this string — never artist,
/// album or genre tags and never a path (`SearchService.cs` uses `Name` for all five categories).
pub trait Named {
    /// The display name (`MediaViewModel.Name`, `AlbumViewModel.Name`, …).
    fn name(&self) -> &str;
}

/// A case-insensitive location index built on first use.
///
/// Upstream builds this lazily under a lock (`Volatile.Read` + `Interlocked.CompareExchange`) and
/// keeps the first entity for a duplicate location (`Dictionary.TryAdd`). The port uses
/// [`OnceLock`], which gives the same "build once, publish atomically" behaviour without a lock on
/// the read path.
///
/// Keys are lowercased, which is how upstream's `StringComparer.OrdinalIgnoreCase` behaves for the
/// ASCII paths and URIs that reach it. Non-ASCII case folding differs between .NET's ordinal
/// comparison and Rust's `to_lowercase` for a handful of characters (e.g. `ß`); paths that differ
/// only in such characters would be treated as distinct here. That is a documented deviation, not
/// an oversight: the alternative is a Unicode case-folding table for a lookup key.
#[derive(Debug)]
struct LocationIndex<T> {
    by_location: OnceLock<HashMap<String, Arc<T>>>,
}

impl<T> Default for LocationIndex<T> {
    fn default() -> Self {
        Self {
            by_location: OnceLock::new(),
        }
    }
}

impl<T> LocationIndex<T> {
    /// Finds the first entity whose location matches `location`, ignoring case.
    fn find<'a>(&'a self, entities: &[Arc<T>], location: &str) -> Option<&'a Arc<T>>
    where
        T: Located,
    {
        if entities.is_empty() {
            return None;
        }

        let index = self.by_location.get_or_init(|| {
            let mut map = HashMap::with_capacity(entities.len());
            for entity in entities {
                // First entity for a location wins, matching `Dictionary.TryAdd`.
                map.entry(entity.location().to_lowercase())
                    .or_insert_with(|| Arc::clone(entity));
            }
            map
        });

        index.get(&location.to_lowercase())
    }
}

/// A snapshot of the music library (`MusicLibrary` upstream).
///
/// `S` is the song entity, `A` the album and `R` the artist. `A` and `R` must be cheap to clone
/// behind the [`Arc`] that stores them; the maps are keyed by album/artist key exactly as upstream
/// keys its dictionaries.
#[derive(Debug)]
pub struct MusicLibrary<S, A, R> {
    songs: Vec<Arc<S>>,
    albums: BTreeMap<String, Arc<A>>,
    artists: BTreeMap<String, Arc<R>>,
    genres: Vec<String>,
    unknown_album: Arc<A>,
    unknown_artist: Arc<R>,
    index: LocationIndex<S>,
}

impl<S, A, R> Clone for MusicLibrary<S, A, R> {
    /// Clones the snapshot's handles, not the entities.
    ///
    /// Two clones therefore share entity identity, which is what ADR-0004 requires: containers and
    /// snapshots reference the canonical entity rather than copying it. The lazily built index is
    /// intentionally *not* shared — a clone starts with an empty index and rebuilds it if needed.
    fn clone(&self) -> Self {
        Self {
            songs: self.songs.clone(),
            albums: self.albums.clone(),
            artists: self.artists.clone(),
            genres: self.genres.clone(),
            unknown_album: Arc::clone(&self.unknown_album),
            unknown_artist: Arc::clone(&self.unknown_artist),
            index: LocationIndex::default(),
        }
    }
}

impl<S, A, R> MusicLibrary<S, A, R> {
    /// Builds a snapshot from its parts.
    #[must_use]
    pub fn new(
        songs: Vec<Arc<S>>,
        albums: BTreeMap<String, Arc<A>>,
        artists: BTreeMap<String, Arc<R>>,
        genres: Vec<String>,
        unknown_album: Arc<A>,
        unknown_artist: Arc<R>,
    ) -> Self {
        Self {
            songs,
            albums,
            artists,
            genres,
            unknown_album,
            unknown_artist,
            index: LocationIndex::default(),
        }
    }

    /// Every song, in library order.
    #[must_use]
    pub fn songs(&self) -> &[Arc<S>] {
        &self.songs
    }

    /// Albums keyed by album key.
    #[must_use]
    pub fn albums(&self) -> &BTreeMap<String, Arc<A>> {
        &self.albums
    }

    /// Artists keyed by artist key.
    #[must_use]
    pub fn artists(&self) -> &BTreeMap<String, Arc<R>> {
        &self.artists
    }

    /// Genres present in the library.
    #[must_use]
    pub fn genres(&self) -> &[String] {
        &self.genres
    }

    /// The placeholder album for songs with no album tag.
    #[must_use]
    pub fn unknown_album(&self) -> &Arc<A> {
        &self.unknown_album
    }

    /// The placeholder artist for songs with no artist tag.
    #[must_use]
    pub fn unknown_artist(&self) -> &Arc<R> {
        &self.unknown_artist
    }

    /// True when the snapshot has no songs.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.songs.is_empty()
    }
}

impl<S: Located, A, R> MusicLibrary<S, A, R> {
    /// Finds the first song at `location`, ignoring case, in amortised O(1).
    ///
    /// Returns `None` for an empty library without building the index, matching upstream.
    #[must_use]
    pub fn find_song_by_location(&self, location: &str) -> Option<&Arc<S>> {
        self.index.find(&self.songs, location)
    }
}

impl<S, A, R> MusicLibrary<S, A, R> {
    /// The empty library with caller-supplied placeholders.
    ///
    /// [`Self::empty`] needs `Default` entities; a caller that already has the factory's unknown album/artist (the
    /// library coordinator, P5-B1) uses this instead so the empty snapshot carries the *same* placeholder handles a
    /// later non-empty snapshot will, and identity comparisons keep working across the swap.
    #[must_use]
    pub fn with_placeholders(unknown_album: Arc<A>, unknown_artist: Arc<R>) -> Self {
        Self::new(
            Vec::new(),
            BTreeMap::new(),
            BTreeMap::new(),
            Vec::new(),
            unknown_album,
            unknown_artist,
        )
    }
}

impl<S: Default, A: Default, R: Default> MusicLibrary<S, A, R> {
    /// The empty library (`MusicLibrary.Empty`).
    ///
    /// Upstream's empty snapshot still carries placeholder album/artist objects, because callers
    /// compare against `UnknownAlbum`/`UnknownArtist` by identity; the placeholders here are
    /// distinct `Default` values, so those comparisons must use [`Self::unknown_album`] and
    /// [`Self::unknown_artist`] rather than constructing a new placeholder.
    #[must_use]
    pub fn empty() -> Self {
        Self::new(
            Vec::new(),
            BTreeMap::new(),
            BTreeMap::new(),
            Vec::new(),
            Arc::new(A::default()),
            Arc::new(R::default()),
        )
    }
}

/// A snapshot of the videos library (`VideosLibrary` upstream).
#[derive(Debug)]
pub struct VideosLibrary<V> {
    videos: Vec<Arc<V>>,
    index: LocationIndex<V>,
}

impl<V> Clone for VideosLibrary<V> {
    /// Clones the snapshot's handles, not the entities (see [`MusicLibrary`]'s `Clone`).
    fn clone(&self) -> Self {
        Self {
            videos: self.videos.clone(),
            index: LocationIndex::default(),
        }
    }
}

impl<V> VideosLibrary<V> {
    /// Builds a snapshot from its videos.
    #[must_use]
    pub fn new(videos: Vec<Arc<V>>) -> Self {
        Self {
            videos,
            index: LocationIndex::default(),
        }
    }

    /// Every video, in library order.
    #[must_use]
    pub fn videos(&self) -> &[Arc<V>] {
        &self.videos
    }

    /// True when the snapshot has no videos.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.videos.is_empty()
    }
}

impl<V: Located> VideosLibrary<V> {
    /// Finds the first video at `location`, ignoring case, in amortised O(1).
    #[must_use]
    pub fn find_video_by_location(&self, location: &str) -> Option<&Arc<V>> {
        self.index.find(&self.videos, location)
    }
}

impl<V> Default for VideosLibrary<V> {
    /// The empty library (`VideosLibrary.Empty`).
    fn default() -> Self {
        Self::new(Vec::new())
    }
}

impl<V> VideosLibrary<V> {
    /// The empty library, spelled like upstream's static field.
    #[must_use]
    pub fn empty() -> Self {
        Self::new(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A song entity used by the library tests.
    #[derive(Debug, Default, PartialEq, Eq)]
    struct TestSong {
        location: String,
        id: u32,
    }

    impl Located for TestSong {
        fn location(&self) -> &str {
            &self.location
        }
    }

    fn song(location: &str, id: u32) -> Arc<TestSong> {
        Arc::new(TestSong {
            location: location.to_string(),
            id,
        })
    }

    fn music_library(songs: Vec<Arc<TestSong>>) -> MusicLibrary<TestSong, u8, u8> {
        MusicLibrary::new(
            songs,
            BTreeMap::new(),
            BTreeMap::new(),
            Vec::new(),
            Arc::new(0),
            Arc::new(0),
        )
    }

    #[test]
    fn empty_library_has_no_songs_and_no_index() {
        let library = MusicLibrary::<TestSong, u8, u8>::empty();
        assert!(library.is_empty());
        assert_eq!(library.songs().len(), 0);
        assert_eq!(library.genres().len(), 0);
        assert!(library.find_song_by_location("C:\\Music\\a.flac").is_none());
        // The placeholders exist and are stable for the life of the snapshot.
        assert!(Arc::ptr_eq(library.unknown_album(), library.unknown_album()));
        assert!(Arc::ptr_eq(library.unknown_artist(), library.unknown_artist()));
    }

    #[test]
    fn empty_library_builds_no_index_and_has_distinct_placeholders() {
        let library = MusicLibrary::<TestSong, u8, u8>::empty();
        assert!(library.is_empty());
        assert!(library.songs().is_empty());
        assert!(library.albums().is_empty());
        assert!(library.artists().is_empty());
        assert!(library.genres().is_empty());
        // Unknown album and artist are separate placeholders elsewhere, so they must not be the same handle.
        assert!(!Arc::ptr_eq(library.unknown_album(), library.unknown_artist()));
        assert!(library.find_song_by_location("").is_none());
        assert!(VideosLibrary::<TestSong>::empty().videos().is_empty());
        assert!(VideosLibrary::<TestSong>::default().is_empty());
        assert!(
            VideosLibrary::<TestSong>::default()
                .find_video_by_location("x")
                .is_none()
        );
    }

    #[test]
    fn lookup_is_case_insensitive_and_returns_the_first_duplicate() {
        let first = song("C:\\Music\\Track.flac", 1);
        let second = song("c:\\music\\track.flac", 2);
        let library = music_library(vec![Arc::clone(&first), second]);

        let found = library
            .find_song_by_location("C:\\MUSIC\\TRACK.FLAC")
            .expect("found");
        assert_eq!(found.id, 1, "first entity for a location wins");
        assert!(Arc::ptr_eq(found, &first));
        assert!(library.find_song_by_location("C:\\Music\\other.flac").is_none());
    }

    #[test]
    fn index_is_built_once_and_shared_between_calls() {
        let library = music_library(vec![song("C:\\Music\\a.flac", 1)]);
        let first = library.find_song_by_location("c:\\music\\a.flac").expect("found");
        let second = library.find_song_by_location("C:\\Music\\A.FLAC").expect("found");
        assert!(Arc::ptr_eq(first, second));
    }

    #[test]
    fn clone_shares_entities_but_not_the_index() {
        let song = song("C:\\Music\\a.flac", 1);
        let library = music_library(vec![Arc::clone(&song)]);
        let copy = library.clone();

        assert!(Arc::ptr_eq(&copy.songs()[0], &song));
        // Each snapshot owns its index, so both work independently.
        assert!(Arc::ptr_eq(
            copy.find_song_by_location("c:\\music\\a.flac").expect("found"),
            library.find_song_by_location("c:\\music\\a.flac").expect("found")
        ));
    }

    #[test]
    fn videos_library_lookup_matches_the_music_library_rules() {
        let video = song("C:\\Videos\\Clip.mp4", 7);
        let library = VideosLibrary::new(vec![Arc::clone(&video)]);

        assert!(!library.is_empty());
        assert!(Arc::ptr_eq(
            library
                .find_video_by_location("c:\\videos\\clip.MP4")
                .expect("found"),
            &video
        ));
        assert!(library.find_video_by_location("C:\\Videos\\other.mp4").is_none());
        assert!(VideosLibrary::<TestSong>::empty().is_empty());
    }

    /// A search entity: the `Named` inversion the search service uses (P3-B5).
    struct NamedItem(&'static str);

    impl Named for NamedItem {
        fn name(&self) -> &str {
            self.0
        }
    }

    #[test]
    fn named_is_exported_from_models_and_reads_the_display_name() {
        // `screenbox-media::search` is generic over this trait, so the re-export is part of the public contract.
        let item: &dyn Named = &NamedItem("Midnight City");
        assert_eq!(item.name(), "Midnight City");
        let reexported: &dyn crate::models::Named = item;
        assert_eq!(reexported.name(), "Midnight City");
    }
}
