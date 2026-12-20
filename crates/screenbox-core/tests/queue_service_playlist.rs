//! Real-factory queue resolution (`QueueService` + `MediaViewModelFactory` + `DefaultMediaSourceFactory`).
//!
//! These tests exercise the production factory seam: playlist files, file URIs and remote URIs are resolved by
//! the source factory, and expanded playlist entries keep their title and duration.

mod support;

use std::rc::Rc;
use std::sync::Arc;

use screenbox_core::enums::RecentItemKind;
use screenbox_core::factories::MediaViewModelFactory;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::{
    DefaultMediaSourceFactory, FileMediaSource, MediaSource, MediaSourceError, MediaSourceFactory,
    PlaylistReader,
};
use screenbox_core::models::library::VideosLibrary;
use screenbox_core::models::{MediaFile, MediaFolder, NeighboringFilesQuery, QueueSession, StorageItem};
use screenbox_core::queue::{QueueService, StaticQueueSettings};
use screenbox_core::services::{
    FileServiceError, FilesService, PickerLocationId, QueryOptions, SnapshotSource,
};
use screenbox_core::testing::MemoryPlaylistReader;
use screenbox_core::time::TimeSpan;
use screenbox_core::view_models::{MediaViewModel, QueueItemViewModel};

#[derive(Debug)]
struct NeighborQuery {
    files: Vec<MediaFile>,
}

impl NeighboringFilesQuery for NeighborQuery {
    fn index_of(&self, file: &MediaFile) -> Option<usize> {
        self.files.iter().position(|candidate| candidate == file)
    }

    fn len(&self) -> usize {
        self.files.len()
    }

    fn files_in_range(&self, start: usize, end: usize) -> Vec<MediaFile> {
        self.files
            .iter()
            .skip(start)
            .take(end.saturating_sub(start))
            .cloned()
            .collect()
    }
}

#[derive(Default)]
struct FakeFs {
    folder_items: Vec<StorageItem>,
    neighbors: Vec<MediaFile>,
    missing_files: bool,
}

impl FakeFs {
    fn folder(items: Vec<StorageItem>) -> Self {
        Self {
            folder_items: items,
            ..Self::default()
        }
    }

    fn empty() -> Self {
        Self::default()
    }

    fn with_neighbors(paths: &[&str]) -> Self {
        Self {
            neighbors: paths.iter().map(|path| MediaFile::new(*path)).collect(),
            ..Self::default()
        }
    }

    fn missing() -> Self {
        Self {
            missing_files: true,
            ..Self::default()
        }
    }
}

impl FilesService for FakeFs {
    fn get_neighboring_files_query(
        &self,
        _file: &MediaFile,
        _options: Option<&QueryOptions>,
    ) -> Option<Arc<dyn NeighboringFilesQuery>> {
        (!self.neighbors.is_empty()).then(|| {
            Arc::new(NeighborQuery {
                files: self.neighbors.clone(),
            }) as Arc<dyn NeighboringFilesQuery>
        })
    }

    fn get_supported_items(&self, _folder: &MediaFolder) -> Result<Vec<StorageItem>, FileServiceError> {
        Ok(self.folder_items.clone())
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
        _cancellation_token: &CancellationToken,
    ) -> Result<MediaFile, FileServiceError> {
        Err(FileServiceError::Snapshot)
    }

    fn try_get_file_from_path(&self, path: &str) -> Option<MediaFile> {
        if self.missing_files || path.contains("://") {
            None
        } else {
            Some(MediaFile::new(path))
        }
    }

    fn try_get_folder_from_path(&self, path: &str) -> Option<MediaFolder> {
        (!self.missing_files).then(|| MediaFolder::new(path))
    }

    fn try_get_file_from_token(&self, _token: Option<&str>) -> Option<MediaFile> {
        None
    }

    fn try_get_folder_from_token(&self, _token: Option<&str>) -> Option<MediaFolder> {
        None
    }
}

#[allow(clippy::arc_with_non_send_sync)] // MediaViewModelFactory is UI-thread confined; QueueService stores it in an Arc
fn queue_with_factory(
    factory: MediaViewModelFactory,
    files: Arc<FakeFs>,
) -> Rc<QueueService<MediaViewModel>> {
    Rc::new(QueueService::new(
        Arc::new(factory),
        files,
        Some(Arc::new(StaticQueueSettings { show_recent: true })),
    ))
}

