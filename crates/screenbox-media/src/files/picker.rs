//! File and folder pickers (`FileOpenPicker`, `FileSavePicker`, `FolderPicker`).
//!
//! Upstream uses the WinRT pickers, which are shell dialogs that also grant persistent access to the chosen item.
//! Linux has no such capability model, so the picker is only a chooser: it returns a path, and the path is the
//! access token.
//!
//! # Backend
//!
//! [`RfdPicker`] wraps [`rfd`] with the `xdg-portal` backend and no window handle:
//!
//! - It talks to `org.freedesktop.portal.FileChooser` over the session bus, so the dialog is the user's desktop
//!   dialog (GTK, GNOME or KDE) rather than a lookalike drawn by the app. That matters for portal-scoped apps and
//!   for sandboxed environments, where only the portal can reach the filesystem.
//! - When the portal is unavailable, `rfd` falls back to `zenity`; when neither exists the call returns `None`,
//!   which the service reports as a cancelled dialog. Upstream's picker cannot fail this way, but on a machine
//!   with no desktop there is nothing to show.
//! - The `wayland` feature is **off**: it only exists to attach a parent surface, and the app has no window handle
//!   to pass until P7-B1. Disabling it drops the `wayland-*` dependency tree.
//! - The GTK backends are **off**: they need GTK development headers at build time, and the portal covers every
//!   desktop the app targets.
//!
//! # Filters
//!
//! Upstream's `FileTypeFilter` takes `.ext` strings; `rfd` takes bare extensions, so [`strip_dots`] converts. An
//! empty filter list means "any playable file", exactly like upstream's `GetFilePickerForFormats`, which adds
//! [`SUPPORTED_FORMATS`] plus `*`.

use std::path::{Path, PathBuf};

use screenbox_core::helpers::files::SUPPORTED_FORMATS;
use screenbox_core::services::{FileServiceError, PickerLocationId};

use crate::files::paths::XdgDirs;
use crate::files::shell::picker_start_directory;

/// The label shown for the "all supported media" filter.
const MEDIA_FILTER_LABEL: &str = "Media";

/// A backend that can show the platform's file chooser.
///
/// Split from [`FsFilesService`](crate::files::service::FsFilesService) so the service logic (filters, defaults, result
/// mapping) is testable without a desktop session: [`FakePicker`] records the request and returns a scripted
/// answer.
pub trait FilePicker: Send + Sync + 'static {
    /// Shows an open-file dialog (`PickSingleFileAsync`).
    fn pick_file(&self, request: &PickerRequest) -> Result<Option<PathBuf>, FileServiceError>;

    /// Shows an open-files dialog (`PickMultipleFilesAsync`).
    fn pick_files(&self, request: &PickerRequest) -> Result<Option<Vec<PathBuf>>, FileServiceError>;

    /// Shows a save-file dialog (`PickSaveFileAsync`).
    fn save_file(&self, request: &SaveRequest) -> Result<Option<PathBuf>, FileServiceError>;

    /// Shows a folder dialog (`PickSingleFolderAsync`).
    fn pick_folder(&self, request: &PickerRequest) -> Result<Option<PathBuf>, FileServiceError>;
}

/// One open dialog's inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerRequest {
    /// Filters as `(label, extensions-without-dots)`; empty means "every supported media format".
    pub filters: Vec<(String, Vec<String>)>,
    /// The directory the dialog starts in.
    pub start_directory: PathBuf,
    /// The dialog title, when the backend shows one.
    pub title: Option<String>,
}

impl PickerRequest {
    /// A request with a single media filter.
    #[must_use]
    pub fn media(start_directory: PathBuf) -> Self {
        Self {
            filters: vec![(
                MEDIA_FILTER_LABEL.to_string(),
                strip_dots(SUPPORTED_FORMATS.iter().copied()),
            )],
            start_directory,
            title: None,
        }
    }
}

