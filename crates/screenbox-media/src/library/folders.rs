//! The durable configured-library-folder store (`library.json`).
//!
//! Upstream's folder list is owned by the OS (`StorageLibrary.Folders`); the SQLite `library_folders` table is only
//! the cache's copy of it and is replaced wholesale by `save_music_cache`/`save_video_cache` (ADR-0001). The user's
//! configured folders therefore live in their own document:
//!
//! `$XDG_CONFIG_HOME/screenbox/library.json`
//!
//! ```json
//! { "music": ["/home/me/Music"], "videos": ["/home/me/Videos"] }
//! ```
//!
//! # Load / write rules (same as the settings store)
//!
//! - A missing file is an empty store: first run has no folders (the user adds them; see
//!   `LibraryFoldersStorage`'s docs for why the port does not adopt the XDG directories automatically).
//! - A file that is not JSON, or not the expected object, is **quarantined** as `library.json.corrupt` (or
//!   `library.json.corrupt.<ticks>` when that name is taken) and the store starts empty. Nothing is silently lost.
//! - Relative paths and blank entries are dropped on load; duplicates are dropped case-insensitively, keeping the
//!   first. A folder the user deleted from disk stays in the list (upstream's `StorageLibrary` also keeps a folder
//!   whose drive is unplugged) and the scanner reports it as an error instead of removing it.
//! - Every write persists the whole document atomically: temp file in the same directory, `fsync`, rename over the
//!   target, `fsync` the directory. A crash leaves the old file or the new one, never a truncated one.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use screenbox_core::library::{LibraryFolderKind, LibraryFolders, LibraryFoldersStorage};
use serde_json::{Map, Value};

/// The configured library folders persisted as JSON on disk.
#[derive(Clone)]
pub struct JsonLibraryFolders {
    path: PathBuf,
    folders: std::sync::Arc<Mutex<LibraryFolders>>,
}

impl JsonLibraryFolders {
    /// Opens (or creates on first write) the folder document at `path`.
    ///
    /// Never fails: a missing file is an empty store, and a corrupt one is quarantined before the store starts
    /// empty.
    #[must_use]
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let folders = load(&path);
        Self {
            path,
            folders: std::sync::Arc::new(Mutex::new(folders)),
        }
    }

    /// The document's path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes the current folder lists to disk now, returning the I/O error a mutation only logs.
    ///
    /// # Errors
    ///
    /// The directory-creation, write, sync or rename failure.
    pub fn flush(&self) -> io::Result<()> {
        let folders = self
            .folders
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        persist(&self.path, &folders)
    }
}

impl LibraryFoldersStorage for JsonLibraryFolders {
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
        if list.iter().any(|existing| existing.eq_ignore_ascii_case(path)) {
            return false;
        }
        list.push(path.to_string());
        let snapshot = folders.clone();
        drop(folders);
        if let Err(error) = persist(&self.path, &snapshot) {
            tracing::error!(error = %error, path = %self.path.display(), "failed to write the library folder list");
        }
        true
    }

    fn remove_folder(&self, kind: LibraryFolderKind, path: &str) -> bool {
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        let list = folders.get_mut(kind);
        let before = list.len();
        list.retain(|existing| !existing.eq_ignore_ascii_case(path));
        if list.len() == before {
            return false;
        }
        let snapshot = folders.clone();
        drop(folders);
        if let Err(error) = persist(&self.path, &snapshot) {
            tracing::error!(error = %error, path = %self.path.display(), "failed to write the library folder list");
        }
        true
    }

    fn set_folders(&self, kind: LibraryFolderKind, paths: &[String]) {
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        let list = folders.get_mut(kind);
        list.clear();
        for path in paths {
            let path = path.trim();
            if !path.is_empty() && !list.iter().any(|existing| existing.eq_ignore_ascii_case(path)) {
                list.push(path.to_string());
            }
        }
        let snapshot = folders.clone();
        drop(folders);
        if let Err(error) = persist(&self.path, &snapshot) {
            tracing::error!(error = %error, path = %self.path.display(), "failed to write the library folder list");
        }
    }
}

fn load(path: &Path) -> LibraryFolders {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return LibraryFolders::default(),
        Err(error) => {
            tracing::warn!(error = %error, path = %path.display(), "cannot read the library folder list");
            return LibraryFolders::default();
        }
    };

    let value: Value = match serde_json::from_slice(&bytes) {
        Ok(value) => value,
        Err(error) => {
            tracing::warn!(error = %error, path = %path.display(), "library folder list is not JSON; quarantining");
            quarantine(path);
            return LibraryFolders::default();
        }
    };

    let Some(object) = value.as_object() else {
        tracing::warn!(path = %path.display(), "library folder list is not a JSON object; quarantining");
        quarantine(path);
        return LibraryFolders::default();
    };

    LibraryFolders {
        music: read_list(object, "music"),
        videos: read_list(object, "videos"),
    }
}

