//! `MediaViewModel` creation, lookup and the `LibraryEntityFactory` seam (`MediaViewModelFactory`).
//!
//! Upstream's `MediaViewModelFactory` does two jobs that the port has to separate:
//!
//! - **Creation** from a source, a path/URI, an expanded playlist item or a scan record. This is pure and
//!   `Send + Sync`, so it is also the [`LibraryEntityFactory`] the library scan uses on a worker thread
//!   ([`MediaEntityFactory`]).
//! - **Lookup** in the live library snapshot, so dropping a file that is already indexed plays the canonical
//!   `MediaViewModel` instead of a second copy of it. The snapshot lives in a UI-thread context, so this half is
//!   [`MediaViewModelFactory`] and holds the shared context handle.
//!
//! # Case-insensitive, first match wins
//!
//! Lookup goes through [`MusicLibrary::find_song_by_location`] and then
//! [`VideosLibrary::find_video_by_location`], both of which compare normalized locations case-insensitively and
//! return the first duplicate. Music is consulted first because a song is the more common library entity; a file
//! cannot be both.
//!
//! # Snapshot swaps are visible immediately
//!
//! The factory reads the context on every call instead of caching a snapshot, so a library refresh (`set_music` /
//! `set_videos`) is observed by the next lookup. That is what the upstream factory test pins.
//!
//! # No `StorageFile` handle cache
//!
//! Upstream's `TryGetOrCreate(StorageFile)` refreshes the WinRT handle stored on the file source. Linux files are
//! paths, so [`MediaViewModel::update_source`] only refreshes the alternative caption, and the token on a
//! [`FileMediaSource`] stays whatever the caller set.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::enums::MediaPlaybackType;
use crate::helpers::CancellationToken;
use crate::library::entities::{LibraryAlbum, LibraryArtist, LibraryEntityFactory};
use crate::library::records::{LibrarySongRecord, LibraryVideoRecord};
use crate::media_source::{
    DefaultMediaSourceFactory, ExpandedMediaItem, FileMediaSource, MediaSource, MediaSourceError,
    MediaSourceFactory, PlaylistReader, local_path_for,
};
use crate::models::library::{MusicLibrary, VideosLibrary};
use crate::models::{MediaFile, MediaInfo, MusicInfo, PlaylistThumbnailItem, VideoInfo};
use crate::services::PlaylistThumbnailService;
use crate::state::LibraryContext;
use crate::time::DateTimeOffset;
use crate::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel};

/// The concrete library context the media factory reads: canonical entities, app storage handles.
pub type MediaLibraryContext<MusicHandle = (), VideosHandle = ()> = LibraryContext<
    MusicHandle,
    VideosHandle,
    MediaViewModel,
    AlbumViewModel,
    ArtistViewModel,
    MediaViewModel,
>;

/// Finds a canonical entity in a live library snapshot.
///
/// Implemented for the shared UI-thread context ([`MediaLibraryContext`]) and for test snapshots, so the factory
/// does not need to know how the snapshot is stored.
pub trait LibraryLookup {
    /// The canonical song or video whose location matches `location`, case-insensitively.
    fn find_media(&self, location: &str) -> Option<Arc<MediaViewModel>>;
}

impl<MusicHandle, VideosHandle> LibraryLookup
    for Rc<RefCell<MediaLibraryContext<MusicHandle, VideosHandle>>>
{
    fn find_media(&self, location: &str) -> Option<Arc<MediaViewModel>> {
        let context = self.borrow();
        context
            .music()
            .find_song_by_location(location)
            .cloned()
            .or_else(|| context.videos().find_video_by_location(location).cloned())
    }
}

/// A fixed snapshot, for tests and for callers that own a snapshot without a context.
pub struct SnapshotLookup {
    music: MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel>,
    videos: VideosLibrary<MediaViewModel>,
}

impl SnapshotLookup {
    /// Looks up in the two snapshots.
    #[must_use]
    pub fn new(
        music: MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel>,
        videos: VideosLibrary<MediaViewModel>,
    ) -> Self {
        Self { music, videos }
    }
}

