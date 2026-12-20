//! Headless play-queue scenario against a real libvlc runtime (P4-B6 gate).
//!
//! This drives `PlayQueueCoordinator` with `VlcMediaPlayer` and a real playback-item buffer — no UI, no window
//! (`--vout=dummy --aout=dummy`). It is the end-to-end half of the coordinator gate; the pure-domain half is the
//! unit-test module inside `screenbox-core::queue::coordinator`.
//!
//! ```text
//! SCREENBOX_LIBVLC_DIR=$HOME/.local/share/screenbox-rs/dev/vlc3/root/usr/lib \
//!     cargo test -p screenbox-vlc --features libvlc-tests --test queue -- --test-threads=1
//! SCREENBOX_LIBVLC_DIR=$HOME/.local/share/cone-player/usr/lib \
//!     cargo test -p screenbox-vlc --features libvlc-tests --test queue -- --test-threads=1
//! ```
//!
//! The scenario is the one the plan names: open a folder, next/previous, shuffle on and off, repeat one and all,
//! remove the current item, insert next, run to the end of the queue, and confirm memory stays flat across a
//! thousand queue operations. Every step asserts against coordinator/context state, and the advance path is
//! exercised through `MediaEnded` so the "no libvlc call from the callback thread" rule is covered too.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use screenbox_core::enums::{MediaPlaybackAutoRepeatMode, MediaPlaybackState};
use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::FileMediaSource;
use screenbox_core::media_source::MediaSource;
use screenbox_core::models::{MediaFile, MediaFolder, NeighboringFilesQuery, StorageItem};
use screenbox_core::playback::{MediaPlayer, PlayQueueBufferManager, QueueMedia};
use screenbox_core::queue::{
    PlayQueueCoordinator, PlayQueueCoordinatorConfig, QueueMediaFactory, QueueService, StaticQueueSettings,
};
use screenbox_core::services::{
    FileServiceError, FilesService, PickerLocationId, QueryOptions, SnapshotSource,
};
use screenbox_core::state::{PlayQueueContext, PlaybackSettingsContext, PlayerContext};
use screenbox_core::testing::{MemorySettingsStorage, TestMedia};
use screenbox_core::time::TimeSpan;
use screenbox_core::view_models::QueueItemViewModel;
use screenbox_vlc::handle::Instance;
use screenbox_vlc::loader;
use screenbox_vlc::player::VlcMediaPlayer;
use screenbox_vlc::services::PlayerService;

/// How long a step waits for playback to start before failing.
const TIMEOUT: Duration = Duration::from_secs(20);

type Slot = QueueItemViewModel<TestMedia>;

fn loaded() -> Option<&'static loader::Libvlc> {
    match loader::load() {
        Ok(lib) => Some(lib),
        Err(err) => {
            #[cfg(feature = "libvlc-tests")]
            panic!(
                "libvlc-tests is enabled but no runtime loaded: {err}\n\
                 set SCREENBOX_LIBVLC_DIR to the directory containing libvlc.so.<n>"
            );

            #[cfg(not(feature = "libvlc-tests"))]
            {
                eprintln!(
                    "skipping libvlc test: no runtime available ({err})\n\
                     set SCREENBOX_LIBVLC_DIR to the directory containing libvlc.so.<n>"
                );
                None
            }
        }
    }
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/media")
}

fn fixture(name: &str) -> Option<PathBuf> {
    let path = fixture_dir().join(name);
    if path.is_file() {
        Some(path)
    } else {
        eprintln!("skipping libvlc test: fixture missing ({})", path.display());
        None
    }
}

macro_rules! require_fixture {
    ($name:expr) => {
        match fixture($name) {
            Some(path) => path,
            None => return,
        }
    };
}

/// Media handles are `TestMedia`; the app will use `MediaViewModel` (P5-B3), which has the same contract.
#[derive(Default)]
struct MediaFactory;

impl QueueMediaFactory<TestMedia> for MediaFactory {
    fn create(&self, source: Arc<dyn MediaSource>) -> Arc<TestMedia> {
        Arc::new(TestMedia::new(source))
    }

