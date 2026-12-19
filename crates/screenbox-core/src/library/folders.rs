//! The configured library folders and where they are stored.
//!
//! # Where the folder list lives (decision, P5-B1)
//!
//! Upstream's folder list belongs to the OS (`StorageLibrary.Folders`); the SQLite `library_folders` table is only
//! the *cache's* record of which folders produced the cached rows (ADR-0001: cache tables are dropped and rebuilt
//! freely, and `save_music_cache`/`save_video_cache` replace that table wholesale on every scan). The configured
//! list is user data and must survive a cache rebuild, so it lives in its own durable document:
//!
//! `$XDG_CONFIG_HOME/screenbox/library.json` — `{"music": ["/abs/path", …], "videos": [...]}`.
//!
//! The `screenbox-media` implementation writes it atomically (temp file + rename) and quarantines a corrupt file,
//! the same rules as the settings store. No schema change and no new settings key: the 35-key settings table
//! (`crate::settings::ALL_SETTINGS`) stays byte-for-byte what upstream has.
//!
//! # First run is empty
//!
//! Upstream's `StorageLibrary` starts with the OS Music/Videos libraries. The port starts with **no** folders: the
//! user adds them with the "Add folder" action, whose picker opens at the XDG music/videos directory. That avoids
//! silently indexing a directory the user never chose. The library is empty (and no scan runs) until a folder is
//! added.
//!
//! # The `StorageLibrary` stand-in
//!
//! [`LibraryHandle`] is the port's replacement for the `StorageLibrary` object that upstream keeps in
//! `LibraryContext.MusicStorageLibrary`/`VideosStorageLibrary` and exposes to the UI for "Add folder"/"Remove
//! folder". It is a plain value: one per media kind, changed (new value) whenever the configured folder list
//! changes. The view model layer (P7) calls [`LibraryFoldersStorage::add_folder`]/[`LibraryFoldersStorage::remove_folder`] in response to
//! the user's action and the coordinator rescans.

use std::sync::{Arc, Mutex, PoisonError};

use crate::enums::MediaPlaybackType;

/// The media kinds a library can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LibraryFolderKind {
    /// The music library (`KnownLibraryId.Music`).
    Music,
    /// The videos library (`KnownLibraryId.Videos`).
    Videos,
}

impl LibraryFolderKind {
    /// Every kind, in declaration order.
    pub const ALL: &'static [Self] = &[Self::Music, Self::Videos];

    /// The playback type the cache uses for this library.
    #[must_use]
    pub const fn media_type(self) -> MediaPlaybackType {
        match self {
            Self::Music => MediaPlaybackType::Music,
            Self::Videos => MediaPlaybackType::Video,
        }
    }
}

/// The configured folder lists for both libraries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryFolders {
    /// Music library folders, in the order they were added.
    pub music: Vec<String>,
    /// Videos library folders, in the order they were added.
    pub videos: Vec<String>,
}

impl LibraryFolders {
    /// The folders for `kind`.
    #[must_use]
    pub fn get(&self, kind: LibraryFolderKind) -> &[String] {
        match kind {
            LibraryFolderKind::Music => &self.music,
            LibraryFolderKind::Videos => &self.videos,
        }
    }

    /// Mutable access to the folders for `kind`.
    pub fn get_mut(&mut self, kind: LibraryFolderKind) -> &mut Vec<String> {
        match kind {
            LibraryFolderKind::Music => &mut self.music,
            LibraryFolderKind::Videos => &mut self.videos,
        }
    }

    /// True when neither library has a folder.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.music.is_empty() && self.videos.is_empty()
    }
}

/// Reads and writes the configured library folders (`StorageLibrary.Folders` + `RequestAddFolderAsync`/
/// `RequestRemoveFolderAsync`).
///
/// Implementations must be safe to share: the coordinator reads on the UI thread while the settings UI may change
/// the list from the same thread, and tests share the in-memory double across threads.
pub trait LibraryFoldersStorage: Send + Sync + 'static {
    /// The current folder lists.
    fn load(&self) -> LibraryFolders;

    /// Adds `path` to `kind`'s list. Duplicate paths (case-insensitive) are ignored, as are blank paths.
    ///
    /// Returns `true` when the list changed (upstream's `DefinitionChanged` fires on a real change only).
    fn add_folder(&self, kind: LibraryFolderKind, path: &str) -> bool;

    /// Removes `path` from `kind`'s list; `true` when it was present.
    fn remove_folder(&self, kind: LibraryFolderKind, path: &str) -> bool;

    /// Replaces `kind`'s list with `paths`, de-duplicating.
    fn set_folders(&self, kind: LibraryFolderKind, paths: &[String]);

    /// The folders of one library.
    fn folders(&self, kind: LibraryFolderKind) -> Vec<String> {
        self.load().get(kind).to_vec()
    }
}

/// The port's `StorageLibrary` handle: one library's configured folders.
///
/// Upstream hands the UI a live `StorageLibrary` whose `Folders` change and whose `RequestAddFolderAsync` opens a
/// picker. Here the handle is an immutable snapshot value and the operations live on the storage: the UI asks the
/// storage to add/remove, then the coordinator turns the new list into a fresh handle. Handles compare by value
/// (their folder list), which is what `LibraryContext`'s `same_handle` sees.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryHandle {
    kind: LibraryFolderKind,
    folders: Vec<String>,
}

