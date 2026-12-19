//! Shared doubles for the P5-B3 view-model tests.
//!
//! Every upstream suite declares its own small fakes (`DummyFilesService`, `TestMetadataService`, `FakeThumbnailService`,
//! `FakePlayerService`, `FakeBufferManager`). The port needs the same ones in several suites, so they live here and
//! each suite opts into the parts it uses with `#[allow(dead_code)]`.

#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use screenbox_core::factories::{MediaViewModelFactory, SnapshotLookup};
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::{
    DefaultMediaSourceFactory, MediaSource, MediaSourceFactory, PlaylistReader,
};
use screenbox_core::models::library::{MusicLibrary, VideosLibrary};
use screenbox_core::models::{
    MediaFile, MediaFolder, MediaInfo, NeighboringFilesQuery, PlaylistThumbnailItem, StorageItem,
};
use screenbox_core::playback::PlaybackItem;
use screenbox_core::services::{
    FileServiceError, FilesService, MediaThumbnailService, PickerLocationId, PlaybackMetadataItem,
    PlaybackMetadataService, PlaylistThumbnailService, SnapshotSource, SourceMetadataService, Thumbnail,
    ThumbnailFormat,
};
use screenbox_core::state::LibraryContext;
use screenbox_core::testing::MemoryPlaylistReader;
use screenbox_core::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel};

// ---------------------------------------------------------------------------
// Media helpers
// ---------------------------------------------------------------------------

/// A media handle over `https://example.com/{name}.mp3`, named `name` (upstream's `CreateDummyMedia`).
pub fn media(name: &str) -> Arc<MediaViewModel> {
    let source = screenbox_core::media_source::UriMediaSource::new(format!("https://example.com/{name}.mp3"))
        .expect("valid URI");
    let media = Arc::new(MediaViewModel::new(Arc::new(source)));
    media.set_name(name);
    media
}

/// A music handle with a genre tag (the albums/songs page fixtures).
pub fn music_media(name: &str, genre: &str) -> Arc<MediaViewModel> {
    let source = screenbox_core::media_source::UriMediaSource::new(format!("file:///c:/music/{name}.mp3"))
        .expect("valid URI");
    let media = Arc::new(MediaViewModel::new(Arc::new(source)));
    media.set_name(name);
    let mut info = MediaInfo::new(screenbox_core::enums::MediaPlaybackType::Music);
    info.music_properties.title = name.to_string();
    info.music_properties.genre = genre.to_string();
    media.set_media_info(info);
    media
}

/// The library context type the view-model tests use.
pub type TestLibraryContext =
    LibraryContext<(), (), MediaViewModel, AlbumViewModel, ArtistViewModel, MediaViewModel>;

/// A canonical context holding `music`/`videos`, for the page and factory tests.
pub fn library_context(
    music: MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel>,
    videos: VideosLibrary<MediaViewModel>,
) -> Rc<RefCell<TestLibraryContext>> {
    Rc::new(RefCell::new(LibraryContext::with_libraries(None, music, videos)))
}

/// An empty canonical music snapshot with its own placeholder album/artist.
pub fn empty_music() -> MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel> {
    MusicLibrary::with_placeholders(
        Arc::new(AlbumViewModel::new("", "")),
        Arc::new(ArtistViewModel::new("")),
    )
}

/// A factory that never finds anything in a library.
pub fn detached_factory() -> MediaViewModelFactory {
    MediaViewModelFactory::detached(Arc::new(MemoryPlaylistReader::new()))
}

/// A factory over a fixed snapshot.
pub fn snapshot_factory(
    music: MusicLibrary<MediaViewModel, AlbumViewModel, ArtistViewModel>,
    videos: VideosLibrary<MediaViewModel>,
) -> MediaViewModelFactory {
    let reader: Arc<dyn PlaylistReader> = Arc::new(MemoryPlaylistReader::new());
    MediaViewModelFactory::new(
        Arc::new(DefaultMediaSourceFactory::new(reader)),
        Rc::new(SnapshotLookup::new(music, videos)),
    )
}

/// A source factory with no playlist content.
pub fn source_factory() -> Arc<dyn MediaSourceFactory> {
    let reader: Arc<dyn PlaylistReader> = Arc::new(MemoryPlaylistReader::new());
    Arc::new(DefaultMediaSourceFactory::new(reader))
}