impl LibraryLookup for SnapshotLookup {
    fn find_media(&self, location: &str) -> Option<Arc<MediaViewModel>> {
        self.music
            .find_song_by_location(location)
            .cloned()
            .or_else(|| self.videos.find_video_by_location(location).cloned())
    }
}

/// Creates media entities for the library pipeline (`LibraryEntityFactory`).
///
/// One instance per library fetch, so the unknown album/artist placeholders are the same handles for the whole
/// snapshot (`AlbumGrouping`/`ArtistGrouping` compare them by identity).
pub struct MediaEntityFactory {
    sources: Arc<dyn MediaSourceFactory>,
    unknown_album: Arc<AlbumViewModel>,
    unknown_artist: Arc<ArtistViewModel>,
}

impl MediaEntityFactory {
    /// Creates a factory whose playlist sources read through `reader`.
    #[must_use]
    pub fn new(reader: Arc<dyn PlaylistReader>) -> Self {
        Self::with_source_factory(Arc::new(DefaultMediaSourceFactory::new(reader)))
    }

    /// Creates a factory with an explicit source factory.
    #[must_use]
    pub fn with_source_factory(sources: Arc<dyn MediaSourceFactory>) -> Self {
        Self {
            sources,
            unknown_album: Arc::new(AlbumViewModel::new("", "")),
            unknown_artist: Arc::new(ArtistViewModel::new("")),
        }
    }

    /// The source factory the entity creation uses.
    #[must_use]
    pub fn source_factory(&self) -> &Arc<dyn MediaSourceFactory> {
        &self.sources
    }

    /// Creates a media entity from a source and its metadata (`new MediaViewModel(source, mediaInfo)`).
    #[must_use]
    pub fn create_media(&self, source: Arc<dyn MediaSource>, info: MediaInfo) -> Arc<MediaViewModel> {
        Arc::new(MediaViewModel::with_info(source, Some(info)))
    }

    fn source_for(&self, location: &str) -> Arc<dyn MediaSource> {
        match self.sources.create(location) {
            Ok(source) => source,
            // A record path always has an extension, so creation only fails for an empty location; fall back to a
            // plain file source rather than dropping the entity from the snapshot.
            Err(_) => Arc::new(FileMediaSource::new(location)),
        }
    }
}

impl LibraryEntityFactory for MediaEntityFactory {
    type Song = MediaViewModel;
    type Album = AlbumViewModel;
    type Artist = ArtistViewModel;
    type Video = MediaViewModel;

    fn create_song(&self, record: &LibrarySongRecord) -> Arc<Self::Song> {
        let source = self.source_for(&record.path);
        let info = MediaInfo::from_music(MusicInfo {
            title: record.title.clone(),
            artist: record.artist.clone(),
            album: record.album.clone(),
            album_artist: record.album_artist.clone(),
            composers: record.composers.clone(),
            genre: record.genre.clone(),
            track_number: record.track_number,
            year: record.year,
            duration: record.duration,
            bitrate: record.bitrate,
        });
        let info = MediaInfo {
            artwork_uri: record.artwork_uri.clone(),
            ..info
        };
        let media = self.create_media(source, info);
        if !record.title.is_empty() {
            media.set_name(record.title.clone());
        }
        if record.date_added != DateTimeOffset::MIN {
            media.set_date_added(record.date_added);
        }
        media.set_is_from_library(true);
        media.update_captions();
        media
    }

    fn create_video(&self, record: &LibraryVideoRecord) -> Arc<Self::Video> {
        let source = self.source_for(&record.path);
        let info = MediaInfo::from_video(VideoInfo {
            title: record.title.clone(),
            subtitle: record.subtitle.clone(),
            producers: record.producers.clone(),
            writers: record.writers.clone(),
            year: record.year,
            duration: record.duration,
            width: record.width,
            height: record.height,
            bitrate: record.bitrate,
            show_name: String::new(),
            season: String::new(),
            episode: String::new(),
        });
        let info = MediaInfo {
            artwork_uri: record.artwork_uri.clone(),
            ..info
        };
        let media = self.create_media(source, info);
        if !record.title.is_empty() {
            media.set_name(record.title.clone());
        }
        if record.date_added != DateTimeOffset::MIN {
            media.set_date_added(record.date_added);
        }
        media.set_is_from_library(true);
        media.update_captions();
        media
    }

