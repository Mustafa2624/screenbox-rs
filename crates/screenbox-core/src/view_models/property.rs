//! The properties pane (`PropertyViewModel`).
//!
//! Shows what the app knows about one media item: its tags, its video/audio facts and its file facts. The interesting
//! part is *where the metadata comes from*, because three sources disagree:
//!
//! 1. the **source probe** (tags on disk) — the baseline, and the only source that has file facts;
//! 2. a **buffered playback item**, when the item is already in the play-queue window — free, no player work;
//! 3. a **temporary playback item**, created and disposed just to read libvlc's view of the file, when the item is
//!    not buffered but a player exists.
//!
//! The playback metadata is merged *selectively* ([`MediaInfo::merge_selective`]), so a live probe that reports an
//! empty artist or a zero bitrate never erases what the file's tags already said. That is why the "storage
//! properties survive a playback probe" test exists.
//!
//! # No decode, no widgets
//!
//! The port keeps the rows as [`MediaMetadata`] values. The page that renders them owns the labels and the
//! localization; this type only decides which rows exist and what they say.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::enums::{MediaPlaybackType, MediaProperty};
use crate::helpers::{CancellationToken, humanizer};
use crate::media_source::MediaSource;
use crate::models::queue::QueueSlot;
use crate::models::{MediaFile, MediaInfo, MediaMetadata};
use crate::playback::{MediaPlayer, PlayQueueBufferManager, PlayerService};
use crate::services::{FilesService, PlaybackMetadataItem, PlaybackMetadataService, SourceMetadataService};
use crate::state::PlayerContext;
use crate::view_models::MediaViewModel;
use crate::view_models::queue_item::QueueItemViewModel;

/// The buffer manager type the properties pane reads from.
pub type MediaBufferManager = PlayQueueBufferManager<QueueItemViewModel<MediaViewModel>>;

/// The rows shown for one media item (`PropertyViewModel`).
#[derive(Default)]
pub struct PropertyViewModel {
    media_properties: Vec<MediaMetadata>,
    video_properties: Vec<MediaMetadata>,
    audio_properties: Vec<MediaMetadata>,
    file_properties: Vec<MediaMetadata>,
    can_navigate_to_file: bool,
    media_file: Option<MediaFile>,
    media_path: Option<String>,
    media_uri: Option<String>,
    files: Option<Rc<dyn FilesService>>,
    metadata: Option<Rc<dyn SourceMetadataService>>,
    playback_metadata: Option<Rc<dyn PlaybackMetadataService>>,
    player_context: Option<Rc<RefCell<PlayerContext<dyn MediaPlayer>>>>,
    player_service: Option<Rc<dyn PlayerService>>,
    buffer: Option<Rc<RefCell<MediaBufferManager>>>,
}

impl PropertyViewModel {
    /// Creates the pane (`new PropertyViewModel(...)`).
    #[must_use]
    pub fn new(
        files: Option<Rc<dyn FilesService>>,
        metadata: Option<Rc<dyn SourceMetadataService>>,
        playback_metadata: Option<Rc<dyn PlaybackMetadataService>>,
        player_context: Option<Rc<RefCell<PlayerContext<dyn MediaPlayer>>>>,
        player_service: Option<Rc<dyn PlayerService>>,
        buffer: Option<Rc<RefCell<MediaBufferManager>>>,
    ) -> Self {
        Self {
            media_properties: Vec::new(),
            video_properties: Vec::new(),
            audio_properties: Vec::new(),
            file_properties: Vec::new(),
            can_navigate_to_file: false,
            media_file: None,
            media_path: None,
            media_uri: None,
            files,
            metadata,
            playback_metadata,
            player_context,
            player_service,
            buffer,
        }
    }

    /// The media rows (`MediaProperties`).
    #[must_use]
    pub fn media_properties(&self) -> &[MediaMetadata] {
        &self.media_properties
    }

