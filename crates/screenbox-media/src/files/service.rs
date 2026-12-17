//! The Linux [`FilesService`] implementation (`FilesService` upstream, 365 lines).
//!
//! The service is a thin, testable layer over three collaborators, each injectable:
//!
//! | Collaborator | Production | Tests |
//! |---|---|---|
//! | [`SystemShell`] — file manager, open with | [`DesktopShell`] | [`FakeShell`](crate::files::shell::FakeShell) |
//! | [`FilePicker`] — open/save/folder dialogs | [`RfdPicker`] | [`FakePicker`](crate::files::picker::FakePicker) |
//! | [`XdgDirs`] — data/config/cache/pictures | [`XdgDirs::resolve`] | an explicit value |
//!
//! Everything else is `std::fs`. No method panics: unreadable paths, a missing shell and a cancelled dialog all
//! become a classified [`FileServiceError`] or `None`.
//!
//! # Upstream method map
//!
//! | Upstream | Here |
//! |---|---|
//! | `GetNeighboringFilesQueryAsync` | [`FilesService::get_neighboring_files_query`] → [`DirectoryQuery`] |
//! | `GetNextFileAsync` / `GetPreviousFileAsync` | default trait methods over [`NeighboringFilesQuery`] |
//! | `GetSupportedItems` / `GetSupportedItemCountAsync` | [`FilesService::get_supported_items`] / `..._count` |
//! | `PickFileAsync` / `PickMultipleFilesAsync` | [`FilesService::pick_file`] / `..._multiple_files` |
//! | `PickSaveFileAsync` / `PickFolderAsync` | [`FilesService::pick_save_file`] / `pick_folder` |
//! | `OpenFileLocationAsync(string)` | [`FilesService::open_file_location`] |
//! | `OpenFileLocationAsync(StorageFile)` | [`FilesService::open_file_location_of`] |
//! | `OpenFolderAsync` | [`FilesService::open_folder`] |
//! | `AddToRecent` | [`FilesService::add_to_recent`] |
//! | `GetFrameCaptureFolderAsync` | [`FilesService::get_frame_capture_folder`] |
//! | `SetFrameCaptureFolder` | [`FilesService::set_frame_capture_folder`] |
//! | `SaveSnapshotAsync` | [`FilesService::save_snapshot`] |
//! | `TryGetFileFromPathAsync` / `TryGetFolderFromPathAsync` | [`FilesService::try_get_file_from_path`] / `..._folder` |
//! | `TryGetFileFromTokenAsync` / `TryGetFolderFromTokenAsync` | [`FilesService::try_get_file_from_token`] / `..._folder` |
//! | `ResolveFileAsync` | [`FilesService::resolve_file`] (default method) |
//!
//! # Tokens are paths
//!
//! `AddToRecent` and `SetFrameCaptureFolder` return the item's absolute path, and the `Try*FromToken` methods treat
//! a token as a path. A token that is not an absolute path — anything written by the Windows app — resolves to
//! `None`, so callers fall back to the source path. See the [contract docs](screenbox_core::services::files) for
//! the schema mapping P3-B2 keeps.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use screenbox_core::helpers::CancellationToken;
use screenbox_core::media_source::FileMediaSource;
use screenbox_core::media_source::path;
use screenbox_core::models::{MediaFile, MediaFolder, NeighboringFilesQuery, StorageItem};
use screenbox_core::services::{
    FileServiceError, FilesService, PickerLocationId, QueryOptions, SnapshotSource,
};
use screenbox_core::time::DateTimeOffset;

use crate::files::paths::XdgDirs;
use crate::files::picker::{
    FilePicker, PickerRequest, RfdPicker, SaveRequest, open_filters, start_directory,
};
use crate::files::query::DirectoryQuery;
use crate::files::shell::{DesktopShell, ShellError, SystemShell, file_uri};

/// The Linux filesystem service.
///
/// Construct with [`FsFilesService::new`] (production collaborators) or
/// [`FsFilesService::with_collaborators`] (tests,
/// custom roots). The service is `Send + Sync`; it holds no mutable state, so the same instance can serve the UI
/// thread and the blocking pool.
pub struct FsFilesService {
    dirs: XdgDirs,
    shell: Arc<dyn SystemShell>,
    picker: Arc<dyn FilePicker>,
}