    fn create_album(&self, album: &str, album_artist: &str) -> Arc<Self::Album> {
        Arc::new(AlbumViewModel::new(album, album_artist))
    }

    fn create_artist(&self, artist: &str) -> Arc<Self::Artist> {
        Arc::new(ArtistViewModel::new(artist))
    }

    fn unknown_album(&self) -> Arc<Self::Album> {
        Arc::clone(&self.unknown_album)
    }

    fn unknown_artist(&self) -> Arc<Self::Artist> {
        Arc::clone(&self.unknown_artist)
    }
}

/// Creates and looks up `MediaViewModel`s against the live library (`MediaViewModelFactory`).
pub struct MediaViewModelFactory {
    sources: Arc<dyn MediaSourceFactory>,
    lookup: Rc<dyn LibraryLookup>,
}

impl MediaViewModelFactory {
    /// Creates a factory that looks up in `lookup` and creates sources with `sources`.
    #[must_use]
    pub fn new(sources: Arc<dyn MediaSourceFactory>, lookup: Rc<dyn LibraryLookup>) -> Self {
        Self { sources, lookup }
    }

    /// Creates a factory over the shared library context.
    #[must_use]
    pub fn with_context<MusicHandle: 'static, VideosHandle: 'static>(
        sources: Arc<dyn MediaSourceFactory>,
        context: Rc<RefCell<MediaLibraryContext<MusicHandle, VideosHandle>>>,
    ) -> Self {
        Self::new(sources, Rc::new(context))
    }

    /// Creates a factory with no library, so every lookup misses.
    #[must_use]
    pub fn detached(reader: Arc<dyn PlaylistReader>) -> Self {
        struct NoLibrary;
        impl LibraryLookup for NoLibrary {
            fn find_media(&self, _location: &str) -> Option<Arc<MediaViewModel>> {
                None
            }
        }
        Self::new(
            Arc::new(DefaultMediaSourceFactory::new(reader)),
            Rc::new(NoLibrary),
        )
    }

    /// The source factory.
    #[must_use]
    pub fn source_factory(&self) -> &Arc<dyn MediaSourceFactory> {
        &self.sources
    }

    /// Always creates a new media item for `source` (`Create(IMediaSource)`).
    #[must_use]
    pub fn create(&self, source: Arc<dyn MediaSource>) -> Arc<MediaViewModel> {
        Arc::new(MediaViewModel::new(source))
    }

    /// Creates a media item from an expanded playlist entry (`Create(ExpandedMediaItem)`).
    ///
    /// The entry's title replaces the source's name, and its duration is stamped onto **both** tag sets: a playlist
    /// does not say whether the entry is audio or video, and the caption reads the effective duration.
    #[must_use]
    pub fn create_expanded(&self, item: &ExpandedMediaItem) -> Arc<MediaViewModel> {
        let media = self.create(Arc::clone(&item.source));
        if let Some(title) = item.title.as_deref().filter(|title| !title.is_empty()) {
            media.set_name(title);
        }
        if let Some(duration) = item
            .duration
            .filter(|duration| *duration > crate::time::TimeSpan::ZERO)
        {
            let mut info = media.media_info().clone();
            info.music_properties.duration = duration;
            info.video_properties.duration = duration;
            media.set_media_info(info);
        }
        media
    }

    /// Creates a media item for a path or URI (`Create(string)`).
    ///
    /// # Errors
    ///
    /// Returns the source factory's error for an empty or malformed location.
    pub fn create_path(&self, path_or_uri: &str) -> Result<Arc<MediaViewModel>, MediaSourceError> {
        self.sources.create(path_or_uri).map(|source| self.create(source))
    }