impl LibraryHandle {
    /// Creates a handle for `kind` with `folders`.
    #[must_use]
    pub fn new(kind: LibraryFolderKind, folders: Vec<String>) -> Self {
        Self { kind, folders }
    }

    /// Which library this is.
    #[must_use]
    pub const fn kind(&self) -> LibraryFolderKind {
        self.kind
    }

    /// The configured folders, in order.
    #[must_use]
    pub fn folders(&self) -> &[String] {
        &self.folders
    }
}

/// An in-memory [`LibraryFoldersStorage`] for tests and the headless services check.
#[derive(Default)]
pub struct MemoryLibraryFolders {
    folders: Mutex<LibraryFolders>,
}

impl MemoryLibraryFolders {
    /// Creates an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a store pre-populated with `folders`.
    #[must_use]
    pub fn with_folders(folders: LibraryFolders) -> Self {
        Self {
            folders: Mutex::new(folders),
        }
    }
}

fn same_path(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

impl LibraryFoldersStorage for MemoryLibraryFolders {
    fn load(&self) -> LibraryFolders {
        self.folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn add_folder(&self, kind: LibraryFolderKind, path: &str) -> bool {
        let path = path.trim();
        if path.is_empty() {
            return false;
        }
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        let list = folders.get_mut(kind);
        if list.iter().any(|existing| same_path(existing, path)) {
            return false;
        }
        list.push(path.to_string());
        true
    }

    fn remove_folder(&self, kind: LibraryFolderKind, path: &str) -> bool {
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        let list = folders.get_mut(kind);
        let before = list.len();
        list.retain(|existing| !same_path(existing, path));
        list.len() != before
    }

    fn set_folders(&self, kind: LibraryFolderKind, paths: &[String]) {
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        let list = folders.get_mut(kind);
        list.clear();
        for path in paths {
            let path = path.trim();
            if !path.is_empty() && !list.iter().any(|existing| same_path(existing, path)) {
                list.push(path.to_string());
            }
        }
    }
}

/// The handle for `kind` built from `storage`'s current folder list.
#[must_use]
pub fn handle_for(storage: &dyn LibraryFoldersStorage, kind: LibraryFolderKind) -> LibraryHandle {
    LibraryHandle::new(kind, storage.folders(kind))
}

/// The handle for `kind` built from `storage`'s current folder list (shared handle form).
#[must_use]
pub fn shared_handle_for(storage: &dyn LibraryFoldersStorage, kind: LibraryFolderKind) -> Arc<LibraryHandle> {
    Arc::new(handle_for(storage, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_start_empty_and_add_remove_are_case_insensitive_and_deduplicated() {
        let storage = MemoryLibraryFolders::new();
        assert!(storage.load().is_empty());
        assert!(storage.add_folder(LibraryFolderKind::Music, "/music"));
        assert!(!storage.add_folder(LibraryFolderKind::Music, "/MUSIC"));
        assert!(!storage.add_folder(LibraryFolderKind::Music, "   "));
        assert_eq!(
            storage.folders(LibraryFolderKind::Music),
            vec!["/music".to_string()]
        );
        assert!(storage.folders(LibraryFolderKind::Videos).is_empty());

        assert!(storage.add_folder(LibraryFolderKind::Music, "/more"));
        assert_eq!(storage.folders(LibraryFolderKind::Music).len(), 2);
        assert!(storage.remove_folder(LibraryFolderKind::Music, "/MUSIC"));
        assert!(!storage.remove_folder(LibraryFolderKind::Music, "/MUSIC"));
        assert_eq!(
            storage.folders(LibraryFolderKind::Music),
            vec!["/more".to_string()]
        );
    }

    #[test]
    fn set_folders_replaces_and_keeps_kinds_independent() {
        let storage = MemoryLibraryFolders::new();
        storage.set_folders(
            LibraryFolderKind::Videos,
            &[
                "/v".to_string(),
                "/V".to_string(),
                " ".to_string(),
                "/v2".to_string(),
            ],
        );
        assert_eq!(
            storage.folders(LibraryFolderKind::Videos),
            vec!["/v".to_string(), "/v2".to_string()]
        );
        assert!(storage.folders(LibraryFolderKind::Music).is_empty());
        storage.set_folders(LibraryFolderKind::Videos, &[]);
        assert!(storage.folders(LibraryFolderKind::Videos).is_empty());
    }

    #[test]
    fn handle_snapshots_the_folder_list_of_its_kind() {
        let storage = MemoryLibraryFolders::new();
        storage.add_folder(LibraryFolderKind::Music, "/m");
        let handle = handle_for(&storage, LibraryFolderKind::Music);
        assert_eq!(handle.kind(), LibraryFolderKind::Music);
        assert_eq!(handle.folders(), &["/m".to_string()]);
        storage.add_folder(LibraryFolderKind::Music, "/n");
        assert_eq!(handle.folders().len(), 1, "handle is a snapshot value");
        assert_eq!(LibraryFolderKind::Music.media_type(), MediaPlaybackType::Music);
        assert_eq!(LibraryFolderKind::Videos.media_type(), MediaPlaybackType::Video);
    }
}
