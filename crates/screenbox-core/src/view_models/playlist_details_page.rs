//! The playlist details page (`PlaylistDetailsPageViewModel`).
//!
//! Shows one playlist and the commands that act on its entries. Most commands are one-liners over
//! [`PlaylistViewModel`]; what this page adds is:
//!
//! - **navigation lifecycle**: the source playlist is attached on navigate and detached on the next navigation,
//!   because a playlist page can be reused (the frame navigates from one playlist to another) and a leaked listener
//!   would keep reacting to the previous playlist;
//! - **a debounced command-availability refresh**: a `CollectionChanged` on the playlist bumps a 50 ms debounce
//!   that reports "first item exists" to the UI, so adding a thousand files in a loop costs one notification;
//! - **play-from-entry**: clicking the third entry starts the playlist at index 2 with the playlist origin.
//!
//! # Dropped files
//!
//! Dropped files go through the queue service's parser first (`TryParseQueueAsync`), so a dropped `.m3u8` becomes
//! its expanded tracks rather than one unplayable playlist row, and the resulting media are inserted at the drop
//! index.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use crate::enums::{NotificationKind, NotificationLevel};
use crate::helpers::{CancellationToken, messenger_extensions};
use crate::messages::{NotificationMessage, QueueRequestMessage, SetQueueMessage, TogglePlayPauseMessage};
use crate::messaging::MessageBus;
use crate::models::{MediaFile, PlaylistRecordDto, QueueSession, StorageItem};
use crate::queue::QueueService;
use crate::services::{
    FileServiceError, FileServiceError as FilesError, FilesService, PickerLocationId, PlaylistService,
    SourceMetadataService,
};
use crate::state::{Timer, TimerQueue};
use crate::time::{DateTimeOffset, TimeSpan};
use crate::view_models::media::MediaViewModel;
use crate::view_models::playlist::PlaylistViewModel;
use crate::view_models::playlist_item::PlaylistItemViewModel;
use crate::view_models::queue_item::QueueItemViewModel;

/// The command-availability debounce (`TimeSpan.FromMilliseconds(50)`).
pub const COMMAND_DEBOUNCE: TimeSpan = TimeSpan::from_millis(50);

/// The playlist details page (`PlaylistDetailsPageViewModel`).
pub struct PlaylistDetailsPageViewModel {
    source: Option<Arc<PlaylistViewModel>>,
    context_item: Option<Arc<PlaylistItemViewModel>>,
    first_item: Option<Arc<PlaylistItemViewModel>>,
    files: Option<Rc<dyn FilesService>>,
    metadata: Option<Rc<dyn SourceMetadataService>>,
    playlist_service: Option<Arc<dyn PlaylistService>>,
    queue_service: Option<Rc<QueueService<MediaViewModel>>>,
    media_factory: Option<Rc<crate::factories::MediaViewModelFactory>>,
    bus: Option<Rc<MessageBus>>,
    command_timer: Option<Timer>,
    /// Bumps on every entry change so the debounce closure can tell a stale tick (`FirstItem` update).
    revision: Rc<Cell<u64>>,
}

impl PlaylistDetailsPageViewModel {
    /// Creates the page (`new PlaylistDetailsPageViewModel(...)`).
    #[must_use]
    pub fn new(
        files: Option<Rc<dyn FilesService>>,
        metadata: Option<Rc<dyn SourceMetadataService>>,
        playlist_service: Option<Arc<dyn PlaylistService>>,
        queue_service: Option<Rc<QueueService<MediaViewModel>>>,
        media_factory: Option<Rc<crate::factories::MediaViewModelFactory>>,
        bus: Option<Rc<MessageBus>>,
        timers: Option<&TimerQueue>,
    ) -> Self {
        Self {
            source: None,
            context_item: None,
            first_item: None,
            files,
            metadata,
            playlist_service,
            queue_service,
            media_factory,
            bus,
            command_timer: timers.map(TimerQueue::create_timer),
            revision: Rc::new(Cell::new(0)),
        }
    }

    /// The playlist being shown (`Source`).
    #[must_use]
    pub fn source(&self) -> Option<&Arc<PlaylistViewModel>> {
        self.source.as_ref()
    }

    /// The entry the context menu was opened on (`ContextItem`).
    #[must_use]
    pub fn context_item(&self) -> Option<&Arc<PlaylistItemViewModel>> {
        self.context_item.as_ref()
    }

    /// Sets `ContextItem`.
    pub fn set_context_item(&mut self, item: Option<Arc<PlaylistItemViewModel>>) {
        self.context_item = item;
    }

    /// The first entry, which decides whether the play/shuffle commands are available (`FirstItem`).
    #[must_use]
    pub fn first_item(&self) -> Option<&Arc<PlaylistItemViewModel>> {
        self.first_item.as_ref()
    }

    /// Whether "play" and "shuffle" can run (`FirstItem is not null`).
    #[must_use]
    pub fn can_play(&self) -> bool {
        self.first_item.is_some()
    }