    fn create_expanded(&self, item: &screenbox_core::media_source::ExpandedMediaItem) -> Arc<TestMedia> {
        self.create(Arc::clone(&item.source))
    }

    fn get_or_create_file(
        &self,
        file: &MediaFile,
    ) -> Result<Arc<TestMedia>, screenbox_core::media_source::MediaSourceError> {
        use screenbox_core::media_source::MediaSourceFactory as _;
        let reader: Arc<dyn screenbox_core::media_source::PlaylistReader> =
            Arc::new(screenbox_core::testing::MemoryPlaylistReader::new());
        let factory = screenbox_core::media_source::DefaultMediaSourceFactory::new(reader);
        let source = factory.create(file.path())?;
        Ok(self.create(source))
    }

    fn get_or_create_uri(
        &self,
        uri: &str,
    ) -> Result<Arc<TestMedia>, screenbox_core::media_source::MediaSourceError> {
        use screenbox_core::media_source::MediaSourceFactory as _;
        let reader: Arc<dyn screenbox_core::media_source::PlaylistReader> =
            Arc::new(screenbox_core::testing::MemoryPlaylistReader::new());
        let factory = screenbox_core::media_source::DefaultMediaSourceFactory::new(reader);
        let source = factory.create_uri(uri)?;
        Ok(self.create(source))
    }
}

#[derive(Debug)]
struct Query {
    files: Vec<MediaFile>,
}

impl NeighboringFilesQuery for Query {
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

/// A filesystem service over the fixture directory: real paths, no pickers.
struct Fixtures {
    root: PathBuf,
}

impl FilesService for Fixtures {
    fn get_neighboring_files_query(
        &self,
        file: &MediaFile,
        _options: Option<&QueryOptions>,
    ) -> Option<Arc<dyn NeighboringFilesQuery>> {
        let parent = Path::new(file.path()).parent()?.to_path_buf();
        let mut files: Vec<MediaFile> = std::fs::read_dir(parent)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| MediaFile::new(entry.path().display().to_string()))
            .filter(MediaFile::is_supported)
            .collect();
        files.sort_by(|a, b| a.path().cmp(b.path()));
        Some(Arc::new(Query { files }))
    }

    fn get_supported_items(&self, folder: &MediaFolder) -> Result<Vec<StorageItem>, FileServiceError> {
        let mut items: Vec<StorageItem> = std::fs::read_dir(folder.path())
            .map_err(|error| FileServiceError::Unsupported(error.to_string()))?
            .filter_map(Result::ok)
            .map(|entry| MediaFile::new(entry.path().display().to_string()))
            .filter(MediaFile::is_supported)
            .map(StorageItem::File)
            .collect();
        items.sort_by(|a, b| match (a, b) {
            (StorageItem::File(a), StorageItem::File(b)) => a.path().cmp(b.path()),
            _ => std::cmp::Ordering::Equal,
        });
        Ok(items)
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
        Ok(MediaFolder::new(self.root.display().to_string()))
    }

    fn set_frame_capture_folder(
        &self,
        folder: &MediaFolder,
        _previous_token: Option<&str>,
    ) -> Result<String, FileServiceError> {
        Ok(folder.path().to_string())
    }

    fn save_snapshot(
        &self,
        _player: &dyn SnapshotSource,
        _frame_capture_folder_token: &str,
        _cancellation_token: &CancellationToken,
    ) -> Result<MediaFile, FileServiceError> {
        Err(FileServiceError::Unsupported("snapshot".to_string()))
    }

    fn try_get_file_from_path(&self, path: &str) -> Option<MediaFile> {
        Path::new(path).is_file().then(|| MediaFile::new(path))
    }

    fn try_get_folder_from_path(&self, path: &str) -> Option<MediaFolder> {
        Path::new(path).is_dir().then(|| MediaFolder::new(path))
    }

    fn try_get_file_from_token(&self, token: Option<&str>) -> Option<MediaFile> {
        token.and_then(|token| self.try_get_file_from_path(token))
    }

    fn try_get_folder_from_token(&self, token: Option<&str>) -> Option<MediaFolder> {
        token.and_then(|token| self.try_get_folder_from_path(token))
    }
}

