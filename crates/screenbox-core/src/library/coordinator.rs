//! The library coordinator (`LibraryCoordinator`): the single writer of [`LibraryContext`].
//!
//! Upstream's coordinator owns three `DispatcherQueueTimer`s, the query watchers and the in-flight cancellation
//! sources, and `await`s `ILibraryService` directly. The port keeps the same responsibilities but splits every fetch
//! into three steps, because there is no async runtime on the UI thread:
//!
//! | Step | Thread | What it does |
//! |---|---|---|
//! | [`LibraryCoordinator::begin_music_fetch`] | UI | cancels the previous fetch, sets `IsLoadingMusic`, builds the request and a [`MusicFetchJob`] |
//! | [`MusicFetchJob::run`] | blocking pool | scans (cache or probe) and pushes record snapshots into a channel |
//! | [`LibraryCoordinator::apply_music_fetch`] | UI | builds the final snapshot, swaps it into the context, clears `IsLoadingMusic` |
//!
//! [`LibraryCoordinator::drain`] is the UI-thread pump: it collects watcher paths, arms the 1 s debounce timers,
//! polls them, applies intermediate progress snapshots and reports which fetches are now due. Nothing blocks and no
//! context is written from a worker thread — the same rule the play queue follows for libvlc callbacks (ADR-0003).
//!
//! # Cancellation
//!
//! Starting a fetch cancels the previous one for the same library (`_musicFetchCts?.Cancel()`). A cancelled fetch
//! leaves `IsLoadingMusic` set, because its successor already set it; the successor clears it when it finishes. That
//! is upstream's `finally` rule (`if (!cts.Token.IsCancellationRequested) IsLoadingMusic = false`) with the
//! superseded fetch's token always cancelled.
//!
//! # Settings wiring
//!
//! `UseIndexer` and `SearchRemovableStorage` changes recreate the watchers (`RefreshWatchersAsync`). On Linux the
//! removable-storage half composes to `false` (`SystemInformation.IsXbox` is always `false`), so only the indexer
//! setting can change behaviour; the subscription is wired anyway so the shape matches upstream.
//!
//! # Watchers
//!
//! The watcher is a [`LibraryWatcher`] (`notify` in `screenbox-media`). It only reports paths; the debounce lives
//! here because the timer must tick on the UI thread. A burst of events within one second collapses into one fetch,
//! which then re-probes exactly the reported paths.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

use crate::helpers::CancellationToken;
use crate::messages::SettingChangedMessage;
use crate::messaging::{MessageBus, Subscription};
use crate::models::{MusicLibrary, VideosLibrary};
use crate::state::timer::{Timer, TimerQueue};
use crate::state::{LibraryContext, LibrarySettingsContext};
use crate::time::TimeSpan;

use super::entities::LibraryEntityFactory;
use super::folders::{LibraryFolderKind, LibraryFoldersStorage, LibraryHandle, shared_handle_for};
use super::records::{LibrarySongRecord, LibraryVideoRecord};
use super::scanner::{
    LibraryError, LibraryScanRequest, LibraryScanService, LibraryWatchGuard, LibraryWatcher,
    MusicScanSnapshot, VideoScanSnapshot,
};
use super::service::LibraryService;

/// How long a burst of watcher events is coalesced (`Debounce(…, TimeSpan.FromMilliseconds(1000))`).
pub const REFRESH_DEBOUNCE: TimeSpan = TimeSpan::from_millis(1_000);

/// Which library a due fetch belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FetchKind {
    /// The music library.
    Music,
    /// The videos library.
    Videos,
}

/// What [`LibraryCoordinator::drain`] did, so the app knows what to run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FetchReport {
    /// Fetches whose debounce expired, in the order they came due.
    pub due: Vec<FetchKind>,
    /// How many watcher paths were folded into the pending changed sets.
    pub changed_paths: usize,
    /// How many intermediate snapshots were applied to the context.
    pub progress_applied: usize,
    /// How many intermediate snapshots were dropped because their fetch was superseded.
    pub progress_dropped: usize,
}

