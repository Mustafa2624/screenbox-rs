//! The canonical media entity (`MediaViewModel`).
//!
//! One object per media item, shared as `Arc<MediaViewModel>` and never cloned (ADR-0004). It is the thing a queue
//! slot, a playlist entry, a recent card, an album and an artist all point at, so the album/artist links and the
//! metadata are written once and seen everywhere.
//!
//! # Interior mutability
//!
//! Upstream's properties are observable fields on a UI-thread object. The port's entity is `Send + Sync` because the
//! library pipeline builds snapshots on a worker thread and the search service may read names from another; and it is
//! shared behind `Arc`, so every mutator takes `&self`. The pieces are chosen per accessor shape:
//!
//! - text whose accessor returns `&str` uses [`StableText`] (construction value in a `OnceLock`, leaked override only
//!   after a real change);
//! - [`MediaInfo`] uses a `OnceLock` plus a leaked override for the same reason (`media_info()` returns `&MediaInfo`);
//! - flags are `AtomicBool`;
//! - the album/artist links, options, date added and thumbnail are behind `RwLock` and read as copies (or shared
//!   handles), because no accessor has to return a reference into them.
//!
//! # What is not here
//!
//! The thumbnail is a [`Thumbnail`] (encoded bytes plus size), not a `BitmapImage`: decoding belongs to the UI layer
//! (P7). The artwork-URI fallback of `LoadThumbnailAsync` is therefore not resolved here; the UI reads
//! [`MediaViewModel::artwork_uri`] when the service has no artwork.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use crate::enums::MediaPlaybackType;
use crate::helpers::{CancellationToken, StableText, args, humanizer};
use crate::library::entities::LibraryMediaEntity;
use crate::media_source::MediaSource;
use crate::models::library::{Located, Named};
use crate::models::{MediaFile, MediaInfo, MediaRecordSource};
use crate::playback::QueueMedia;
use crate::services::{
    MediaThumbnailService, PlaybackMetadataItem, PlaybackMetadataService, SourceMetadataService, Thumbnail,
};
use crate::time::{DateTimeOffset, TimeSpan};

use super::album::AlbumViewModel;
use super::artist::ArtistViewModel;

/// The en dash separating an artist and an album in [`MediaViewModel::alt_caption`] (`" – "` upstream).
pub const CAPTION_SEPARATOR: &str = " \u{2013} ";

/// One media item (`MediaViewModel`).
///
/// Construct with [`MediaViewModel::new`]; share the result as `Arc`. There is deliberately no `Clone`.
pub struct MediaViewModel {
    source: Arc<dyn MediaSource>,
    name: StableText,
    caption: StableText,
    alt_caption: StableText,
    info: OnceLock<MediaInfo>,
    info_override: RwLock<Option<&'static MediaInfo>>,
    is_from_library: AtomicBool,
    details_loaded: AtomicBool,
    is_media_active: AtomicBool,
    is_playing: AtomicBool,
    is_available: AtomicBool,
    album: RwLock<Option<Arc<AlbumViewModel>>>,
    artists: RwLock<Vec<Arc<ArtistViewModel>>>,
    options: RwLock<Vec<String>>,
    date_added: RwLock<DateTimeOffset>,
    thumbnail: RwLock<Option<Arc<Thumbnail>>>,
}

impl MediaViewModel {
    /// Creates a media item (`new MediaViewModel(source, mediaInfo?)`).
    ///
    /// The name and alternative caption start as the source's name, the metadata as `MediaInfo(source.MediaType)` or
    /// the supplied value, the date added as now, and the item is available.
    #[must_use]
    pub fn new(source: Arc<dyn MediaSource>) -> Self {
        Self::with_info(source, None)
    }

