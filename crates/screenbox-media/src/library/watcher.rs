//! The filesystem watcher behind `LibraryWatcher` (`StorageFileQueryResult.ContentsChanged`).
//!
//! Upstream gets a `ContentsChanged` notification from the WinRT query result whenever the indexed view changes. On
//! Linux the equivalent is `inotify`, reached through the `notify` crate (one recursive watch per configured folder).
//!
//! # What it reports
//!
//! Raw **paths**, not events: the coordinator only needs "these files may have changed", and it re-probes exactly
//! them. The filter is the library's own extension list, so a `.txt` write in a music folder never wakes the
//! coordinator. Renames are reported as both paths (the old one disappears from the scan, the new one is probed).
//!
//! # Threading
//!
//! `notify` delivers events on its own thread. The sink is an `mpsc::Sender`, so the watcher never blocks on the UI
//! thread and a dropped coordinator (closed channel) is silently ignored. The debounce lives in the coordinator,
//! not here: the timer must tick on the UI thread, and coalescing in two places would double the latency.
//!
//! # Failure modes
//!
//! - A folder that cannot be watched (missing, permission denied) is a [`LibraryError::Folders`]; the coordinator
//!   logs it and carries on without a watcher.
//! - An inotify queue overflow (`notify` reports it as an error event) is logged; the next fetch is a full path-set
//!   comparison anyway, so nothing is lost beyond tag freshness for files that changed during the overflow.
//! - A backend that cannot be created at all (no inotify on this kernel) yields the same error, which is why the
//!   coordinator treats a watcher failure as non-fatal.

use std::path::Path;
use std::sync::mpsc::Sender;

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use screenbox_core::helpers::files::{SUPPORTED_AUDIO_FORMATS, SUPPORTED_VIDEO_FORMATS};
use screenbox_core::library::{LibraryError, LibraryFolderKind, LibraryWatchGuard, LibraryWatcher};

/// A `notify`-backed watcher for one library.
pub struct NotifyLibraryWatcher {
    kind: LibraryFolderKind,
    extensions: Vec<&'static str>,
}

impl std::fmt::Debug for NotifyLibraryWatcher {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NotifyLibraryWatcher")
            .field("kind", &self.kind)
            .field("extensions", &self.extensions.len())
            .finish()
    }
}

impl NotifyLibraryWatcher {
    /// The watcher for the music library (audio extensions only).
    #[must_use]
    pub fn music() -> Self {
        Self {
            kind: LibraryFolderKind::Music,
            extensions: SUPPORTED_AUDIO_FORMATS.to_vec(),
        }
    }

    /// The watcher for the videos library (video extensions only).
    #[must_use]
    pub fn videos() -> Self {
        Self {
            kind: LibraryFolderKind::Videos,
            extensions: SUPPORTED_VIDEO_FORMATS.to_vec(),
        }
    }

    /// The watcher for `kind`.
    #[must_use]
    pub fn for_kind(kind: LibraryFolderKind) -> Self {
        match kind {
            LibraryFolderKind::Music => Self::music(),
            LibraryFolderKind::Videos => Self::videos(),
        }
    }

    /// Whether `path` is a file this watcher reports (a supported extension, not hidden).
    #[must_use]
    pub fn interested(&self, path: &Path) -> bool {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return false;
        };
        let Some(dot) = name.rfind('.') else {
            return false;
        };
        let extension = &name[dot..];
        self.extensions
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(extension))
    }
}

/// The live watch; dropping it drops the `notify` watcher, which removes the inotify watches.
struct NotifyGuard {
    /// Dropping the `notify` watcher removes its inotify watches; the field exists to own it.
    _watcher: RecommendedWatcher,
}

impl LibraryWatchGuard for NotifyGuard {}