// ---------------------------------------------------------------------------
// FilesService
// ---------------------------------------------------------------------------

/// A filesystem service that resolves nothing and opens nothing (upstream's `DummyFilesService`).
#[derive(Default)]
pub struct FakeFiles {
    /// Files the pickers return.
    pub picked: Mutex<Option<Vec<MediaFile>>>,
    /// Folders the folder picker returns.
    pub picked_folder: Mutex<Option<MediaFolder>>,
    /// Whether a picker should fail.
    pub picker_error: Mutex<Option<FileServiceError>>,
    /// Locations `open_file_location` was called with.
    pub opened: Mutex<Vec<String>>,
    /// Paths that resolve to a file.
    pub existing: Mutex<Vec<String>>,
}

impl FakeFiles {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_picked_files(files: Vec<MediaFile>) -> Self {
        let fake = Self::new();
        *fake.picked.lock().expect("lock") = Some(files);
        fake
    }

    pub fn with_picked_folder(folder: MediaFolder) -> Self {
        let fake = Self::new();
        *fake.picked_folder.lock().expect("lock") = Some(folder);
        fake
    }

    pub fn failing(error: FileServiceError) -> Self {
        let fake = Self::new();
        *fake.picker_error.lock().expect("lock") = Some(error);
        fake
    }

    pub fn opened(&self) -> Vec<String> {
        self.opened.lock().expect("lock").clone()
    }
}

impl FilesService for FakeFiles {
    fn get_neighboring_files_query(
        &self,
        _file: &MediaFile,
        _options: Option<&screenbox_core::services::QueryOptions>,
    ) -> Option<Arc<dyn NeighboringFilesQuery>> {
        None
    }

    fn get_supported_items(&self, _folder: &MediaFolder) -> Result<Vec<StorageItem>, FileServiceError> {
        Ok(Vec::new())
    }

    fn pick_file(&self, _formats: &[&str]) -> Result<Option<MediaFile>, FileServiceError> {
        if let Some(error) = self.picker_error.lock().expect("lock").clone() {
            return Err(error);
        }
        Ok(self
            .picked
            .lock()
            .expect("lock")
            .as_ref()
            .and_then(|files| files.first().cloned()))
    }

    fn pick_multiple_files(&self, _formats: &[&str]) -> Result<Option<Vec<MediaFile>>, FileServiceError> {
        if let Some(error) = self.picker_error.lock().expect("lock").clone() {
            return Err(error);
        }
        Ok(self.picked.lock().expect("lock").clone())
    }

    fn pick_save_file(
        &self,
        _suggested_file_name: &str,
        _file_types: &[(String, Vec<String>)],
        _start_location: PickerLocationId,
    ) -> Result<Option<MediaFile>, FileServiceError> {
        Ok(self
            .picked
            .lock()
            .expect("lock")
            .as_ref()
            .and_then(|files| files.first().cloned()))
    }

    fn pick_folder(&self) -> Result<Option<MediaFolder>, FileServiceError> {
        if let Some(error) = self.picker_error.lock().expect("lock").clone() {
            return Err(error);
        }
        Ok(self.picked_folder.lock().expect("lock").clone())
    }

    fn open_file_location(&self, path: &str) -> Result<(), FileServiceError> {
        self.opened.lock().expect("lock").push(path.to_string());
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
        self.existing
            .lock()
            .expect("lock")
            .iter()
            .any(|candidate| candidate == path)
            .then(|| MediaFile::new(path))
    }

    fn try_get_folder_from_path(&self, path: &str) -> Option<MediaFolder> {
        Some(MediaFolder::new(path))
    }

    fn try_get_file_from_token(&self, _token: Option<&str>) -> Option<MediaFile> {
        None
    }

    fn try_get_folder_from_token(&self, _token: Option<&str>) -> Option<MediaFolder> {
        None
    }
}

// ---------------------------------------------------------------------------
// Metadata services
// ---------------------------------------------------------------------------

/// A source probe returning a fixed result and counting its calls.
pub struct FakeSourceMetadata {
    info: Option<MediaInfo>,
    calls: AtomicU32,
}