fn queue_with_reader(
    reader: Arc<MemoryPlaylistReader>,
    files: Arc<FakeFs>,
) -> Rc<QueueService<MediaViewModel>> {
    queue_with_factory(MediaViewModelFactory::detached(reader), files)
}

fn reader_with(path: &str, content: &str) -> Arc<MemoryPlaylistReader> {
    let reader = Arc::new(MemoryPlaylistReader::new());
    reader.insert(path, content.as_bytes().to_vec());
    reader
}

fn locations(session: &QueueSession<QueueItemViewModel<MediaViewModel>>) -> Vec<String> {
    session
        .items()
        .iter()
        .map(|slot| slot.media().location().to_string())
        .collect()
}

#[test]
fn ordinary_folder_files_are_queued_in_order_without_expansion() {
    let files = Arc::new(FakeFs::folder(vec![
        StorageItem::File(MediaFile::new("/music/a.mp3")),
        StorageItem::File(MediaFile::new("/music/b.mp3")),
    ]));
    let service = queue_with_reader(Arc::new(MemoryPlaylistReader::new()), files);

    let session = service
        .try_create_queue(
            &[StorageItem::Folder(MediaFolder::new("/music"))],
            None,
            &CancellationToken::new(),
        )
        .expect("queue");

    assert_eq!(locations(&session), vec!["/music/a.mp3", "/music/b.mp3"]);
    for slot in session.items() {
        assert!(slot.media().source().as_file().is_some());
        assert!(slot.media().source().as_expandable().is_none());
    }
    let origin = session
        .current_item()
        .and_then(|slot| slot.origin())
        .expect("origin");
    assert_eq!(origin.kind, RecentItemKind::MediaCollection);
    assert_eq!(origin.source_id, "/music");
}

#[test]
fn folder_with_m3u_playlist_expands_entries_in_place() {
    let reader = reader_with(
        "/music/list.m3u",
        "#EXTINF:90,First Song\n/music/in1.mp3\n#EXTINF:30,Second Song\n/music/in2.mp3\n",
    );
    let files = Arc::new(FakeFs::folder(vec![
        StorageItem::File(MediaFile::new("/music/a.mp3")),
        StorageItem::File(MediaFile::new("/music/list.m3u")),
        StorageItem::File(MediaFile::new("/music/b.mp3")),
    ]));
    let service = queue_with_reader(reader, files);

    let session = service
        .try_create_queue(
            &[StorageItem::Folder(MediaFolder::new("/music"))],
            None,
            &CancellationToken::new(),
        )
        .expect("queue");

    assert_eq!(
        locations(&session),
        vec!["/music/a.mp3", "/music/in1.mp3", "/music/in2.mp3", "/music/b.mp3"]
    );
    let first = session.items()[1].media();
    assert_eq!(first.name(), "First Song");
    assert_eq!(
        first.media_info().music_properties.duration,
        TimeSpan::from_secs(90)
    );
    assert_eq!(
        first.media_info().video_properties.duration,
        TimeSpan::from_secs(90)
    );
    let second = session.items()[2].media();
    assert_eq!(second.name(), "Second Song");
    assert_eq!(
        second.media_info().music_properties.duration,
        TimeSpan::from_secs(30)
    );
    assert!(
        session
            .items()
            .iter()
            .all(|slot| slot.media().source().as_expandable().is_none())
    );
}

#[test]
fn folder_with_uppercase_m3u8_expands_entries() {
    let reader = reader_with("/music/LIST.M3U8", "#EXTINF:10,Upper Entry\n/music/upper.mp3\n");
    let files = Arc::new(FakeFs::folder(vec![StorageItem::File(MediaFile::new(
        "/music/LIST.M3U8",
    ))]));
    let service = queue_with_reader(reader, files);

    let session = service
        .try_create_queue(
            &[StorageItem::Folder(MediaFolder::new("/music"))],
            None,
            &CancellationToken::new(),
        )
        .expect("queue");

    assert_eq!(locations(&session), vec!["/music/upper.mp3"]);
    assert_eq!(session.items()[0].media().name(), "Upper Entry");
}