struct Session {
    coordinator: Rc<RefCell<PlayQueueCoordinator<TestMedia>>>,
    queue_service: QueueService<TestMedia>,
    player: Arc<VlcMediaPlayer>,
    _player_context: Rc<RefCell<PlayerContext<dyn MediaPlayer>>>,
    _instance: Arc<Instance>,
    _subscriptions: screenbox_core::queue::CoordinatorSubscriptions,
}

impl Session {
    fn new(lib: &'static loader::Libvlc, root: &Path) -> Self {
        let args = vec![
            "--no-video-title-show".to_owned(),
            "--vout=dummy".to_owned(),
            "--aout=dummy".to_owned(),
        ];
        let instance = Instance::new(lib, &args).expect("libvlc instance");
        let player = VlcMediaPlayer::new(&instance).expect("libvlc player");

        let bus = Rc::new(screenbox_core::messaging::MessageBus::new());
        let storage = MemorySettingsStorage::new();
        let settings = Rc::new(RefCell::new(PlaybackSettingsContext::new(
            storage,
            Some(Rc::clone(&bus)),
        )));
        let files = Arc::new(Fixtures {
            root: root.to_path_buf(),
        });
        let queue_service = QueueService::new(
            Arc::new(MediaFactory) as Arc<dyn QueueMediaFactory<TestMedia>>,
            files as Arc<dyn FilesService>,
            Some(Arc::new(StaticQueueSettings { show_recent: false })
                as Arc<dyn screenbox_core::queue::QueueSettings>),
        );
        let buffer = PlayQueueBufferManager::new(
            Rc::new(PlayerService::new()) as Rc<dyn screenbox_core::playback::PlayerService>,
            None,
        );

        let erased: Arc<dyn MediaPlayer> = player.clone();
        let player_context: Rc<RefCell<PlayerContext<dyn MediaPlayer>>> =
            Rc::new(RefCell::new(PlayerContext::new(Some(Rc::clone(&bus)))));
        player_context
            .borrow_mut()
            .set_media_player(Some(Arc::clone(&erased)));

        let coordinator = Rc::new(RefCell::new(PlayQueueCoordinator::new(
            PlayQueueCoordinatorConfig {
                context: PlayQueueContext::new(),
                player_context: Rc::clone(&player_context),
                queue_service: queue_service.clone(),
                playback_settings: Rc::clone(&settings),
                transport: Arc::new(screenbox_core::queue::NoopTransportControls),
                media_factory: Arc::new(MediaFactory),
                buffer,
                messages: Some(bus.sender()),
            },
        )));
        let subscriptions = PlayQueueCoordinator::subscribe(&coordinator, &bus);

        Self {
            coordinator,
            queue_service,
            player,
            _player_context: player_context,
            _instance: instance,
            _subscriptions: subscriptions,
        }
    }

    /// A single-file queue built the way the app builds one, so it carries the neighboring-folder query.
    fn single_file_queue(&self, path: &Path) -> screenbox_core::models::QueueSession<Slot> {
        self.queue_service
            .try_create_queue(
                &[StorageItem::File(MediaFile::new(path.display().to_string()))],
                None,
                &CancellationToken::new(),
            )
            .expect("single-file queue")
    }

    fn drain(&self) -> usize {
        self.coordinator.borrow_mut().drain()
    }

    fn set_queue(&self, session: screenbox_core::models::QueueSession<Slot>, should_play: bool) {
        self.coordinator
            .borrow_mut()
            .receive_set_queue(session, should_play);
    }

    fn single_file_location(&self) -> String {
        self.player
            .playback_item()
            .map(|item| item.source().location().to_string())
            .unwrap_or_default()
    }

    fn current(&self) -> Option<Arc<Slot>> {
        self.coordinator.borrow().context().current_item().cloned()
    }

    fn locations(&self) -> Vec<String> {
        self.coordinator
            .borrow()
            .context()
            .items()
            .as_slice()
            .iter()
            .map(|slot| slot.media().location().to_string())
            .collect()
    }

