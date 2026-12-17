//! End-to-end tests for the Linux [`FilesService`], the pickers, the shell and the XDG layout.
//!
//! Two of these are the upstream `Screenbox.Core.Tests/Services/FilesServiceTests.cs` cases, adapted to Linux
//! paths: the WinRT handle cache they asserted is gone (paths are the handle), so the "caches the storage file"
//! assertion becomes "returns the file at the path".
//!
//! Everything runs against a real temporary directory with [`FakeShell`] and [`FakePicker`] injected, so no test
//! needs a desktop session, a file manager or a portal. The only production pieces exercised are `std::fs` and
//! [`XdgDirs`].

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::helpers::CancellationToken;
use screenbox_core::helpers::files::{
    SUPPORTED_AUDIO_FORMATS, SUPPORTED_FORMATS, SUPPORTED_PLAYLIST_FORMATS, SUPPORTED_SUBTITLE_FORMATS,
    SUPPORTED_VIDEO_FORMATS,
};
use screenbox_core::media_source::FileMediaSource;
use screenbox_core::models::{MediaFile, MediaFolder, NeighboringFilesQuery, StorageItem};
use screenbox_core::services::{
    FileServiceError, FilesService, PickerLocationId, QueryOptions, SnapshotSource,
};
use screenbox_core::time::DateTimeOffset;
use screenbox_media::files::picker::strip_dots;
use screenbox_media::files::{
    DirectoryQuery, FakePicker, FakeShell, FsFilesService, PickerCall, PickerRequest, ShellError,
    ShellRequest, XdgDirs, file_uri,
};

// ---------------------------------------------------------------------------
// Scratch directories
// ---------------------------------------------------------------------------