#[test]
fn empty_playlist_falls_back_to_the_playlist_item() {
    let files = Arc::new(FakeFs::folder(vec![StorageItem::File(MediaFile::new(
        "/music/list.m3u",
    ))]));
    let service = queue_with_reader(Arc::new(MemoryPlaylistReader::new()), files);

    let session = service
        .try_create_queue(
            &[StorageItem::Folder(MediaFolder::new("/music"))],
            None,
            &CancellationToken::new(),
        )
        .expect("queue");

    assert_eq!(locations(&session), vec!["/music/list.m3u"]);
    assert!(session.items()[0].media().source().as_expandable().is_some());
}

#[test]
fn direct_m3u_and_m3u8_files_and_collection_resolution_expand() {
    let reader = Arc::new(MemoryPlaylistReader::new());
    reader.insert(
        "/music/list.m3u",
        "#EXTINF:5,Direct\n/music/one.mp3\n/music/two.mp3\n"
            .as_bytes()
            .to_vec(),
    );
    reader.insert(
        "/music/list.m3u8",
        "#EXTINF:8,Direct Eight\n/music/eight.mp3\n".as_bytes().to_vec(),
    );
    let service = queue_with_reader(reader, Arc::new(FakeFs::empty()));

    let direct_m3u = service
        .try_create_queue(
            &[StorageItem::File(MediaFile::new("/music/list.m3u"))],
            None,
            &CancellationToken::new(),
        )
        .expect("m3u queue");
    assert_eq!(locations(&direct_m3u), vec!["/music/one.mp3", "/music/two.mp3"]);
    assert_eq!(direct_m3u.items()[0].media().name(), "Direct");
    assert_eq!(direct_m3u.items()[1].media().name(), "two.mp3");
    let origin = direct_m3u
        .current_item()
        .and_then(|slot| slot.origin())
        .expect("origin");
    assert_eq!(origin.kind, RecentItemKind::MediaCollection);
    assert_eq!(origin.source_id, "/music/list.m3u");

    let resolved = service
        .try_resolve_collection_queue("/music/list.m3u8", None, &CancellationToken::new())
        .expect("collection");
    assert_eq!(locations(&resolved), vec!["/music/eight.mp3"]);
    assert_eq!(resolved.items()[0].media().name(), "Direct Eight");
}

#[test]
fn file_uri_naming_a_playlist_resolves_and_expands() {
    let reader = reader_with(
        "/tmp/music/list.m3u",
        "#EXTINF:12,From File URI\n/tmp/music/entry.mp3\n",
    );
    let service = queue_with_reader(reader, Arc::new(FakeFs::empty()));

    let session = service.parse_uri("file:///tmp/music/list.m3u").expect("session");

    assert_eq!(session.items().len(), 1);
    let current = session.current_item().expect("current");
    assert_eq!(current.media().location(), "/tmp/music/entry.mp3");
    assert_eq!(current.media().name(), "From File URI");
    assert_eq!(
        current.media().media_info().music_properties.duration,
        TimeSpan::from_secs(12)
    );
    let origin = current.origin().expect("origin");
    assert_eq!(origin.kind, RecentItemKind::MediaCollection);
    assert_eq!(origin.source_id, "/tmp/music/list.m3u");
}

#[test]
fn remote_uri_stays_a_single_uri_source() {
    let service = queue_with_reader(Arc::new(MemoryPlaylistReader::new()), Arc::new(FakeFs::empty()));

    let parsed = service
        .parse_uri("https://example.com/live/stream.m3u8")
        .expect("session");
    assert_eq!(parsed.items().len(), 1);
    let media = parsed.current_item().expect("current").media();
    assert_eq!(media.location(), "https://example.com/live/stream.m3u8");
    assert_eq!(media.name(), "stream.m3u8");
    assert!(media.source().as_uri().is_some());
    assert!(media.source().as_expandable().is_none());

    let resolved = service
        .try_resolve_collection_queue(
            "https://example.com/live/stream.m3u8",
            None,
            &CancellationToken::new(),
        )
        .expect("collection");
    assert_eq!(resolved.items().len(), 1);
    let media = resolved.current_item().expect("current").media();
    assert_eq!(media.location(), "https://example.com/live/stream.m3u8");
    assert!(media.source().as_uri().is_some());
}