fn read_list(object: &Map<String, Value>, key: &str) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    let Some(entries) = object.get(key).and_then(Value::as_array) else {
        return list;
    };
    for entry in entries {
        let Some(text) = entry.as_str() else {
            continue;
        };
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        if !Path::new(text).is_absolute() {
            tracing::warn!(path = text, "ignoring a relative library folder");
            continue;
        }
        if !list.iter().any(|existing| existing.eq_ignore_ascii_case(text)) {
            list.push(text.to_string());
        }
    }
    list
}

fn quarantine(path: &Path) {
    let corrupt = path.with_extension("json.corrupt");
    let target = if corrupt.exists() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        path.with_extension(format!("json.corrupt.{stamp}"))
    } else {
        corrupt
    };
    if let Err(error) = fs::rename(path, &target) {
        tracing::warn!(error = %error, from = %path.display(), to = %target.display(), "cannot quarantine the corrupt library folder list");
    }
}

fn persist(path: &Path, folders: &LibraryFolders) -> io::Result<()> {
    let mut object = BTreeMap::new();
    object.insert("music", &folders.music);
    object.insert("videos", &folders.videos);
    let json = serde_json::to_vec_pretty(&object).map_err(io::Error::other)?;

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension("json.tmp");
    {
        let mut file = File::create(&temp)?;
        file.write_all(&json)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
    }
    fs::rename(&temp, path)?;
    if let Some(parent) = path.parent()
        && let Ok(directory) = File::open(parent)
    {
        let _ = directory.sync_all();
    }
    Ok(())
}

/// The `library.json` path under `dirs` (`$XDG_CONFIG_HOME/screenbox/library.json`).
#[must_use]
pub fn library_folders_path(dirs: &super::super::files::XdgDirs) -> PathBuf {
    dirs.config.join("library.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn store(label: &str) -> (TempDir, JsonLibraryFolders) {
        let dir = TempDir::new(label);
        let path = dir.join("library.json");
        (dir, JsonLibraryFolders::open(path))
    }

    #[test]
    fn a_missing_file_is_an_empty_store() {
        let (_dir, store) = store("missing");
        assert!(store.load().is_empty());
        assert!(store.folders(LibraryFolderKind::Music).is_empty());
    }

    #[test]
    fn folders_round_trip_through_the_document() {
        let (_dir, store) = store("roundtrip");
        assert!(store.add_folder(LibraryFolderKind::Music, "/music"));
        assert!(store.add_folder(LibraryFolderKind::Videos, "/videos"));
        assert!(!store.add_folder(LibraryFolderKind::Music, "/MUSIC"));
        assert!(store.remove_folder(LibraryFolderKind::Videos, "/VIDEOS"));

        let reopened = JsonLibraryFolders::open(store.path());
        assert_eq!(
            reopened.folders(LibraryFolderKind::Music),
            vec!["/music".to_string()]
        );
        assert!(reopened.folders(LibraryFolderKind::Videos).is_empty());
    }

    #[test]
    fn a_corrupt_document_is_quarantined_and_the_store_starts_empty() {
        let dir = TempDir::new("corrupt");
        let path = dir.join("library.json");
        fs::write(&path, b"{not json").expect("write");
        let store = JsonLibraryFolders::open(&path);
        assert!(store.load().is_empty());
        assert!(!path.exists());
        assert!(path.with_extension("json.corrupt").exists());
    }

    #[test]
    fn relative_and_duplicate_entries_are_dropped_on_load() {
        let dir = TempDir::new("relative");
        let path = dir.join("library.json");
        fs::write(
            &path,
            br#"{ "music": ["/a", "relative", "  ", "/A", "/b"], "videos": [1, "/v"] }"#,
        )
        .expect("write");
        let store = JsonLibraryFolders::open(&path);
        assert_eq!(
            store.folders(LibraryFolderKind::Music),
            vec!["/a".to_string(), "/b".to_string()]
        );
        assert_eq!(store.folders(LibraryFolderKind::Videos), vec!["/v".to_string()]);
    }

    #[test]
    fn set_folders_replaces_the_list_and_persists() {
        let (_dir, store) = store("set");
        store.set_folders(
            LibraryFolderKind::Music,
            &["/one".to_string(), "/one".to_string()],
        );
        assert_eq!(store.folders(LibraryFolderKind::Music), vec!["/one".to_string()]);
        let reopened = JsonLibraryFolders::open(store.path());
        assert_eq!(
            reopened.folders(LibraryFolderKind::Music),
            vec!["/one".to_string()]
        );
        store.set_folders(LibraryFolderKind::Music, &[]);
        assert!(JsonLibraryFolders::open(store.path()).load().music.is_empty());
    }

    #[test]
    fn the_path_helpers_agree_with_xdg_layout() {
        let dirs = crate::files::XdgDirs::resolve();
        assert_eq!(library_folders_path(&dirs), dirs.config.join("library.json"));
        assert!(!library_folders_path(&dirs).exists() || library_folders_path(&dirs).is_absolute());
    }
}