    /// The video rows (`VideoProperties`).
    #[must_use]
    pub fn video_properties(&self) -> &[MediaMetadata] {
        &self.video_properties
    }

    /// The audio rows (`AudioProperties`).
    #[must_use]
    pub fn audio_properties(&self) -> &[MediaMetadata] {
        &self.audio_properties
    }

    /// The file rows (`FileProperties`).
    #[must_use]
    pub fn file_properties(&self) -> &[MediaMetadata] {
        &self.file_properties
    }

    /// Whether the file can be shown in a file manager (`CanNavigateToFile`).
    #[must_use]
    pub const fn can_navigate_to_file(&self) -> bool {
        self.can_navigate_to_file
    }

    /// The row for `key`, when the pane shows it.
    #[must_use]
    pub fn value(&self, key: MediaProperty) -> Option<&str> {
        self.media_properties
            .iter()
            .chain(self.video_properties.iter())
            .chain(self.audio_properties.iter())
            .chain(self.file_properties.iter())
            .find(|row| row.key == key)
            .map(|row| row.value.as_str())
    }

    /// Loads the item's metadata and refreshes the rows (`LoadPropertiesAsync`).
    pub fn load_properties(&mut self, media: &Arc<MediaViewModel>) {
        self.load_properties_with(media, &CancellationToken::new());
    }

    /// [`Self::load_properties`] with a cancellation token.
    pub fn load_properties_with(
        &mut self,
        media: &Arc<MediaViewModel>,
        cancellation_token: &CancellationToken,
    ) {
        if !media.details_loaded()
            && let Some(service) = self.metadata.clone()
        {
            media.load_details_source_with(service.as_ref(), cancellation_token);
        }

        let buffered = self
            .buffer
            .as_ref()
            .and_then(|buffer| buffer.borrow().try_get_playback_item_by_media(media));
        if let Some(item) = buffered {
            if let Some(service) = self.playback_metadata.clone() {
                let metadata_item = MetadataItemRef(item.as_ref());
                media.load_details_playback_with(service.as_ref(), &metadata_item, cancellation_token);
            }
        } else if let Some(player) = self.active_player() {
            let active = player.playback_item();
            let same_source = active
                .as_ref()
                .is_some_and(|item| Arc::ptr_eq(item.source(), media.source()));
            match active.filter(|_| same_source) {
                Some(item) => {
                    if let Some(service) = self.playback_metadata.clone() {
                        let metadata_item = MetadataItemRef(item.as_ref());
                        media.load_details_playback_with(
                            service.as_ref(),
                            &metadata_item,
                            cancellation_token,
                        );
                    }
                }
                None => {
                    if let (Some(service), Some(player_service)) =
                        (self.playback_metadata.clone(), self.player_service.clone())
                    {
                        let options = media.options();
                        match player_service.create_playback_item(player.as_ref(), media.source(), &options) {
                            Ok(item) => {
                                // The item exists only for this probe: read its tags, then release it.
                                let metadata_item = MetadataItemRef(item.as_ref());
                                media.load_details_playback_with(
                                    service.as_ref(),
                                    &metadata_item,
                                    cancellation_token,
                                );
                                item.dispose();
                            }
                            Err(error) => {
                                tracing::debug!(
                                    %error,
                                    location = media.location(),
                                    "could not create a playback item for the properties pane"
                                );
                            }
                        }
                    }
                }
            }
        }

        let resolved = media
            .source()
            .as_file()
            .and_then(|source| self.files.as_ref().and_then(|files| files.resolve_file(source)));
        self.update_properties_with_file(media, resolved);
    }

    /// Recomputes the rows from the item's current metadata (`UpdateProperties`).
    pub fn update_properties(&mut self, media: &Arc<MediaViewModel>) {
        self.update_properties_with_file(media, None);
    }