    /// [`Self::new`] with parsed metadata (`new MediaViewModel(source, mediaInfo)`).
    #[must_use]
    pub fn with_info(source: Arc<dyn MediaSource>, media_info: Option<MediaInfo>) -> Self {
        let name = source.name().to_string();
        let info = media_info.unwrap_or_else(|| MediaInfo::new(source.media_type()));
        let info_cell = OnceLock::new();
        let _ = info_cell.set(info);
        Self {
            name: StableText::new(name.clone()),
            caption: StableText::default(),
            alt_caption: StableText::new(name),
            source,
            info: info_cell,
            info_override: RwLock::new(None),
            is_from_library: AtomicBool::new(false),
            details_loaded: AtomicBool::new(false),
            is_media_active: AtomicBool::new(false),
            is_playing: AtomicBool::new(false),
            is_available: AtomicBool::new(true),
            album: RwLock::new(None),
            artists: RwLock::new(Vec::new()),
            options: RwLock::new(Vec::new()),
            date_added: RwLock::new(DateTimeOffset::now()),
            thumbnail: RwLock::new(None),
        }
    }

    // -----------------------------------------------------------------------
    // Source & identity
    // -----------------------------------------------------------------------

    /// The media source (`Source`).
    #[must_use]
    pub fn source(&self) -> &Arc<dyn MediaSource> {
        &self.source
    }

    /// The canonical location (`Location`).
    #[must_use]
    pub fn location(&self) -> &str {
        self.source.location()
    }

    /// The display name (`Name`).
    #[must_use]
    pub fn name(&self) -> &str {
        self.name.as_str()
    }

    /// Replaces the display name (`Name = value`); returns whether it changed.
    pub fn set_name(&self, value: impl Into<String>) -> bool {
        self.name.set(value)
    }

    /// The list subtitle (`Caption`): the duration until metadata arrives, then the artist.
    #[must_use]
    pub fn caption(&self) -> &str {
        self.caption.as_str()
    }

    /// The player-page subtitle (`AltCaption`): `"artist – album"`, the album, or empty.
    #[must_use]
    pub fn alt_caption(&self) -> &str {
        self.alt_caption.as_str()
    }

    /// Whether the item came from the library (`IsFromLibrary`).
    #[must_use]
    pub fn is_from_library(&self) -> bool {
        self.is_from_library.load(Ordering::Acquire)
    }

    /// Sets `IsFromLibrary`.
    pub fn set_is_from_library(&self, value: bool) {
        self.is_from_library.store(value, Ordering::Release);
    }

    /// Whether metadata has been loaded (`DetailsLoaded`).
    ///
    /// Set by the source probe for any item and by the playback probe for non-file sources; a file source stays
    /// unloaded after a playback probe so the library's own tags still win later.
    #[must_use]
    pub fn details_loaded(&self) -> bool {
        self.details_loaded.load(Ordering::Acquire)
    }

    /// Sets `DetailsLoaded`.
    pub fn set_details_loaded(&self, value: bool) {
        self.details_loaded.store(value, Ordering::Release);
    }

    /// Whether this item is the queue's current item (`IsMediaActive`).
    #[must_use]
    pub fn is_media_active(&self) -> bool {
        self.is_media_active.load(Ordering::Acquire)
    }

    /// Sets `IsMediaActive`.
    pub fn set_is_media_active(&self, value: bool) {
        self.is_media_active.store(value, Ordering::Release);
    }

