//! Recent folder / playlist-file cards (`MediaCollectionViewModelTests`).

mod support;

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use screenbox_core::enums::RecentItemKind;
use screenbox_core::messages::{QueuePlaybackState, SetQueueMessage, TogglePlayPauseMessage};
use screenbox_core::messaging::MessageBus;
use screenbox_core::models::queue::SessionId;
use screenbox_core::models::{MediaFile, MediaFolder, NeighboringFilesQuery, QueueOrigin, StorageItem};
use screenbox_core::queue::QueueService;
use screenbox_core::services::{
    FileServiceError, FilesService, PickerLocationId, QueryOptions, SnapshotSource,
};
use screenbox_core::testing::MemoryPlaylistReader;
use screenbox_core::view_models::MediaCollectionViewModel;

use support::FakeFolders;

/// A files service that records the folder lookups the card makes.
#[derive(Default)]
struct RecordingFolders {
    token: Mutex<Option<String>>,
    path: Mutex<Option<String>>,
    items: Vec<StorageItem>,
}

impl RecordingFolders {
    fn with_items(items: Vec<StorageItem>) -> Self {
        Self {
            items,
            ..Self::default()
        }
    }

    fn last_token(&self) -> Option<String> {
        self.token.lock().expect("lock").clone()
    }

    fn last_path(&self) -> Option<String> {
        self.path.lock().expect("lock").clone()
    }
}

impl FilesService for RecordingFolders {
    fn get_neighboring_files_query(
        &self,
        _file: &MediaFile,
        _options: Option<&QueryOptions>,
    ) -> Option<Arc<dyn NeighboringFilesQuery>> {
        None
    }

    fn get_supported_items(&self, _folder: &MediaFolder) -> Result<Vec<StorageItem>, FileServiceError> {
        Ok(self.items.clone())
    }

    fn pick_file(&self, _formats: &[&str]) -> Result<Option<MediaFile>, FileServiceError> {
        Ok(None)
    }

    fn pick_multiple_files(&self, _formats: &[&str]) -> Result<Option<Vec<MediaFile>>, FileServiceError> {
        Ok(None)
    }

    fn pick_save_file(
        &self,
        _suggested_file_name: &str,
        _file_types: &[(String, Vec<String>)],
        _start_location: PickerLocationId,
    ) -> Result<Option<MediaFile>, FileServiceError> {
        Ok(None)
    }

    fn pick_folder(&self) -> Result<Option<MediaFolder>, FileServiceError> {
        Ok(None)
    }

    fn open_file_location(&self, _path: &str) -> Result<(), FileServiceError> {
        Ok(())
    }

    fn open_folder(&self, _folder: &MediaFolder) -> Result<(), FileServiceError> {
        Ok(())
    }

    fn open_with(&self, _file: &MediaFile) -> Result<(), FileServiceError> {
        Ok(())
    }

    fn add_to_recent(&self, _item: &StorageItem) -> Option<String> {
        None
    }

    fn get_frame_capture_folder(&self, _token: &str) -> Result<MediaFolder, FileServiceError> {
        Err(FileServiceError::Unsupported("no captures".to_string()))
    }

    fn set_frame_capture_folder(
        &self,
        _folder: &MediaFolder,
        _previous_token: Option<&str>,
    ) -> Result<String, FileServiceError> {
        Err(FileServiceError::Unsupported("no captures".to_string()))
    }

    fn save_snapshot(
        &self,
        _player: &dyn SnapshotSource,
        _frame_capture_folder_token: &str,
        _cancellation_token: &screenbox_core::helpers::CancellationToken,
    ) -> Result<MediaFile, FileServiceError> {
        Err(FileServiceError::Snapshot)
    }

    fn try_get_file_from_path(&self, path: &str) -> Option<MediaFile> {
        Some(MediaFile::new(path))
    }

    fn try_get_folder_from_path(&self, path: &str) -> Option<MediaFolder> {
        *self.path.lock().expect("lock") = Some(path.to_string());
        Some(MediaFolder::new(path))
    }

    fn try_get_file_from_token(&self, token: Option<&str>) -> Option<MediaFile> {
        *self.token.lock().expect("lock") = token.map(str::to_string);
        None
    }

    fn try_get_folder_from_token(&self, token: Option<&str>) -> Option<MediaFolder> {
        *self.token.lock().expect("lock") = token.map(str::to_string);
        None
    }
}

#[allow(clippy::arc_with_non_send_sync)] // the factory is UI-thread confined; QueueService stores it in an Arc
fn factory() -> Arc<dyn screenbox_core::queue::QueueMediaFactory<screenbox_core::view_models::MediaViewModel>>
{
    Arc::new(screenbox_core::factories::MediaViewModelFactory::detached(
        Arc::new(MemoryPlaylistReader::new()),
    ))
}

