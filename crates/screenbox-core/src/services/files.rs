//! The filesystem contract implemented by `screenbox-media` (P2-B2).
//!
//! Upstream's `IFilesService` (136 lines) is the app's only door to the shell: it lists folders, walks neighbouring
//! files, opens pickers, launches the file manager, hands out access tokens, and saves frame snapshots. The port
//! keeps the method surface and the semantics, and replaces the WinRT storage handles with the path-based
//! [`MediaFile`]/[`MediaFolder`]/[`StorageItem`] values from [`crate::models`].
//!
//! # Why the trait lives here
//!
//! `screenbox-core` owns every contract so the registry, coordinators and lifecycle depend only on traits; the
//! implementation lives in `screenbox-media` (see [`CORE_REGISTRATIONS`](crate::runtime::registry::CORE_REGISTRATIONS),
//! `IFilesService → FilesService → screenbox-media`). The core has no OS access and no async runtime, so the methods
//! are synchronous and return plain values; the implementation runs blocking I/O on the caller's thread, which is
//! the blocking pool in the app.
//!
//! # Token mapping (T2.2.3)
//!
//! Upstream stores opaque `StorageApplicationPermissions` tokens (`MostRecentlyUsedList`, `FutureAccessList`) in
//! `recent_entries.token`, `QueueOrigin.token` and the `General/FrameCaptureFolderToken` setting. Linux has no
//! capability broker: a process can read any file the user can. The port therefore stores the **resolved path** in
//! those existing fields, and resolution is always path-based:
//!
//! | Upstream | Port |
//! |---|---|
//! | `AddToRecent(item)` → opaque MRU token | [`FilesService::add_to_recent`] → the item's path |
//! | `TryGetFileFromTokenAsync(token)` | [`FilesService::try_get_file_from_token`] → `MediaFile` at that path |
//! | `FutureAccessList.Add(folder, "frame-capture")` | [`FilesService::set_frame_capture_folder`] → the folder path |
//! | `ResolveFileAsync(source)` | [`FilesService::resolve_file`] → token path, then source path |
//!
//! A token written by the Windows app is still an opaque string that names nothing on Linux; it resolves to `None`
//! and the caller falls back to the path, which is what makes a copied `screenbox.db` degrade instead of break.
//! `P3-B2` keeps the same columns: nothing about the schema changes, only the meaning of the string.
//!
//! # What is deliberately not here
//!
//! - **`OpenUrlCommand`/`Launcher.LaunchUriAsync`.** Launching a URI is not a filesystem operation; P8 owns the
//!   shell integration for URLs.
//! - **`IMediaPlayer`.** `SaveSnapshotAsync` takes a [`SnapshotSource`], a one-method trait `screenbox-vlc`
//!   implements in P4-B2. That keeps libvlc out of `screenbox-media` (workspace rule R4) while preserving the
//!   upstream call shape and its failure path.

use std::sync::Arc;

use crate::helpers::CancellationToken;
use crate::media_source::FileMediaSource;
use crate::models::{MediaFile, MediaFolder, NeighboringFilesQuery, StorageItem};
use crate::runtime::errors::{CRITICAL_ERROR, ResourceKey, UserMessage};

// ---------------------------------------------------------------------------
// Pickers
// ---------------------------------------------------------------------------

/// The suggested start location of a picker (`Windows.Storage.Pickers.PickerLocationId`).
///
/// Upstream passes `ComputerFolder` by default and `MusicLibrary` when exporting a playlist. Linux pickers are
/// asked for a directory instead of a shell location id, so the implementation maps these to the matching XDG
/// user directory and falls back to the home directory when it is unset.
///
/// The discriminants are the WinRT ones, but unlike the ported C# enums this value is never persisted: it is a
/// picker hint, so it carries no `serde`/settings surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(i32)]
pub enum PickerLocationId {
    /// The filesystem root / computer view (default).
    #[default]
    ComputerFolder = 0,
    /// The documents library.
    DocumentsLibrary = 1,
    /// The downloads folder.
    Downloads = 2,
    /// The home group (never used by the app; kept for the enum's shape).
    HomeGroup = 3,
    /// The music library.
    MusicLibrary = 4,
    /// The pictures library.
    PicturesLibrary = 5,
    /// The videos library.
    VideosLibrary = 6,
    /// The desktop.
    Desktop = 7,
}