    /// Whether this item is playing (`IsPlaying`).
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.is_playing.load(Ordering::Acquire)
    }

    /// Sets `IsPlaying`.
    pub fn set_is_playing(&self, value: bool) {
        self.is_playing.store(value, Ordering::Release);
    }

    /// Whether the source can still be played (`IsAvailable`; a playlist entry whose path no longer parses is not).
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.is_available.load(Ordering::Acquire)
    }

    /// Sets `IsAvailable`.
    pub fn set_is_available(&self, value: bool) {
        self.is_available.store(value, Ordering::Release);
    }

    // -----------------------------------------------------------------------
    // Metadata
    // -----------------------------------------------------------------------

    /// The parsed metadata (`MediaInfo`).
    #[must_use]
    pub fn media_info(&self) -> &MediaInfo {
        if let Some(info) = *self.info_override.read().unwrap_or_else(PoisonError::into_inner) {
            return info;
        }
        self.info.get().expect("metadata is set at construction")
    }

    /// Replaces the metadata (`MediaInfo = value`) and refreshes the captions; returns whether it changed.
    pub fn set_media_info(&self, value: MediaInfo) -> bool {
        if self.media_info() == &value {
            return false;
        }
        let leaked: &'static MediaInfo = Box::leak(Box::new(value));
        *self.info_override.write().unwrap_or_else(PoisonError::into_inner) = Some(leaked);
        self.update_captions();
        true
    }

    /// Merges `parsed` into the current metadata, preserving known fields
    /// (`ApplyMediaInfo`: keep a known media type, then `MergeSelective`).
    pub fn apply_media_info(&self, mut parsed: MediaInfo) {
        if self.media_type() != MediaPlaybackType::Unknown {
            parsed.media_type = self.media_type();
        } else if self.source.media_type() != MediaPlaybackType::Unknown {
            parsed.media_type = self.source.media_type();
        }
        let merged = self.media_info().merge_selective(&parsed);
        self.set_media_info(merged);
    }

    /// The media kind (`MediaType`).
    #[must_use]
    pub fn media_type(&self) -> MediaPlaybackType {
        self.media_info().media_type
    }

    /// The length to show (`Duration`): the music duration when positive, else the video duration.
    #[must_use]
    pub fn duration(&self) -> TimeSpan {
        self.media_info().effective_duration()
    }

    /// The one-based track number as text, or empty (`TrackNumberText`).
    #[must_use]
    pub fn track_number_text(&self) -> String {
        let track = self.media_info().music_properties.track_number;
        if track > 0 {
            track.to_string()
        } else {
            String::new()
        }
    }

    /// The artwork URI from the metadata, when it has one.
    #[must_use]
    pub fn artwork_uri(&self) -> Option<&str> {
        self.media_info().artwork_uri.as_deref()
    }

    // -----------------------------------------------------------------------
    // Album & artists
    // -----------------------------------------------------------------------

    /// The album the grouping pass assigned (`Album`).
    #[must_use]
    pub fn album(&self) -> Option<Arc<AlbumViewModel>> {
        self.album.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Sets `Album`.
    pub fn set_album_handle(&self, value: Option<Arc<AlbumViewModel>>) {
        *self.album.write().unwrap_or_else(PoisonError::into_inner) = value;
    }

    /// The artists the grouping pass assigned (`Artists`), in tag order.
    #[must_use]
    pub fn artist_handles(&self) -> Vec<Arc<ArtistViewModel>> {
        self.artists
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Replaces `Artists`.
    pub fn set_artist_handles(&self, value: Vec<Arc<ArtistViewModel>>) {
        *self.artists.write().unwrap_or_else(PoisonError::into_inner) = value;
    }

    /// The first artist, when any (`MainArtist`).
    #[must_use]
    pub fn main_artist(&self) -> Option<Arc<ArtistViewModel>> {
        self.artists
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .first()
            .cloned()
    }

    // -----------------------------------------------------------------------
    // Date added, options & thumbnail
    // -----------------------------------------------------------------------

    /// When the item entered the library (`DateAdded`).
    #[must_use]
    pub fn date_added(&self) -> DateTimeOffset {
        *self.date_added.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets `DateAdded`.
    pub fn set_date_added(&self, value: DateTimeOffset) {
        *self.date_added.write().unwrap_or_else(PoisonError::into_inner) = value;
    }

    /// The libvlc options applied to this item (`Options`), as a copy.
    #[must_use]
    pub fn options(&self) -> Vec<String> {
        self.options
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Replaces the parsed options (`SetOptions` after parsing); a no-op when the list is unchanged.
    pub fn set_options(&self, options: Vec<String>) {
        let mut current = self.options.write().unwrap_or_else(PoisonError::into_inner);
        if *current == options {
            return;
        }
        *current = options;
    }

    /// Parses a raw option string and replaces the options (`SetOptions(string)`).
    ///
    /// Only `:`-prefixed tokens longer than one character survive, which is what libvlc's per-media options look like;
    /// quoted values with spaces are unquoted by the parser.
    pub fn set_options_text(&self, raw: &str) {
        let parsed: Vec<String> = args::parse_arguments(raw)
            .into_iter()
            .filter(|option| option.starts_with(':') && option.len() > 1)
            .collect();
        self.set_options(parsed);
    }

    /// The thumbnail handle (`Thumbnail`), when one was loaded.
    #[must_use]
    pub fn thumbnail(&self) -> Option<Arc<Thumbnail>> {
        self.thumbnail
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Sets the thumbnail, ignoring an equal write (`Thumbnail = value`).
    ///
    /// Equality is handle identity, matching upstream's comparison of the `BitmapImage` target.
    pub fn set_thumbnail(&self, value: Option<Arc<Thumbnail>>) {
        let mut current = self.thumbnail.write().unwrap_or_else(PoisonError::into_inner);
        let same = match (current.as_ref(), value.as_ref()) {
            (None, None) => true,
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            _ => false,
        };
        if !same {
            *current = value;
        }
    }

    // -----------------------------------------------------------------------
    // Loading
    // -----------------------------------------------------------------------

    /// Loads metadata from the source (`LoadDetailsAsync(ISourceMetadataService)`).
    ///
    /// `DetailsLoaded` is set before the probe, exactly as upstream: a failed probe still marks the item as visited so
    /// a list does not retry it on every scroll.
    pub fn load_details_source(&self, service: &dyn SourceMetadataService) {
        self.load_details_source_with(service, &CancellationToken::new());
    }

    /// [`Self::load_details_source`] with a cancellation token.
    pub fn load_details_source_with(
        &self,
        service: &dyn SourceMetadataService,
        cancellation_token: &CancellationToken,
    ) {
        self.details_loaded.store(true, Ordering::Release);
        if let Some(parsed) = service.get_media_info(self.source.as_ref(), cancellation_token) {
            self.apply_media_info(parsed);
        }
    }

    /// Loads metadata from a playback item (`LoadDetailsAsync(IPlaybackMetadataService, IPlaybackItem)`).
    ///
    /// A file source keeps `DetailsLoaded == false`: libvlc's live tags must not stop the library's own probe from
    /// running later and filling the storage properties (size, modification time).
    pub fn load_details_playback(
        &self,
        service: &dyn PlaybackMetadataService,
        item: &dyn PlaybackMetadataItem,
    ) {
        self.load_details_playback_with(service, item, &CancellationToken::new());
    }

    /// [`Self::load_details_playback`] with a cancellation token.
    pub fn load_details_playback_with(
        &self,
        service: &dyn PlaybackMetadataService,
        item: &dyn PlaybackMetadataItem,
        cancellation_token: &CancellationToken,
    ) {
        if let Some(parsed) = service.get_media_info(item, cancellation_token) {
            if self.source.as_file().is_none() {
                self.details_loaded.store(true, Ordering::Release);
            }
            self.apply_media_info(parsed);
        }
    }

    /// Loads the thumbnail through the service (`LoadThumbnailAsync`).
    ///
    /// A missing thumbnail leaves the handle `None`; the artwork-URI fallback is the UI layer's job (see the module
    /// docs).
    pub fn load_thumbnail(&self, service: &dyn MediaThumbnailService) {
        self.load_thumbnail_with(service, &CancellationToken::new());
    }

    /// [`Self::load_thumbnail`] with a cancellation token.
    pub fn load_thumbnail_with(
        &self,
        service: &dyn MediaThumbnailService,
        cancellation_token: &CancellationToken,
    ) {
        if self.thumbnail().is_some() {
            return;
        }
        if let Some(thumbnail) = service.get_default_thumbnail(self.source.as_ref(), cancellation_token) {
            self.set_thumbnail(Some(Arc::new(thumbnail)));
        }
    }

    /// Records a resolved file for the source (`UpdateSource(StorageFile)`).
    ///
    /// Upstream refreshes the WinRT storage handle; the Linux source has no handle cache, so only the alternative
    /// caption is updated, as upstream also does.
    pub fn update_source(&self, file: &MediaFile) {
        self.alt_caption.set(file.name());
    }

    /// Recomputes the captions from the metadata (`UpdateCaptions`).
    pub fn update_captions(&self) {
        let info = self.media_info();
        let title = if info.media_type == MediaPlaybackType::Video {
            info.video_properties.title.as_str()
        } else if !info.music_properties.title.is_empty() {
            info.music_properties.title.as_str()
        } else {
            info.video_properties.title.as_str()
        };
        if !title.is_empty() {
            self.name.set(title);
        }

        let duration = self.duration();
        if duration > TimeSpan::ZERO {
            self.caption.set(humanizer::to_duration(duration));
        }

        let music = &info.music_properties;
        if !music.artist.is_empty() {
            self.caption.set(music.artist.clone());
            self.alt_caption.set(if music.album.is_empty() {
                music.artist.clone()
            } else {
                format!("{}{}{}", music.artist, CAPTION_SEPARATOR, music.album)
            });
        } else if !music.album.is_empty() {
            self.alt_caption.set(music.album.clone());
        }

        if self.name.as_str() == self.alt_caption.as_str() {
            self.alt_caption.set("");
        }
    }
}

impl std::fmt::Debug for MediaViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MediaViewModel")
            .field("location", &self.location())
            .field("name", &self.name())
            .field("media_type", &self.media_type())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Display for MediaViewModel {
    /// `"{Name}; {Caption}"` (`ToString`).
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}; {}", self.name(), self.caption())
    }
}

impl Located for MediaViewModel {
    fn location(&self) -> &str {
        self.location()
    }
}

impl Named for MediaViewModel {
    fn name(&self) -> &str {
        self.name()
    }
}

impl QueueMedia for MediaViewModel {
    fn source(&self) -> &Arc<dyn MediaSource> {
        &self.source
    }

    fn options(&self) -> Vec<String> {
        self.options()
    }

    fn set_options(&self, options: Vec<String>) {
        self.set_options(options);
    }

    fn location(&self) -> &str {
        self.location()
    }
}

impl MediaRecordSource for MediaViewModel {
    fn location(&self) -> &str {
        self.location()
    }

    fn name(&self) -> &str {
        self.name()
    }

    fn media_type(&self) -> MediaPlaybackType {
        self.media_type()
    }

    fn date_added(&self) -> DateTimeOffset {
        self.date_added()
    }

    fn duration(&self) -> TimeSpan {
        self.duration()
    }

    fn media_info(&self) -> &MediaInfo {
        self.media_info()
    }
}

impl LibraryMediaEntity for MediaViewModel {
    type Album = AlbumViewModel;
    type Artist = ArtistViewModel;

    fn media_info(&self) -> &MediaInfo {
        self.media_info()
    }

    fn date_added(&self) -> DateTimeOffset {
        self.date_added()
    }

    fn set_album(&self, album: Option<Arc<Self::Album>>) {
        self.set_album_handle(album);
    }

    fn set_artists(&self, artists: Vec<Arc<Self::Artist>>) {
        self.set_artist_handles(artists);
    }

    fn album(&self) -> Option<Arc<Self::Album>> {
        self.album()
    }

    fn artists(&self) -> Vec<Arc<Self::Artist>> {
        self.artist_handles()
    }
}
