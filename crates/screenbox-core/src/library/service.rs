//! Snapshot assembly: records → entities → `MusicLibrary`/`VideosLibrary` (`LibraryService`'s generic half).
//!
//! Upstream `LibraryService` both scans and assembles, because it can name `MediaViewModel`. The port splits that:
//! the platform half is [`crate::library::LibraryScanService`] (`screenbox-media`), and this type turns its records into entities and
//! a snapshot. It owns the grouping pass (`AlbumViewModelFactory`/`ArtistViewModelFactory`) and the genre
//! extraction, which are the parts with behaviour worth testing.
//!
//! # Order
//!
//! Songs keep the order the scanner produced, which is the folder order and then name order inside a folder — the
//! same order upstream's `CommonFileQuery.OrderByTitle` produces for the library query, with the port's
//! case-insensitive name ordering. The snapshot does not re-sort: the pages sort by `SongSortOrder` when they bind
//! (P5-B3), exactly as upstream's `SongsPageViewModel` does.
//!
//! # Album/artist wiring
//!
//! Every song is added to both groupings, then the entity's `album`/`artists` links are set from the grouping
//! result, and finally each album's display artist is recomputed (`song.Album.UpdateProperties()` in upstream's
//! loop). A cache hit takes the same path — upstream's cache branch does the same `AddSong` calls, just without
//! probing — so a warm start produces the identical snapshot shape.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::models::library::Located;
use crate::models::{MusicLibrary, VideosLibrary};

use super::entities::{LibraryAlbum, LibraryEntityFactory, LibraryMediaEntity};
use super::grouping::{AlbumGrouping, ArtistGrouping, album_display_artist, extract_genres};
use super::records::{LibrarySongRecord, LibraryVideoRecord};
use super::scanner::{LibraryError, MusicScanSnapshot, VideoScanSnapshot};

/// A music snapshot built by a factory `F` (`MusicLibrary<S, A, R>` for the factory's entity types).
pub type FactoryMusicLibrary<F> = MusicLibrary<
    <F as LibraryEntityFactory>::Song,
    <F as LibraryEntityFactory>::Album,
    <F as LibraryEntityFactory>::Artist,
>;

/// A videos snapshot built by a factory `F`.
pub type FactoryVideosLibrary<F> = VideosLibrary<<F as LibraryEntityFactory>::Video>;

/// Builds snapshots from scanned records (`LibraryService.FetchMusicAsync`'s assembly half).
///
/// One instance per fetch: the groupings are per-scan state, and upstream creates fresh factories for every call.
pub struct LibraryService<F: LibraryEntityFactory> {
    factory: F,
}

impl<F: LibraryEntityFactory> LibraryService<F> {
    /// Creates the builder over `factory`.
    pub fn new(factory: F) -> Self {
        Self { factory }
    }

    /// The entity factory.
    pub fn factory(&self) -> &F {
        &self.factory
    }

    /// Turns a music scan into a snapshot (`FetchMusicAsync`'s `new MusicLibrary(...)`).
    ///
    /// The factory's unknown album/artist placeholders become the snapshot's, and the same handles receive the
    /// untagged songs, so `unknown_album()`/`unknown_artist()` identity works for callers.
    ///
    /// # Errors
    ///
    /// Currently infallible; the `Result` keeps the shape of the fetch path, whose scan can fail.
    pub fn build_music(&self, snapshot: &MusicScanSnapshot) -> Result<FactoryMusicLibrary<F>, LibraryError> {
        let unknown_album = self.factory.unknown_album();
        let unknown_artist = self.factory.unknown_artist();
        let mut albums = AlbumGrouping::new(Arc::clone(&unknown_album));
        let mut artists = ArtistGrouping::new(Arc::clone(&unknown_artist));
        let mut songs = Vec::with_capacity(snapshot.songs.len());

        for record in &snapshot.songs {
            let song = self.factory.create_song(record);
            albums.add_song(&song, &|album, artist| self.factory.create_album(album, artist));
            artists.add_song(&song, &|artist| self.factory.create_artist(artist));

            let album = albums.album_of(&song).cloned();
            let artist_list = artists
                .artists_of(&song)
                .map(<[Arc<F::Artist>]>::to_vec)
                .unwrap_or_default();
            song.set_album(album);
            song.set_artists(artist_list);
            songs.push(song);
        }

        // `song.Album.UpdateProperties()`: every album recomputes its display artist from its first song.
        for (_, album) in albums.albums() {
            let first = songs
                .iter()
                .find(|song| {
                    song.album()
                        .is_some_and(|candidate| Arc::ptr_eq(&candidate, &album))
                })
                .cloned();
            let artist = album_display_artist(album.album_artist(), first.as_deref());
            album.set_display_artist(Some(artist.as_str()));
        }

        let album_map: BTreeMap<String, Arc<F::Album>> = albums.albums().into_iter().collect();
        let artist_map: BTreeMap<String, Arc<F::Artist>> = artists.artists().into_iter().collect();
        let genres = extract_genres(&songs);

        Ok(MusicLibrary::new(
            songs,
            album_map,
            artist_map,
            genres,
            unknown_album,
            unknown_artist,
        ))
    }