/// One save dialog's inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveRequest {
    /// The suggested file name, without extension (`SuggestedFileName`).
    pub suggested_file_name: String,
    /// The choices as `(label, extensions-without-dots)` (`FileTypeChoices`), in insertion order.
    pub file_types: Vec<(String, Vec<String>)>,
    /// The starting directory.
    pub start_directory: PathBuf,
    /// The dialog title.
    pub title: Option<String>,
}

impl SaveRequest {
    /// The extension the saved file should have: the first extension of the first choice.
    ///
    /// Upstream's save picker appends the selected choice's extension; with no choices there is none.
    #[must_use]
    pub fn primary_extension(&self) -> Option<&str> {
        self.file_types
            .first()
            .and_then(|(_, extensions)| extensions.first())
            .map(String::as_str)
    }
}

/// Converts `.mp4`/`.MP4` filters to `rfd`'s bare `mp4`, dropping empties and duplicates.
#[must_use]
pub fn strip_dots<I, S>(extensions: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut out: Vec<String> = Vec::new();
    for extension in extensions {
        let bare = extension
            .as_ref()
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase();
        if bare.is_empty() || bare == "*" || out.contains(&bare) {
            continue;
        }
        out.push(bare);
    }
    out
}

/// Builds the filter list for an open dialog (`GetFilePickerForFormats`).
///
/// An empty `formats` becomes the single "Media" filter over [`SUPPORTED_FORMATS`], matching upstream's
/// "no formats ⇒ every supported format plus `*`" branch (the `*` is implied by not restricting the dialog to
/// media: the portal shows all files when a filter is a wildcard, and `rfd` has no separate wildcard entry).
#[must_use]
pub fn open_filters(formats: &[&str]) -> Vec<(String, Vec<String>)> {
    let extensions = strip_dots(formats.iter().copied());
    if extensions.is_empty() {
        vec![(
            MEDIA_FILTER_LABEL.to_string(),
            strip_dots(SUPPORTED_FORMATS.iter().copied()),
        )]
    } else {
        vec![(MEDIA_FILTER_LABEL.to_string(), extensions)]
    }
}

/// The production picker: [`rfd`] over the XDG desktop portal.
///
/// Stateless: every dialog's start directory, filters and title arrive in the request the service builds, so the
/// picker needs no view of the XDG layout.
#[derive(Debug, Clone, Default)]
pub struct RfdPicker;

impl RfdPicker {
    /// Creates the picker.
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    fn dialog(request: &PickerRequest) -> rfd::FileDialog {
        let mut dialog = rfd::FileDialog::new();
        for (label, extensions) in &request.filters {
            dialog = dialog.add_filter(label.clone(), extensions);
        }
        if let Some(title) = &request.title {
            dialog = dialog.set_title(title.clone());
        }
        dialog.set_directory(&request.start_directory)
    }
}

impl FilePicker for RfdPicker {
    fn pick_file(&self, request: &PickerRequest) -> Result<Option<PathBuf>, FileServiceError> {
        Ok(Self::dialog(request).pick_file())
    }

    fn pick_files(&self, request: &PickerRequest) -> Result<Option<Vec<PathBuf>>, FileServiceError> {
        Ok(Self::dialog(request).pick_files())
    }

    fn save_file(&self, request: &SaveRequest) -> Result<Option<PathBuf>, FileServiceError> {
        let mut dialog = rfd::FileDialog::new().set_file_name(&request.suggested_file_name);
        for (label, extensions) in &request.file_types {
            dialog = dialog.add_filter(label.clone(), extensions);
        }
        if let Some(title) = &request.title {
            dialog = dialog.set_title(title.clone());
        }
        dialog = dialog.set_directory(&request.start_directory);
        let Some(path) = dialog.save_file() else {
            return Ok(None);
        };
        // GTK does not append the selected filter's extension; the WinRT picker does. Add it so the caller gets a
        // usable file name, and never double-append.
        let path = match (request.primary_extension(), path.extension()) {
            (Some(extension), None) => path.with_extension(extension),
            _ => path,
        };
        Ok(Some(path))
    }