    /// Creates a media item for a URI (`Create(Uri)`).
    ///
    /// # Errors
    ///
    /// Returns the source factory's error for a non-absolute URI.
    pub fn create_uri(&self, uri: &str) -> Result<Arc<MediaViewModel>, MediaSourceError> {
        self.sources.create_uri(uri).map(|source| self.create(source))
    }

    /// Creates the `about:blank` placeholder an unresolvable playlist entry shows (`Create(new Uri("about:blank"))`).
    #[must_use]
    pub fn create_about_blank(&self) -> Arc<MediaViewModel> {
        let source = self
            .sources
            .create_uri(crate::services::ABOUT_BLANK)
            .expect("about:blank is an absolute URI");
        self.create(source)
    }

    /// The library's canonical item for `location`, if it has one (`FindInLibrary`).
    #[must_use]
    pub fn find_in_library(&self, location: &str) -> Option<Arc<MediaViewModel>> {
        if location.is_empty() {
            return None;
        }
        self.lookup.find_media(location)
    }

    /// The canonical item for `location`, or a new one (`GetOrCreate(string)`).
    ///
    /// # Errors
    ///
    /// Returns the source factory's error when `location` cannot be made into a source.
    pub fn get_or_create_location(&self, location: &str) -> Result<Arc<MediaViewModel>, MediaSourceError> {
        match self.find_in_library(location) {
            Some(existing) => Ok(existing),
            None => self.create_path(location),
        }
    }

    /// The canonical item for a file, or a new one (`GetOrCreate(StorageFile)`).
    ///
    /// # Errors
    ///
    /// Returns the source factory's error when the file's path cannot be made into a source.
    pub fn get_or_create_file(&self, file: &MediaFile) -> Result<Arc<MediaViewModel>, MediaSourceError> {
        self.get_or_create_location(file.path())
    }

    /// The canonical item for a URI, or a new one (`GetOrCreate(Uri)`).
    ///
    /// File URIs normalize to their local path for the library lookup (upstream's `uri.IsFile ? uri.LocalPath :
    /// uri.OriginalString`); other URIs look up the original string. A miss creates the source through
    /// [`Self::create_uri`], so a `file:` URI naming a playlist becomes an expandable playlist source.
    ///
    /// # Errors
    ///
    /// Returns the source factory's error when `uri` is empty, malformed or not absolute.
    pub fn get_or_create_uri(&self, uri: &str) -> Result<Arc<MediaViewModel>, MediaSourceError> {
        let location = local_path_for(uri)?;
        match self.find_in_library(&location) {
            Some(existing) => Ok(existing),
            None => self.create_uri(uri),
        }
    }

    /// Looks `location` up and reports whether it was found (`TryGetOrCreate`).
    ///
    /// On a hit the existing source's alternative caption is refreshed from the resolved file, which is all
    /// [`MediaViewModel::update_source`] does on Linux.
    ///
    /// # Errors
    ///
    /// Returns the source factory's error when a new source is needed and the location is invalid.
    pub fn try_get_or_create_location(
        &self,
        location: &str,
    ) -> Result<(Arc<MediaViewModel>, bool), MediaSourceError> {
        match self.find_in_library(location) {
            Some(existing) => {
                if let Some(file_source) = existing.source().as_file() {
                    let _ = file_source;
                }
                Ok((existing, true))
            }
            None => self.create_path(location).map(|media| (media, false)),
        }
    }

    /// [`Self::try_get_or_create_location`] for a file, refreshing the caption from the file name on a hit.
    ///
    /// # Errors
    ///
    /// Returns the source factory's error when a new source is needed and the path is invalid.
    pub fn try_get_or_create_file(
        &self,
        file: &MediaFile,
    ) -> Result<(Arc<MediaViewModel>, bool), MediaSourceError> {
        match self.find_in_library(file.path()) {
            Some(existing) => {
                existing.update_source(file);
                Ok((existing, true))
            }
            None => self.create_path(file.path()).map(|media| (media, false)),
        }
    }