impl std::fmt::Debug for FsFilesService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FsFilesService")
            .field("data", &self.dirs.data)
            .field("config", &self.dirs.config)
            .field("cache", &self.dirs.cache)
            .finish_non_exhaustive()
    }
}

impl FsFilesService {
    /// The production service over the resolved XDG directories and the desktop shell/picker.
    #[must_use]
    pub fn new(dirs: XdgDirs) -> Self {
        Self {
            shell: Arc::new(DesktopShell::new()),
            picker: Arc::new(RfdPicker::new()),
            dirs,
        }
    }

    /// A service with explicit collaborators.
    #[must_use]
    pub fn with_collaborators(
        dirs: XdgDirs,
        shell: Arc<dyn SystemShell>,
        picker: Arc<dyn FilePicker>,
    ) -> Self {
        Self { dirs, shell, picker }
    }

    /// The resolved XDG directories.
    #[must_use]
    pub fn dirs(&self) -> &XdgDirs {
        &self.dirs
    }

    /// The frame-capture directory a token names, without creating it.
    ///
    /// `Some` when the token is an absolute path that exists as a directory. This is the first branch of
    /// [`FilesService::get_frame_capture_folder`].
    fn frame_capture_from_token(&self, token: &str) -> Option<MediaFolder> {
        let path = token_path(token)?;
        path.is_dir()
            .then(|| MediaFolder::new(path.to_string_lossy().into_owned()))
    }

    /// `<Pictures>/Screenbox`, created if needed; `None` when the pictures directory is unusable.
    ///
    /// This is the upstream `StorageLibrary.GetLibraryAsync(Pictures).SaveFolder.CreateFolderAsync("Screenbox",
    /// OpenIfExists)` branch, including its `UnauthorizedAccessException` → fall through behaviour.
    fn pictures_capture_folder(&self) -> Option<MediaFolder> {
        let folder = self.dirs.frame_capture_folder();
        std::fs::create_dir_all(&folder).ok()?;
        folder
            .is_dir()
            .then(|| MediaFolder::new(folder.to_string_lossy().into_owned()))
    }

    /// `<data>/Captures`, created if needed; the last-resort frame-capture destination.
    fn app_captures_folder(&self) -> Result<MediaFolder, FileServiceError> {
        let folder = self.dirs.app_captures();
        std::fs::create_dir_all(&folder).map_err(|error| io_error(&folder, error))?;
        Ok(MediaFolder::new(folder.to_string_lossy().into_owned()))
    }

    /// The temporary scratch directory for one snapshot (`TemporaryFolder/snapshot_<ticks>`).
    fn create_snapshot_folder(&self) -> Result<PathBuf, FileServiceError> {
        let root = self.dirs.cache.join("snapshots");
        std::fs::create_dir_all(&root).map_err(|error| io_error(&root, error))?;
        // Upstream uses `FailIfExists`; a unique name per tick plus a retry loop gives the same guarantee without
        // depending on a clock that may not have ticked between two calls.
        let base = DateTimeOffset::now().ticks();
        for offset in 0..1000_i64 {
            let candidate = root.join(format!("snapshot_{}", base + offset));
            match std::fs::create_dir(&candidate) {
                Ok(()) => return Ok(candidate),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(io_error(&candidate, error)),
            }
        }
        Err(FileServiceError::Io(format!(
            "could not create a unique snapshot folder under {}",
            root.display()
        )))
    }

    /// Copies `source` into `destination_folder` as `base_name<ext>`, appending ` (n)` until the name is free
    /// (`NameCollisionOption.GenerateUniqueName`).
    fn copy_with_unique_name(
        source: &Path,
        destination_folder: &Path,
        base_name: &str,
        extension: &str,
    ) -> Result<PathBuf, FileServiceError> {
        for attempt in 0..10_000_u32 {
            let name = if attempt == 0 {
                format!("{base_name}{extension}")
            } else {
                format!("{base_name} ({attempt}){extension}")
            };
            let destination = destination_folder.join(name);
            if destination.exists() {
                continue;
            }
            match std::fs::copy(source, &destination) {
                Ok(_) => return Ok(destination),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(io_error(&destination, error)),
            }
        }
        Err(FileServiceError::Io(format!(
            "could not find a free snapshot name in {}",
            destination_folder.display()
        )))
    }
}

