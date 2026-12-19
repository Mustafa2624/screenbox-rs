//! Library scanning and library state (`LibraryService` + `LibraryCoordinator`).
//!
//! Upstream reaches the user's media through the Windows StorageLibrary API: `StorageLibrary` supplies the folder
//! list and a change tracker, `StorageFileQueryResult` pages through the files, and the app just glues the results
//! into view models. Linux has none of that, so the port splits the work along the crate boundary instead:
//!
//! | Concern | Upstream | Port | Crate |
//! |---|---|---|---|
//! | Configured folders | `StorageLibrary.Folders` | [`LibraryFoldersStorage`] over `library.json` | contract here, `screenbox-media` |
//! | File enumeration & metadata probing | `StorageFileQueryResult` + property prefetch | [`LibraryScanService`] | `screenbox-media` |
//! | Cache | `StorageLibraryChangeTracker` + SQLite cache | [`LibraryScanService`] (validates and saves it) | `screenbox-media` + `screenbox-db` |
//! | Snapshot assembly & grouping | `AlbumViewModelFactory`/`ArtistViewModelFactory` | [`grouping`] | here |
//! | Watching & rescan scheduling | `QueryOptions.ContentsChanged` + `DispatcherQueueTimer` | [`LibraryCoordinator`] + [`LibraryWatcher`] | here, `screenbox-media` |
//!
//! # Why the entity types are traits
//!
//! `MusicLibrary` is generic over its entity types (P5-B3 supplies `MediaViewModel`, `AlbumViewModel`,
//! `ArtistViewModel`), so the scanner pipeline cannot name them. [`LibraryEntityFactory`] is the seam: the
//! coordinator owns a concrete factory, the pipeline is generic over it, and [`grouping`] works through
//! [`entities`]' traits.
//!
//! # Threading
//!
//! Everything is synchronous. A fetch is split into a *prepare* step on the UI thread (start a job, flip
//! `IsLoadingMusic`) and a *run* step that blocks on the app's blocking pool, reporting intermediate snapshots over
//! a channel. [`LibraryCoordinator::drain`] applies them on the UI thread, the same pattern the play queue uses for
//! libvlc callbacks (ADR-0003): nothing writes a context from a worker thread.
//!
//! # Platform differences (decisions recorded in `context/architecture.md`)
//!
//! - **`UseIndexer`** has no Windows Search equivalent. `true` means "trust a valid cache and validate it with a
//!   directory listing"; `false` means "probe every file" (a deep rescan).
//! - **`SearchRemovableStorage`** is `setting && IsXbox` upstream, and `IsXbox` is always `false` here, so the
//!   removable-storage scan and the portable-device watcher are not ported.
//! - **First run is empty.** Upstream's `StorageLibrary` starts with the OS Music/Videos libraries; the port starts
//!   with no folders and adds them only through the user's "Add folder" action.

pub mod coordinator;
pub mod entities;
pub mod folders;
pub mod grouping;
pub mod records;
pub mod scanner;
pub mod service;

#[cfg(test)]
mod tests;

pub use coordinator::{
    FetchKind, FetchReport, LibraryCoordinator, LibraryCoordinatorConfig, LibraryCoordinatorSubscriptions,
    LibraryState, MusicFetchJob, MusicFetchOutcome, REFRESH_DEBOUNCE, VideoFetchJob, VideoFetchOutcome,
    empty_music_library, empty_videos_library,
};
pub use entities::{LibraryAlbum, LibraryArtist, LibraryEntityFactory, LibraryMediaEntity};
pub use folders::{
    LibraryFolderKind, LibraryFolders, LibraryFoldersStorage, LibraryHandle, MemoryLibraryFolders,
    handle_for, shared_handle_for,
};
pub use grouping::{
    AlbumGrouping, ArtistGrouping, album_display_artist, album_key, artist_key, extract_genres,
    song_identity, split_artist_names,
};
pub use records::{LibrarySongRecord, LibraryVideoRecord};
pub use scanner::{
    LibraryError, LibraryScanError, LibraryScanRequest, LibraryScanService, LibraryWatchGuard,
    LibraryWatcher, MusicScanSnapshot, NoopLibraryWatcher, NoopWatchGuard, ScanProgress,
    SharedLibraryScanner, VideoScanSnapshot,
};
pub use service::{FactoryMusicLibrary, FactoryVideosLibrary, LibraryService};