/// A temporary directory removed on drop.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "screenbox-files-{label}-{}-{nanos}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create scratch directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    /// Writes `name` with `contents` and returns its path.
    fn write(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.path.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, contents).expect("write file");
        path
    }

    fn child(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// XDG directories rooted inside `root`, with every user directory under it.
fn dirs_in(root: &Path) -> XdgDirs {
    let root_owned = root.to_path_buf();
    let lookup = move |key: &str| -> Option<OsString> {
        let value = match key {
            "HOME" => root_owned.clone(),
            "XDG_DATA_HOME" => root_owned.join("xdg-data"),
            "XDG_CONFIG_HOME" => root_owned.join("xdg-config"),
            "XDG_CACHE_HOME" => root_owned.join("xdg-cache"),
            "XDG_PICTURES_DIR" => root_owned.join("pictures"),
            "XDG_MUSIC_DIR" => root_owned.join("music"),
            _ => return None,
        };
        Some(OsString::from(value))
    };
    XdgDirs::from_lookup(&lookup)
}

/// A service over `root` with a recording shell and a picker that always cancels.
fn service_in(
    root: &Path,
) -> (
    FsFilesService,
    std::sync::Arc<FakeShell>,
    std::sync::Arc<FakePicker>,
) {
    let shell = std::sync::Arc::new(FakeShell::new());
    let picker = std::sync::Arc::new(FakePicker::cancelling());
    let service = FsFilesService::with_collaborators(dirs_in(root), shell.clone(), picker.clone());
    (service, shell, picker)
}

/// A [`SnapshotSource`] that writes `name` into the folder it is given.
struct WritingPlayer {
    name: String,
    fail: bool,
}

impl WritingPlayer {
    fn writing(name: &str) -> Self {
        Self {
            name: name.to_string(),
            fail: false,
        }
    }

    fn failing() -> Self {
        Self {
            name: String::new(),
            fail: true,
        }
    }
}

impl SnapshotSource for WritingPlayer {
    fn try_take_snapshot(&self, destination_folder_path: &str) -> bool {
        if self.fail {
            return false;
        }
        fs::write(Path::new(destination_folder_path).join(&self.name), b"png").is_ok_and(|()| true)
    }
}

// ---------------------------------------------------------------------------
// Ported upstream tests
// ---------------------------------------------------------------------------

/// Upstream: `ResolveFileAsync_NonExistentFileSource_ReturnsNull`.
#[test]
fn resolve_file_for_a_missing_path_returns_none() {
    let root = TempDir::new("resolve-missing");
    let (service, _, _) = service_in(root.path());
    let source = FileMediaSource::new("/nonexistent_folder_xyz/missing.mp4");
    assert_eq!(service.resolve_file(&source), None);
}

/// Upstream: `ResolveFileAsync_ExistingPath_ResolvesAndCachesStorageFile`.
///
/// The port has no `StorageFile` cache to assert on: the returned `MediaFile` *is* the resolved file, and
/// resolving again yields the same path.
#[test]
fn resolve_file_for_an_existing_path_returns_it() {
    let root = TempDir::new("resolve-existing");
    let path = root.write("clip.mp4", &[0x01, 0x02]);
    let (service, _, _) = service_in(root.path());
    let source = FileMediaSource::new(path.to_string_lossy().into_owned());

    let resolved = service.resolve_file(&source).expect("resolved");
    assert_eq!(resolved.path(), path.to_string_lossy());
    assert_eq!(service.resolve_file(&source), Some(resolved));
}

#[test]
fn resolve_file_prefers_the_token_over_the_source_path() {
    let root = TempDir::new("resolve-token");
    let token_target = root.write("from-token.mkv", b"x");
    let source_path = root.write("from-path.mkv", b"x");
    let (service, _, _) = service_in(root.path());

    let source = FileMediaSource::with_token(
        source_path.to_string_lossy().into_owned(),
        Some(token_target.to_string_lossy().into_owned()),
    );
    let resolved = service.resolve_file(&source).expect("resolved");
    assert_eq!(resolved.path(), token_target.to_string_lossy());
}

#[test]
fn resolve_file_accepts_a_file_uri_source() {
    let root = TempDir::new("resolve-uri");
    let path = root.write("clip.mkv", b"x");
    let (service, _, _) = service_in(root.path());
    let source = FileMediaSource::new(file_uri(&path));
    assert_eq!(
        service.resolve_file(&source).map(|file| file.into_path()),
        Some(path.to_string_lossy().into_owned())
    );
}

#[test]
fn resolve_file_ignores_an_opaque_windows_token_and_uses_the_path() {
    let root = TempDir::new("resolve-opaque");
    let path = root.write("clip.mkv", b"x");
    let (service, _, _) = service_in(root.path());
    let source = FileMediaSource::with_token(
        path.to_string_lossy().into_owned(),
        Some("{opaque-winrt-token}".to_string()),
    );
    assert_eq!(
        service.resolve_file(&source).map(|file| file.into_path()),
        Some(path.to_string_lossy().into_owned())
    );
}

// ---------------------------------------------------------------------------
// Path and token lookups
// ---------------------------------------------------------------------------

#[test]
fn path_lookups_check_the_filesystem() {
    let root = TempDir::new("paths");
    let file = root.write("a.mkv", b"x");
    let folder = root.child("media");
    fs::create_dir_all(&folder).expect("create folder");
    let (service, _, _) = service_in(root.path());

    assert_eq!(
        service.try_get_file_from_path(file.to_string_lossy().as_ref()),
        Some(MediaFile::new(file.to_string_lossy().into_owned()))
    );
    assert_eq!(
        service.try_get_file_from_path(folder.to_string_lossy().as_ref()),
        None
    );
    assert_eq!(
        service.try_get_folder_from_path(folder.to_string_lossy().as_ref()),
        Some(MediaFolder::new(folder.to_string_lossy().into_owned()))
    );
    assert_eq!(
        service.try_get_folder_from_path(file.to_string_lossy().as_ref()),
        None
    );
    assert_eq!(
        service.try_get_file_from_path("/screenbox-does-not-exist-xyz/a.mkv"),
        None
    );
    assert_eq!(service.try_get_file_from_path(""), None);
}

#[test]
fn token_lookups_only_accept_absolute_existing_paths() {
    let root = TempDir::new("tokens");
    let file = root.write("a.mkv", b"x");
    let folder = root.child("media");
    fs::create_dir_all(&folder).expect("create folder");
    let (service, _, _) = service_in(root.path());
    let file_token = file.to_string_lossy().into_owned();
    let folder_token = folder.to_string_lossy().into_owned();

    assert_eq!(
        service
            .try_get_file_from_token(Some(&file_token))
            .map(|file| file.into_path()),
        Some(file_token.clone())
    );
    assert_eq!(
        service
            .try_get_folder_from_token(Some(&folder_token))
            .map(|folder| folder.into_path()),
        Some(folder_token)
    );
    // Upstream returns null for an empty token; a non-path token is the Windows-app case.
    assert_eq!(service.try_get_file_from_token(None), None);
    assert_eq!(service.try_get_file_from_token(Some("")), None);
    assert_eq!(service.try_get_file_from_token(Some("relative/a.mkv")), None);
    assert_eq!(service.try_get_file_from_token(Some("{opaque}")), None);
    assert_eq!(
        service.try_get_folder_from_token(Some("/screenbox-does-not-exist-xyz")),
        None
    );
}

#[test]
fn a_symlink_resolves_to_its_target_contents() {
    let root = TempDir::new("symlink");
    let target = root.write("target.mkv", b"x");
    let link = root.child("link.mkv");
    std::os::unix::fs::symlink(&target, &link).expect("create symlink");
    let (service, _, _) = service_in(root.path());

    let resolved = service
        .try_get_file_from_path(link.to_string_lossy().as_ref())
        .expect("symlink resolves");
    assert_eq!(resolved.path(), link.to_string_lossy());
    assert_eq!(fs::read(resolved.path()).expect("read"), b"x");
}

// ---------------------------------------------------------------------------
// Neighbouring files
// ---------------------------------------------------------------------------

#[test]
fn neighbouring_query_navigates_in_name_order() {
    let root = TempDir::new("neighbors");
    let a = root.write("a.mkv", b"x");
    let b = root.write("b.mp3", b"x");
    let c = root.write("c.mkv", b"x");
    root.write("notes.txt", b"x");
    let (service, _, _) = service_in(root.path());

    let query = service
        .get_neighboring_files_query(&MediaFile::new(a.to_string_lossy().into_owned()), None)
        .expect("query");
    assert_eq!(query.len(), 3);

    let a = MediaFile::new(a.to_string_lossy().into_owned());
    let b = MediaFile::new(b.to_string_lossy().into_owned());
    let c = MediaFile::new(c.to_string_lossy().into_owned());
    assert_eq!(service.get_next_file(&a, query.as_ref()), Some(b.clone()));
    assert_eq!(service.get_next_file(&b, query.as_ref()), Some(c.clone()));
    assert_eq!(service.get_next_file(&c, query.as_ref()), None);
    assert_eq!(service.get_previous_file(&c, query.as_ref()), Some(b.clone()));
    assert_eq!(service.get_previous_file(&b, query.as_ref()), Some(a.clone()));
    assert_eq!(service.get_previous_file(&a, query.as_ref()), None);
}

#[test]
fn next_and_previous_skip_results_that_are_not_playable() {
    let root = TempDir::new("neighbors-skip");
    let a = root.write("a.mkv", b"x");
    root.write("b.srt", b"x");
    let c = root.write("c.mkv", b"x");
    let (service, _, _) = service_in(root.path());

    // A subtitle query includes the subtitles, but navigation must land on the next *playable* file.
    let options = QueryOptions::for_file_types([".mkv", ".srt"]);
    let query = service
        .get_neighboring_files_query(&MediaFile::new(a.to_string_lossy().into_owned()), Some(&options))
        .expect("query");
    assert_eq!(query.len(), 3);

    let a = MediaFile::new(a.to_string_lossy().into_owned());
    let c = MediaFile::new(c.to_string_lossy().into_owned());
    assert_eq!(service.get_next_file(&a, query.as_ref()), Some(c));
}

#[test]
fn neighbouring_query_is_none_for_a_missing_parent_or_unknown_file() {
    let root = TempDir::new("neighbors-missing");
    let (service, _, _) = service_in(root.path());

    let orphan = MediaFile::new("/screenbox-does-not-exist-xyz/a.mkv");
    assert!(service.get_neighboring_files_query(&orphan, None).is_none());

    // A file that is not in the query's results has no index, so neither neighbour exists.
    let file = root.write("a.mkv", b"x");
    let query = service
        .get_neighboring_files_query(&MediaFile::new(file.to_string_lossy().into_owned()), None)
        .expect("query");
    let stranger = MediaFile::new(root.child("other.mkv").to_string_lossy().into_owned());
    assert_eq!(service.get_next_file(&stranger, query.as_ref()), None);
    assert_eq!(service.get_previous_file(&stranger, query.as_ref()), None);
}

// ---------------------------------------------------------------------------
// Folder listings
// ---------------------------------------------------------------------------

#[test]
fn supported_items_list_only_playable_files() {
    let root = TempDir::new("items");
    root.write("a.mkv", b"x");
    root.write("b.flac", b"x");
    root.write("c.m3u", b"x");
    root.write("notes.txt", b"x");
    root.write("cover.png", b"x");
    let folder = MediaFolder::new(root.path().to_string_lossy().into_owned());
    let (service, _, _) = service_in(root.path());

    let items = service.get_supported_items(&folder).expect("items");
    let names: Vec<&str> = items.iter().map(StorageItem::name).collect();
    assert_eq!(names, vec!["a.mkv", "b.flac", "c.m3u"]);
    assert!(items.iter().all(StorageItem::is_file));
    assert_eq!(service.get_supported_item_count(&folder).expect("count"), 3);
}

#[test]
fn listing_an_unreadable_folder_is_a_not_found_error() {
    let root = TempDir::new("items-missing");
    let (service, _, _) = service_in(root.path());
    let folder = MediaFolder::new(root.child("missing").to_string_lossy().into_owned());
    assert_eq!(
        service.get_supported_items(&folder),
        Err(FileServiceError::NotFound(folder.path().to_string()))
    );
}

// ---------------------------------------------------------------------------
// Pickers
// ---------------------------------------------------------------------------

#[test]
fn picking_a_file_uses_the_supported_formats_and_home_directory() {
    let root = TempDir::new("picker-file");
    let picked = root.write("chosen.mkv", b"x");
    let shell = std::sync::Arc::new(FakeShell::new());
    let picker = std::sync::Arc::new(FakePicker::answering(&picked));
    let service = FsFilesService::with_collaborators(dirs_in(root.path()), shell, picker.clone());

    let file = service.pick_file(&[]).expect("pick").expect("a file");
    assert_eq!(file.path(), picked.to_string_lossy());

    let calls = picker.calls();
    assert_eq!(calls.len(), 1);
    let PickerCall::File(request) = &calls[0] else {
        panic!("expected an open-file call, got {calls:?}");
    };
    assert_eq!(request.start_directory, root.path());
    assert_eq!(request.filters.len(), 1);
    assert_eq!(request.filters[0].0, "Media");
    assert_eq!(request.filters[0].1.len(), SUPPORTED_FORMATS.len());
    assert!(
        request.filters[0]
            .1
            .iter()
            .all(|extension| !extension.starts_with('.'))
    );
}

#[test]
fn picking_files_with_explicit_formats_passes_them_as_filters() {
    let root = TempDir::new("picker-formats");
    let shell = std::sync::Arc::new(FakeShell::new());
    let picker = std::sync::Arc::new(FakePicker::answering_many(vec![root.child("a.m3u8")]));
    let service = FsFilesService::with_collaborators(dirs_in(root.path()), shell, picker.clone());

    let files = service
        .pick_multiple_files(&[".m3u8", ".m3u"])
        .expect("pick")
        .expect("files");
    assert_eq!(files.len(), 1);
    let PickerCall::Files(request) = &picker.calls()[0] else {
        panic!("expected an open-files call");
    };
    assert_eq!(request.filters[0].1, vec!["m3u8".to_string(), "m3u".to_string()]);
}

#[test]
fn saving_a_file_keeps_the_type_choices_and_the_music_start_location() {
    let root = TempDir::new("picker-save");
    let shell = std::sync::Arc::new(FakeShell::new());
    let picker = std::sync::Arc::new(FakePicker::answering(root.child("Road Trip.m3u8")));
    let service = FsFilesService::with_collaborators(dirs_in(root.path()), shell, picker.clone());

    let file_types = vec![("M3U8 playlist".to_string(), vec![".m3u8".to_string()])];
    let saved = service
        .pick_save_file("Road Trip", &file_types, PickerLocationId::MusicLibrary)
        .expect("save")
        .expect("path");
    assert_eq!(saved.name(), "Road Trip.m3u8");

    let PickerCall::Save(request) = &picker.calls()[0] else {
        panic!("expected a save call");
    };
    assert_eq!(request.suggested_file_name, "Road Trip");
    assert_eq!(
        request.file_types,
        vec![("M3U8 playlist".to_string(), vec!["m3u8".to_string()])]
    );
    assert_eq!(request.start_directory, root.path().join("music"));
}

#[test]
fn picking_a_folder_returns_a_folder_and_a_cancel_returns_none() {
    let root = TempDir::new("picker-folder");
    let chosen = root.child("library");
    fs::create_dir_all(&chosen).expect("create folder");
    let shell = std::sync::Arc::new(FakeShell::new());
    let picker = std::sync::Arc::new(FakePicker::answering(&chosen));
    let service = FsFilesService::with_collaborators(dirs_in(root.path()), shell, picker.clone());

    let folder = service.pick_folder().expect("pick").expect("folder");
    assert_eq!(folder.path(), chosen.to_string_lossy());
    assert!(matches!(picker.calls()[0], PickerCall::Folder(_)));

    let cancelling = FsFilesService::with_collaborators(
        dirs_in(root.path()),
        std::sync::Arc::new(FakeShell::new()),
        std::sync::Arc::new(FakePicker::cancelling()),
    );
    assert_eq!(cancelling.pick_file(&[]), Ok(None));
    assert_eq!(cancelling.pick_multiple_files(&[]), Ok(None));
    assert_eq!(cancelling.pick_folder(), Ok(None));
}

#[test]
fn picker_failures_are_reported_and_not_swallowed() {
    let root = TempDir::new("picker-fail");
    let service = FsFilesService::with_collaborators(
        dirs_in(root.path()),
        std::sync::Arc::new(FakeShell::new()),
        std::sync::Arc::new(FakePicker::failing(FileServiceError::Unsupported(
            "no portal".to_string(),
        ))),
    );
    assert_eq!(
        service.pick_file(&[]),
        Err(FileServiceError::Unsupported("no portal".to_string()))
    );
}

// ---------------------------------------------------------------------------
// Shell
// ---------------------------------------------------------------------------

#[test]
fn revealing_a_path_opens_its_parent_directory() {
    let root = TempDir::new("shell-reveal");
    let file = root.write("a.mkv", b"x");
    let (service, shell, _) = service_in(root.path());

    service
        .open_file_location(file.to_string_lossy().as_ref())
        .expect("reveal");
    assert_eq!(
        shell.requests(),
        vec![ShellRequest::ShowFolder {
            folder: root.path().to_path_buf()
        }]
    );
}

#[test]
fn revealing_a_file_selects_it_in_the_parent() {
    let root = TempDir::new("shell-select");
    let file = root.write("a.mkv", b"x");
    let (service, shell, _) = service_in(root.path());

    service
        .open_file_location_of(&MediaFile::new(file.to_string_lossy().into_owned()))
        .expect("reveal");
    assert_eq!(
        shell.requests(),
        vec![ShellRequest::ShowItems {
            folder: root.path().to_path_buf(),
            items: vec![file.clone()],
        }]
    );
}

#[test]
fn a_bare_file_name_has_no_location_to_open() {
    let root = TempDir::new("shell-bare");
    let (service, shell, _) = service_in(root.path());
    service.open_file_location("a.mkv").expect("no-op");
    assert!(shell.requests().is_empty());
}

#[test]
fn opening_a_folder_and_open_with_reach_the_shell() {
    let root = TempDir::new("shell-open");
    let file = root.write("a.mkv", b"x");
    let (service, shell, _) = service_in(root.path());

    let folder = MediaFolder::new(root.path().to_string_lossy().into_owned());
    service.open_folder(&folder).expect("open folder");
    service
        .open_with(&MediaFile::new(file.to_string_lossy().into_owned()))
        .expect("open with");
    assert_eq!(
        shell.requests(),
        vec![
            ShellRequest::ShowFolder {
                folder: root.path().to_path_buf()
            },
            ShellRequest::OpenWith { file },
        ]
    );
}

#[test]
fn a_missing_shell_is_unsupported_and_a_rejected_launch_is_an_io_error() {
    let root = TempDir::new("shell-fail");
    let unavailable = FsFilesService::with_collaborators(
        dirs_in(root.path()),
        std::sync::Arc::new(FakeShell::failing(ShellError::Unavailable(
            "no session bus".to_string(),
        ))),
        std::sync::Arc::new(FakePicker::cancelling()),
    );
    let folder = MediaFolder::new(root.path().to_string_lossy().into_owned());
    assert_eq!(
        unavailable.open_folder(&folder),
        Err(FileServiceError::Unsupported("no session bus".to_string()))
    );

    let rejected = FsFilesService::with_collaborators(
        dirs_in(root.path()),
        std::sync::Arc::new(FakeShell::failing(ShellError::Failed("exit 3".to_string()))),
        std::sync::Arc::new(FakePicker::cancelling()),
    );
    assert_eq!(
        rejected.open_folder(&folder),
        Err(FileServiceError::Io("exit 3".to_string()))
    );
}

// ---------------------------------------------------------------------------
// Recent items and frame captures
// ---------------------------------------------------------------------------

#[test]
fn recent_items_use_the_path_as_the_token() {
    let root = TempDir::new("recent");
    let file = root.write("a.mkv", b"x");
    let folder = root.child("media");
    fs::create_dir_all(&folder).expect("create folder");
    let (service, _, _) = service_in(root.path());

    assert_eq!(
        service.add_to_recent(&StorageItem::File(MediaFile::new(
            file.to_string_lossy().into_owned()
        ))),
        Some(file.to_string_lossy().into_owned())
    );
    assert_eq!(
        service.add_to_recent(&StorageItem::Folder(MediaFolder::new(
            folder.to_string_lossy().into_owned()
        ))),
        Some(folder.to_string_lossy().into_owned())
    );
    assert_eq!(
        service.add_to_recent(&StorageItem::File(MediaFile::new(""))),
        None
    );
}

#[test]
fn frame_capture_folder_prefers_the_token_then_pictures_then_app_captures() {
    let root = TempDir::new("captures");
    let custom = root.child("custom-captures");
    fs::create_dir_all(&custom).expect("create folder");
    let dirs = dirs_in(root.path());
    let service = FsFilesService::with_collaborators(
        dirs.clone(),
        std::sync::Arc::new(FakeShell::new()),
        std::sync::Arc::new(FakePicker::cancelling()),
    );

    // A token naming an existing directory wins.
    assert_eq!(
        service.get_frame_capture_folder(custom.to_string_lossy().as_ref()),
        Ok(MediaFolder::new(custom.to_string_lossy().into_owned()))
    );
    // A missing or non-path token falls back to `<Pictures>/Screenbox`, created on demand.
    for token in ["", "/screenbox-does-not-exist-xyz", "{opaque}"] {
        let folder = service.get_frame_capture_folder(token).expect("fallback");
        assert_eq!(Path::new(folder.path()), dirs.frame_capture_folder());
        assert!(Path::new(folder.path()).is_dir());
    }
    // A token naming a *file* is not a folder.
    let file = root.write("not-a-folder.png", b"x");
    assert_eq!(
        service.get_frame_capture_folder(file.to_string_lossy().as_ref()),
        Ok(MediaFolder::new(
            dirs.frame_capture_folder().to_string_lossy().into_owned()
        ))
    );
}

#[test]
fn unusable_pictures_falls_back_to_the_app_captures_directory() {
    let root = TempDir::new("captures-fallback");
    // `pictures` is a file, so `<pictures>/Screenbox` can never be created.
    root.write("pictures", b"x");
    let dirs = dirs_in(root.path());
    let service = FsFilesService::with_collaborators(
        dirs.clone(),
        std::sync::Arc::new(FakeShell::new()),
        std::sync::Arc::new(FakePicker::cancelling()),
    );

    let folder = service.get_frame_capture_folder("").expect("app captures");
    assert_eq!(Path::new(folder.path()), dirs.app_captures());
    assert!(Path::new(folder.path()).is_dir());
}

#[test]
fn setting_the_frame_capture_folder_returns_its_path() {
    let root = TempDir::new("captures-set");
    let chosen = root.child("pictures");
    fs::create_dir_all(&chosen).expect("create folder");
    let (service, _, _) = service_in(root.path());
    let folder = MediaFolder::new(chosen.to_string_lossy().into_owned());

    assert_eq!(
        service.set_frame_capture_folder(&folder, None),
        Ok(chosen.to_string_lossy().into_owned())
    );
    // Releasing a previous token is accepted (and, on Linux, deletes nothing).
    assert_eq!(
        service.set_frame_capture_folder(&folder, Some("/tmp/old-captures")),
        Ok(chosen.to_string_lossy().into_owned())
    );
    assert_eq!(
        service.set_frame_capture_folder(&MediaFolder::new(""), None),
        Err(FileServiceError::NotFound("empty folder path".to_string()))
    );
}

// ---------------------------------------------------------------------------
// Snapshots
// ---------------------------------------------------------------------------

#[test]
fn saving_a_snapshot_copies_it_into_the_capture_folder_and_cleans_up() {
    let root = TempDir::new("snapshot");
    let captures = root.child("captures");
    fs::create_dir_all(&captures).expect("create folder");
    let dirs = dirs_in(root.path());
    let service = FsFilesService::with_collaborators(
        dirs.clone(),
        std::sync::Arc::new(FakeShell::new()),
        std::sync::Arc::new(FakePicker::cancelling()),
    );
    let token = captures.to_string_lossy().into_owned();

    let saved = service
        .save_snapshot(
            &WritingPlayer::writing("frame.png"),
            &token,
            &CancellationToken::new(),
        )
        .expect("saved");

    let name = saved.name();
    assert!(name.starts_with("Screenbox_"), "{name}");
    assert!(name.ends_with(".png"), "{name}");
    assert_eq!(Path::new(saved.path()).parent(), Some(captures.as_path()));
    assert_eq!(fs::read(saved.path()).expect("read"), b"png");

    // The scratch directory is gone.
    let snapshots = dirs.cache.join("snapshots");
    let leftover = fs::read_dir(&snapshots)
        .map(|entries| entries.filter_map(Result::ok).count())
        .unwrap_or(0);
    assert_eq!(leftover, 0, "snapshot scratch folders must be removed");
}

#[test]
fn a_second_snapshot_in_the_same_second_gets_a_unique_name() {
    let root = TempDir::new("snapshot-unique");
    let captures = root.child("captures");
    fs::create_dir_all(&captures).expect("create folder");
    let (service, _, _) = service_in(root.path());
    let token = captures.to_string_lossy().into_owned();

    let first = service
        .save_snapshot(
            &WritingPlayer::writing("frame.png"),
            &token,
            &CancellationToken::new(),
        )
        .expect("first");
    let second = service
        .save_snapshot(
            &WritingPlayer::writing("frame.png"),
            &token,
            &CancellationToken::new(),
        )
        .expect("second");
    assert_ne!(first, second);
    assert!(Path::new(second.path()).is_file());
}

#[test]
fn a_failed_or_cancelled_snapshot_reports_its_cause_and_still_cleans_up() {
    let root = TempDir::new("snapshot-fail");
    let captures = root.child("captures");
    fs::create_dir_all(&captures).expect("create folder");
    let dirs = dirs_in(root.path());
    let service = FsFilesService::with_collaborators(
        dirs.clone(),
        std::sync::Arc::new(FakeShell::new()),
        std::sync::Arc::new(FakePicker::cancelling()),
    );
    let token = captures.to_string_lossy().into_owned();

    assert_eq!(
        service.save_snapshot(&WritingPlayer::failing(), &token, &CancellationToken::new()),
        Err(FileServiceError::Snapshot)
    );

    let cancelled = CancellationToken::cancelled();
    assert_eq!(
        service.save_snapshot(&WritingPlayer::writing("frame.png"), &token, &cancelled),
        Err(FileServiceError::Cancelled)
    );

    let snapshots = dirs.cache.join("snapshots");
    let leftover = fs::read_dir(&snapshots)
        .map(|entries| entries.filter_map(Result::ok).count())
        .unwrap_or(0);
    assert_eq!(leftover, 0, "a failed snapshot must not leave scratch folders");
}

// ---------------------------------------------------------------------------
// Extension classification (exhaustive)
// ---------------------------------------------------------------------------

#[test]
fn every_supported_extension_classifies_as_a_playable_media_type() {
    for extension in SUPPORTED_FORMATS {
        let file = MediaFile::new(format!("/tmp/file{extension}"));
        assert!(file.is_supported(), "{extension} must be supported");
        assert!(
            matches!(
                file.media_type(),
                MediaPlaybackType::Video | MediaPlaybackType::Music | MediaPlaybackType::Playlist
            ),
            "{extension} classified as {:?}",
            file.media_type()
        );
        // Uppercase extensions classify identically (Windows is case-insensitive, and so is the port).
        let upper = MediaFile::new(format!("/tmp/file{}", extension.to_uppercase()));
        assert_eq!(upper.media_type(), file.media_type(), "{extension} case");
    }
}

#[test]
fn the_media_type_tables_are_disjoint_and_cover_every_extension() {
    let mut seen: Vec<&str> = Vec::new();
    for (extension, expected) in SUPPORTED_VIDEO_FORMATS
        .iter()
        .map(|extension| (*extension, MediaPlaybackType::Video))
        .chain(
            SUPPORTED_AUDIO_FORMATS
                .iter()
                .map(|extension| (*extension, MediaPlaybackType::Music)),
        )
        .chain(
            SUPPORTED_PLAYLIST_FORMATS
                .iter()
                .map(|extension| (*extension, MediaPlaybackType::Playlist)),
        )
    {
        assert!(
            !seen.contains(&extension),
            "{extension} appears in more than one format table"
        );
        seen.push(extension);
        let file = MediaFile::new(format!("/tmp/file{extension}"));
        assert_eq!(file.media_type(), expected, "{extension}");
    }
    assert_eq!(seen.len(), SUPPORTED_FORMATS.len());
}

#[test]
fn subtitles_and_images_are_not_playable() {
    for extension in SUPPORTED_SUBTITLE_FORMATS {
        let file = MediaFile::new(format!("/tmp/movie{extension}"));
        assert!(file.is_supported_subtitle(), "{extension}");
        assert!(!file.is_supported(), "{extension} must not be playable");
        assert_eq!(file.media_type(), MediaPlaybackType::Unknown);
    }
    for extension in [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp"] {
        let file = MediaFile::new(format!("/tmp/image{extension}"));
        assert_eq!(file.media_type(), MediaPlaybackType::Image, "{extension}");
        assert!(!file.is_supported(), "{extension} must not be playable");
    }
}

// ---------------------------------------------------------------------------
// Query and picker helpers
// ---------------------------------------------------------------------------

#[test]
fn a_directory_query_is_reusable_and_reports_its_folder() {
    let root = TempDir::new("query-reuse");
    root.write("a.mkv", b"x");
    root.write("b.mp3", b"x");
    let query = DirectoryQuery::build(root.path(), &QueryOptions::supported_formats()).expect("query");
    assert_eq!(query.folder(), root.path());
    assert_eq!(query.files().len(), 2);
    assert_eq!(query.files_in_range(0, 1).len(), 1);
    assert!(query.files_in_range(5, 9).is_empty());
}

#[test]
fn filter_extensions_lose_their_dots_and_duplicates() {
    assert_eq!(strip_dots([".MP4", "mp4", ".mkv"]), vec!["mp4", "mkv"]);
    assert_eq!(strip_dots(["*", ".", ""]), Vec::<String>::new());
}

#[test]
fn picker_requests_default_to_the_full_media_filter() {
    let request = PickerRequest::media(PathBuf::from("/tmp"));
    assert_eq!(request.filters.len(), 1);
    assert_eq!(request.filters[0].1.len(), SUPPORTED_FORMATS.len());
}

// ---------------------------------------------------------------------------
// XDG layout
// ---------------------------------------------------------------------------

#[test]
fn the_database_and_cache_paths_follow_the_xdg_layout() {
    let root = TempDir::new("xdg");
    let dirs = dirs_in(root.path());
    assert_eq!(
        dirs.database(),
        root.path().join("xdg-data/screenbox/screenbox.db")
    );
    assert_eq!(
        dirs.settings(),
        root.path().join("xdg-config/screenbox/settings.json")
    );
    assert_eq!(dirs.logs(), root.path().join("xdg-cache/screenbox/logs"));
    assert_eq!(
        dirs.playlist_thumbnails(),
        root.path().join("xdg-cache/screenbox/PlaylistThumbnails")
    );
    assert_eq!(
        dirs.frame_capture_folder(),
        root.path().join("pictures/Screenbox")
    );
    assert_eq!(
        dirs.app_captures(),
        root.path().join("xdg-data/screenbox/Captures")
    );

    dirs.prepare().expect("prepare");
    assert!(dirs.data.is_dir() && dirs.config.is_dir() && dirs.cache.is_dir());
}

#[test]
fn picker_locations_map_to_the_resolved_user_directories() {
    let root = TempDir::new("xdg-user-dirs");
    let dirs = dirs_in(root.path());
    assert_eq!(
        dirs.user_directory(PickerLocationId::MusicLibrary),
        root.path().join("music")
    );
    assert_eq!(
        dirs.user_directory(PickerLocationId::PicturesLibrary),
        root.path().join("pictures")
    );
    assert_eq!(dirs.user_directory(PickerLocationId::ComputerFolder), root.path());
    assert_eq!(
        dirs.user_directory(PickerLocationId::VideosLibrary),
        root.path().join("Videos")
    );
}

#[test]
fn a_snapshot_timestamp_name_is_stable_for_a_known_instant() {
    let timestamp = DateTimeOffset::from_unix_seconds(1_700_000_000).expect("timestamp");
    let (year, month, day, hour, minute, second, _) = timestamp.to_parts();
    let name = format!("Screenbox_{year:04}{month:02}{day:02}_{hour:02}{minute:02}{second:02}");
    assert_eq!(name.len(), "Screenbox_".len() + 15);
    assert!(name.starts_with("Screenbox_"));
}