/// Interprets a token as an absolute path; `None` for empty, relative or non-path tokens.
fn token_path(token: &str) -> Option<PathBuf> {
    if token.is_empty() {
        return None;
    }
    let path = PathBuf::from(token);
    path.is_absolute().then_some(path)
}

fn io_error(path: &Path, error: std::io::Error) -> FileServiceError {
    match error.kind() {
        std::io::ErrorKind::NotFound => FileServiceError::NotFound(path.display().to_string()),
        std::io::ErrorKind::PermissionDenied => FileServiceError::NotFound(path.display().to_string()),
        _ => FileServiceError::Io(format!("{}: {error}", path.display())),
    }
}

fn shell_error(error: ShellError) -> FileServiceError {
    match error {
        ShellError::Unavailable(message) => FileServiceError::Unsupported(message),
        ShellError::Failed(message) => FileServiceError::Io(message),
    }
}

/// The directory that contains `path` (`Path.GetDirectoryName`), or `None` for a path without one.
fn parent_directory(path: &str) -> Option<&str> {
    let trimmed = path.trim_end_matches(['/', '\\']);
    let index = trimmed
        .as_bytes()
        .iter()
        .rposition(|&byte| byte == b'/' || byte == b'\\')?;
    // `/file` has the root as its parent; `file` has none.
    trimmed.get(..index.max(1))
}

/// Formats a timestamp as `yyyyMMdd_HHmmss`, the upstream snapshot name suffix.
fn snapshot_stamp(timestamp: DateTimeOffset) -> String {
    let (year, month, day, hour, minute, second, _) = timestamp.to_parts();
    format!("{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}")
}

impl FilesService for FsFilesService {
    fn get_neighboring_files_query(
        &self,
        file: &MediaFile,
        options: Option<&QueryOptions>,
    ) -> Option<Arc<dyn NeighboringFilesQuery>> {
        let folder = parent_directory(file.path())?;
        let default_options;
        let options = match options {
            Some(options) => options,
            None => {
                default_options = QueryOptions::supported_formats();
                &default_options
            }
        };
        let query = DirectoryQuery::build(Path::new(folder), options)?;
        Some(Arc::new(query))
    }

    fn get_supported_items(&self, folder: &MediaFolder) -> Result<Vec<StorageItem>, FileServiceError> {
        let options = QueryOptions::supported_formats();
        let query = DirectoryQuery::build(Path::new(folder.path()), &options)
            .ok_or_else(|| FileServiceError::NotFound(folder.path().to_string()))?;
        Ok(query.files().iter().cloned().map(StorageItem::File).collect())
    }

    fn pick_file(&self, formats: &[&str]) -> Result<Option<MediaFile>, FileServiceError> {
        let request = PickerRequest {
            filters: open_filters(formats),
            start_directory: start_directory(&self.dirs, PickerLocationId::ComputerFolder),
            title: None,
        };
        Ok(self
            .picker
            .pick_file(&request)?
            .map(|path| MediaFile::new(path.to_string_lossy().into_owned())))
    }

    fn pick_multiple_files(&self, formats: &[&str]) -> Result<Option<Vec<MediaFile>>, FileServiceError> {
        let request = PickerRequest {
            filters: open_filters(formats),
            start_directory: start_directory(&self.dirs, PickerLocationId::ComputerFolder),
            title: None,
        };
        Ok(self.picker.pick_files(&request)?.map(|paths| {
            paths
                .into_iter()
                .map(|path| MediaFile::new(path.to_string_lossy().into_owned()))
                .collect()
        }))
    }

    fn pick_save_file(
        &self,
        suggested_file_name: &str,
        file_types: &[(String, Vec<String>)],
        start_location: PickerLocationId,
    ) -> Result<Option<MediaFile>, FileServiceError> {
        let request = SaveRequest {
            suggested_file_name: suggested_file_name.to_string(),
            file_types: file_types
                .iter()
                .map(|(label, extensions)| {
                    (
                        label.clone(),
                        crate::files::picker::strip_dots(extensions.iter().map(String::as_str)),
                    )
                })
                .collect(),
            start_directory: start_directory(&self.dirs, start_location),
            title: None,
        };
        Ok(self
            .picker
            .save_file(&request)?
            .map(|path| MediaFile::new(path.to_string_lossy().into_owned())))
    }

