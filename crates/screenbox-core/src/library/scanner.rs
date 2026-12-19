//! The scanning contract implemented by `screenbox-media`, plus the watcher contract.
//!
//! `LibraryService` upstream does the filesystem work itself (`StorageFileQueryResult`, property prefetch,
//! `StorageLibraryChangeTracker`) and the SQLite cache round-trip. The port keeps the *pipeline* in core (what a
//! snapshot is, when a cache is valid, what is persisted) and moves the *platform* work behind this trait, so
//! `screenbox-core` still depends on no filesystem, SQLite or inotify code (workspace rule R1).
//!
//! # The pipeline in one place
//!
//! ```text
//! scan(request) ─┬─ cache hit (valid folder list, UseIndexer) → records from SQLite, paths validated by a listing
//!                ├─ warm change (watcher paths) → cached records + re-probe of the changed paths
//!                └─ cold / deep → walk the folders, probe every supported file
//!                ↓
//!          records + errors + counters  →  LibraryService builds the snapshot
//!                ↓
//!          save_music_cache/save_video_cache (only when the record set changed)
//! ```
//!
//! A scan reports progress by calling [`ScanProgress`] with a growing record list, which is what upstream's
//! `IProgress<MusicLibrary>` does every five seconds. The coordinator forwards that to the UI thread; the scan
//! itself never touches a context.
//!
//! # Cancellation
//!
//! Cancellation is a value, not an error: a cancelled scan returns `None` from [`LibraryScanService::scan_music`]
//! and the coordinator leaves the context untouched (upstream's `catch (OperationCanceledException)`). Implementations
//! must check the token between files and between batches.

use std::sync::Arc;

use crate::helpers::CancellationToken;

use super::folders::LibraryFolderKind;
use super::records::{LibrarySongRecord, LibraryVideoRecord};

/// Why a scan failed as a whole.
///
/// Per-file failures are [`LibraryScanError`]s inside a successful snapshot; these are the failures that mean "no
/// snapshot at all" (the database could not be read or written, the folder list could not be loaded).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LibraryError {
    /// The configured folder list could not be read or written.
    #[error("library folders unavailable: {0}")]
    Folders(String),
    /// The cache could not be read or written (`DatabaseError` mapped to text: core has no DB dependency).
    #[error("library cache unavailable: {0}")]
    Cache(String),
    /// The scan was cancelled.
    #[error("library scan cancelled")]
    Cancelled,
}

/// One file the scanner could not read, kept for diagnostics (`_logger.LogError` per file upstream).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryScanError {
    /// The file's path.
    pub path: String,
    /// What went wrong, for the log line.
    pub message: String,
}

impl LibraryScanError {
    /// Creates an error row.
    #[must_use]
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            message: message.into(),
        }
    }
}

/// What the scanner should do for one library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryScanRequest {
    /// Which library.
    pub kind: LibraryFolderKind,
    /// The configured folders to scan, in order.
    pub folders: Vec<String>,
    /// Whether a valid cache may be used (`UseIndexer` and not a forced deep rescan).
    pub use_cache: bool,
    /// Paths the watcher reported changed; they are re-probed even on a cache hit.
    ///
    /// Empty for a plain refresh. A path that no longer exists is dropped from the snapshot.
    pub changed_paths: Vec<String>,
    /// When true, every file is probed and the cache is ignored (`FetchMusicAsync(useCache: false)`).
    pub deep_rescan: bool,
}

impl LibraryScanRequest {
    /// A request for `kind` over `folders`.
    #[must_use]
    pub fn new(kind: LibraryFolderKind, folders: Vec<String>) -> Self {
        Self {
            kind,
            folders,
            use_cache: true,
            changed_paths: Vec::new(),
            deep_rescan: false,
        }
    }

    /// Disables the cache (`deep_rescan` + `use_cache = false`).
    #[must_use]
    pub fn deep(mut self) -> Self {
        self.deep_rescan = true;
        self.use_cache = false;
        self
    }

    /// Attaches watcher-reported paths.
    #[must_use]
    pub fn with_changed_paths(mut self, paths: Vec<String>) -> Self {
        self.changed_paths = paths;
        self
    }
}

/// The result of one scan, before entities are built.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MusicScanSnapshot {
    /// The songs, in library order.
    pub songs: Vec<LibrarySongRecord>,
    /// Whether the records came from the cache rather than a full probe.
    pub from_cache: bool,
    /// How many files were probed (a cache hit with no changed paths probes none).
    pub probed: usize,
    /// Files that could not be read.
    pub errors: Vec<LibraryScanError>,
    /// Whether the record set differs from what was cached, so the caller must persist it.
    ///
    /// A pure cache hit with no changed paths is `false`: upstream compares `songs.SequenceEqual(cachedSongs)`.
    pub cache_dirty: bool,
}

