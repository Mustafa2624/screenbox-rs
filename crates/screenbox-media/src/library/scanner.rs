//! The library scanner (`LibraryService.FetchMusicAsync`/`FetchVideosAsync`'s platform half).
//!
//! The core owns the pipeline contract ([`screenbox_core::library::scanner`]); this module is the Linux
//! implementation: walk the configured folders, probe metadata, and round-trip the SQLite cache.
//!
//! # Enumeration
//!
//! - Folders are walked recursively, depth-first, in sorted name order, so the result does not depend on the
//!   filesystem's directory order (`readdir` order is not stable across filesystems).
//! - Only files with a supported extension for the library are kept: music takes `SUPPORTED_AUDIO_FORMATS`, videos
//!   takes `SUPPORTED_VIDEO_FORMATS`. A `.mkv` therefore never appears in the music library even though libvlc could
//!   play it, which is upstream's `QueryOptions(CommonFileQuery, fileTypes)` filter.
//! - Hidden entries (a name starting with `.`), `lost+found`, and the trash directories (`.Trash-*`, `.Trash`,
//!   `.local/share/Trash`) are skipped. Windows' `System`/`Temporary` file attributes have no Linux equivalent; a
//!   file whose name starts with `.` is the closest thing, and the trash directories are skipped because a deleted
//!   file is not library content.
//! - Symlinks are followed only when they resolve to a directory that is not already on the walk stack, which keeps
//!   a self-referencing link from looping. A broken link is reported as a per-file error and skipped.
//! - A folder that cannot be read is reported once as a per-folder error; the rest of the walk continues.
//!
//! # Probing and caching
//!
//! | Request | What runs |
//! |---|---|
//! | `deep_rescan` | probe every file |
//! | cache valid, no changed paths | **no probe**: records come from the cache, and the path set is compared with the directory listing to detect additions/removals |
//! | cache valid, changed paths | cached records + re-probe of exactly those paths (+ probe of paths that appeared, − drop of paths that vanished) |
//! | cache invalid/absent | probe every file |
//!
//! The path-set comparison is the port's replacement for `StorageLibraryChangeTracker`: it catches everything except
//! a file whose *contents* changed without a watcher event. `context/architecture.md` records that deviation; a
//! forced refresh (`use_cache: false`) re-probes.
//!
//! # Progress
//!
//! The scan reports after every [`PROBE_BATCH`] probed files (and never on a pure cache hit), which is upstream's
//! five-second `IProgress` report translated to a deterministic batch size — a timer would make the number of
//! intermediate snapshots depend on machine speed, and the coordinator only needs "often enough for a live count".

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use screenbox_core::helpers::CancellationToken;
use screenbox_core::helpers::files::{SUPPORTED_AUDIO_FORMATS, SUPPORTED_VIDEO_FORMATS};
use screenbox_core::library::{
    LibraryError, LibraryScanError, LibraryScanRequest, LibraryScanService, MusicScanSnapshot, ScanProgress,
    VideoScanSnapshot,
};
use screenbox_core::media_source::{FileMediaSource, MediaSource};
use screenbox_core::models::{MusicCacheRecordDto, RawMediaRecordDto, VideoCacheRecordDto};
use screenbox_core::services::{DatabaseService, SourceMetadataService};
use screenbox_core::time::DateTimeOffset;

use crate::files::XdgDirs;

/// How many probed files are collected before an intermediate snapshot is reported.
pub const PROBE_BATCH: usize = 50;

/// The library scanner (`LibraryService`).
pub struct FsLibraryScanner {
    database: Arc<dyn DatabaseService>,
    metadata: Arc<dyn SourceMetadataService>,
    /// How many metadata probes a scan has performed, for tests and diagnostics.
    probes: std::sync::atomic::AtomicU64,
}