impl FetchReport {
    /// True when nothing happened.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.due.is_empty()
            && self.changed_paths == 0
            && self.progress_applied == 0
            && self.progress_dropped == 0
    }
}

/// The result of one music scan (`FetchMusicAsync`'s result before it reaches the context).
#[derive(Debug)]
pub struct MusicFetchOutcome {
    /// The records, or `None` when the scan was cancelled.
    pub snapshot: Option<MusicScanSnapshot>,
    /// A scan-wide failure, already logged by the job.
    pub error: Option<LibraryError>,
    /// The folders this scan covered, used when the cache is saved.
    pub folders: Vec<String>,
}

/// The result of one videos scan.
#[derive(Debug)]
pub struct VideoFetchOutcome {
    /// The records, or `None` when cancelled.
    pub snapshot: Option<VideoScanSnapshot>,
    /// A scan-wide failure.
    pub error: Option<LibraryError>,
    /// The folders this scan covered, used when the cache is saved.
    pub folders: Vec<String>,
}

impl MusicFetchOutcome {
    /// True when the scan was cancelled (nothing should be applied).
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.snapshot.is_none() && self.error.is_none()
    }
}

impl VideoFetchOutcome {
    /// True when the scan was cancelled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.snapshot.is_none() && self.error.is_none()
    }
}

/// A prepared music scan that can run on a worker thread (`FetchMusicAsync` up to its first `await`).
pub struct MusicFetchJob {
    scanner: Arc<dyn LibraryScanService>,
    request: LibraryScanRequest,
    token: CancellationToken,
    progress: Sender<Vec<LibrarySongRecord>>,
}

impl std::fmt::Debug for MusicFetchJob {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MusicFetchJob")
            .field("folders", &self.request.folders.len())
            .field("use_cache", &self.request.use_cache)
            .field("changed", &self.request.changed_paths.len())
            .finish()
    }
}

impl MusicFetchJob {
    /// The request this job will scan.
    #[must_use]
    pub fn request(&self) -> &LibraryScanRequest {
        &self.request
    }

    /// Runs the scan. Blocks for the whole scan; call it on the blocking pool.
    #[must_use]
    pub fn run(self) -> MusicFetchOutcome {
        let mut sink = |records: &[LibrarySongRecord]| {
            // A closed receiver means the coordinator dropped this fetch (a newer one superseded it); the send is
            // simply lost, and the scan finishes into a snapshot nobody reads.
            let _ = self.progress.send(records.to_vec());
        };
        let folders = self.request.folders.clone();
        if self.token.is_cancelled() {
            return MusicFetchOutcome {
                snapshot: None,
                error: None,
                folders,
            };
        }
        match self.scanner.scan_music(&self.request, &self.token, &mut sink) {
            Ok(Some(snapshot)) => MusicFetchOutcome {
                snapshot: Some(snapshot),
                error: None,
                folders,
            },
            Ok(None) => MusicFetchOutcome {
                snapshot: None,
                error: None,
                folders,
            },
            Err(error) => {
                tracing::error!(error = %error, "library music scan failed");
                MusicFetchOutcome {
                    snapshot: None,
                    error: Some(error),
                    folders,
                }
            }
        }
    }
}

/// A prepared videos scan (see [`MusicFetchJob`]).
pub struct VideoFetchJob {
    scanner: Arc<dyn LibraryScanService>,
    request: LibraryScanRequest,
    token: CancellationToken,
    progress: Sender<Vec<LibraryVideoRecord>>,
}

impl std::fmt::Debug for VideoFetchJob {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VideoFetchJob")
            .field("folders", &self.request.folders.len())
            .field("use_cache", &self.request.use_cache)
            .field("changed", &self.request.changed_paths.len())
            .finish()
    }
}

impl VideoFetchJob {
    /// The request this job will scan.
    #[must_use]
    pub fn request(&self) -> &LibraryScanRequest {
        &self.request
    }