    /// Opens the item's location in the platform file manager (`OpenFileLocation`).
    ///
    /// # Errors
    ///
    /// Returns the files service's error; `Ok(())` when there is nothing to open or no service.
    pub fn open_file_location(&self) -> Result<(), crate::services::FileServiceError> {
        let Some(files) = &self.files else {
            return Ok(());
        };
        if let Some(file) = &self.media_file {
            return files.open_file_location_of(file);
        }
        if let Some(path) = self.media_path.as_deref().filter(|path| !path.is_empty()) {
            return files.open_file_location(path);
        }
        if let Some(uri) = &self.media_uri {
            return files.open_file_location(uri);
        }
        Ok(())
    }

    /// Formats a byte count the way the properties pane does (`BytesToHumanReadable`).
    #[must_use]
    pub fn bytes_to_human_readable(byte_count: i64) -> String {
        let absolute = byte_count.unsigned_abs();
        let (suffix, readable) = if absolute >= 0x1000_0000_0000_0000 {
            ("EB", byte_count >> 50)
        } else if absolute >= 0x0004_0000_0000_0000 {
            ("PB", byte_count >> 40)
        } else if absolute >= 0x0000_0100_0000_0000 {
            ("TB", byte_count >> 30)
        } else if absolute >= 0x0000_0000_4000_0000 {
            ("GB", byte_count >> 20)
        } else if absolute >= 0x0000_0000_0010_0000 {
            ("MB", byte_count >> 10)
        } else if absolute >= 0x0000_0000_0000_0400 {
            ("KB", byte_count)
        } else {
            return format!("{byte_count} B");
        };
        let value = readable as f64 / 1024.0;
        format!("{} {suffix}", format_short(value))
    }

    fn active_player(&self) -> Option<Arc<dyn MediaPlayer>> {
        self.player_context
            .as_ref()
            .and_then(|context| context.borrow().media_player().cloned())
    }

    fn update_properties_with_file(&mut self, media: &Arc<MediaViewModel>, resolved_file: Option<MediaFile>) {
        let info = media.media_info().clone();
        let mut media_rows = Vec::new();
        let mut video_rows = Vec::new();
        let mut audio_rows = Vec::new();
        let mut file_rows = Vec::new();

        match info.media_type {
            MediaPlaybackType::Video => {
                let video = &info.video_properties;
                let title = if video.title.is_empty() {
                    media.name()
                } else {
                    video.title.as_str()
                };
                media_rows.push(MediaMetadata::new(MediaProperty::Title, title));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::Subtitle,
                    video.subtitle.clone(),
                ));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::Year,
                    if video.year > 0 {
                        video.year.to_string()
                    } else {
                        String::new()
                    },
                ));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::Producers,
                    join_names(&video.producers),
                ));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::Writers,
                    join_names(&video.writers),
                ));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::Length,
                    humanizer::to_duration(video.duration),
                ));

                video_rows.push(MediaMetadata::new(
                    MediaProperty::Resolution,
                    format!("{}\u{00d7}{}", video.width, video.height),
                ));
                video_rows.push(MediaMetadata::new(
                    MediaProperty::BitRate,
                    format!("{} kbps", video.bitrate / 1000),
                ));
                audio_rows.push(MediaMetadata::new(
                    MediaProperty::BitRate,
                    format!("{} kbps", info.music_properties.bitrate / 1000),
                ));
            }
            MediaPlaybackType::Music => {
                let music = &info.music_properties;
                media_rows.push(MediaMetadata::new(MediaProperty::Title, music.title.clone()));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::ContributingArtists,
                    music.artist.clone(),
                ));
                media_rows.push(MediaMetadata::new(MediaProperty::Album, music.album.clone()));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::AlbumArtist,
                    music.album_artist.clone(),
                ));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::Composers,
                    join_names(&music.composers),
                ));
                media_rows.push(MediaMetadata::new(MediaProperty::Genre, join_names(&music.genre)));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::Track,
                    music.track_number.to_string(),
                ));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::Year,
                    if music.year > 0 {
                        music.year.to_string()
                    } else {
                        String::new()
                    },
                ));
                media_rows.push(MediaMetadata::new(
                    MediaProperty::Length,
                    humanizer::to_duration(music.duration),
                ));

                audio_rows.push(MediaMetadata::new(
                    MediaProperty::BitRate,
                    format!("{} kbps", music.bitrate / 1000),
                ));
            }
            _ => {}
        }

        if let Some(file_source) = media.source().as_file() {
            self.media_file = resolved_file;
            self.media_path = Some(file_source.path().to_string());
            self.media_uri = None;
            self.can_navigate_to_file = true;
            file_rows.push(MediaMetadata::new(
                MediaProperty::FileType,
                file_source.file_type(),
            ));
            if let Some(file) = &self.media_file
                && let Some(content_type) = file.content_type()
            {
                file_rows.push(MediaMetadata::new(MediaProperty::ContentType, content_type));
            }
            file_rows.push(MediaMetadata::new(
                MediaProperty::Size,
                Self::bytes_to_human_readable(i64::try_from(info.size).unwrap_or(i64::MAX)),
            ));
            file_rows.push(MediaMetadata::new(
                MediaProperty::LastModified,
                info.date_modified.to_string(),
            ));
        } else if let Some(uri_source) = media.source().as_uri() {
            self.media_file = None;
            self.media_path = None;
            let uri = uri_source.uri().to_string();
            self.can_navigate_to_file = is_file_uri(&uri);
            self.media_uri = Some(uri);
        }

        self.media_properties = media_rows;
        self.video_properties = video_rows;
        self.audio_properties = audio_rows;
        self.file_properties = file_rows;
    }
}