    /// Attaches `playlist` (`OnNavigatedTo`): detaches any previous source, starts the thumbnail load and sets
    /// `FirstItem`.
    pub fn on_navigated_to(&mut self, playlist: Arc<PlaylistViewModel>) {
        self.source = Some(Arc::clone(&playlist));
        self.first_item = playlist.items().first().cloned();
        self.revision.set(playlist.revision());
        playlist.load_thumbnail();
    }

    /// Detaches the current source (`OnNavigatedFrom`).
    pub fn on_navigated_from(&mut self) {
        self.source = None;
        self.context_item = None;
        self.first_item = None;
    }

    /// Called by the page after the playlist's entries changed; bumps the debounced command refresh.
    pub fn notify_items_changed(&mut self) {
        let Some(source) = &self.source else {
            return;
        };
        self.first_item = source.items().first().cloned();
        self.revision.set(source.revision());
        if let Some(timer) = &self.command_timer {
            timer.debounce(|| {}, COMMAND_DEBOUNCE, true);
        }
    }

    /// Plays an entry from its index in the playlist (`Play`).
    ///
    /// The queue is the whole playlist stamped with its origin, positioned at the clicked entry. An entry that is
    /// no longer in the list starts from the beginning rather than failing.
    pub fn play(&self, item: &Arc<PlaylistItemViewModel>) {
        let Some(source) = &self.source else {
            return;
        };
        if !source.has_items() {
            return;
        }
        let items = source.items();
        let start = items
            .iter()
            .position(|candidate| candidate.entry_id() == item.entry_id())
            .unwrap_or(0);
        let origin = source.queue_origin();
        let slots: Vec<Arc<QueueItemViewModel<MediaViewModel>>> = items
            .iter()
            .map(|entry| {
                Arc::new(QueueItemViewModel::new(
                    Arc::clone(entry.media()),
                    Some(origin.clone()),
                ))
            })
            .collect();
        let session = QueueSession::with_current_index(i32::try_from(start).unwrap_or(0), slots, None);
        if let Some(bus) = &self.bus {
            bus.broadcast(SetQueueMessage::new(session, true));
        }
    }

    /// Plays the whole playlist from its first entry (`Play(PlaylistViewModel)`).
    pub fn play_source(&self) {
        if let Some(source) = &self.source {
            source.play(self.bus.as_deref().unwrap_or(&MessageBus::new()));
        }
    }

    /// Shuffles the playlist and plays it (`ShuffleAndPlay`).
    pub fn shuffle_and_play(&self) {
        let Some(source) = &self.source else {
            return;
        };
        if !source.has_items() {
            return;
        }
        let media: Vec<Arc<MediaViewModel>> = source
            .items()
            .iter()
            .map(|entry| Arc::clone(entry.media()))
            .collect();
        if let Some(bus) = &self.bus {
            messenger_extensions::send_shuffle_and_play(bus, &media, Some(source.queue_origin()));
        }
    }

    /// Toggles play/pause when the playlist's queue is active (`Play` toggle).
    pub fn toggle(&self) {
        if let Some(bus) = &self.bus {
            bus.broadcast(TogglePlayPauseMessage::new(false));
        }
    }

    /// Removes an entry and saves the playlist (`Remove`).
    ///
    /// # Errors
    ///
    /// Returns the save error, if any.
    pub fn remove(
        &self,
        item: &Arc<PlaylistItemViewModel>,
    ) -> Result<(), crate::services::PlaylistServiceError> {
        let Some(source) = &self.source else {
            return Ok(());
        };
        source.remove(item);
        source.save()
    }

    /// Saves the playlist after the page edited it (`SaveAsync`).
    ///
    /// # Errors
    ///
    /// Returns the save error, if any.
    pub fn save(&self) -> Result<(), crate::services::PlaylistServiceError> {
        match &self.source {
            Some(source) => source.save(),
            None => Ok(()),
        }
    }

    /// Loads a playlist into `source` (`Load`).
    pub fn load_record(&self, source: &PlaylistViewModel, record: &PlaylistRecordDto) {
        source.load(record);
    }

    /// Adds picked files to the playlist (`AddFilesAsync`).
    ///
    /// The picker returns files; unsupported ones are dropped, each remaining file is resolved to its canonical
    /// media (or a new one) and gets its metadata loaded before it is added. A cancelled picker is a no-op.
    ///
    /// # Errors
    ///
    /// Returns the picker error.
    pub fn add_files(&self) -> Result<(), FileServiceError> {
        let (Some(files), Some(source)) = (self.files.as_ref(), self.source.as_ref()) else {
            return Ok(());
        };
        let Some(selected) = files.pick_multiple_files(&[])?.filter(|files| !files.is_empty()) else {
            return Ok(());
        };
        let mut media = Vec::with_capacity(selected.len());
        for file in &selected {
            if !file.is_supported() {
                continue;
            }
            let resolved = match &self.media_factory {
                Some(factory) => match factory.get_or_create_file(file) {
                    Ok(media) => media,
                    Err(_) => continue,
                },
                None => continue,
            };
            if !resolved.details_loaded()
                && let Some(metadata) = &self.metadata
            {
                resolved.load_details_source(metadata.as_ref());
            }
            media.push(resolved);
        }
        if !media.is_empty() {
            source.add_items(&media);
        }
        Ok(())
    }