    /// Runs the scan. Blocks; call it on the blocking pool.
    #[must_use]
    pub fn run(self) -> VideoFetchOutcome {
        let mut sink = |records: &[LibraryVideoRecord]| {
            let _ = self.progress.send(records.to_vec());
        };
        let folders = self.request.folders.clone();
        if self.token.is_cancelled() {
            return VideoFetchOutcome {
                snapshot: None,
                error: None,
                folders,
            };
        }
        match self.scanner.scan_videos(&self.request, &self.token, &mut sink) {
            Ok(Some(snapshot)) => VideoFetchOutcome {
                snapshot: Some(snapshot),
                error: None,
                folders,
            },
            Ok(None) => VideoFetchOutcome {
                snapshot: None,
                error: None,
                folders,
            },
            Err(error) => {
                tracing::error!(error = %error, "library videos scan failed");
                VideoFetchOutcome {
                    snapshot: None,
                    error: Some(error),
                    folders,
                }
            }
        }
    }
}

/// An in-flight music fetch: its cancellation token, progress receiver and whether it is still the current one.
struct ActiveMusicFetch {
    token: CancellationToken,
    progress: Receiver<Vec<LibrarySongRecord>>,
}

/// An in-flight videos fetch.
struct ActiveVideoFetch {
    token: CancellationToken,
    progress: Receiver<Vec<LibraryVideoRecord>>,
}

/// A live watcher and the channel it reports on.
struct Watch {
    _guard: Box<dyn LibraryWatchGuard>,
    events: Receiver<Vec<String>>,
}

/// The [`LibraryContext`] type a coordinator with factory `F` writes (both storage handles are [`LibraryHandle`]).
pub type LibraryState<F> = LibraryContext<
    LibraryHandle,
    LibraryHandle,
    <F as LibraryEntityFactory>::Song,
    <F as LibraryEntityFactory>::Album,
    <F as LibraryEntityFactory>::Artist,
    <F as LibraryEntityFactory>::Video,
>;

/// Owns the library watchers, the rescan timers and [`LibraryContext`] (`LibraryCoordinator`).
pub struct LibraryCoordinator<F: LibraryEntityFactory> {
    context: LibraryState<F>,
    service: LibraryService<F>,
    scanner: Arc<dyn LibraryScanService>,
    folders: Arc<dyn LibraryFoldersStorage>,
    watcher: Arc<dyn LibraryWatcher>,
    settings: Rc<RefCell<LibrarySettingsContext>>,
    timers: TimerQueue,
    music_timer: Timer,
    videos_timer: Timer,
    music_due: Rc<Cell<bool>>,
    videos_due: Rc<Cell<bool>>,
    music_fetch: Option<ActiveMusicFetch>,
    videos_fetch: Option<ActiveVideoFetch>,
    music_changed: Vec<String>,
    videos_changed: Vec<String>,
    music_watch: Option<Watch>,
    videos_watch: Option<Watch>,
}

impl<F: LibraryEntityFactory> std::fmt::Debug for LibraryCoordinator<F> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LibraryCoordinator")
            .field("music_loading", &self.context.is_loading_music())
            .field("videos_loading", &self.context.is_loading_videos())
            .field(
                "music_folders",
                &self
                    .context
                    .music_storage_library()
                    .map(|handle| handle.folders().len()),
            )
            .field(
                "videos_folders",
                &self
                    .context
                    .videos_storage_library()
                    .map(|handle| handle.folders().len()),
            )
            .field("music_fetch", &self.music_fetch.is_some())
            .field("videos_fetch", &self.videos_fetch.is_some())
            .field("music_watching", &self.music_watch.is_some())
            .field("videos_watching", &self.videos_watch.is_some())
            .finish_non_exhaustive()
    }
}

/// Everything [`LibraryCoordinator::new`] needs.
pub struct LibraryCoordinatorConfig<F: LibraryEntityFactory> {
    /// The context this coordinator is the single writer of.
    pub context: LibraryState<F>,
    /// The entity factory (`MediaViewModelFactory` + the grouping factories in P5-B3).
    pub factory: F,
    /// The platform scan implementation (`screenbox-media`).
    pub scanner: Arc<dyn LibraryScanService>,
    /// The configured folder store.
    pub folders: Arc<dyn LibraryFoldersStorage>,
    /// The filesystem watcher (`notify` in `screenbox-media`).
    pub watcher: Arc<dyn LibraryWatcher>,
    /// The settings context (`UseIndexer`/`SearchRemovableStorage` drive watcher refreshes).
    pub settings: Rc<RefCell<LibrarySettingsContext>>,
    /// The timer queue the debounce timers live in (the UI thread's, or a `TestClock`'s queue).
    pub timers: TimerQueue,
}