impl PickerLocationId {
    /// Every variant, in WinRT declaration order.
    pub const ALL: &'static [Self] = &[
        Self::ComputerFolder,
        Self::DocumentsLibrary,
        Self::Downloads,
        Self::HomeGroup,
        Self::MusicLibrary,
        Self::PicturesLibrary,
        Self::VideosLibrary,
        Self::Desktop,
    ];

    /// The WinRT numeric value.
    #[must_use]
    pub const fn as_i32(self) -> i32 {
        self as i32
    }

    /// Decodes a WinRT numeric value; `None` for a value that is not a member.
    #[must_use]
    pub const fn from_i32(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::ComputerFolder),
            1 => Some(Self::DocumentsLibrary),
            2 => Some(Self::Downloads),
            3 => Some(Self::HomeGroup),
            4 => Some(Self::MusicLibrary),
            5 => Some(Self::PicturesLibrary),
            6 => Some(Self::VideosLibrary),
            7 => Some(Self::Desktop),
            _ => None,
        }
    }

    /// The XDG user directory environment variable for this location, when it has one.
    #[must_use]
    pub const fn xdg_user_dir_variable(self) -> Option<&'static str> {
        match self {
            Self::DocumentsLibrary => Some("XDG_DOCUMENTS_DIR"),
            Self::Downloads => Some("XDG_DOWNLOAD_DIR"),
            Self::MusicLibrary => Some("XDG_MUSIC_DIR"),
            Self::PicturesLibrary => Some("XDG_PICTURES_DIR"),
            Self::VideosLibrary => Some("XDG_VIDEOS_DIR"),
            Self::Desktop => Some("XDG_DESKTOP_DIR"),
            Self::ComputerFolder | Self::HomeGroup => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Queries
// ---------------------------------------------------------------------------

/// How a folder query filters its results (`QueryOptions`).
///
/// Upstream builds `new QueryOptions(CommonFileQuery.DefaultQuery, FilesHelpers.SupportedFormats)` and, for
/// subtitle discovery, sets `ApplicationSearchFilter = "System.FileName:~\"Iron*Man*2008*\""`. The AQS filter is
/// reduced to the one thing the app actually uses — a `*` glob over the file name — so the Linux implementation
/// needs no Windows Search index and the semantics stay testable.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct QueryOptions {
    /// Extensions the results must have, with or without a leading dot and in any case.
    ///
    /// An empty list means "every playable format" ([`SUPPORTED_FORMATS`](crate::helpers::files::SUPPORTED_FORMATS)),
    /// which is what upstream's constructor default supplies.
    pub file_types: Vec<String>,
    /// Optional `*` glob matched case-insensitively against the file name (`System.FileName:~"..."`).
    ///
    /// `None` matches everything.
    pub name_pattern: Option<String>,
}

impl QueryOptions {
    /// Query options over `file_types` (`new QueryOptions(CommonFileQuery.DefaultQuery, fileTypes)`).
    #[must_use]
    pub fn for_file_types<I, S>(file_types: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            file_types: file_types.into_iter().map(Into::into).collect(),
            name_pattern: None,
        }
    }

    /// The upstream default: every playable format.
    #[must_use]
    pub fn supported_formats() -> Self {
        Self::for_file_types(crate::helpers::files::SUPPORTED_FORMATS.iter().copied())
    }

    /// Adds a name glob (`ApplicationSearchFilter`).
    #[must_use]
    pub fn with_name_pattern(mut self, pattern: impl Into<String>) -> Self {
        self.name_pattern = Some(pattern.into());
        self
    }

    /// True when `name` passes the name glob (and therefore, if the query is otherwise usable).
    ///
    /// `*` matches any run of characters; every other character is literal. The comparison is ASCII
    /// case-insensitive, like `RegexOptions.IgnoreCase` on the patterns upstream builds.
    #[must_use]
    pub fn matches_name(&self, name: &str) -> bool {
        match &self.name_pattern {
            Some(pattern) => name_pattern_matches(pattern, name),
            None => true,
        }
    }

    /// True when `file` passes both the extension and the name filter.
    #[must_use]
    pub fn matches(&self, file: &MediaFile) -> bool {
        let extension_ok = if self.file_types.is_empty() {
            file.is_supported()
        } else {
            self.file_types
                .iter()
                .any(|candidate| extension_matches(candidate, file.file_type()))
        };
        extension_ok && self.matches_name(file.name())
    }
}