    /// Waits until the player reports `state`, draining coordinator work each tick.
    fn wait_for_state(&self, state: MediaPlaybackState) {
        let started = Instant::now();
        while self.player.playback_state() != state {
            assert!(
                started.elapsed() < TIMEOUT,
                "timed out waiting for {state:?}; player is {:?}",
                self.player.playback_state()
            );
            self.drain();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Waits until playback reaches the end of the loaded item (position stops short of the duration).
    fn wait_for_end(&self) {
        let started = Instant::now();
        loop {
            self.drain();
            let position = self.player.position();
            let duration = self.player.natural_duration();
            if duration.ticks() > 0 && position >= duration - TimeSpan::from_millis(300) {
                return;
            }
            assert!(
                started.elapsed() < TIMEOUT,
                "timed out waiting for the item to end; position {position:?} of {duration:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            return rest
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<u64>().ok())
                .map(|kb| kb * 1024);
        }
    }
    None
}

fn queue_from_paths(paths: &[PathBuf]) -> screenbox_core::models::QueueSession<Slot> {
    let factory = MediaFactory;
    let slots: Vec<Arc<Slot>> = paths
        .iter()
        .map(|path| {
            let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(path.display().to_string()));
            Arc::new(QueueItemViewModel::new(factory.create(source), None))
        })
        .collect();
    screenbox_core::models::QueueSession::with_current_index(0, slots, None)
}

#[test]
fn headless_queue_playback_scenario() {
    let lib = match loaded() {
        Some(lib) => lib,
        None => return,
    };
    let clip = require_fixture!("clip-h264-aac.mp4");
    let track = require_fixture!("track.ogg");
    let root = fixture_dir();
    let session = Session::new(lib, &root);

    eprintln!("step: set queue");
    let queue = queue_from_paths(&[clip.clone(), track.clone()]);
    session.set_queue(queue, true);
    session.wait_for_state(MediaPlaybackState::Playing);

    eprintln!("step: next");
    // --- next / previous -------------------------------------------------
    assert_eq!(session.locations().len(), 2);
    let first = session.current().expect("current").media().location().to_string();
    session.coordinator.borrow_mut().next();
    session.wait_for_state(MediaPlaybackState::Playing);
    let second = session.current().expect("current").media().location().to_string();
    assert_ne!(first, second, "next advanced to the second item");
    assert!(second.ends_with("track.ogg"));

    session.coordinator.borrow_mut().previous();
    session.wait_for_state(MediaPlaybackState::Playing);
    assert_eq!(
        session.current().expect("current").media().location(),
        first,
        "previous went back"
    );

    eprintln!("step: shuffle");
    // --- shuffle on and off ----------------------------------------------
    let before: Vec<String> = session.locations();
    session.coordinator.borrow_mut().set_shuffle_mode(true);
    assert!(session.coordinator.borrow().context().shuffle_mode());
    let mut shuffled: Vec<String> = session.locations();
    shuffled.sort();
    let mut sorted_before = before.clone();
    sorted_before.sort();
    assert_eq!(shuffled, sorted_before, "shuffle is a permutation");
    session.coordinator.borrow_mut().set_shuffle_mode(false);
    assert_eq!(session.locations(), before, "restore brings the order back");

    eprintln!("step: repeat one");
    // --- repeat one ------------------------------------------------------
    session
        .coordinator
        .borrow_mut()
        .set_repeat_mode(MediaPlaybackAutoRepeatMode::Track);
    let current = session.current().expect("current").clone();
    session.player.set_position(TimeSpan::from_secs(5));
    session.wait_for_end();
    session.drain();
    assert!(
        Arc::ptr_eq(&session.current().expect("current"), &current),
        "track repeat keeps the same item"
    );

    eprintln!("step: repeat all");
    // --- repeat all + end of queue ---------------------------------------
    session
        .coordinator
        .borrow_mut()
        .set_repeat_mode(MediaPlaybackAutoRepeatMode::List);
    let first_item = session.coordinator.borrow().context().items().as_slice()[0].clone();
    session.coordinator.borrow_mut().next();
    session.wait_for_state(MediaPlaybackState::Playing);
    session.player.set_position(TimeSpan::from_secs(4));
    session.wait_for_end();
    // The end of the last item wraps to the first one under list repeat.
    let started = Instant::now();
    while !session
        .current()
        .is_some_and(|slot| Arc::ptr_eq(&slot, &first_item))
    {
        session.drain();
        assert!(
            started.elapsed() < TIMEOUT,
            "list repeat did not wrap to the first item"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    session
        .coordinator
        .borrow_mut()
        .set_repeat_mode(MediaPlaybackAutoRepeatMode::None);

    eprintln!("step: remove/insert");
    // --- remove current, insert next --------------------------------------
    let current = session.current().expect("current").clone();
    let len_before = session.locations().len();
    session.coordinator.borrow_mut().remove(&current);
    session.drain();
    assert_eq!(session.locations().len(), len_before - 1);
    assert!(
        session.player.playback_item().is_none(),
        "removing the current item unloads it"
    );

    let extra_source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(clip.display().to_string()));
    let extra = Arc::new(TestMedia::new(extra_source));
    session.coordinator.borrow_mut().insert_next(extra);
    assert_eq!(session.locations().len(), len_before);
    assert_eq!(session.coordinator.borrow().context().current_index(), -1);

    eprintln!("step: neighbors");
    // --- single file + neighboring folder navigation ----------------------
    let single = session.coordinator.borrow().session().items().first().cloned();
    assert!(single.is_some());
    session.coordinator.borrow_mut().clear();
    let neighbor_queue = session.single_file_queue(&clip);
    session.set_queue(neighbor_queue, true);
    session.wait_for_state(MediaPlaybackState::Playing);
    let first_file = session.single_file_location();
    session.coordinator.borrow_mut().next();
    session.wait_for_state(MediaPlaybackState::Playing);
    let next_file = session.single_file_location();
    assert!(
        next_file.ends_with("clip-multitrack.mkv"),
        "next crossed into the neighboring folder (got {next_file})"
    );
    assert_ne!(first_file, next_file);
    assert_eq!(
        session.locations().len(),
        1,
        "the neighboring file is a single-item queue on its own"
    );
    // `previous` past five seconds restarts the current item instead of moving; rewind first so it navigates.
    session.player.set_position(TimeSpan::from_secs(0));
    std::thread::sleep(Duration::from_millis(200));
    session.coordinator.borrow_mut().previous();
    session.wait_for_state(MediaPlaybackState::Playing);
    assert_eq!(
        session.single_file_location(),
        first_file,
        "previous went back to the file we started on"
    );

    eprintln!("step: 1000 ops");
    // --- a thousand queue operations do not leak --------------------------
    let rss_before = rss_bytes();
    for round in 0..1_000 {
        let slot = session.coordinator.borrow().context().current_item().cloned();
        if let Some(slot) = slot {
            session.coordinator.borrow_mut().reset_current_item();
            let _ = session.drain();
            let _ = slot;
        }
        let source: Arc<dyn MediaSource> = Arc::new(FileMediaSource::new(clip.display().to_string()));
        let extra = Arc::new(TestMedia::new(source));
        session.coordinator.borrow_mut().insert_next(extra);
        let extra = session
            .coordinator
            .borrow()
            .context()
            .items()
            .as_slice()
            .iter()
            .find(|slot| slot.media().location() == clip.display().to_string())
            .cloned();
        if let Some(extra) = extra
            && round % 2 == 0
        {
            session.coordinator.borrow_mut().remove(&extra);
        }
    }
    session.coordinator.borrow_mut().clear();
    session.drain();
    std::thread::sleep(Duration::from_millis(500));
    let rss_after = rss_bytes();
    eprintln!("queue operations: 1000; rss {rss_before:?} -> {rss_after:?}");
    if let (Some(before), Some(after)) = (rss_before, rss_after) {
        assert!(
            after <= before + 64 * 1024 * 1024,
            "RSS grew by {} bytes across 1000 queue operations ({before} -> {after})",
            after.saturating_sub(before)
        );
    }
    assert!(session.coordinator.borrow().context().items().is_empty());
    assert!(session.coordinator.borrow().session().is_empty());
}