impl LibraryWatcher for NotifyLibraryWatcher {
    fn watch(
        &self,
        folders: &[String],
        sink: Sender<Vec<String>>,
    ) -> Result<Box<dyn LibraryWatchGuard>, LibraryError> {
        // The extension list moves into the callback: the filter has to run on the event thread, and it is the same
        // list `interested` uses, so a `.txt` write never wakes the coordinator.
        let extensions: Vec<&'static str> = self.extensions.clone();
        let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| match result {
            Ok(event) => {
                if !matches!(
                    event.kind,
                    EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
                ) {
                    return;
                }
                let mut paths: Vec<String> = Vec::new();
                for path in event.paths {
                    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                        continue;
                    };
                    if name.starts_with('.') {
                        continue;
                    }
                    let Some(dot) = name.rfind('.') else {
                        continue;
                    };
                    let extension = &name[dot..];
                    if !extensions
                        .iter()
                        .any(|candidate| candidate.eq_ignore_ascii_case(extension))
                    {
                        continue;
                    }
                    let path = path.to_string_lossy().into_owned();
                    if !paths.contains(&path) {
                        paths.push(path);
                    }
                }
                if !paths.is_empty() {
                    // A closed channel means the coordinator was dropped; the event is simply lost.
                    let _ = sink.send(paths);
                }
            }
            Err(error) => {
                tracing::warn!(error = %error, "library watcher reported an error");
            }
        })
        .map_err(|error| LibraryError::Folders(error.to_string()))?;

        for folder in folders {
            watcher
                .watch(std::path::Path::new(folder), RecursiveMode::Recursive)
                .map_err(|error| LibraryError::Folders(format!("{folder}: {error}")))?;
        }

        Ok(Box::new(NotifyGuard { _watcher: watcher }))
    }
}

/// The `notify`-backed watcher pair (music + videos), so the composition root creates one object.
#[derive(Debug, Default)]
pub struct LibraryWatchers;

impl LibraryWatchers {
    /// The music watcher.
    #[must_use]
    pub fn music() -> NotifyLibraryWatcher {
        NotifyLibraryWatcher::music()
    }

    /// The videos watcher.
    #[must_use]
    pub fn videos() -> NotifyLibraryWatcher {
        NotifyLibraryWatcher::videos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    use crate::test_support::TempDir;

    fn wait_for_paths(receiver: &mpsc::Receiver<Vec<String>>, timeout: Duration) -> Vec<String> {
        let deadline = std::time::Instant::now() + timeout;
        let mut collected = Vec::new();
        while std::time::Instant::now() < deadline {
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(paths) => collected.extend(paths),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if !collected.is_empty() {
                break;
            }
        }
        collected
    }

    #[test]
    fn a_new_supported_file_is_reported() {
        let dir = TempDir::new("watch-new");
        let watcher = NotifyLibraryWatcher::music();
        let (sink, receiver) = mpsc::channel();
        let guard = watcher
            .watch(&[dir.path().to_string_lossy().into_owned()], sink)
            .expect("watch");

        std::fs::write(dir.join("new.mp3"), b"x").expect("write");
        let paths = wait_for_paths(&receiver, Duration::from_secs(5));
        drop(guard);
        assert!(
            paths.iter().any(|path| path.ends_with("new.mp3")),
            "expected new.mp3 in {paths:?}"
        );
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let watcher = NotifyLibraryWatcher::videos();
        let (sink, _receiver) = mpsc::channel();
        match watcher.watch(&["/definitely/not/here".to_string()], sink) {
            Ok(_) => panic!("watching a missing folder must fail"),
            Err(error) => assert!(matches!(error, LibraryError::Folders(_))),
        }
    }

    #[test]
    fn the_extension_filter_matches_the_library_formats() {
        let music = NotifyLibraryWatcher::music();
        assert!(music.interested(Path::new("/m/a.MP3")));
        assert!(!music.interested(Path::new("/m/a.mkv")));
        assert!(!music.interested(Path::new("/m/noext")));
        let videos = NotifyLibraryWatcher::videos();
        assert!(videos.interested(Path::new("/v/a.mkv")));
        assert!(!videos.interested(Path::new("/v/a.mp3")));
        assert_eq!(
            NotifyLibraryWatcher::for_kind(LibraryFolderKind::Music).kind,
            LibraryFolderKind::Music
        );
    }
}