/// The result of one videos scan (see [`MusicScanSnapshot`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VideoScanSnapshot {
    /// The videos, in library order.
    pub videos: Vec<LibraryVideoRecord>,
    /// Whether the records came from the cache.
    pub from_cache: bool,
    /// How many files were probed.
    pub probed: usize,
    /// Files that could not be read.
    pub errors: Vec<LibraryScanError>,
    /// Whether the caller must persist the records.
    pub cache_dirty: bool,
}

/// Receives intermediate record lists during a scan (`IProgress<MusicLibrary>`).
///
/// Called from the scanning thread. Implementations must be cheap and thread-safe: the coordinator's version pushes
/// into an `mpsc` channel for `drain` to apply on the UI thread.
pub type ScanProgress<'a, T> = &'a mut dyn FnMut(&[T]);

/// Enumerates, probes and caches one library (`LibraryService.FetchMusicAsync`/`FetchVideosAsync`'s platform half).
pub trait LibraryScanService: Send + Sync + 'static {
    /// Scans the music library.
    ///
    /// `None` means cancelled. Errors that prevent a snapshot are returned as [`LibraryError`]; per-file failures are
    /// collected into [`MusicScanSnapshot::errors`].
    ///
    /// # Errors
    ///
    /// [`LibraryError::Cache`] when the cache cannot be read or written, [`LibraryError::Folders`] when the folder
    /// list cannot be resolved. A cancelled scan returns `Ok(None)`.
    fn scan_music(
        &self,
        request: &LibraryScanRequest,
        cancellation_token: &CancellationToken,
        progress: ScanProgress<'_, LibrarySongRecord>,
    ) -> Result<Option<MusicScanSnapshot>, LibraryError>;

    /// Scans the videos library (see [`Self::scan_music`]).
    ///
    /// # Errors
    ///
    /// As [`Self::scan_music`].
    fn scan_videos(
        &self,
        request: &LibraryScanRequest,
        cancellation_token: &CancellationToken,
        progress: ScanProgress<'_, LibraryVideoRecord>,
    ) -> Result<Option<VideoScanSnapshot>, LibraryError>;

    /// Replaces the music cache with `rows` for `folder_paths` (`SaveMusicCacheAsync`).
    ///
    /// Called by the coordinator after it builds the library snapshot, because upstream writes the *view models'*
    /// fields (`CacheSongsAsync`) rather than the raw scan records.
    ///
    /// # Errors
    ///
    /// [`LibraryError::Cache`] when the database rejects the write.
    fn save_music_cache(
        &self,
        folder_paths: &[String],
        rows: &[crate::models::MusicCacheRecordDto],
    ) -> Result<(), LibraryError>;

    /// Replaces the video cache with `rows` for `folder_paths` (`SaveVideoCacheAsync`).
    ///
    /// # Errors
    ///
    /// [`LibraryError::Cache`] when the database rejects the write.
    fn save_video_cache(
        &self,
        folder_paths: &[String],
        rows: &[crate::models::VideoCacheRecordDto],
    ) -> Result<(), LibraryError>;
}

/// Keeps a filesystem watch alive; dropping it stops watching (`StorageFileQueryResult.ContentsChanged -= …`).
pub trait LibraryWatchGuard: Send + 'static {}

/// Watches library folders for changes (`StorageFileQueryResult.ContentsChanged`).
///
/// The watcher reports raw path batches; debouncing and rescan scheduling belong to
/// [`LibraryCoordinator`](super::coordinator::LibraryCoordinator), because the timer must run on the UI thread.
pub trait LibraryWatcher: Send + Sync + 'static {
    /// Starts watching `folders` (recursively) and sends changed paths to `sink`.
    ///
    /// Implementations must filter to files the library cares about (supported audio/video extensions) and must not
    /// block: the sink is an `mpsc::Sender`, so a full or closed channel never stalls a filesystem thread.
    ///
    /// # Errors
    ///
    /// [`LibraryError::Folders`] when a folder cannot be watched (missing, permission denied). The coordinator logs
    /// and continues without a watcher rather than failing the fetch.
    fn watch(
        &self,
        folders: &[String],
        sink: std::sync::mpsc::Sender<Vec<String>>,
    ) -> Result<Box<dyn LibraryWatchGuard>, LibraryError>;
}

/// A watcher that never reports anything (tests, and platforms without inotify).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopLibraryWatcher;

/// The guard [`NoopLibraryWatcher`] returns.
#[derive(Debug)]
pub struct NoopWatchGuard;

impl LibraryWatchGuard for NoopWatchGuard {}

impl LibraryWatcher for NoopLibraryWatcher {
    fn watch(
        &self,
        _folders: &[String],
        _sink: std::sync::mpsc::Sender<Vec<String>>,
    ) -> Result<Box<dyn LibraryWatchGuard>, LibraryError> {
        Ok(Box::new(NoopWatchGuard))
    }
}

/// A shared scan service handle, the form the coordinator holds.
pub type SharedLibraryScanner = Arc<dyn LibraryScanService>;