    /// Turns a videos scan into a snapshot (`new VideosLibrary(videos)`).
    ///
    /// # Errors
    ///
    /// Currently infallible; see [`Self::build_music`].
    pub fn build_videos(
        &self,
        snapshot: &VideoScanSnapshot,
    ) -> Result<FactoryVideosLibrary<F>, LibraryError> {
        let videos: Vec<Arc<F::Video>> = snapshot
            .videos
            .iter()
            .map(|record| self.factory.create_video(record))
            .collect();
        Ok(VideosLibrary::new(videos))
    }

    /// The music cache rows for `snapshot`'s entities, ready for `DatabaseService::save_music_cache`.
    ///
    /// Upstream builds these from the finished view models (`CacheSongsAsync`), not from the scan records, because a
    /// grouping pass can change the title. The port's entities expose the same fields, so the rows are read back from
    /// them.
    #[must_use]
    pub fn music_cache_rows(
        &self,
        library: &FactoryMusicLibrary<F>,
    ) -> Vec<crate::models::MusicCacheRecordDto> {
        library
            .songs()
            .iter()
            .map(|song| song_cache_row(song.as_ref()))
            .collect()
    }

    /// The video cache rows for `library` (`CacheVideosAsync`).
    #[must_use]
    pub fn video_cache_rows(
        &self,
        library: &VideosLibrary<F::Video>,
    ) -> Vec<crate::models::VideoCacheRecordDto> {
        library
            .videos()
            .iter()
            .map(|video| video_cache_row(video.as_ref()))
            .collect()
    }
}

fn song_cache_row<S: LibraryMediaEntity>(song: &S) -> crate::models::MusicCacheRecordDto {
    let info = song.media_info();
    let music = &info.music_properties;
    crate::models::MusicCacheRecordDto {
        path: song.location().to_string(),
        title: song.name().to_string(),
        date_added: song.date_added(),
        duration: music.duration,
        year: music.year,
        artist: music.artist.clone(),
        album: music.album.clone(),
        album_artist: music.album_artist.clone(),
        composers: music.composers.clone(),
        genre: music.genre.clone(),
        track_number: music.track_number,
        bitrate: music.bitrate,
    }
}

fn video_cache_row<V: LibraryMediaEntity>(video: &V) -> crate::models::VideoCacheRecordDto {
    let info = video.media_info();
    let properties = &info.video_properties;
    crate::models::VideoCacheRecordDto {
        path: video.location().to_string(),
        title: video.name().to_string(),
        date_added: video.date_added(),
        duration: properties.duration,
        year: properties.year,
        subtitle: properties.subtitle.clone(),
        producers: properties.producers.clone(),
        writers: properties.writers.clone(),
        width: properties.width,
        height: properties.height,
        video_bitrate: properties.bitrate,
    }
}

/// The album a song ended up in, for callers that need it after a build (recent-items relinking, P5-B2).
#[must_use]
pub fn song_album<S: LibraryMediaEntity>(song: &S) -> Option<Arc<S::Album>> {
    song.album()
}

/// The display name of a song's album, if it has one.
#[must_use]
pub fn song_album_name<S: LibraryMediaEntity>(song: &S) -> Option<String> {
    song.album().map(|album| album.name().to_string())
}

/// A record's location, used to compare a scan against the cached set.
#[must_use]
pub fn record_locations(records: &[LibrarySongRecord]) -> Vec<&str> {
    records.iter().map(|record| record.path.as_str()).collect()
}

/// A video record's location.
#[must_use]
pub fn video_record_locations(records: &[LibraryVideoRecord]) -> Vec<&str> {
    records.iter().map(|record| record.path.as_str()).collect()
}

#[allow(dead_code)]
fn assert_album_trait_is_object_safe_where_needed<A: LibraryAlbum<Arc<dyn Located>>>(_: &A) {}