#[test]
fn invalid_and_missing_locations_fail_without_file_source_fallback() {
    let service = queue_with_reader(Arc::new(MemoryPlaylistReader::new()), Arc::new(FakeFs::missing()));

    assert!(matches!(
        service.parse_uri(""),
        Err(MediaSourceError::EmptyLocation)
    ));
    assert!(matches!(
        service.parse_uri("not a uri"),
        Err(MediaSourceError::InvalidUri(_))
    ));
    assert!(matches!(
        service.parse_file(&MediaFile::new("")),
        Err(MediaSourceError::EmptyLocation)
    ));
    assert!(
        service
            .try_create_queue(
                &[StorageItem::File(MediaFile::new(""))],
                None,
                &CancellationToken::new(),
            )
            .is_none()
    );
    assert!(
        service
            .try_resolve_collection_queue("/music/missing.m3u", None, &CancellationToken::new())
            .is_none()
    );
    assert!(
        service
            .try_resolve_collection_queue("", None, &CancellationToken::new())
            .is_none()
    );
}

#[test]
fn neighboring_playlists_are_skipped_unless_selected() {
    let reader = reader_with(
        "/music/list.m3u",
        "#EXTINF:20,Neighbor One\n/music/n1.mp3\n#EXTINF:40,Neighbor Two\n/music/n2.mp3\n",
    );
    let files = Arc::new(FakeFs::with_neighbors(&[
        "/music/a.mp3",
        "/music/list.m3u",
        "/music/b.mp3",
    ]));
    let service = queue_with_reader(reader, files);
    let token = CancellationToken::new();

    let single = service
        .try_create_queue(&[StorageItem::File(MediaFile::new("/music/a.mp3"))], None, &token)
        .expect("single");
    assert!(single.neighboring_files_query().is_some());

    let neighbors = service.add_neighboring_files(single, &token);
    assert_eq!(locations(&neighbors), vec!["/music/a.mp3", "/music/b.mp3"]);

    let items = vec![
        StorageItem::File(MediaFile::new("/music/a.mp3")),
        StorageItem::File(MediaFile::new("/music/list.m3u")),
        StorageItem::File(MediaFile::new("/music/b.mp3")),
    ];
    let selected = service
        .try_parse_queue(&items, Some(&MediaFile::new("/music/list.m3u")), false, &token)
        .expect("selected");
    assert_eq!(
        locations(&selected),
        vec!["/music/a.mp3", "/music/n1.mp3", "/music/n2.mp3", "/music/b.mp3"]
    );
    assert_eq!(
        selected.current_item().expect("current").media().location(),
        "/music/n1.mp3"
    );
}

#[test]
fn canonical_library_identity_is_preserved_and_expanded_entries_stay_fresh() {
    let canonical_source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new("/tmp/music/library.mp3"));
    let canonical = Arc::new(MediaViewModel::new(canonical_source));
    canonical.set_name("Library Name");
    let context = support::library_context(
        support::empty_music(),
        VideosLibrary::new(vec![Arc::clone(&canonical)]),
    );
    let reader = Arc::new(MemoryPlaylistReader::new());
    reader.insert(
        "/tmp/music/playlist.m3u",
        "#EXTINF:15,Playlist Title\n/tmp/music/library.mp3\n"
            .as_bytes()
            .to_vec(),
    );
    let reader: Arc<dyn PlaylistReader> = reader;
    let source_factory: Arc<dyn MediaSourceFactory> =
        Arc::new(DefaultMediaSourceFactory::new(Arc::clone(&reader)));
    let factory = MediaViewModelFactory::with_context(source_factory, context);
    let service = queue_with_factory(factory, Arc::new(FakeFs::empty()));

    let from_file = service
        .parse_file(&MediaFile::new("/tmp/music/library.mp3"))
        .expect("file session");
    assert!(Arc::ptr_eq(
        from_file.current_item().expect("current").media(),
        &canonical
    ));

    let from_uri = service
        .parse_uri("file:///tmp/music/library.mp3")
        .expect("uri session");
    assert!(Arc::ptr_eq(
        from_uri.current_item().expect("current").media(),
        &canonical
    ));

    let playlist = service
        .try_resolve_collection_queue("/tmp/music/playlist.m3u", None, &CancellationToken::new())
        .expect("playlist session");
    let entry = playlist.current_item().expect("current").media();
    assert!(!Arc::ptr_eq(entry, &canonical));
    assert_eq!(entry.name(), "Playlist Title");
    assert_eq!(canonical.name(), "Library Name");
    assert_eq!(canonical.media_info().music_properties.duration, TimeSpan::ZERO);
}