    fn pick_folder(&self) -> Result<Option<MediaFolder>, FileServiceError> {
        let request = PickerRequest {
            filters: open_filters(&[]),
            start_directory: start_directory(&self.dirs, PickerLocationId::ComputerFolder),
            title: None,
        };
        Ok(self
            .picker
            .pick_folder(&request)?
            .map(|path| MediaFolder::new(path.to_string_lossy().into_owned())))
    }

    fn open_file_location(&self, path: &str) -> Result<(), FileServiceError> {
        // Upstream: no directory part means nothing to reveal, and the call is a silent no-op.
        let Some(folder) = parent_directory(path) else {
            return Ok(());
        };
        self.shell.show_folder(Path::new(folder)).map_err(shell_error)
    }

    fn open_file_location_of(&self, file: &MediaFile) -> Result<(), FileServiceError> {
        let Some(folder) = parent_directory(file.path()) else {
            return Ok(());
        };
        self.shell
            .show_items(Path::new(folder), &[PathBuf::from(file.path())])
            .map_err(shell_error)
    }

    fn open_folder(&self, folder: &MediaFolder) -> Result<(), FileServiceError> {
        self.shell
            .show_folder(Path::new(folder.path()))
            .map_err(shell_error)
    }

    fn open_with(&self, file: &MediaFile) -> Result<(), FileServiceError> {
        self.shell.open_with(Path::new(file.path())).map_err(shell_error)
    }

    fn add_to_recent(&self, item: &StorageItem) -> Option<String> {
        // Upstream stores `DateTimeOffset.Now.ToUnixTimeSeconds()` as metadata beside the token. Linux has no MRU
        // list to hold that metadata, and the recent *database* row (P3-B2) carries `last_played` instead, so the
        // token is only the path.
        let path = item.path();
        (!path.is_empty()).then(|| path.to_string())
    }

    fn get_frame_capture_folder(&self, token: &str) -> Result<MediaFolder, FileServiceError> {
        if let Some(folder) = self.frame_capture_from_token(token) {
            return Ok(folder);
        }
        if let Some(folder) = self.pictures_capture_folder() {
            return Ok(folder);
        }
        self.app_captures_folder()
    }

    fn set_frame_capture_folder(
        &self,
        folder: &MediaFolder,
        previous_token: Option<&str>,
    ) -> Result<String, FileServiceError> {
        // The previous token is a path too, and releasing it means "stop pointing there". Nothing is deleted: the
        // directory belongs to the user, and upstream's `FutureAccessList.Remove` only drops the permission entry.
        if let Some(previous) = previous_token.filter(|token| !token.is_empty()) {
            tracing::debug!(token = previous, "releasing previous frame-capture folder");
        }
        if folder.path().is_empty() {
            return Err(FileServiceError::NotFound("empty folder path".to_string()));
        }
        Ok(folder.path().to_string())
    }

    fn save_snapshot(
        &self,
        player: &dyn SnapshotSource,
        frame_capture_folder_token: &str,
        cancellation_token: &CancellationToken,
    ) -> Result<MediaFile, FileServiceError> {
        if cancellation_token.is_cancelled() {
            return Err(FileServiceError::Cancelled);
        }
        let temp_folder = self.create_snapshot_folder()?;
        let result = (|| {
            if !player.try_take_snapshot(&temp_folder.to_string_lossy()) {
                return Err(FileServiceError::Snapshot);
            }
            if cancellation_token.is_cancelled() {
                return Err(FileServiceError::Cancelled);
            }
            // Upstream takes the first produced file; the vmem path always writes exactly one.
            let produced = std::fs::read_dir(&temp_folder)
                .map_err(|error| io_error(&temp_folder, error))?
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .find(|path| path.is_file())
                .ok_or(FileServiceError::Snapshot)?;

            let destination = self.get_frame_capture_folder(frame_capture_folder_token)?;
            let extension = produced
                .extension()
                .map(|extension| format!(".{}", extension.to_string_lossy()))
                .unwrap_or_default();
            let base_name = format!("Screenbox_{}", snapshot_stamp(DateTimeOffset::now()));
            let saved = Self::copy_with_unique_name(
                &produced,
                Path::new(destination.path()),
                &base_name,
                &extension,
            )?;
            Ok(MediaFile::new(saved.to_string_lossy().into_owned()))
        })();
        // Always remove the scratch folder, like upstream's `finally { tempFolder.DeleteAsync(PermanentDelete) }`.
        if let Err(error) = std::fs::remove_dir_all(&temp_folder) {
            tracing::warn!(
                folder = %temp_folder.display(),
                error = %error,
                "could not remove the snapshot scratch folder"
            );
        }
        result
    }