impl<F: LibraryEntityFactory> LibraryCoordinator<F> {
    /// Creates the coordinator (`new LibraryCoordinator(...)`).
    ///
    /// Call [`Self::ensure_watching`] once at startup to publish the configured folders into the context.
    pub fn new(config: LibraryCoordinatorConfig<F>) -> Self {
        let LibraryCoordinatorConfig {
            context,
            factory,
            scanner,
            folders,
            watcher,
            settings,
            timers,
        } = config;
        let music_timer = timers.create_timer();
        let videos_timer = timers.create_timer();
        let music_due = Rc::new(Cell::new(false));
        let videos_due = Rc::new(Cell::new(false));

        {
            let flag = Rc::clone(&music_due);
            music_timer.set_callback(move || flag.set(true));
        }
        {
            let flag = Rc::clone(&videos_due);
            videos_timer.set_callback(move || flag.set(true));
        }

        Self {
            context,
            service: LibraryService::new(factory),
            scanner,
            folders,
            watcher,
            settings,
            timers,
            music_timer,
            videos_timer,
            music_due,
            videos_due,
            music_fetch: None,
            videos_fetch: None,
            music_changed: Vec::new(),
            videos_changed: Vec::new(),
            music_watch: None,
            videos_watch: None,
        }
    }

    /// The context this coordinator writes.
    #[must_use]
    pub fn context(&self) -> &LibraryState<F> {
        &self.context
    }

    /// The context for the caller that owns it (the composition root).
    #[must_use]
    pub fn context_mut(&mut self) -> &mut LibraryState<F> {
        &mut self.context
    }

    /// The folder store, for the settings UI's add/remove actions.
    #[must_use]
    pub fn folders(&self) -> &Arc<dyn LibraryFoldersStorage> {
        &self.folders
    }

    /// Whether a valid cache may be trusted (`UseIndexer`).
    #[must_use]
    pub fn use_indexer(&self) -> bool {
        self.settings.borrow_mut().use_indexer()
    }

    /// Whether removable storage is searched. Always `false` on Linux (`setting && IsXbox`).
    #[must_use]
    pub fn search_removable_storage(&self) -> bool {
        self.settings.borrow_mut().search_removable_storage() && crate::helpers::system_info::is_xbox()
    }

    // -----------------------------------------------------------------------
    // Watchers & handles
    // -----------------------------------------------------------------------

    /// Publishes the current folder lists into the context and creates the watchers (`EnsureWatchingAsync`).
    ///
    /// # Errors
    ///
    /// Returns the first watcher failure. The context is still updated, so the library can be fetched without
    /// watching (upstream logs the failure and carries on).
    pub fn ensure_watching(&mut self) -> Result<(), LibraryError> {
        self.refresh_handles();
        self.restart_watchers()
    }

    /// Publishes the configured folders into the context as fresh handles.
    ///
    /// Returns whether either handle changed.
    pub fn refresh_handles(&mut self) -> bool {
        let music = shared_handle_for(self.folders.as_ref(), LibraryFolderKind::Music);
        let videos = shared_handle_for(self.folders.as_ref(), LibraryFolderKind::Videos);
        let music_changed = self.context.set_music_storage_library(Some(music));
        let videos_changed = self.context.set_videos_storage_library(Some(videos));
        music_changed || videos_changed
    }

    /// Drops both watchers and disarms the timers (`StopWatching`).
    pub fn stop_watching(&mut self) {
        self.music_watch = None;
        self.videos_watch = None;
        self.music_timer.stop();
        self.videos_timer.stop();
        self.music_due.set(false);
        self.videos_due.set(false);
    }

