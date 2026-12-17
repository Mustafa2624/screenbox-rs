use std::fmt;
use std::sync::{Mutex, PoisonError};

use crate::enums::MediaPlaybackType;
use crate::helpers::files::media_type_for_extension;

use super::MediaSource;
use super::path;

/// A media source backed by a local or network file path (`FileMediaSource`).
///
/// The path is inspected lexically: the display name is the final component (with extension), `file_type` is the
/// extension including its leading period, and the media type comes from the shared extension table. Both `/` and
/// `\` are accepted as separators, so Windows paths classify correctly on Linux without touching the filesystem.
///
/// `token` is the opaque access-cache key persisted in recent entries and settings. It is settable through a
/// shared reference (upstream mutates `Token` after the source has been placed in a view model), so it lives
/// behind a mutex. The WinRT `StorageFile` cache methods are not part of the Linux port; see the
/// [module docs](super).
pub struct FileMediaSource {
    path: String,
    file_type: String,
    name: String,
    media_type: MediaPlaybackType,
    token: Mutex<Option<String>>,
}

impl FileMediaSource {
    /// Creates a path-backed source (`new FileMediaSource(string path, string? token = null)`).
    #[must_use]
    pub fn new(path: impl Into<String>) -> Self {
        Self::with_token(path, None)
    }

    /// Creates a path-backed source with an initial access token.
    #[must_use]
    pub fn with_token(path: impl Into<String>, token: Option<String>) -> Self {
        let path = path.into();
        let file_type = path::extension(&path).to_string();
        let name = path::file_name(&path).to_string();
        let media_type = media_type_for_extension(&file_type);
        Self {
            path,
            file_type,
            name,
            media_type,
            token: Mutex::new(token),
        }
    }

    /// The absolute or relative path as supplied (`Path`).
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The extension including its leading period, e.g. `.mp4` (`FileType`).
    #[must_use]
    pub fn file_type(&self) -> &str {
        &self.file_type
    }

    /// A copy of the optional access token (`Token`).
    #[must_use]
    pub fn token(&self) -> Option<String> {
        self.token.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Replaces the access token (`Token = value`).
    pub fn set_token(&self, token: Option<String>) {
        *self.token.lock().unwrap_or_else(PoisonError::into_inner) = token;
    }
}

impl MediaSource for FileMediaSource {
    fn location(&self) -> &str {
        &self.path
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn media_type(&self) -> MediaPlaybackType {
        self.media_type
    }

    fn as_file(&self) -> Option<&FileMediaSource> {
        Some(self)
    }
}

impl fmt::Display for FileMediaSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.path)
    }
}

impl fmt::Debug for FileMediaSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FileMediaSource")
            .field("path", &self.path)
            .field("file_type", &self.file_type)
            .field("name", &self.name)
            .field("media_type", &self.media_type)
            .field("token", &self.token())
            .finish()
    }
}