impl std::fmt::Debug for FsLibraryScanner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FsLibraryScanner")
            .field("probes", &self.probes.load(std::sync::atomic::Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl FsLibraryScanner {
    /// Creates the scanner over the database and the metadata service.
    pub fn new(database: Arc<dyn DatabaseService>, metadata: Arc<dyn SourceMetadataService>) -> Self {
        Self {
            database,
            metadata,
            probes: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Creates the scanner with the XDG directories only for the debug line (`--print-dirs` style diagnostics).
    #[must_use]
    pub fn with_dirs(self, _dirs: &XdgDirs) -> Self {
        self
    }

    /// How many metadata probes this scanner has performed (`ProbeCount`).
    #[must_use]
    pub fn probe_count(&self) -> u64 {
        self.probes.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Resets the probe counter.
    pub fn reset_probe_count(&self) {
        self.probes.store(0, std::sync::atomic::Ordering::Relaxed);
    }

    fn probe_file(
        &self,
        path: &Path,
        token: &CancellationToken,
    ) -> Option<screenbox_core::models::MediaInfo> {
        let source = FileMediaSource::new(path.to_string_lossy().into_owned());
        self.probes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let source_ref: &dyn MediaSource = &source;
        self.metadata.get_media_info(source_ref, token)
    }

    /// Probes one file and records why a non-cancelled probe returned nothing.
    ///
    /// `None` from the metadata service means "cancelled, not a file, or unresolvable". The walk already filtered
    /// out non-files, so a non-cancelled `None` is a file that vanished between the listing and the probe (or a
    /// metadata read failure). It is kept as an untagged record and reported once as a scan error, matching
    /// upstream keeping the file in the library and logging the failure per file.
    fn probe_for_scan(
        &self,
        file: &FoundFile,
        token: &CancellationToken,
        errors: &mut Vec<LibraryScanError>,
    ) -> Option<screenbox_core::models::MediaInfo> {
        let info = self.probe_file(&file.path, token);
        if info.is_none() && !token.is_cancelled() {
            errors.push(LibraryScanError::new(
                file.path.to_string_lossy().into_owned(),
                "metadata could not be read",
            ));
        }
        info
    }
}

// ---------------------------------------------------------------------------
// Enumeration
// ---------------------------------------------------------------------------

/// One file the walk found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFile {
    /// The file's path.
    pub path: PathBuf,
    /// Its display name (`file name`), used as the title fallback.
    pub name: String,
}

/// A recursive walk of the configured folders, filtered to `extensions`.
///
/// Returns the files in walk order plus the errors the walk hit. The walk never fails as a whole: an unreadable
/// folder is one error row.
#[must_use]
pub fn walk_folders(
    folders: &[String],
    extensions: &[&str],
    token: &CancellationToken,
) -> (Vec<FoundFile>, Vec<LibraryScanError>) {
    let mut files = Vec::new();
    let mut errors = Vec::new();
    let mut visited: HashSet<PathBuf> = HashSet::new();

    for folder in folders {
        if token.is_cancelled() {
            break;
        }
        let root = PathBuf::from(folder);
        if !root.exists() {
            errors.push(LibraryScanError::new(folder.clone(), "folder does not exist"));
            continue;
        }
        walk(&root, extensions, token, &mut visited, &mut files, &mut errors);
    }

    (files, errors)
}

fn is_skipped_directory(name: &str) -> bool {
    name.starts_with('.') || name == "lost+found"
}

fn walk(
    folder: &Path,
    extensions: &[&str],
    token: &CancellationToken,
    visited: &mut HashSet<PathBuf>,
    files: &mut Vec<FoundFile>,
    errors: &mut Vec<LibraryScanError>,
) {
    if token.is_cancelled() {
        return;
    }

    // `canonicalize` both de-duplicates a folder reached twice (two configured folders, one inside the other) and
    // detects a symlink loop: a link back to an ancestor resolves to a path already on the stack.
    let Ok(canonical) = std::fs::canonicalize(folder) else {
        errors.push(LibraryScanError::new(
            folder.to_string_lossy().into_owned(),
            "cannot resolve folder",
        ));
        return;
    };
    if !visited.insert(canonical) {
        return;
    }

    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => {
            errors.push(LibraryScanError::new(
                folder.to_string_lossy().into_owned(),
                error.to_string(),
            ));
            return;
        }
    };

    let mut directories: Vec<PathBuf> = Vec::new();
    let mut batch: Vec<FoundFile> = Vec::new();
    for entry in entries {
        if token.is_cancelled() {
            return;
        }
        let Ok(entry) = entry else {
            errors.push(LibraryScanError::new(
                folder.to_string_lossy().into_owned(),
                "cannot read a directory entry",
            ));
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(file_type) = entry.file_type() else {
            errors.push(LibraryScanError::new(
                entry.path().to_string_lossy().into_owned(),
                "cannot stat",
            ));
            continue;
        };
        let path = entry.path();
        let is_directory = if file_type.is_symlink() {
            match std::fs::metadata(&path) {
                Ok(metadata) => metadata.is_dir(),
                Err(error) => {
                    errors.push(LibraryScanError::new(
                        path.to_string_lossy().into_owned(),
                        error.to_string(),
                    ));
                    false
                }
            }
        } else {
            file_type.is_dir()
        };

        if is_directory {
            if !is_skipped_directory(&name) {
                directories.push(path);
            }
            continue;
        }
        if name.starts_with('.') || !extension_matches(&name, extensions) {
            continue;
        }
        batch.push(FoundFile { path, name });
    }

    batch.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
            .then_with(|| left.name.cmp(&right.name))
    });
    files.append(&mut batch);

    directories.sort_by(|left, right| {
        left.file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .cmp(
                &right
                    .file_name()
                    .map(|name| name.to_string_lossy().to_ascii_lowercase()),
            )
    });
    for directory in directories {
        walk(&directory, extensions, token, visited, files, errors);
    }
}

fn extension_matches(name: &str, extensions: &[&str]) -> bool {
    let Some(dot) = name.rfind('.') else {
        return false;
    };
    let extension = &name[dot..];
    extensions
        .iter()
        .any(|candidate| candidate.eq_ignore_ascii_case(extension))
}

// ---------------------------------------------------------------------------
// Record conversion
// ---------------------------------------------------------------------------

/// A cache row as a song record (the fields the snapshot builder needs).
#[must_use]
pub fn song_record_from_raw(raw: &RawMediaRecordDto) -> screenbox_core::library::LibrarySongRecord {
    screenbox_core::library::LibrarySongRecord {
        path: raw.path.clone(),
        title: raw.title.clone(),
        date_added: raw.date_added,
        duration: raw.duration,
        year: raw.year,
        artist: raw.artist.clone(),
        album: raw.album.clone(),
        album_artist: raw.album_artist.clone(),
        composers: raw.composers.clone(),
        genre: raw.genre.clone(),
        track_number: raw.track_number,
        bitrate: raw.bitrate,
        artwork_uri: None,
    }
}

/// A cache row as a video record.
#[must_use]
pub fn video_record_from_raw(raw: &RawMediaRecordDto) -> screenbox_core::library::LibraryVideoRecord {
    screenbox_core::library::LibraryVideoRecord {
        path: raw.path.clone(),
        title: raw.title.clone(),
        date_added: raw.date_added,
        duration: raw.duration,
        year: raw.year,
        subtitle: raw.subtitle.clone(),
        producers: raw.producers.clone(),
        writers: raw.writers.clone(),
        width: raw.width,
        height: raw.height,
        bitrate: raw.video_bitrate,
        artwork_uri: None,
    }
}

fn title_from(info: &screenbox_core::models::MediaInfo, name: &str) -> String {
    let music = info.music_properties.title.trim();
    if !music.is_empty() {
        return music.to_string();
    }
    let video = info.video_properties.title.trim();
    if !video.is_empty() {
        return video.to_string();
    }
    name.to_string()
}

fn date_added_from(info: &screenbox_core::models::MediaInfo) -> DateTimeOffset {
    if info.date_modified == DateTimeOffset::MIN {
        DateTimeOffset::now()
    } else {
        info.date_modified
    }
}

/// Builds a song record from a probed file (`CreateSongsFromRawRecords`/`LoadDetailsAsync`'s outcome).
#[must_use]
pub fn song_record_from_probe(
    path: &Path,
    name: &str,
    info: Option<&screenbox_core::models::MediaInfo>,
) -> screenbox_core::library::LibrarySongRecord {
    let Some(info) = info else {
        return screenbox_core::library::LibrarySongRecord::unprobed(
            path.to_string_lossy().into_owned(),
            name,
            DateTimeOffset::now(),
        );
    };
    let music = &info.music_properties;
    screenbox_core::library::LibrarySongRecord {
        path: path.to_string_lossy().into_owned(),
        title: title_from(info, name),
        date_added: date_added_from(info),
        duration: music.duration,
        year: music.year,
        artist: music.artist.clone(),
        album: music.album.clone(),
        album_artist: music.album_artist.clone(),
        composers: music.composers.clone(),
        genre: music.genre.clone(),
        track_number: music.track_number,
        bitrate: music.bitrate,
        artwork_uri: info.artwork_uri.clone(),
    }
}

/// Builds a video record from a probed file.
#[must_use]
pub fn video_record_from_probe(
    path: &Path,
    name: &str,
    info: Option<&screenbox_core::models::MediaInfo>,
) -> screenbox_core::library::LibraryVideoRecord {
    let Some(info) = info else {
        return screenbox_core::library::LibraryVideoRecord::unprobed(
            path.to_string_lossy().into_owned(),
            name,
            DateTimeOffset::now(),
        );
    };
    let video = &info.video_properties;
    screenbox_core::library::LibraryVideoRecord {
        path: path.to_string_lossy().into_owned(),
        title: title_from(info, name),
        date_added: date_added_from(info),
        duration: video.duration,
        year: video.year,
        subtitle: video.subtitle.clone(),
        producers: video.producers.clone(),
        writers: video.writers.clone(),
        width: video.width,
        height: video.height,
        bitrate: video.bitrate,
        artwork_uri: info.artwork_uri.clone(),
    }
}

fn row_is_music(row: &RawMediaRecordDto) -> bool {
    row.media_type == screenbox_core::enums::MediaPlaybackType::Music
}

impl LibraryScanService for FsLibraryScanner {
    fn scan_music(
        &self,
        request: &LibraryScanRequest,
        token: &CancellationToken,
        progress: ScanProgress<'_, screenbox_core::library::LibrarySongRecord>,
    ) -> Result<Option<MusicScanSnapshot>, LibraryError> {
        scan_music_impl(self, request, token, progress)
    }

    fn scan_videos(
        &self,
        request: &LibraryScanRequest,
        token: &CancellationToken,
        progress: ScanProgress<'_, screenbox_core::library::LibraryVideoRecord>,
    ) -> Result<Option<VideoScanSnapshot>, LibraryError> {
        scan_videos_impl(self, request, token, progress)
    }

    fn save_music_cache(
        &self,
        folder_paths: &[String],
        rows: &[MusicCacheRecordDto],
    ) -> Result<(), LibraryError> {
        self.database
            .save_music_cache(folder_paths, rows)
            .map_err(|error| LibraryError::Cache(error.to_string()))
    }

    fn save_video_cache(
        &self,
        folder_paths: &[String],
        rows: &[VideoCacheRecordDto],
    ) -> Result<(), LibraryError> {
        self.database
            .save_video_cache(folder_paths, rows)
            .map_err(|error| LibraryError::Cache(error.to_string()))
    }
}

fn scan_music_impl(
    scanner: &FsLibraryScanner,
    request: &LibraryScanRequest,
    token: &CancellationToken,
    progress: ScanProgress<'_, screenbox_core::library::LibrarySongRecord>,
) -> Result<Option<MusicScanSnapshot>, LibraryError> {
    let cache = if request.use_cache && !request.deep_rescan {
        Some(
            scanner
                .database
                .load_library_cache(screenbox_core::enums::MediaPlaybackType::Music)
                .map_err(|error| LibraryError::Cache(error.to_string()))?,
        )
    } else {
        None
    };

    let cache_valid = cache
        .as_ref()
        .is_some_and(|cache| !cache.is_empty() && !cache.folder_paths_changed(&request.folders));

    let (found, mut errors) = walk_folders(&request.folders, SUPPORTED_AUDIO_FORMATS, token);
    if token.is_cancelled() {
        return Ok(None);
    }

    let mut snapshot = MusicScanSnapshot::default();

    if cache_valid {
        let cache = cache.expect("cache_valid implies a cache");
        let mut records: Vec<screenbox_core::library::LibrarySongRecord> = cache
            .records
            .iter()
            .filter(|row| row_is_music(row))
            .map(song_record_from_raw)
            .collect();
        let cached_paths: HashSet<String> = records.iter().map(|record| record.path.clone()).collect();
        let found_paths: HashSet<String> = found
            .iter()
            .map(|file| file.path.to_string_lossy().into_owned())
            .collect();
        let changed: HashSet<String> = request.changed_paths.iter().cloned().collect();

        let vanished = records.iter().any(|record| !found_paths.contains(&record.path));
        let appeared = found
            .iter()
            .any(|file| !cached_paths.contains(file.path.to_string_lossy().as_ref()));
        let touched = request
            .changed_paths
            .iter()
            .any(|path| cached_paths.contains(path.as_str()) || found_paths.contains(path.as_str()));

        if !vanished && !appeared && !touched {
            snapshot.songs = records;
            snapshot.from_cache = true;
            snapshot.errors = errors;
            snapshot.cache_dirty = false;
            return Ok(Some(snapshot));
        }

        // Keep the cached record for untouched files, probe the changed/new ones, and drop vanished ones.
        let by_path: std::collections::HashMap<String, screenbox_core::library::LibrarySongRecord> = records
            .drain(..)
            .map(|record| (record.path.clone(), record))
            .collect();
        let mut songs = Vec::with_capacity(found.len());
        let mut probed = 0usize;
        for file in &found {
            if token.is_cancelled() {
                return Ok(None);
            }
            let path = file.path.to_string_lossy().into_owned();
            if !changed.contains(&path)
                && let Some(record) = by_path.get(&path)
            {
                songs.push(record.clone());
                continue;
            }
            let info = scanner.probe_for_scan(file, token, &mut errors);
            songs.push(song_record_from_probe(&file.path, &file.name, info.as_ref()));
            probed += 1;
            if probed.is_multiple_of(PROBE_BATCH) {
                progress(&songs);
            }
        }
        snapshot.probed = probed;
        snapshot.songs = songs;
        snapshot.from_cache = false;
        snapshot.errors = errors;
        snapshot.cache_dirty = true;
        return Ok(Some(snapshot));
    }

    // Cold or deep scan: probe every file.
    let mut songs = Vec::with_capacity(found.len());
    let mut probed = 0usize;
    for file in &found {
        if token.is_cancelled() {
            return Ok(None);
        }
        let info = scanner.probe_for_scan(file, token, &mut errors);
        songs.push(song_record_from_probe(&file.path, &file.name, info.as_ref()));
        probed += 1;
        if probed.is_multiple_of(PROBE_BATCH) {
            progress(&songs);
        }
    }
    snapshot.probed = probed;
    snapshot.songs = songs;
    snapshot.from_cache = false;
    snapshot.errors = std::mem::take(&mut errors);
    snapshot.cache_dirty = true;
    Ok(Some(snapshot))
}

fn scan_videos_impl(
    scanner: &FsLibraryScanner,
    request: &LibraryScanRequest,
    token: &CancellationToken,
    progress: ScanProgress<'_, screenbox_core::library::LibraryVideoRecord>,
) -> Result<Option<VideoScanSnapshot>, LibraryError> {
    let cache = if request.use_cache && !request.deep_rescan {
        Some(
            scanner
                .database
                .load_library_cache(screenbox_core::enums::MediaPlaybackType::Video)
                .map_err(|error| LibraryError::Cache(error.to_string()))?,
        )
    } else {
        None
    };

    let cache_valid = cache
        .as_ref()
        .is_some_and(|cache| !cache.is_empty() && !cache.folder_paths_changed(&request.folders));

    let (found, mut errors) = walk_folders(&request.folders, SUPPORTED_VIDEO_FORMATS, token);
    if token.is_cancelled() {
        return Ok(None);
    }

    let mut snapshot = VideoScanSnapshot::default();

    if cache_valid {
        let cache = cache.expect("cache_valid implies a cache");
        let mut records: Vec<screenbox_core::library::LibraryVideoRecord> = cache
            .records
            .iter()
            .filter(|row| !row_is_music(row))
            .map(video_record_from_raw)
            .collect();
        let cached_paths: HashSet<String> = records.iter().map(|record| record.path.clone()).collect();
        let found_paths: HashSet<String> = found
            .iter()
            .map(|file| file.path.to_string_lossy().into_owned())
            .collect();
        let changed: HashSet<String> = request.changed_paths.iter().cloned().collect();

        let vanished = records.iter().any(|record| !found_paths.contains(&record.path));
        let appeared = found
            .iter()
            .any(|file| !cached_paths.contains(file.path.to_string_lossy().as_ref()));
        let touched = request
            .changed_paths
            .iter()
            .any(|path| cached_paths.contains(path.as_str()) || found_paths.contains(path.as_str()));

        if !vanished && !appeared && !touched {
            snapshot.videos = records;
            snapshot.from_cache = true;
            snapshot.errors = errors;
            snapshot.cache_dirty = false;
            return Ok(Some(snapshot));
        }

        let by_path: std::collections::HashMap<String, screenbox_core::library::LibraryVideoRecord> = records
            .drain(..)
            .map(|record| (record.path.clone(), record))
            .collect();
        let mut videos = Vec::with_capacity(found.len());
        let mut probed = 0usize;
        for file in &found {
            if token.is_cancelled() {
                return Ok(None);
            }
            let path = file.path.to_string_lossy().into_owned();
            if !changed.contains(&path)
                && let Some(record) = by_path.get(&path)
            {
                videos.push(record.clone());
                continue;
            }
            let info = scanner.probe_for_scan(file, token, &mut errors);
            videos.push(video_record_from_probe(&file.path, &file.name, info.as_ref()));
            probed += 1;
            if probed.is_multiple_of(PROBE_BATCH) {
                progress(&videos);
            }
        }
        snapshot.probed = probed;
        snapshot.videos = videos;
        snapshot.from_cache = false;
        snapshot.errors = errors;
        snapshot.cache_dirty = true;
        return Ok(Some(snapshot));
    }

    let mut videos = Vec::with_capacity(found.len());
    let mut probed = 0usize;
    for file in &found {
        if token.is_cancelled() {
            return Ok(None);
        }
        let info = scanner.probe_for_scan(file, token, &mut errors);
        videos.push(video_record_from_probe(&file.path, &file.name, info.as_ref()));
        probed += 1;
        if probed.is_multiple_of(PROBE_BATCH) {
            progress(&videos);
        }
    }
    snapshot.probed = probed;
    snapshot.videos = videos;
    snapshot.from_cache = false;
    snapshot.errors = std::mem::take(&mut errors);
    snapshot.cache_dirty = true;
    Ok(Some(snapshot))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn write(dir: &TempDir, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(&path, bytes).expect("write");
        path
    }

    #[test]
    fn walk_is_recursive_filtered_sorted_and_skips_hidden_and_trash() {
        let dir = TempDir::new("walk");
        write(&dir, "b.mp3", b"x");
        write(&dir, "A.flac", b"x");
        write(&dir, "notes.txt", b"x");
        write(&dir, ".hidden.mp3", b"x");
        write(&dir, "sub/c.ogg", b"x");
        write(&dir, ".Trash/old.mp3", b"x");
        write(&dir, "sub/.git/obj.mp3", b"x");

        let (files, errors) = walk_folders(
            &[dir.path().to_string_lossy().into_owned()],
            SUPPORTED_AUDIO_FORMATS,
            &CancellationToken::new(),
        );
        let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(names, vec!["A.flac", "b.mp3", "c.ogg"]);
        assert!(errors.is_empty());
    }

    #[test]
    fn a_symlink_loop_does_not_recurse_forever() {
        let dir = TempDir::new("loop");
        write(&dir, "a.mp3", b"x");
        let link = dir.join("self");
        std::os::unix::fs::symlink(dir.path(), &link).expect("symlink");

        let (files, _errors) = walk_folders(
            &[dir.path().to_string_lossy().into_owned()],
            SUPPORTED_AUDIO_FORMATS,
            &CancellationToken::new(),
        );
        assert_eq!(files.len(), 1, "the loop is visited once");
    }

    #[test]
    fn a_missing_folder_is_one_error_and_the_rest_still_walks() {
        let dir = TempDir::new("missing-folder");
        write(&dir, "a.mp3", b"x");
        let (files, errors) = walk_folders(
            &[
                "/definitely/not/here".to_string(),
                dir.path().to_string_lossy().into_owned(),
            ],
            SUPPORTED_AUDIO_FORMATS,
            &CancellationToken::new(),
        );
        assert_eq!(files.len(), 1);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("does not exist"));
    }

    #[test]
    fn a_cancelled_walk_stops_early() {
        let dir = TempDir::new("cancel");
        write(&dir, "a.mp3", b"x");
        let token = CancellationToken::cancelled();
        let (files, _errors) = walk_folders(
            &[dir.path().to_string_lossy().into_owned()],
            SUPPORTED_AUDIO_FORMATS,
            &token,
        );
        assert!(files.is_empty());
    }

    #[test]
    fn extensions_match_case_insensitively_and_need_a_dot() {
        assert!(extension_matches("Track.MP3", SUPPORTED_AUDIO_FORMATS));
        assert!(extension_matches("track.flac", SUPPORTED_AUDIO_FORMATS));
        assert!(!extension_matches("trackmp3", SUPPORTED_AUDIO_FORMATS));
        assert!(!extension_matches("track.mkv", SUPPORTED_AUDIO_FORMATS));
        assert!(extension_matches("clip.mkv", SUPPORTED_VIDEO_FORMATS));
    }

    #[test]
    fn cache_rows_convert_to_records_with_the_video_bitrate_on_the_right_field() {
        let raw = RawMediaRecordDto {
            path: "/v/clip.mp4".to_string(),
            title: "Clip".to_string(),
            media_type: screenbox_core::enums::MediaPlaybackType::Video,
            bitrate: 128_000,
            video_bitrate: 4_000_000,
            width: 1920,
            height: 1080,
            ..RawMediaRecordDto::default()
        };
        let record = video_record_from_raw(&raw);
        assert_eq!(record.bitrate, 4_000_000);
        assert_eq!(record.width, 1920);
        assert!(!row_is_music(&raw));
    }
}