    /// Restarts the watchers over the current folders (`RefreshWatchersAsync`).
    ///
    /// A library with no folders is not watched and is not an error.
    ///
    /// # Errors
    ///
    /// The first watcher failure, after both libraries have been attempted.
    pub fn restart_watchers(&mut self) -> Result<(), LibraryError> {
        self.stop_watching();
        let mut first_error = None;

        let music_folders = self
            .context
            .music_storage_library()
            .map(|handle| handle.folders().to_vec())
            .unwrap_or_default();
        if !music_folders.is_empty() {
            let (sink, events) = mpsc::channel();
            match self.watcher.watch(&music_folders, sink) {
                Ok(guard) => {
                    self.music_watch = Some(Watch {
                        _guard: guard,
                        events,
                    })
                }
                Err(error) => {
                    tracing::warn!(error = %error, "cannot watch the music library folders");
                    first_error = Some(error);
                }
            }
        }

        let video_folders = self
            .context
            .videos_storage_library()
            .map(|handle| handle.folders().to_vec())
            .unwrap_or_default();
        if !video_folders.is_empty() {
            let (sink, events) = mpsc::channel();
            match self.watcher.watch(&video_folders, sink) {
                Ok(guard) => {
                    self.videos_watch = Some(Watch {
                        _guard: guard,
                        events,
                    });
                }
                Err(error) => {
                    tracing::warn!(error = %error, "cannot watch the videos library folders");
                    first_error.get_or_insert(error);
                }
            }
        }

        match first_error {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    // -----------------------------------------------------------------------
    // Fetching
    // -----------------------------------------------------------------------

    /// Starts a music fetch (`FetchMusicAsync` up to its first `await`).
    ///
    /// Returns `None` when the context has no storage handle yet (`EnsureWatchingAsync` has not run), which is
    /// upstream's `if (_context.MusicStorageLibrary is null) return;`.
    pub fn begin_music_fetch(&mut self, use_cache: bool) -> Option<MusicFetchJob> {
        let folders = self.context.music_storage_library()?.folders().to_vec();
        if let Some(active) = self.music_fetch.take() {
            active.token.cancel();
        }
        let token = CancellationToken::new();
        let (progress, receiver) = mpsc::channel();
        self.music_fetch = Some(ActiveMusicFetch {
            token: token.clone(),
            progress: receiver,
        });
        self.context.set_is_loading_music(true);

        let cache_allowed = use_cache && self.use_indexer();
        let mut request = LibraryScanRequest::new(LibraryFolderKind::Music, folders);
        request.use_cache = cache_allowed;
        request.deep_rescan = !cache_allowed;
        request.changed_paths = std::mem::take(&mut self.music_changed);

        Some(MusicFetchJob {
            scanner: Arc::clone(&self.scanner),
            request,
            token,
            progress,
        })
    }

    /// Starts a videos fetch (`FetchVideosAsync` up to its first `await`).
    pub fn begin_video_fetch(&mut self, use_cache: bool) -> Option<VideoFetchJob> {
        let folders = self.context.videos_storage_library()?.folders().to_vec();
        if let Some(active) = self.videos_fetch.take() {
            active.token.cancel();
        }
        let token = CancellationToken::new();
        let (progress, receiver) = mpsc::channel();
        self.videos_fetch = Some(ActiveVideoFetch {
            token: token.clone(),
            progress: receiver,
        });
        self.context.set_is_loading_videos(true);

        let cache_allowed = use_cache && self.use_indexer();
        let mut request = LibraryScanRequest::new(LibraryFolderKind::Videos, folders);
        request.use_cache = cache_allowed;
        request.deep_rescan = !cache_allowed;
        request.changed_paths = std::mem::take(&mut self.videos_changed);

        Some(VideoFetchJob {
            scanner: Arc::clone(&self.scanner),
            request,
            token,
            progress,
        })
    }

    /// Applies a finished music scan to the context (`FetchMusicAsync` after its `await`).
    ///
    /// Returns whether the context changed. A cancelled outcome leaves the loading flag alone (its successor owns
    /// it, exactly as upstream's `finally` does).
    pub fn apply_music_fetch(&mut self, outcome: MusicFetchOutcome) -> bool {
        self.music_fetch = None;
        if outcome.is_cancelled() {
            return false;
        }
        let Some(snapshot) = outcome.snapshot else {
            // A scan-wide failure: keep the previous library and stop the spinner.
            self.context.set_is_loading_music(false);
            return false;
        };
        let Ok(library) = self.service.build_music(&snapshot) else {
            self.context.set_is_loading_music(false);
            return false;
        };
        if snapshot.cache_dirty {
            let rows = self.service.music_cache_rows(&library);
            if let Err(error) = self.scanner.save_music_cache(&outcome.folders, &rows) {
                tracing::error!(error = %error, "failed to write the music library cache");
            }
        }
        self.context.set_is_loading_music(false);
        self.context.set_music(library)
    }

    /// Applies a finished videos scan to the context (`FetchVideosAsync` after its `await`).
    pub fn apply_video_fetch(&mut self, outcome: VideoFetchOutcome) -> bool {
        self.videos_fetch = None;
        if outcome.is_cancelled() {
            return false;
        }
        let Some(snapshot) = outcome.snapshot else {
            self.context.set_is_loading_videos(false);
            return false;
        };
        let Ok(library) = self.service.build_videos(&snapshot) else {
            self.context.set_is_loading_videos(false);
            return false;
        };
        if snapshot.cache_dirty {
            let rows = self.service.video_cache_rows(&library);
            if let Err(error) = self.scanner.save_video_cache(&outcome.folders, &rows) {
                tracing::error!(error = %error, "failed to write the videos library cache");
            }
        }
        self.context.set_is_loading_videos(false);
        self.context.set_videos(library)
    }

    /// Fetches the music library synchronously (`FetchMusicAsync`).
    ///
    /// Blocks for the whole scan, so the app calls it on the blocking pool; tests use it directly. Returns whether
    /// the context changed.
    pub fn fetch_music(&mut self, use_cache: bool) -> bool {
        match self.begin_music_fetch(use_cache) {
            Some(job) => {
                let outcome = job.run();
                self.apply_music_fetch(outcome)
            }
            None => false,
        }
    }

    /// Fetches the videos library synchronously (`FetchVideosAsync`).
    pub fn fetch_videos(&mut self, use_cache: bool) -> bool {
        match self.begin_video_fetch(use_cache) {
            Some(job) => {
                let outcome = job.run();
                self.apply_video_fetch(outcome)
            }
            None => false,
        }
    }

    /// Applies the intermediate snapshots a running fetch has produced (called by [`Self::drain`]).
    fn apply_progress(&mut self) -> (usize, usize) {
        let mut applied = 0;
        let mut dropped = 0;

        if let Some(active) = &self.music_fetch {
            loop {
                match active.progress.try_recv() {
                    Ok(records) => {
                        let snapshot = MusicScanSnapshot {
                            songs: records,
                            ..MusicScanSnapshot::default()
                        };
                        if let Ok(library) = self.service.build_music(&snapshot) {
                            self.context.set_music(library);
                            applied += 1;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if active.token.is_cancelled() {
                            dropped += 1;
                        }
                        break;
                    }
                }
            }
        }

        if let Some(active) = &self.videos_fetch {
            loop {
                match active.progress.try_recv() {
                    Ok(records) => {
                        let snapshot = VideoScanSnapshot {
                            videos: records,
                            ..VideoScanSnapshot::default()
                        };
                        if let Ok(library) = self.service.build_videos(&snapshot) {
                            self.context.set_videos(library);
                            applied += 1;
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if active.token.is_cancelled() {
                            dropped += 1;
                        }
                        break;
                    }
                }
            }
        }

        (applied, dropped)
    }

    /// The UI-thread pump: folds watcher paths in, fires expired debounces and applies progress.
    ///
    /// Returns what happened so the app can start the due fetches (on its blocking pool) and update the UI.
    pub fn drain(&mut self) -> FetchReport {
        let mut report = FetchReport::default();

        let mut music_events = 0;
        if let Some(watch) = &self.music_watch {
            while let Ok(paths) = watch.events.try_recv() {
                music_events += paths.len();
                self.music_changed.extend(paths);
            }
        }
        let mut video_events = 0;
        if let Some(watch) = &self.videos_watch {
            while let Ok(paths) = watch.events.try_recv() {
                video_events += paths.len();
                self.videos_changed.extend(paths);
            }
        }
        report.changed_paths = music_events + video_events;

        // A burst arms (or re-arms) the debounce: `start` restarts the interval from now, so only the last event in
        // a burst is followed by a fetch. Re-arming only on *new* events matters — re-arming on every drain while
        // paths are still pending would push the deadline out forever.
        if music_events > 0 {
            self.music_timer.start(REFRESH_DEBOUNCE);
        }
        if video_events > 0 {
            self.videos_timer.start(REFRESH_DEBOUNCE);
        }

        self.timers.poll();

        if self.music_due.replace(false) {
            report.due.push(FetchKind::Music);
        }
        if self.videos_due.replace(false) {
            report.due.push(FetchKind::Videos);
        }

        let (applied, dropped) = self.apply_progress();
        report.progress_applied = applied;
        report.progress_dropped = dropped;
        report
    }

    /// The watcher paths still waiting to be scanned, for diagnostics and tests.
    #[must_use]
    pub fn pending_changes(&self) -> (&[String], &[String]) {
        (&self.music_changed, &self.videos_changed)
    }

    /// Whether a fetch is in flight for `kind`.
    #[must_use]
    pub fn is_fetching(&self, kind: FetchKind) -> bool {
        match kind {
            FetchKind::Music => self.music_fetch.is_some(),
            FetchKind::Videos => self.videos_fetch.is_some(),
        }
    }

    /// The timer queue the debounce timers run in, so the app can poll it with its own frame loop.
    #[must_use]
    pub fn timers(&self) -> &TimerQueue {
        &self.timers
    }

    // -----------------------------------------------------------------------
    // Bus wiring
    // -----------------------------------------------------------------------

    /// Wires the coordinator onto `bus` (`Messenger.Register<SettingChangedMessage<…>>`).
    ///
    /// Only `UseIndexer` and `SearchRemovableStorage` matter: they recreate the watchers. The returned
    /// [`LibraryCoordinatorSubscriptions`] unregisters on drop.
    #[must_use]
    pub fn subscribe(this: &Rc<RefCell<Self>>, bus: &Rc<MessageBus>) -> LibraryCoordinatorSubscriptions {
        let coordinator = Rc::clone(this);
        let subscription = bus.subscribe(
            move |message: &mut SettingChangedMessage<LibrarySettingsContext, bool>| {
                if message.property_name != "UseIndexer"
                    && message.property_name != "SearchRemovableStorage"
                {
                    return;
                }
                if let Err(error) = coordinator.borrow_mut().restart_watchers() {
                    tracing::error!(error = %error, "failed to refresh library watchers after a setting change");
                }
            },
        );
        LibraryCoordinatorSubscriptions {
            subscriptions: vec![subscription],
        }
    }
}

/// Keeps the coordinator's bus subscriptions alive; dropping it unregisters them.
#[derive(Debug)]
pub struct LibraryCoordinatorSubscriptions {
    subscriptions: Vec<Subscription>,
}

impl LibraryCoordinatorSubscriptions {
    /// How many message types are wired.
    #[must_use]
    pub fn len(&self) -> usize {
        self.subscriptions.len()
    }

    /// Whether nothing is wired.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.subscriptions.is_empty()
    }

    /// Unregisters every handler now instead of at drop.
    pub fn unsubscribe(self) {
        for subscription in self.subscriptions {
            subscription.unsubscribe();
        }
    }
}

/// The music snapshot a coordinator with no folders holds (`MusicLibrary` with the factory's placeholders).
#[must_use]
pub fn empty_music_library<F: LibraryEntityFactory>(
    factory: &F,
) -> MusicLibrary<F::Song, F::Album, F::Artist> {
    MusicLibrary::with_placeholders(factory.unknown_album(), factory.unknown_artist())
}

/// The videos snapshot a coordinator with no folders holds.
#[must_use]
pub fn empty_videos_library<F: LibraryEntityFactory>() -> VideosLibrary<F::Video> {
    VideosLibrary::new(Vec::new())
}