fn service(files: Arc<dyn FilesService>) -> Rc<QueueService<screenbox_core::view_models::MediaViewModel>> {
    Rc::new(QueueService::new(
        factory(),
        files,
        Some(Arc::new(screenbox_core::queue::StaticQueueSettings {
            show_recent: true,
        })),
    ))
}

#[allow(clippy::arc_with_non_send_sync)] // same UI-thread-confined factory
fn service_with_reader(
    reader: Arc<MemoryPlaylistReader>,
    files: Arc<dyn FilesService>,
) -> Rc<QueueService<screenbox_core::view_models::MediaViewModel>> {
    Rc::new(QueueService::new(
        Arc::new(screenbox_core::factories::MediaViewModelFactory::detached(reader)),
        files,
        Some(Arc::new(screenbox_core::queue::StaticQueueSettings {
            show_recent: true,
        })),
    ))
}

#[test]
fn constructor_detects_folder_versus_playlist_file_path() {
    let files = Arc::new(FakeFolders::default());
    let folder = MediaCollectionViewModel::new(
        "Rock",
        r"C:\Music\Rock",
        Some(service(files.clone())),
        Some("tok1".to_string()),
    );
    let playlist = MediaCollectionViewModel::new(
        "Favorites",
        r"C:\Playlists\fav.m3u8",
        Some(service(files.clone())),
        Some("tok2".to_string()),
    );
    let stream = MediaCollectionViewModel::new(
        "Stream",
        "https://example.com/live.m3u8",
        Some(service(files)),
        None,
    );

    assert!(!folder.is_playlist_file());
    assert!(playlist.is_playlist_file());
    assert!(stream.is_playlist_file());
    assert_eq!(folder.token().as_deref(), Some("tok1"));
}

#[test]
fn queue_playback_state_syncs_badges_when_the_origin_matches() {
    let files = Arc::new(FakeFolders::default());
    let collection = MediaCollectionViewModel::new("Rock", r"C:\Music\Rock", Some(service(files)), None);
    let song = support::media("song1");
    let session = SessionId::new();

    collection.apply_playback_state(&QueuePlaybackState::new(
        session,
        Some(QueueOrigin::media_collection(
            "Rock",
            Some(r"c:\music\rock"),
            None,
        )),
        Some(Arc::clone(&song)),
        true,
    ));
    assert!(collection.is_queue_active());
    assert!(collection.is_playing());

    collection.apply_playback_state(&QueuePlaybackState::new(
        session,
        Some(QueueOrigin::single_media(
            song.location(),
            song.name(),
            song.caption(),
        )),
        Some(song),
        true,
    ));
    assert!(!collection.is_queue_active());
    assert!(!collection.is_playing());
}

#[test]
fn play_resolves_a_live_folder_into_its_files_and_stamps_the_collection_origin() {
    let bus = MessageBus::new();
    let files = Arc::new(FakeFolders::with_items(vec![
        StorageItem::File(MediaFile::new(r"C:\Music\Rock\track1.mp3")),
        StorageItem::File(MediaFile::new(r"C:\Music\Rock\track2.mp3")),
    ]));
    let queue = Rc::new(QueueService::new(
        factory(),
        files,
        Some(Arc::new(screenbox_core::queue::StaticQueueSettings {
            show_recent: true,
        })),
    ));

    let collection = MediaCollectionViewModel::new("Rock", r"C:\Music\Rock", Some(queue), None);

    let sent = Arc::new(Mutex::new(None));
    let recorder = Arc::clone(&sent);
    let _guard = bus.subscribe(
        move |message: &mut SetQueueMessage<
            screenbox_core::view_models::QueueItemViewModel<screenbox_core::view_models::MediaViewModel>,
        >| {
            let origin = message
                .value
                .current_item()
                .and_then(|slot| slot.origin())
                .cloned();
            *recorder.lock().expect("lock") =
                Some((message.should_play, message.value.items().len(), origin));
        },
    );
    let toggled = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let toggled_recorder = Arc::clone(&toggled);
    let _toggle_guard = bus.subscribe(move |_message: &mut TogglePlayPauseMessage| {
        toggled_recorder.store(true, std::sync::atomic::Ordering::Release);
    });

    collection.play(&bus);

    let (should_play, count, origin) = sent.lock().expect("lock").clone().expect("a queue was sent");
    assert!(should_play);
    assert_eq!(count, 2);
    let origin = origin.expect("origin");
    assert_eq!(origin.kind, RecentItemKind::MediaCollection);
    assert_eq!(origin.source_id, r"C:\Music\Rock");

    // Once the card is active, playing again toggles instead of rebuilding the queue.
    collection.apply_playback_state(&QueuePlaybackState::new(
        SessionId::new(),
        Some(origin),
        Some(support::media("track1")),
        true,
    ));
    collection.play(&bus);
    assert!(toggled.load(std::sync::atomic::Ordering::Acquire));
}