fn extension_matches(candidate: &str, file_type: &str) -> bool {
    if candidate.is_empty() {
        return false;
    }
    if candidate.starts_with('.') {
        candidate.eq_ignore_ascii_case(file_type)
    } else {
        candidate.len() == file_type.len().saturating_sub(1)
            && file_type
                .strip_prefix('.')
                .is_some_and(|rest| candidate.eq_ignore_ascii_case(rest))
    }
}

/// Matches `pattern` (`*` wildcard) against `name`, ASCII case-insensitively.
///
/// The match is iterative with a single backtrack point, so a hostile pattern cannot make it exponential.
#[must_use]
pub fn name_pattern_matches(pattern: &str, name: &str) -> bool {
    let pattern = pattern.as_bytes();
    let name = name.as_bytes();
    let mut p = 0;
    let mut n = 0;
    let mut star: Option<(usize, usize)> = None;

    while n < name.len() {
        match pattern.get(p) {
            Some(b'*') => {
                star = Some((p, n));
                p += 1;
            }
            Some(&byte) if byte.eq_ignore_ascii_case(&name[n]) => {
                p += 1;
                n += 1;
            }
            _ => match star {
                Some((star_p, star_n)) => {
                    p = star_p + 1;
                    n = star_n + 1;
                    star = Some((star_p, star_n + 1));
                }
                None => return false,
            },
        }
    }
    pattern
        .get(p..)
        .is_some_and(|rest| rest.iter().all(|&byte| byte == b'*'))
}

// ---------------------------------------------------------------------------
// Snapshot capture
// ---------------------------------------------------------------------------

/// The one capability `SaveSnapshotAsync` needs from the media player (`IMediaPlayer.TryTakeSnapshot`).
///
/// `screenbox-vlc` implements it in P4-B2 by delegating to `libvlc_video_take_snapshot`. Keeping it a separate
/// one-method trait means `screenbox-media` never depends on the playback backend.
pub trait SnapshotSource {
    /// Writes a snapshot of the current video frame into `destination_folder_path` (`TryTakeSnapshot`).
    ///
    /// Returns `false` when the player has no video output or the capture failed; the service turns that into
    /// [`FileServiceError::Snapshot`], matching upstream's `Exception("Media player failed to save snapshot")`.
    fn try_take_snapshot(&self, destination_folder_path: &str) -> bool;
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// A failure reported by a [`FilesService`] implementation.
///
/// Upstream lets `IOException`, `UnauthorizedAccessException` and `COMException` escape; the port classifies them so
/// callers can decide between notifying the user and degrading quietly, exactly as the call sites do today
/// (`FrameSaveFailed`, `FileOpenFailed`, ...). Nothing here is fatal to the process.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FileServiceError {
    /// The file or folder does not exist or is not accessible.
    #[error("file or folder not found: {0}")]
    NotFound(String),
    /// A filesystem operation failed.
    #[error("filesystem error: {0}")]
    Io(String),
    /// The operation needs a platform feature that is unavailable (no picker backend, no D-Bus, no shell).
    #[error("unsupported operation: {0}")]
    Unsupported(String),
    /// The media player produced no snapshot.
    #[error("media player failed to save snapshot")]
    Snapshot,
    /// Work was abandoned through its [`CancellationToken`].
    #[error("operation cancelled")]
    Cancelled,
}

impl UserMessage for FileServiceError {
    fn resource_key(&self) -> ResourceKey {
        CRITICAL_ERROR
    }