impl FakeSourceMetadata {
    pub fn returning(info: MediaInfo) -> Self {
        Self {
            info: Some(info),
            calls: AtomicU32::new(0),
        }
    }

    pub fn empty() -> Self {
        Self {
            info: None,
            calls: AtomicU32::new(0),
        }
    }

    pub fn call_count(&self) -> u32 {
        self.calls.load(Ordering::Relaxed)
    }
}

impl SourceMetadataService for FakeSourceMetadata {
    fn get_media_info(
        &self,
        _source: &dyn MediaSource,
        cancellation_token: &CancellationToken,
    ) -> Option<MediaInfo> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        if cancellation_token.is_cancelled() {
            return None;
        }
        self.info.clone()
    }
}

/// A playback probe returning a fixed result, counting its calls and remembering the item it saw.
pub struct FakePlaybackMetadata {
    info: Option<MediaInfo>,
    calls: AtomicU32,
    last_item: Mutex<Option<usize>>,
}

impl FakePlaybackMetadata {
    pub fn returning(info: MediaInfo) -> Self {
        Self {
            info: Some(info),
            calls: AtomicU32::new(0),
            last_item: Mutex::new(None),
        }
    }

    pub fn empty() -> Self {
        Self {
            info: None,
            calls: AtomicU32::new(0),
            last_item: Mutex::new(None),
        }
    }

    pub fn call_count(&self) -> u32 {
        self.calls.load(Ordering::Relaxed)
    }

    /// The address of the last item the probe was handed, so a test can assert which item was probed.
    pub fn last_item_address(&self) -> Option<usize> {
        *self.last_item.lock().expect("lock")
    }
}

impl PlaybackMetadataService for FakePlaybackMetadata {
    fn get_media_info(
        &self,
        item: &dyn PlaybackMetadataItem,
        cancellation_token: &CancellationToken,
    ) -> Option<MediaInfo> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        let address = (item.source() as *const dyn MediaSource).cast::<()>() as usize;
        *self.last_item.lock().expect("lock") = Some(address);
        if cancellation_token.is_cancelled() {
            return None;
        }
        self.info.clone()
    }
}

// ---------------------------------------------------------------------------
// Thumbnail services
// ---------------------------------------------------------------------------

/// A media thumbnail service that returns nothing and records the sources it was asked about
/// (upstream's `FakeThumbnailService`).
#[derive(Default)]
pub struct FakeThumbnails {
    calls: AtomicU32,
    last: Mutex<Option<usize>>,
}

impl FakeThumbnails {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn call_count(&self) -> u32 {
        self.calls.load(Ordering::Relaxed)
    }

    /// The address of the last source the service was handed.
    pub fn last_source_address(&self) -> Option<usize> {
        *self.last.lock().expect("lock")
    }
}

impl MediaThumbnailService for FakeThumbnails {
    fn get_thumbnail(
        &self,
        source: &dyn MediaSource,
        _requested_size: u32,
        _cancellation_token: &CancellationToken,
    ) -> Option<Thumbnail> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        *self.last.lock().expect("lock") = Some((source as *const dyn MediaSource).cast::<()>() as usize);
        None
    }
}

/// What a scripted collage service should do for one call.
#[derive(Clone, Debug)]
pub enum CollageStep {
    /// Return these bytes.
    Bytes(Vec<u8>),
    /// Return nothing.
    None,
    /// Park the call until the test releases it.
    Pending,
}

/// A playlist collage service with per-call scripts (upstream's `FakePlaylistThumbnailService`).
#[derive(Default)]
pub struct FakeCollages {
    reads: Mutex<Vec<CollageStep>>,
    builds: Mutex<Vec<CollageStep>>,
    read_calls: AtomicU32,
    build_calls: AtomicU32,
    deleted: Mutex<Vec<String>>,
    cancelled_builds: AtomicU32,
}

impl FakeCollages {
    pub fn new() -> Self {
        Self::default()
    }

    /// Scripts the read calls, in order; calls past the script return `None`.
    pub fn with_reads(self, steps: Vec<CollageStep>) -> Self {
        *self.reads.lock().expect("lock") = steps;
        self
    }

    /// Scripts the build calls, in order; calls past the script return `None`.
    pub fn with_builds(self, steps: Vec<CollageStep>) -> Self {
        *self.builds.lock().expect("lock") = steps;
        self
    }