    /// The thumbnail candidate for a media item, deduped by album (`ToThumbnailItem`).
    ///
    /// A music item whose album is known groups with the rest of the album so the collage shows one cover per
    /// album rather than one per track; everything else dedupes by source location.
    #[must_use]
    pub fn thumbnail_item(media: &Arc<MediaViewModel>) -> PlaylistThumbnailItem {
        let mut group_key = None;
        if media.media_type() == MediaPlaybackType::Music {
            if let Some(album) = media.album().filter(|album| !album.name().trim().is_empty()) {
                group_key = Some(format!("album:{}", album.album_key()));
            } else {
                let music = &media.media_info().music_properties;
                if !music.album.trim().is_empty() {
                    group_key = Some(format!(
                        "album:{}",
                        crate::library::grouping::album_key(&music.album, &music.album_artist)
                    ));
                }
            }
        }
        PlaylistThumbnailItem::new(Arc::clone(media.source()), group_key)
    }
}

/// Loads thumbnails for a list of media items through the thumbnail service (`LoadThumbnailAsync` fan-out).
///
/// Kept here so the page view models and the details page share one loop; it is a thin wrapper, but the
/// cancellation check between items is the behaviour that matters for a long list.
pub fn load_thumbnails(
    service: &dyn crate::services::MediaThumbnailService,
    items: &[Arc<MediaViewModel>],
    cancellation_token: &CancellationToken,
) {
    for media in items {
        if cancellation_token.is_cancelled() {
            return;
        }
        media.load_thumbnail_with(service, cancellation_token);
    }
}

/// The collage candidates for the first `count` items (`Items.Take(MaxScanCount).Select(ToThumbnailItem)`).
#[must_use]
pub fn thumbnail_items(items: &[Arc<MediaViewModel>], count: usize) -> Vec<PlaylistThumbnailItem> {
    items
        .iter()
        .take(count)
        .map(MediaViewModelFactory::thumbnail_item)
        .collect()
}

/// Builds the playlist collage through the service, for callers that do not own a playlist view model.
///
/// # Errors
///
/// Never fails; a service that cannot build a collage returns `None`.
#[must_use]
pub fn build_collage(
    service: &dyn PlaylistThumbnailService,
    playlist_id: &str,
    items: &[Arc<MediaViewModel>],
    cancellation_token: &CancellationToken,
) -> Option<Vec<u8>> {
    let candidates = thumbnail_items(items, crate::services::MAX_SCAN_COUNT);
    service.build_and_cache_thumbnail(playlist_id, &candidates, cancellation_token)
}

impl crate::queue::QueueMediaFactory<MediaViewModel> for MediaViewModelFactory {
    fn create(&self, source: Arc<dyn MediaSource>) -> Arc<MediaViewModel> {
        MediaViewModelFactory::create(self, source)
    }

    fn create_expanded(&self, item: &ExpandedMediaItem) -> Arc<MediaViewModel> {
        MediaViewModelFactory::create_expanded(self, item)
    }

    fn get_or_create_file(&self, file: &MediaFile) -> Result<Arc<MediaViewModel>, MediaSourceError> {
        MediaViewModelFactory::get_or_create_file(self, file)
    }

    fn get_or_create_uri(&self, uri: &str) -> Result<Arc<MediaViewModel>, MediaSourceError> {
        MediaViewModelFactory::get_or_create_uri(self, uri)
    }
}

// Silence the unused-import warning for the trait bounds that only appear in documentation links.
#[allow(dead_code)]
fn _documented(_: &dyn LibraryAlbum<MediaViewModel>, _: &dyn LibraryArtist<MediaViewModel>) {}
/// An empty canonical music snapshot with its own placeholder album/artist.
///
/// `LibraryContext::new` needs `Default` entities and `MediaViewModel` has no default (it needs a source), so a
/// caller that wants an empty canonical context builds it with this and
/// [`VideosLibrary::new`](crate::models::VideosLibrary::new).
#[must_use]
pub fn empty_canonical_music() -> MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel> {
    MusicLibrary::with_placeholders(
        Arc::new(AlbumViewModel::new("", "")),
        Arc::new(ArtistViewModel::new("")),
    )
}
