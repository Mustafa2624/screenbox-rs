//! Library scanning on Linux: the configured folder store, the scanner and the filesystem watcher (P5-B1).
//!
//! The contract lives in [`screenbox_core::library`]; this module implements it:
//!
//! | Piece | Type | Upstream |
//! |---|---|---|
//! | Configured folders | [`JsonLibraryFolders`] over `library.json` | `StorageLibrary.Folders` |
//! | Scan pipeline | [`FsLibraryScanner`] | `LibraryService.FetchMusicAsync`/`FetchVideosAsync` |
//! | Change notifications | [`NotifyLibraryWatcher`] | `StorageFileQueryResult.ContentsChanged` |
//!
//! `screenbox-core` keeps the snapshot assembly and the coordinator; nothing here knows about entities, contexts or
//! messages.

pub mod folders;
pub mod scanner;
pub mod watcher;

pub use folders::{JsonLibraryFolders, library_folders_path};
pub use scanner::{
    FoundFile, FsLibraryScanner, PROBE_BATCH, song_record_from_probe, song_record_from_raw,
    video_record_from_probe, video_record_from_raw, walk_folders,
};
pub use watcher::{LibraryWatchers, NotifyLibraryWatcher};