    pub fn read_calls(&self) -> u32 {
        self.read_calls.load(Ordering::Relaxed)
    }

    pub fn build_calls(&self) -> u32 {
        self.build_calls.load(Ordering::Relaxed)
    }

    pub fn deleted(&self) -> Vec<String> {
        self.deleted.lock().expect("lock").clone()
    }

    pub fn cancelled_builds(&self) -> u32 {
        self.cancelled_builds.load(Ordering::Relaxed)
    }

    /// Scripts one more read step.
    pub fn push_read(&self, step: CollageStep) {
        self.reads.lock().expect("lock").push(step);
    }

    /// Scripts one more build step.
    pub fn push_build(&self, step: CollageStep) {
        self.builds.lock().expect("lock").push(step);
    }
}

fn next_step(steps: &Mutex<Vec<CollageStep>>) -> CollageStep {
    let mut steps = steps.lock().expect("lock");
    if steps.is_empty() {
        CollageStep::None
    } else {
        steps.remove(0)
    }
}

impl PlaylistThumbnailService for FakeCollages {
    fn read_thumbnail(&self, _playlist_id: &str) -> Option<Vec<u8>> {
        self.read_calls.fetch_add(1, Ordering::Relaxed);
        match next_step(&self.reads) {
            CollageStep::Bytes(bytes) => Some(bytes),
            CollageStep::None | CollageStep::Pending => None,
        }
    }

    fn build_and_cache_thumbnail(
        &self,
        _playlist_id: &str,
        _items: &[PlaylistThumbnailItem],
        cancellation_token: &CancellationToken,
    ) -> Option<Vec<u8>> {
        self.build_calls.fetch_add(1, Ordering::Relaxed);
        if cancellation_token.is_cancelled() {
            self.cancelled_builds.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        match next_step(&self.builds) {
            CollageStep::Bytes(bytes) => Some(bytes),
            CollageStep::None | CollageStep::Pending => None,
        }
    }

    fn delete_thumbnail(&self, playlist_id: &str) {
        self.deleted.lock().expect("lock").push(playlist_id.to_string());
    }
}

/// A thumbnail of the given bytes (what the production backend decodes to).
pub fn thumbnail(bytes: &[u8]) -> Thumbnail {
    Thumbnail::new(bytes.to_vec(), ThumbnailFormat::Jpeg, 4, 4)
}

/// A minimal playback item that counts its own disposal, for the properties-pane and metadata tests
/// (upstream's `DummyPlaybackItem`).
pub struct PlaybackPuppet {
    source: Arc<dyn MediaSource>,
    disposed: std::sync::atomic::AtomicBool,
}

/// Wraps `source` in a playback item that never reads tracks.
pub fn dummy_item(source: Arc<dyn MediaSource>) -> PlaybackPuppet {
    PlaybackPuppet::new(source)
}

impl PlaybackPuppet {
    pub fn new(source: Arc<dyn MediaSource>) -> Self {
        Self {
            source,
            disposed: std::sync::atomic::AtomicBool::new(false),
        }
    }

    pub fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::Acquire)
    }
}

/// A fake files service with a scripted folder listing (upstream's `StubFilesService`).
#[derive(Default)]
pub struct FakeFolders {
    /// Items `get_supported_items` returns.
    pub items: Mutex<Vec<StorageItem>>,
}

impl FakeFolders {
    pub fn with_items(items: Vec<StorageItem>) -> Self {
        Self {
            items: Mutex::new(items),
        }
    }
}

impl FilesService for FakeFolders {
    fn get_neighboring_files_query(
        &self,
        _file: &MediaFile,
        _options: Option<&screenbox_core::services::QueryOptions>,
    ) -> Option<Arc<dyn NeighboringFilesQuery>> {
        None
    }

    fn get_supported_items(&self, _folder: &MediaFolder) -> Result<Vec<StorageItem>, FileServiceError> {
        Ok(self.items.lock().expect("lock").clone())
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
        Some(MediaFile::new(path))
    }

    fn try_get_folder_from_path(&self, path: &str) -> Option<MediaFolder> {
        Some(MediaFolder::new(path))
    }

    fn try_get_file_from_token(&self, _token: Option<&str>) -> Option<MediaFile> {
        None
    }