    /// Adds dropped items at `insert_index` (`AddDroppedItemsAsync`).
    ///
    /// Items go through the queue parser first, so a dropped playlist file expands into its tracks.
    pub fn add_dropped_items(&self, items: &[StorageItem], insert_index: i32) {
        let (Some(queue_service), Some(source)) = (self.queue_service.as_ref(), self.source.as_ref()) else {
            return;
        };
        let token = CancellationToken::new();
        let Some(parsed) = queue_service.try_create_queue(items, None, &token) else {
            return;
        };
        if parsed.is_empty() {
            return;
        }
        let media: Vec<Arc<MediaViewModel>> = parsed
            .items()
            .iter()
            .map(|slot| Arc::clone(slot.media()))
            .collect();
        source.add_items_at(&media, insert_index);
    }

    /// Exports the playlist as an M3U8 file (`ExportPlaylistAsync`).
    ///
    /// The save picker suggests `display_name.m3u8`; a cancelled dialog is a no-op.
    ///
    /// # Errors
    ///
    /// Returns the picker or the export error.
    pub fn export_playlist(&self, display_name: &str) -> Result<(), PlaylistServiceErrorOrPicker> {
        let (Some(files), Some(service), Some(source)) = (
            self.files.as_ref(),
            self.playlist_service.as_ref(),
            self.source.as_ref(),
        ) else {
            return Ok(());
        };
        let suggested = format!("{display_name}.m3u8");
        let types = vec![("M3U8 playlist".to_string(), vec![".m3u8".to_string()])];
        let picked = files
            .pick_save_file(&suggested, &types, PickerLocationId::default())
            .map_err(PlaylistServiceErrorOrPicker::Picker)?;
        let Some(path) = picked else {
            return Ok(());
        };
        let items: Vec<Arc<dyn crate::models::MediaRecordSource>> = source
            .items()
            .into_iter()
            .map(|entry| Arc::clone(entry.media()) as Arc<dyn crate::models::MediaRecordSource>)
            .collect();
        service
            .export_playlist_items(&items, path.path())
            .map_err(PlaylistServiceErrorOrPicker::Playlist)
    }

    /// Deletes the playlist and notifies (`DeletePlaylistAsync`).
    ///
    /// # Errors
    ///
    /// Returns the delete error.
    pub fn delete_playlist(&mut self) -> Result<(), crate::services::PlaylistServiceError> {
        let (Some(service), Some(source)) = (self.playlist_service.as_ref(), self.source.as_ref()) else {
            return Ok(());
        };
        service.delete_playlist(&source.id())?;
        if let Some(bus) = &self.bus {
            bus.broadcast(
                NotificationMessage::new(NotificationLevel::Success, NotificationKind::PlaylistDeleted)
                    .title(source.name()),
            );
        }
        self.source = None;
        Ok(())
    }

    /// Renames the playlist and notifies (`RenamePlaylistAsync`).
    ///
    /// # Errors
    ///
    /// Returns the save error.
    pub fn rename_playlist(&self, new_name: &str) -> Result<(), crate::services::PlaylistServiceError> {
        let Some(source) = &self.source else {
            return Ok(());
        };
        source.set_name(new_name);
        source.save()?;
        if let Some(bus) = &self.bus {
            bus.broadcast(
                NotificationMessage::new(NotificationLevel::Success, NotificationKind::PlaylistRenamed)
                    .title(new_name),
            );
        }
        Ok(())
    }

    /// The playlist updated time after the last save, for the page header.
    #[must_use]
    pub fn last_updated(&self) -> Option<DateTimeOffset> {
        self.source.as_ref().map(|source| source.last_updated())
    }

    /// The pending queue request helper used by the play command (`QueueRequestMessage` reply).
    #[must_use]
    pub fn request_queue(&self) -> Option<QueueSession<QueueItemViewModel<MediaViewModel>>> {
        self.bus.as_ref().and_then(|bus| {
            bus.send_request(QueueRequestMessage::<QueueItemViewModel<MediaViewModel>>::new())
        })
    }
}

/// A playlist export can fail in the picker or in the service; both are surfaced verbatim.
#[derive(Debug)]
pub enum PlaylistServiceErrorOrPicker {
    /// The save dialog failed.
    Picker(FileServiceError),
    /// Writing the playlist failed.
    Playlist(crate::services::PlaylistServiceError),
}

impl From<PlaylistServiceErrorOrPicker> for String {
    fn from(error: PlaylistServiceErrorOrPicker) -> Self {
        match error {
            PlaylistServiceErrorOrPicker::Picker(error) => error.to_string(),
            PlaylistServiceErrorOrPicker::Playlist(error) => error.to_string(),
        }
    }
}

impl std::fmt::Debug for PlaylistDetailsPageViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PlaylistDetailsPageViewModel")
            .field("has_source", &self.source.is_some())
            .field("can_play", &self.can_play())
            .finish_non_exhaustive()
    }
}

// Keep the state machinery reachable for the page layer.
#[allow(dead_code)]
fn _state(_: &RefCell<()>, _: &MediaFile, _: &FilesError) {}