    fn pick_folder(&self, request: &PickerRequest) -> Result<Option<PathBuf>, FileServiceError> {
        Ok(Self::dialog(request).pick_folder())
    }
}

/// A [`FilePicker`] that records requests and answers with a scripted path.
///
/// The service tests assert the filters and start directory the real dialog would have received, which is the part
/// of the picker the port owns.
#[derive(Debug, Default)]
pub struct FakePicker {
    requests: std::sync::Mutex<Vec<PickerCall>>,
    answer: Option<PathBuf>,
    multi_answer: Option<Vec<PathBuf>>,
    fail_with: Option<FileServiceError>,
}

/// One recorded picker call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickerCall {
    /// An open-file dialog.
    File(PickerRequest),
    /// An open-files dialog.
    Files(PickerRequest),
    /// A save dialog.
    Save(SaveRequest),
    /// A folder dialog.
    Folder(PickerRequest),
}

impl FakePicker {
    /// A picker that always cancels.
    #[must_use]
    pub fn cancelling() -> Self {
        Self::default()
    }

    /// A picker that answers `path` for a single-file or folder dialog.
    #[must_use]
    pub fn answering(path: impl Into<PathBuf>) -> Self {
        Self {
            answer: Some(path.into()),
            ..Self::default()
        }
    }

    /// A picker that answers `paths` for a multi-file dialog.
    #[must_use]
    pub fn answering_many(paths: Vec<PathBuf>) -> Self {
        Self {
            multi_answer: Some(paths),
            ..Self::default()
        }
    }

    /// A picker whose every call fails with `error`.
    #[must_use]
    pub fn failing(error: FileServiceError) -> Self {
        Self {
            fail_with: Some(error),
            ..Self::default()
        }
    }

    /// The calls recorded so far, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<PickerCall> {
        self.requests
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn record(&self, call: PickerCall) -> Result<(), FileServiceError> {
        self.requests
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(call);
        match &self.fail_with {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }
}

impl FilePicker for FakePicker {
    fn pick_file(&self, request: &PickerRequest) -> Result<Option<PathBuf>, FileServiceError> {
        self.record(PickerCall::File(request.clone()))?;
        Ok(self.answer.clone())
    }

    fn pick_files(&self, request: &PickerRequest) -> Result<Option<Vec<PathBuf>>, FileServiceError> {
        self.record(PickerCall::Files(request.clone()))?;
        Ok(self.multi_answer.clone())
    }

    fn save_file(&self, request: &SaveRequest) -> Result<Option<PathBuf>, FileServiceError> {
        self.record(PickerCall::Save(request.clone()))?;
        Ok(self.answer.clone())
    }