    fn try_get_folder_from_token(&self, _token: Option<&str>) -> Option<MediaFolder> {
        None
    }
}

/// A queue service over the real parser, a detached media factory and scripted folders.
pub fn queue_service(
    files: Arc<dyn FilesService>,
    settings: Option<Arc<dyn screenbox_core::queue::QueueSettings>>,
    factory: Arc<dyn screenbox_core::queue::QueueMediaFactory<MediaViewModel>>,
) -> Rc<screenbox_core::queue::QueueService<MediaViewModel>> {
    Rc::new(screenbox_core::queue::QueueService::new(factory, files, settings))
}

/// A `QueueSettings` with fixed `ShowRecent`.
pub struct FixedQueueSettings {
    pub show_recent: bool,
}

impl screenbox_core::queue::QueueSettings for FixedQueueSettings {
    fn show_recent(&self) -> bool {
        self.show_recent
    }
}

/// A `SelectionViewModel` with the given active mode.
pub fn selection_with_source(
    items: Vec<Arc<dyn screenbox_core::coordinators::RecentItem<MediaViewModel>>>,
) -> (
    screenbox_core::view_models::SelectionViewModel,
    Rc<dyn screenbox_core::view_models::SelectionSource>,
) {
    struct Source {
        items: Vec<Arc<dyn screenbox_core::coordinators::RecentItem<MediaViewModel>>>,
    }
    impl screenbox_core::view_models::SelectionSource for Source {
        fn len(&self) -> usize {
            self.items.len()
        }
        fn item(&self, index: usize) -> Option<Rc<dyn std::any::Any>> {
            self.items
                .get(index)
                .map(|item| Rc::new(Arc::clone(item)) as Rc<dyn std::any::Any>)
        }
        fn position_of(&self, item: &dyn std::any::Any) -> Option<usize> {
            let item =
                item.downcast_ref::<Arc<dyn screenbox_core::coordinators::RecentItem<MediaViewModel>>>()?;
            self.items
                .iter()
                .position(|candidate| std::ptr::eq(Arc::as_ptr(candidate), Arc::as_ptr(item)))
        }
    }
    let mut selection = screenbox_core::view_models::SelectionViewModel::new();
    selection.set_items_source(Some(Rc::new(Source { items })));
    (selection, Rc::new(Source { items: Vec::new() }))
}

/// The pairwise source identity check the tests need for `MediaViewModel`.
pub fn same_media(left: &Arc<MediaViewModel>, right: &Arc<MediaViewModel>) -> bool {
    Arc::ptr_eq(left, right)
}

impl PlaybackItem for PlaybackPuppet {
    fn source(&self) -> &Arc<dyn MediaSource> {
        &self.source
    }

    fn duration(&self) -> Option<screenbox_core::time::TimeSpan> {
        None
    }

    fn audio_tracks(
        &self,
    ) -> &screenbox_core::playback::SingleSelectTrackList<screenbox_core::playback::AudioTrack> {
        unimplemented!("the properties pane never reads tracks")
    }

    fn video_tracks(
        &self,
    ) -> &screenbox_core::playback::SingleSelectTrackList<screenbox_core::playback::VideoTrack> {
        unimplemented!("the properties pane never reads tracks")
    }

    fn subtitle_tracks(&self) -> &dyn screenbox_core::playback::SubtitleTrackList {
        unimplemented!("the properties pane never reads tracks")
    }

    fn chapters(&self) -> &[screenbox_core::models::ChapterCue] {
        &[]
    }

    fn wait_for_parsed(
        &self,
        _timeout: screenbox_core::time::TimeSpan,
        _cancellation_token: &CancellationToken,
    ) -> bool {
        true
    }

    fn expand_sub_items(
        &self,
        _timeout: screenbox_core::time::TimeSpan,
        _cancellation_token: &CancellationToken,
    ) -> Vec<screenbox_core::media_source::ExpandedMediaItem> {
        Vec::new()
    }

    fn dispose(&self) {
        self.disposed.store(true, Ordering::Release);
    }

    fn is_disposed(&self) -> bool {
        is_disposed(self)
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

fn is_disposed(item: &PlaybackPuppet) -> bool {
    item.is_disposed()
}