    fn try_get_file_from_path(&self, path: &str) -> Option<MediaFile> {
        let candidate = Path::new(path);
        candidate.is_file().then(|| MediaFile::new(path.to_string()))
    }

    fn try_get_folder_from_path(&self, path: &str) -> Option<MediaFolder> {
        let candidate = Path::new(path);
        candidate.is_dir().then(|| MediaFolder::new(path.to_string()))
    }

    fn try_get_file_from_token(&self, token: Option<&str>) -> Option<MediaFile> {
        let path = token_path(token?)?;
        self.try_get_file_from_path(&path.to_string_lossy())
    }

    fn try_get_folder_from_token(&self, token: Option<&str>) -> Option<MediaFolder> {
        let path = token_path(token?)?;
        self.try_get_folder_from_path(&path.to_string_lossy())
    }

    fn resolve_file(&self, source: &FileMediaSource) -> Option<MediaFile> {
        if let Some(file) = self.try_get_file_from_token(source.token().as_deref()) {
            return Some(file);
        }
        if source.path().is_empty() {
            return None;
        }
        // Upstream also normalises a `file:` URI here, because a dragged or dropped item can arrive as one.
        if let Ok(local) = screenbox_core::media_source::local_path_for(source.path())
            && local != source.path()
        {
            return self.try_get_file_from_path(&local);
        }
        self.try_get_file_from_path(source.path())
    }
}

/// The URI of `path`, for shell integrations that take URIs (`FileManager1.ShowItems`).
#[must_use]
pub fn path_uri(path: &Path) -> String {
    file_uri(path)
}

/// True when `path` looks like a path this service can resolve (absolute, or a `file:` URI).
///
/// Used by the app when it turns a command-line argument into a `FileMediaSource`.
#[must_use]
pub fn is_resolvable_path(path: &str) -> bool {
    !path.is_empty() && (path::is_absolute_path(path) || path.starts_with("file:"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_directory_matches_get_directory_name() {
        assert_eq!(parent_directory("/tmp/music/a.mkv"), Some("/tmp/music"));
        assert_eq!(parent_directory("/a.mkv"), Some("/"));
        assert_eq!(parent_directory("/tmp/music/"), Some("/tmp"));
        assert_eq!(parent_directory("a.mkv"), None);
        assert_eq!(parent_directory(""), None);
        assert_eq!(parent_directory(r"C:\Music\a.mkv"), Some(r"C:\Music"));
        assert_eq!(parent_directory(r"C:\a.mkv"), Some("C:"));
    }

    #[test]
    fn snapshot_stamp_is_compact_and_sortable() {
        let timestamp = DateTimeOffset::from_unix_seconds(1_700_000_000).expect("timestamp");
        let (year, month, day, hour, minute, second, _) = timestamp.to_parts();
        let stamp = snapshot_stamp(timestamp);
        assert_eq!(
            stamp,
            format!("{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}")
        );
        assert_eq!(stamp.len(), 15);
        assert_eq!(stamp.as_bytes()[8], b'_');
    }

    #[test]
    fn token_paths_must_be_absolute() {
        assert_eq!(token_path("/tmp/a.mkv"), Some(PathBuf::from("/tmp/a.mkv")));
        assert_eq!(token_path(""), None);
        assert_eq!(token_path("a.mkv"), None);
        assert_eq!(token_path("{opaque-winrt-token}"), None);
    }

    #[test]
    fn resolvable_paths_include_file_uris() {
        assert!(is_resolvable_path("/tmp/a.mkv"));
        assert!(is_resolvable_path("file:///tmp/a.mkv"));
        assert!(is_resolvable_path(r"C:\Music\a.mkv"));
        assert!(!is_resolvable_path("a.mkv"));
        assert!(!is_resolvable_path(""));
    }
}