#[test]
fn play_resolves_a_live_playlist_into_its_entries_and_toggles_when_active() {
    let bus = MessageBus::new();
    let reader = Arc::new(MemoryPlaylistReader::new());
    reader.insert(
        "/music/playlist.m3u8",
        "#EXTINF:60,Track One\n/music/track1.mp3\n#EXTINF:90,Track Two\n/music/track2.mp3\n"
            .as_bytes()
            .to_vec(),
    );
    let queue = service_with_reader(reader, Arc::new(FakeFolders::default()));
    let collection = MediaCollectionViewModel::new("Rock", "/music/playlist.m3u8", Some(queue), None);

    let sent = Arc::new(Mutex::new(None));
    let recorder = Arc::clone(&sent);
    let _guard = bus.subscribe(
        move |message: &mut SetQueueMessage<
            screenbox_core::view_models::QueueItemViewModel<screenbox_core::view_models::MediaViewModel>,
        >| {
            let entries = message
                .value
                .items()
                .iter()
                .map(|slot| {
                    let media = slot.media();
                    (
                        media.location().to_string(),
                        media.name().to_string(),
                        media.media_info().music_properties.duration,
                    )
                })
                .collect::<Vec<_>>();
            let origin = message
                .value
                .current_item()
                .and_then(|slot| slot.origin())
                .cloned();
            *recorder.lock().expect("lock") = Some((message.should_play, entries, origin));
        },
    );
    let toggled = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let toggled_recorder = Arc::clone(&toggled);
    let _toggle_guard = bus.subscribe(move |_message: &mut TogglePlayPauseMessage| {
        toggled_recorder.store(true, std::sync::atomic::Ordering::Release);
    });

    collection.play(&bus);

    let (should_play, entries, origin) = sent.lock().expect("lock").clone().expect("a queue was sent");
    assert!(should_play);
    assert_eq!(
        entries,
        vec![
            (
                "/music/track1.mp3".to_string(),
                "Track One".to_string(),
                screenbox_core::time::TimeSpan::from_secs(60),
            ),
            (
                "/music/track2.mp3".to_string(),
                "Track Two".to_string(),
                screenbox_core::time::TimeSpan::from_secs(90),
            ),
        ]
    );
    let origin = origin.expect("origin");
    assert_eq!(origin.kind, RecentItemKind::MediaCollection);
    assert_eq!(origin.source_id, "/music/playlist.m3u8");

    // Once the card is active, playing again toggles instead of rebuilding the queue.
    collection.apply_playback_state(&QueuePlaybackState::new(
        SessionId::new(),
        Some(origin),
        Some(support::media("track1")),
        true,
    ));
    collection.play(&bus);
    assert!(toggled.load(std::sync::atomic::Ordering::Acquire));
}

#[test]
fn playable_items_resolve_through_the_queue_service_with_path_and_token() {
    let files = Arc::new(RecordingFolders::with_items(vec![StorageItem::File(
        MediaFile::new(r"C:\Music\Rock\track1.mp3"),
    )]));
    let collection = MediaCollectionViewModel::new(
        "Rock",
        r"C:\Music\Rock",
        Some(service(files.clone())),
        Some("tok-rock".to_string()),
    );

    let items = collection.get_playable_items();

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].location(), r"C:\Music\Rock\track1.mp3");
    assert_eq!(files.last_path().as_deref(), Some(r"C:\Music\Rock"));
    assert_eq!(files.last_token().as_deref(), Some("tok-rock"));
}

#[test]
fn playable_items_are_empty_without_a_queue_service() {
    let collection = MediaCollectionViewModel::new("Rock", r"C:\Music\Rock", None, None);
    assert!(collection.get_playable_items().is_empty());
}

#[test]
#[allow(clippy::arc_with_non_send_sync)] // the bus and card are UI-thread confined
fn bind_playback_syncs_the_initial_state() {
    let bus = MessageBus::new();
    let card = Arc::new(MediaCollectionViewModel::new(
        "Rock",
        r"C:\Music\Rock",
        None,
        None,
    ));
    let state = QueuePlaybackState::new(
        SessionId::new(),
        Some(card.queue_origin()),
        Some(support::media("song1")),
        true,
    );
    let _responder = bus.subscribe(
        move |message: &mut screenbox_core::messages::QueuePlaybackStateRequestMessage<
            screenbox_core::view_models::MediaViewModel,
        >| {
            screenbox_core::messaging::RequestMessage::set_response(message, state.clone());
        },
    );

    let subscription = screenbox_core::view_models::media_collection::bind_playback(&bus, &card);

    assert!(card.is_queue_active());
    assert!(card.is_playing());
    drop(subscription);
}