    fn pick_folder(&self, request: &PickerRequest) -> Result<Option<PathBuf>, FileServiceError> {
        self.record(PickerCall::Folder(request.clone()))?;
        Ok(self.answer.clone())
    }
}

/// The directory a picker should start in for `location`.
#[must_use]
pub fn start_directory(dirs: &XdgDirs, location: PickerLocationId) -> PathBuf {
    picker_start_directory(dirs, location)
}

/// True when `path` names a directory that exists (the picker's own answer is trusted, but a scripted or stale
/// answer should still be validated before it becomes a token).
#[must_use]
pub fn is_directory(path: &Path) -> bool {
    path.is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_dots_normalizes_deduplicates_and_drops_wildcards() {
        assert_eq!(strip_dots([".mp4", "MP3", ".m4a"]), vec!["mp4", "mp3", "m4a"]);
        assert_eq!(strip_dots([".mp4", "mp4", ".MP4"]), vec!["mp4"]);
        assert_eq!(strip_dots([".", "", "*", "  "]), Vec::<String>::new());
        assert_eq!(strip_dots(Vec::<String>::new()), Vec::<String>::new());
    }

    #[test]
    fn empty_formats_become_the_full_media_filter() {
        let filters = open_filters(&[]);
        assert_eq!(filters.len(), 1);
        assert_eq!(filters[0].0, "Media");
        assert_eq!(filters[0].1.len(), SUPPORTED_FORMATS.len());
        assert!(filters[0].1.contains(&"mp4".to_string()));
        assert!(filters[0].1.contains(&"m3u8".to_string()));
        assert!(filters[0].1.iter().all(|extension| !extension.starts_with('.')));
    }

    #[test]
    fn explicit_formats_are_used_verbatim_after_normalization() {
        let filters = open_filters(&[".srt", ".VTT", "*"]);
        assert_eq!(
            filters,
            vec![("Media".to_string(), vec!["srt".to_string(), "vtt".to_string()])]
        );
    }

    #[test]
    fn media_request_matches_the_empty_format_case() {
        let request = PickerRequest::media(PathBuf::from("/tmp"));
        assert_eq!(request.filters, open_filters(&[]));
        assert_eq!(request.start_directory, PathBuf::from("/tmp"));
        assert_eq!(request.title, None);
    }

    #[test]
    fn save_request_reports_its_primary_extension() {
        let request = SaveRequest {
            suggested_file_name: "Road Trip".to_string(),
            file_types: vec![("M3U8".to_string(), vec!["m3u8".to_string()])],
            start_directory: PathBuf::from("/tmp"),
            title: None,
        };
        assert_eq!(request.primary_extension(), Some("m3u8"));

        let none = SaveRequest {
            file_types: Vec::new(),
            ..request
        };
        assert_eq!(none.primary_extension(), None);
    }

    #[test]
    fn fake_picker_records_and_answers() {
        let picker = FakePicker::answering("/tmp/a.mkv");
        let request = PickerRequest::media(PathBuf::from("/tmp"));
        assert_eq!(
            picker.pick_file(&request).expect("pick"),
            Some(PathBuf::from("/tmp/a.mkv"))
        );
        assert_eq!(picker.calls(), vec![PickerCall::File(request.clone())]);

        let multi = FakePicker::answering_many(vec![PathBuf::from("/tmp/a.mkv")]);
        assert_eq!(
            multi.pick_files(&request).expect("pick many"),
            Some(vec![PathBuf::from("/tmp/a.mkv")])
        );

        let cancelling = FakePicker::cancelling();
        assert_eq!(cancelling.pick_folder(&request).expect("cancel"), None);
        assert_eq!(cancelling.calls(), vec![PickerCall::Folder(request)]);
    }

    #[test]
    fn fake_picker_failure_is_propagated() {
        let picker = FakePicker::failing(FileServiceError::Unsupported("no portal".to_string()));
        assert_eq!(
            picker.pick_file(&PickerRequest::media(PathBuf::from("/tmp"))),
            Err(FileServiceError::Unsupported("no portal".to_string()))
        );
    }

    #[test]
    fn start_directory_uses_the_location_and_falls_back_to_home() {
        let dirs = XdgDirs::from_lookup(&|key| match key {
            "HOME" => Some(std::ffi::OsString::from("/home/zara")),
            "XDG_MUSIC_DIR" => Some(std::ffi::OsString::from("/srv/music")),
            _ => None,
        });
        assert_eq!(
            start_directory(&dirs, PickerLocationId::MusicLibrary),
            PathBuf::from("/srv/music")
        );
        assert_eq!(
            start_directory(&dirs, PickerLocationId::ComputerFolder),
            PathBuf::from("/home/zara")
        );
    }

    #[test]
    fn directory_validation_follows_the_filesystem() {
        let dir = std::env::temp_dir();
        assert!(is_directory(&dir));
        assert!(!is_directory(&dir.join("screenbox-does-not-exist-xyz")));
    }
}