impl std::fmt::Debug for PropertyViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PropertyViewModel")
            .field("media", &self.media_properties.len())
            .field("video", &self.video_properties.len())
            .field("audio", &self.audio_properties.len())
            .field("file", &self.file_properties.len())
            .field("can_navigate", &self.can_navigate_to_file)
            .finish_non_exhaustive()
    }
}

/// `string.Join("; ", value)`: the metadata stores one joined string already, so this only normalizes separators.
fn join_names(value: &str) -> String {
    let parts: Vec<&str> = value
        .split([',', ';'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    parts.join("; ")
}

/// `Uri.IsFile` for a source location.
fn is_file_uri(location: &str) -> bool {
    location
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("file:"))
}

/// `value.ToString("0.##")`: at most two decimals, no trailing zeros.
fn format_short(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if (rounded - rounded.trunc()).abs() < f64::EPSILON {
        return format!("{rounded:.0}");
    }
    let text = format!("{rounded:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Borrows a `PlaybackItem` as a `PlaybackMetadataItem`.
///
/// `PlaybackItem` is not a supertrait of `PlaybackMetadataItem`; the blanket impl makes a concrete item one, but a
/// `dyn PlaybackItem` needs this adapter to reach the metadata seam without a downcast. Public because the player
/// and the tests hold trait objects and must hand one to
/// [`MediaViewModel::load_details_playback`](crate::view_models::MediaViewModel::load_details_playback).
pub struct MetadataItemRef<'a>(&'a dyn crate::playback::PlaybackItem);

impl<'a> MetadataItemRef<'a> {
    /// Borrows `item`.
    #[must_use]
    pub const fn new(item: &'a dyn crate::playback::PlaybackItem) -> Self {
        Self(item)
    }
}

impl PlaybackMetadataItem for MetadataItemRef<'_> {
    fn source(&self) -> &dyn MediaSource {
        crate::playback::PlaybackItem::source(self.0).as_ref()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self.0.as_any()
    }
}

// The trait bounds below only appear in documentation links; keep the imports honest.
#[allow(dead_code)]
fn _documented(_: &dyn QueueSlot, _: &MediaInfo, _: &dyn PlaybackMetadataItem, _: &dyn MediaSource) {}
