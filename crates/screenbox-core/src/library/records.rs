//! The wire format between the scanner and the snapshot builder.
//!
//! Upstream builds `MediaViewModel` objects directly inside `LibraryService` and then hands them to
//! `AlbumViewModelFactory`/`ArtistViewModelFactory`. The port cannot do that: the entity types are P5-B3's, and the
//! scan itself runs in `screenbox-media`, which must not know about them. The scan therefore produces plain records
//! and the snapshot builder (which does own the factory) turns them into entities.
//!
//! A record is what a cache row or a metadata probe can supply. It is deliberately the same field set as
//! [`MusicCacheRecordDto`](crate::models::MusicCacheRecordDto)/[`VideoCacheRecordDto`](crate::models::VideoCacheRecordDto)
//! so a cache hit and a fresh probe are interchangeable, with one addition: [`LibrarySongRecord::artwork_uri`] and
//! [`LibraryVideoRecord::artwork_uri`], which the cache does not store (upstream re-derives artwork on demand).

use crate::time::{DateTimeOffset, TimeSpan};

/// One song as the scanner knows it (`MediaViewModel` fields the library snapshot needs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibrarySongRecord {
    /// Canonical file path.
    pub path: String,
    /// Display title (`MediaViewModel.Name`), already falling back to the file name.
    pub title: String,
    /// When the file entered the library (`DateAdded`); [`DateTimeOffset::MIN`] when unknown.
    pub date_added: DateTimeOffset,
    /// Track length.
    pub duration: TimeSpan,
    /// Release year; `0` when unknown.
    pub year: u32,
    /// Contributing artists, comma-joined as the tag held them.
    pub artist: String,
    /// Album name.
    pub album: String,
    /// Album artist.
    pub album_artist: String,
    /// Composers, comma-joined.
    pub composers: String,
    /// Genres, comma-joined.
    pub genre: String,
    /// One-based track number; `0` when unknown.
    pub track_number: u32,
    /// Bit rate in bits per second.
    pub bitrate: u32,
    /// Cover art location, when the file has one.
    pub artwork_uri: Option<String>,
}

impl LibrarySongRecord {
    /// Creates a record with only its path filled in, which is what a file that failed to probe becomes.
    ///
    /// Upstream keeps such a file in the library with a type-only `MediaInfo` (`LoadDetailsAsync` leaves the
    /// metadata empty when the probe returns nothing), so the song is still listed under the unknown album/artist
    /// rather than silently dropped.
    #[must_use]
    pub fn unprobed(path: impl Into<String>, title: impl Into<String>, date_added: DateTimeOffset) -> Self {
        Self {
            path: path.into(),
            title: title.into(),
            date_added,
            ..Self::default()
        }
    }
}

/// One video as the scanner knows it (`MediaViewModel` fields the library snapshot needs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryVideoRecord {
    /// Canonical file path.
    pub path: String,
    /// Display title, already falling back to the file name.
    pub title: String,
    /// When the file entered the library; [`DateTimeOffset::MIN`] when unknown.
    pub date_added: DateTimeOffset,
    /// Length.
    pub duration: TimeSpan,
    /// Release year; `0` when unknown.
    pub year: u32,
    /// Subtitle.
    pub subtitle: String,
    /// Producers, comma-joined.
    pub producers: String,
    /// Writers, comma-joined.
    pub writers: String,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Bit rate in bits per second.
    pub bitrate: u32,
    /// Cover art location, when the file has one.
    pub artwork_uri: Option<String>,
}

impl LibraryVideoRecord {
    /// Creates a record with only its path and title filled in (see [`LibrarySongRecord::unprobed`]).
    #[must_use]
    pub fn unprobed(path: impl Into<String>, title: impl Into<String>, date_added: DateTimeOffset) -> Self {
        Self {
            path: path.into(),
            title: title.into(),
            date_added,
            ..Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unprobed_records_keep_the_file_visible_with_no_tags() {
        let stamp = DateTimeOffset::from_utc_ticks(1, 0).expect("valid");
        let song = LibrarySongRecord::unprobed("/music/a.mp3", "a.mp3", stamp);
        assert_eq!(song.path, "/music/a.mp3");
        assert_eq!(song.title, "a.mp3");
        assert_eq!(song.date_added, stamp);
        assert!(song.artist.is_empty());
        assert_eq!(song.duration, TimeSpan::ZERO);
        assert_eq!(song.artwork_uri, None);

        let video = LibraryVideoRecord::unprobed("/video/a.mp4", "a.mp4", stamp);
        assert_eq!(video.path, "/video/a.mp4");
        assert_eq!(video.date_added, stamp);
        assert_eq!(video.width, 0);
    }
}