    fn detail(&self) -> Option<String> {
        match self {
            Self::Cancelled => None,
            other => Some(other.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// The service
// ---------------------------------------------------------------------------

/// The next supported file after `current` in `query` (`GetNextFileAsync`).
///
/// Free function so navigation logic that only has a [`NeighboringFilesQuery`] (such as
/// [`PlaybackControlService`](crate::playback_control::PlaybackControlService)) shares the exact scan rule.
#[must_use]
pub fn next_supported_file(current: &MediaFile, query: &dyn NeighboringFilesQuery) -> Option<MediaFile> {
    let start_index = query.index_of(current)? + 1;
    query
        .files_in_range(start_index, query.len())
        .into_iter()
        .find(MediaFile::is_supported)
}

/// The last supported file before `current` in `query` (`GetPreviousFileAsync`).
#[must_use]
pub fn previous_supported_file(current: &MediaFile, query: &dyn NeighboringFilesQuery) -> Option<MediaFile> {
    let start_index = query.index_of(current)?;
    query
        .files_in_range(0, start_index)
        .into_iter()
        .rev()
        .find(MediaFile::is_supported)
}

/// The application's filesystem service (`IFilesService`).
///
/// Implementations are shared across threads (`Send + Sync`) because folder listings, snapshot saves and playlist
/// imports run on the blocking pool. Every method is synchronous and must return a classified error instead of
/// panicking on unreadable paths.
///
/// Default methods implement the upstream logic that is pure once a [`NeighboringFilesQuery`] exists (next/previous
/// navigation, snapshot filename policy, path/token resolution), so the platform crate only supplies OS calls.
pub trait FilesService: Send + Sync + 'static {
    /// Creates a query over the folder that contains `file` (`GetNeighboringFilesQueryAsync`).
    ///
    /// Returns `None` when the parent folder cannot be opened or queried, which is upstream's `catch → null`.
    /// `options` defaults to [`QueryOptions::supported_formats`].
    fn get_neighboring_files_query(
        &self,
        file: &MediaFile,
        options: Option<&QueryOptions>,
    ) -> Option<Arc<dyn NeighboringFilesQuery>>;

    /// The next supported file after `current` in `query` (`GetNextFileAsync`).
    ///
    /// Upstream finds the current index, then scans forward and returns the first *supported* file: the query may
    /// include playlists and other formats, so the neighbour is not necessarily the immediately following result.
    fn get_next_file(&self, current: &MediaFile, query: &dyn NeighboringFilesQuery) -> Option<MediaFile> {
        next_supported_file(current, query)
    }

    /// The last supported file before `current` in `query` (`GetPreviousFileAsync`).
    fn get_previous_file(&self, current: &MediaFile, query: &dyn NeighboringFilesQuery) -> Option<MediaFile> {
        previous_supported_file(current, query)
    }

    /// Lists the supported files in `folder` (`GetSupportedItems`).
    ///
    /// Upstream returns a paged `StorageItemQueryResult`; a Linux directory listing is a single `readdir`, so the
    /// filtered result is returned at once. The order is the directory enumeration order, as upstream's
    /// `CommonFileQuery.DefaultQuery` is unspecified but stable per call.
    fn get_supported_items(&self, folder: &MediaFolder) -> Result<Vec<StorageItem>, FileServiceError>;

    /// Counts the supported files in `folder` (`GetSupportedItemCountAsync`).
    fn get_supported_item_count(&self, folder: &MediaFolder) -> Result<usize, FileServiceError> {
        Ok(self
            .get_supported_items(folder)?
            .into_iter()
            .filter(StorageItem::is_file)
            .count())
    }

    /// Asks the user for one file (`PickFileAsync`).
    ///
    /// An empty `formats` means "any playable file", matching upstream's `GetFilePickerForFormats`.
    /// `Ok(None)` is a cancelled dialog.
    fn pick_file(&self, formats: &[&str]) -> Result<Option<MediaFile>, FileServiceError>;

    /// Asks the user for one or more files (`PickMultipleFilesAsync`); `Ok(None)` is a cancelled dialog.
    fn pick_multiple_files(&self, formats: &[&str]) -> Result<Option<Vec<MediaFile>>, FileServiceError>;

    /// Asks the user where to save a file (`PickSaveFileAsync`).
    ///
    /// `file_types` maps a display label to its extensions (`FileTypeChoices`), in insertion order.
    fn pick_save_file(
        &self,
        suggested_file_name: &str,
        file_types: &[(String, Vec<String>)],
        start_location: PickerLocationId,
    ) -> Result<Option<MediaFile>, FileServiceError>;

    /// Asks the user for a folder (`PickFolderAsync`); `Ok(None)` is a cancelled dialog.
    fn pick_folder(&self) -> Result<Option<MediaFolder>, FileServiceError>;

    /// Reveals `path` in the file manager (`OpenFileLocationAsync(string)`).
    ///
    /// Upstream launches the *parent directory* and does nothing when the path has no directory part. Returns
    /// [`FileServiceError::Unsupported`] when no file manager could be launched.
    fn open_file_location(&self, path: &str) -> Result<(), FileServiceError>;

    /// Reveals `file` in the file manager, selecting it when the shell supports it (`OpenFileLocationAsync(StorageFile)`).
    ///
    /// The default implementation falls back to opening the parent directory, like upstream's `folder == null` branch.
    fn open_file_location_of(&self, file: &MediaFile) -> Result<(), FileServiceError> {
        self.open_file_location(file.path())
    }

    /// Opens `folder` in the file manager (`OpenFolderAsync`).
    fn open_folder(&self, folder: &MediaFolder) -> Result<(), FileServiceError>;

    /// Opens `file` with the system's "open with" chooser (`LauncherOptions.DisplayApplicationPicker`).
    fn open_with(&self, file: &MediaFile) -> Result<(), FileServiceError>;

    /// Records `item` as recently used and returns its access token (`AddToRecent`).
    ///
    /// On Linux the token is the item's path (see the module docs); `None` mirrors upstream's failure branch when the
    /// item is unusable (empty path).
    fn add_to_recent(&self, item: &StorageItem) -> Option<String>;

    /// The frame-capture destination for `token` (`GetFrameCaptureFolderAsync`).
    ///
    /// Upstream resolves the token, falls back to `<Pictures>/Screenbox`, and finally to the app captures folder.
    /// The port does the same with paths; a missing or unusable token simply falls back.
    fn get_frame_capture_folder(&self, token: &str) -> Result<MediaFolder, FileServiceError>;

    /// Persists `folder` as the frame-capture destination and returns its new token (`SetFrameCaptureFolder`).
    ///
    /// `previous_token` is released first so a stale path does not accumulate, matching the upstream
    /// `FutureAccessList.Remove` branch.
    fn set_frame_capture_folder(
        &self,
        folder: &MediaFolder,
        previous_token: Option<&str>,
    ) -> Result<String, FileServiceError>;

    /// Captures the current video frame into the frame-capture folder (`SaveSnapshotAsync`).
    ///
    /// Upstream: a unique temporary folder, `player.try_take_snapshot`, copy the first produced file into the
    /// destination as `Screenbox_yyyyMMdd_HHmmss<ext>` with a unique name, and delete the temporary folder even on
    /// failure. The implementation owns the temporary directory (the app cache directory) and the copy.
    fn save_snapshot(
        &self,
        player: &dyn SnapshotSource,
        frame_capture_folder_token: &str,
        cancellation_token: &CancellationToken,
    ) -> Result<MediaFile, FileServiceError>;

    /// The file at `path`, or `None` when it does not exist (`TryGetFileFromPathAsync`).
    fn try_get_file_from_path(&self, path: &str) -> Option<MediaFile>;

    /// The folder at `path`, or `None` when it does not exist (`TryGetFolderFromPathAsync`).
    fn try_get_folder_from_path(&self, path: &str) -> Option<MediaFolder>;

    /// The file named by an access token (`TryGetFileFromTokenAsync`).
    ///
    /// An empty token resolves to `None`; on Linux a non-path token (one written by the Windows app) also resolves to
    /// `None` rather than to a bogus relative path.
    fn try_get_file_from_token(&self, token: Option<&str>) -> Option<MediaFile>;

    /// The folder named by an access token (`TryGetFolderFromTokenAsync`).
    fn try_get_folder_from_token(&self, token: Option<&str>) -> Option<MediaFolder>;

    /// Resolves `source` to a file (`ResolveFileAsync`).
    ///
    /// Upstream order: cached `StorageFile` → token → path. The port has no handle cache (paths are the handle), so
    /// it is token → path, and the result is not stored on the source. Callers that need the resolved path use the
    /// returned value; `FileMediaSource::path` remains authoritative for playback.
    fn resolve_file(&self, source: &FileMediaSource) -> Option<MediaFile> {
        if let Some(file) = self.try_get_file_from_token(source.token().as_deref()) {
            return Some(file);
        }
        if source.path().is_empty() {
            return None;
        }
        self.try_get_file_from_path(source.path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helpers::files::SUPPORTED_FORMATS;

    #[test]
    fn name_pattern_matches_star_globs_case_insensitively() {
        assert!(name_pattern_matches("*", "anything.mkv"));
        assert!(name_pattern_matches("", ""));
        assert!(!name_pattern_matches("", "a"));
        assert!(name_pattern_matches("Iron*Man*2008*", "Iron.Man.2008.1080p.srt"));
        assert!(name_pattern_matches("iron*man*", "IRON MAN.srt"));
        assert!(!name_pattern_matches("Iron*Man*2008*", "Iron.Man.2007.srt"));
        assert!(name_pattern_matches("*.srt", "Movie.SRT"));
        assert!(!name_pattern_matches("*.srt", "Movie.ass"));
        // A literal `.` in the pattern is not a regex wildcard.
        assert!(!name_pattern_matches("a.c", "abc"));
        assert!(name_pattern_matches("a.c", "a.c"));
        // A trailing star can match nothing, and consecutive stars collapse.
        assert!(name_pattern_matches("abc**", "abc"));
        assert!(name_pattern_matches("**abc", "abc"));
    }

    #[test]
    fn query_options_default_to_every_supported_format() {
        let options = QueryOptions::supported_formats();
        assert_eq!(options.file_types.len(), SUPPORTED_FORMATS.len());
        assert!(options.matches(&MediaFile::new("/tmp/a.mkv")));
        assert!(options.matches(&MediaFile::new("/tmp/a.m3u")));
        assert!(!options.matches(&MediaFile::new("/tmp/a.srt")));
        assert!(!options.matches(&MediaFile::new("/tmp/a.txt")));
    }

    #[test]
    fn query_options_accept_extensions_with_or_without_dots() {
        let options = QueryOptions::for_file_types([".SRT", "ass", "", ".vtt"]);
        assert!(options.matches(&MediaFile::new("/tmp/a.srt")));
        assert!(options.matches(&MediaFile::new("/tmp/a.ass")));
        assert!(options.matches(&MediaFile::new("/tmp/a.vtt")));
        assert!(!options.matches(&MediaFile::new("/tmp/a.idx")));
        assert!(!options.matches(&MediaFile::new("/tmp/a")));
    }

    #[test]
    fn query_options_combine_extension_and_name_filters() {
        let options = QueryOptions::for_file_types([".srt"]).with_name_pattern("Iron*Man*");
        assert!(options.matches(&MediaFile::new("/tmp/Iron Man.srt")));
        assert!(!options.matches(&MediaFile::new("/tmp/Iron Man.ass")));
        assert!(!options.matches(&MediaFile::new("/tmp/Other.srt")));
    }

    #[test]
    fn picker_locations_map_to_xdg_variables() {
        assert_eq!(
            PickerLocationId::MusicLibrary.xdg_user_dir_variable(),
            Some("XDG_MUSIC_DIR")
        );
        assert_eq!(
            PickerLocationId::PicturesLibrary.xdg_user_dir_variable(),
            Some("XDG_PICTURES_DIR")
        );
        assert_eq!(PickerLocationId::ComputerFolder.xdg_user_dir_variable(), None);
        assert_eq!(
            PickerLocationId::from_i32(4),
            Some(PickerLocationId::MusicLibrary)
        );
        assert_eq!(PickerLocationId::from_i32(99), None);
    }
}
