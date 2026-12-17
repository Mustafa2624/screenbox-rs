//! Path-based storage model for the Linux port (`StorageFile`, `StorageFolder`, `IStorageItem`).
//!
//! Upstream threads WinRT handles through the whole media domain: `IFilesService` returns `StorageFile`s,
//! `QueueService` walks `IStorageItem`s, and the view models keep `StorageFolder`s for breadcrumbs. WinRT handles
//! are proxies to the shell namespace, not values: they carry capabilities (a folder picked by the user stays
//! readable) and metadata (`ContentType`, `DateCreated`) that only the platform can supply.
//!
//! Linux files are paths, and the capability model is "can this process open it". The port therefore replaces the
//! handles with two thin values, [`MediaFile`] and [`MediaFolder`], plus the [`StorageItem`] union that stands in
//! for `IStorageItem`. They own only the path; everything else is derived lexically:
//!
//! | Upstream member | Port |
//! |---|---|
//! | `StorageFile.Path` / `StorageFolder.Path` | [`MediaFile::path`] / [`MediaFolder::path`] |
//! | `StorageFile.Name` / `StorageFolder.Name` | [`MediaFile::name`] / [`MediaFolder::name`] |
//! | `StorageFile.DisplayName` | [`MediaFile::display_name`] |
//! | `StorageFile.FileType` | [`MediaFile::file_type`] |
//! | `StorageFile.ContentType` | [`MediaFile::content_type`] (image types only; see below) |
//! | `IStorageItem.IsOfType(StorageItemTypes.File)` | [`StorageItem::is_file`] |
//! | `FilesHelpers.GetMediaTypeForFile` | [`MediaFile::media_type`] |
//! | `FilesHelpers.IsSupported*(StorageFile)` | [`MediaFile::is_supported`] and friends |
//!
//! ## What is deliberately missing
//!
//! - **`DateCreated` / `DateModified` / `Size`.** Upstream reads them from the WinRT proxy; on Linux they need a
//!   `stat`, and metadata probing is P2-B3's job (`SourceMetadataService`). Keeping them off this value type means
//!   a `MediaFile` can be built from a playlist entry that does not exist yet, exactly like a `FileMediaSource`.
//! - **`DeleteAsync` / `CopyAsync` / `MoveAsync`.** Destructive operations belong to the service that owns the
//!   policy (snapshot saving, playlist export), not to a path wrapper.
//! - **A full MIME table.** [`MediaFile::content_type`] knows the image types because
//!   [`MediaPlaybackType::Image`] classification depends on an `image/*` content type. The complete
//!   extension→MIME table is generated from the app manifest in `screenbox-app` (P0-B5) and is only needed for
//!   display, not for this crate.
//!
//! Paths are inspected with [`crate::media_source::path`], so both `/` and `\` are separators on every host. That
//! keeps the upstream tests' `C:\...` strings meaningful without touching the filesystem, and it means these types
//! are pure values: constructing one never performs I/O.

use std::fmt;

use crate::enums::MediaPlaybackType;
use crate::helpers::files;
use crate::media_source::path;

/// A file identified by its path (`StorageFile`).
///
/// The path is stored verbatim; a relative path stays relative. Whether it exists is the filesystem service's
/// question ([`FilesService::try_get_file_from_path`](crate::services::FilesService::try_get_file_from_path)), not
/// this type's.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MediaFile {
    path: String,
}

impl MediaFile {
    /// Wraps a path (`new StorageFile` equivalent).
    #[must_use]
    pub fn new(path: impl Into<String>) -> Self {
        Self { path: path.into() }
    }

    /// The path as supplied (`Path`).
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The final path component (`Name`), e.g. `Track01.flac`.
    #[must_use]
    pub fn name(&self) -> &str {
        path::file_name(&self.path)
    }

    /// The name without its extension (`DisplayName`), e.g. `Track01`.
    ///
    /// Empty for a dotfile whose whole name is its extension (`.bashrc`), matching
    /// `Path.GetFileNameWithoutExtension`.
    #[must_use]
    pub fn display_name(&self) -> &str {
        let name = self.name();
        let extension_len = self.file_type().len();
        name.get(..name.len().saturating_sub(extension_len)).unwrap_or("")
    }

    /// The extension including its leading period (`FileType`), or `""`.
    #[must_use]
    pub fn file_type(&self) -> &str {
        path::extension(&self.path)
    }

    /// The MIME content type (`ContentType`) for the image types the port recognises, or `None`.
    ///
    /// Upstream gets this from the shell; only `image*` values change behaviour
    /// ([`MediaPlaybackType::Image`]), so the port only carries that subset. A display surface that needs the full
    /// MIME type uses the manifest table in `screenbox-app`.
    #[must_use]
    pub fn content_type(&self) -> Option<&'static str> {
        files::content_type_for_extension(self.file_type())
    }

    /// The playback type (`FilesHelpers.GetMediaTypeForFile`).
    #[must_use]
    pub fn media_type(&self) -> MediaPlaybackType {
        files::media_type_for_file(self.file_type(), self.content_type().unwrap_or(""))
    }

    /// True for a supported audio extension (`IsSupportedAudio`).
    #[must_use]
    pub fn is_supported_audio(&self) -> bool {
        files::is_supported_audio(self.file_type())
    }

    /// True for a supported video extension (`IsSupportedVideo`).
    #[must_use]
    pub fn is_supported_video(&self) -> bool {
        files::is_supported_video(self.file_type())
    }

    /// True for a supported playlist extension (`IsSupportedPlaylist`).
    #[must_use]
    pub fn is_supported_playlist(&self) -> bool {
        files::is_supported_playlist(self.file_type())
    }

    /// True for a supported subtitle extension (`IsSupportedSubtitle`).
    #[must_use]
    pub fn is_supported_subtitle(&self) -> bool {
        files::is_supported_subtitle(self.file_type())
    }

    /// True for any playable extension (`IsSupported`).
    #[must_use]
    pub fn is_supported(&self) -> bool {
        files::is_supported(self.file_type())
    }

    /// Consumes the value, returning its path.
    #[must_use]
    pub fn into_path(self) -> String {
        self.path
    }
}

impl fmt::Display for MediaFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.path)
    }
}

impl fmt::Debug for MediaFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("MediaFile").field(&self.path).finish()
    }
}

impl From<&str> for MediaFile {
    fn from(path: &str) -> Self {
        Self::new(path)
    }
}

impl From<String> for MediaFile {
    fn from(path: String) -> Self {
        Self::new(path)
    }
}

/// A directory identified by its path (`StorageFolder`).
///
/// Trailing separators are ignored when deriving [`name`](Self::name), so `/tmp/music/` and `/tmp/music` name
/// themselves `music`; the stored path keeps whatever the caller supplied.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MediaFolder {
    path: String,
}

impl MediaFolder {
    /// Wraps a path.
    #[must_use]
    pub fn new(path: impl Into<String>) -> Self {
        Self { path: path.into() }
    }

    /// The path as supplied (`Path`).
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The folder name (`Name`): the final component with trailing separators ignored.
    ///
    /// Empty for the filesystem root and for a path that is only separators, which is the closest Linux analogue
    /// of a shell item with no display name.
    #[must_use]
    pub fn name(&self) -> &str {
        let trimmed = self.path.trim_end_matches(['/', '\\']);
        path::file_name(trimmed)
    }

    /// Consumes the value, returning its path.
    #[must_use]
    pub fn into_path(self) -> String {
        self.path
    }
}

impl fmt::Display for MediaFolder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.path)
    }
}

impl fmt::Debug for MediaFolder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("MediaFolder").field(&self.path).finish()
    }
}

impl From<&str> for MediaFolder {
    fn from(path: &str) -> Self {
        Self::new(path)
    }
}

impl From<String> for MediaFolder {
    fn from(path: String) -> Self {
        Self::new(path)
    }
}

/// A file or a folder (`IStorageItem`).
///
/// Folder listings and pickers mix both, so the union keeps its variants and offers the shared `Path`/`Name`
/// surface. Upstream tests `is StorageFile` / `is StorageFolder`; callers here use [`as_file`](Self::as_file) /
/// [`as_folder`](Self::as_folder), which are the same checks without a type hierarchy.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StorageItem {
    /// A file.
    File(MediaFile),
    /// A folder.
    Folder(MediaFolder),
}

impl StorageItem {
    /// The item's path.
    #[must_use]
    pub fn path(&self) -> &str {
        match self {
            Self::File(file) => file.path(),
            Self::Folder(folder) => folder.path(),
        }
    }

    /// The item's name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::File(file) => file.name(),
            Self::Folder(folder) => folder.name(),
        }
    }

    /// True for a file (`IsOfType(StorageItemTypes.File)`).
    #[must_use]
    pub const fn is_file(&self) -> bool {
        matches!(self, Self::File(_))
    }

    /// True for a folder (`IsOfType(StorageItemTypes.Folder)`).
    #[must_use]
    pub const fn is_folder(&self) -> bool {
        matches!(self, Self::Folder(_))
    }

    /// The file, when this item is one.
    #[must_use]
    pub const fn as_file(&self) -> Option<&MediaFile> {
        match self {
            Self::File(file) => Some(file),
            Self::Folder(_) => None,
        }
    }

    /// The folder, when this item is one.
    #[must_use]
    pub const fn as_folder(&self) -> Option<&MediaFolder> {
        match self {
            Self::File(_) => None,
            Self::Folder(folder) => Some(folder),
        }
    }

    /// Consumes the item, returning the file when it is one.
    #[must_use]
    pub fn into_file(self) -> Option<MediaFile> {
        match self {
            Self::File(file) => Some(file),
            Self::Folder(_) => None,
        }
    }

    /// Consumes the item, returning the folder when it is one.
    #[must_use]
    pub fn into_folder(self) -> Option<MediaFolder> {
        match self {
            Self::File(_) => None,
            Self::Folder(folder) => Some(folder),
        }
    }
}

impl fmt::Display for StorageItem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.path())
    }
}

impl From<MediaFile> for StorageItem {
    fn from(file: MediaFile) -> Self {
        Self::File(file)
    }
}

impl From<MediaFolder> for StorageItem {
    fn from(folder: MediaFolder) -> Self {
        Self::Folder(folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_accessors_follow_dotnet_path_rules() {
        let file = MediaFile::new(r"C:\Music\TestArtist\AwesomeSong.mp3");
        assert_eq!(file.path(), r"C:\Music\TestArtist\AwesomeSong.mp3");
        assert_eq!(file.name(), "AwesomeSong.mp3");
        assert_eq!(file.display_name(), "AwesomeSong");
        assert_eq!(file.file_type(), ".mp3");
        assert_eq!(file.media_type(), MediaPlaybackType::Music);
        assert!(file.is_supported_audio() && file.is_supported());
        assert!(!file.is_supported_video() && !file.is_supported_subtitle());
        assert_eq!(file.to_string(), file.path());

        let posix = MediaFile::new("/tmp/media/archive.tar.gz");
        assert_eq!(posix.display_name(), "archive.tar");
        assert_eq!(posix.file_type(), ".gz");
        assert!(!posix.is_supported());
        assert_eq!(posix.media_type(), MediaPlaybackType::Unknown);
    }

    #[test]
    fn file_content_type_only_classifies_images() {
        assert_eq!(MediaFile::new("/tmp/photo.PNG").content_type(), Some("image/png"));
        assert_eq!(
            MediaFile::new("/tmp/photo.jpeg").content_type(),
            Some("image/jpeg")
        );
        assert_eq!(
            MediaFile::new("/tmp/photo.png").media_type(),
            MediaPlaybackType::Image
        );
        assert_eq!(MediaFile::new("/tmp/photo.png").content_type(), Some("image/png"));
        assert_eq!(MediaFile::new("/tmp/clip.mp4").content_type(), None);
        assert_eq!(
            MediaFile::new("/tmp/clip.mp4").media_type(),
            MediaPlaybackType::Video
        );
        assert_eq!(
            MediaFile::new("/tmp/list.m3u8").media_type(),
            MediaPlaybackType::Playlist
        );
        assert_eq!(
            MediaFile::new("/tmp/notes.txt").media_type(),
            MediaPlaybackType::Unknown
        );
    }

    #[test]
    fn dotfiles_and_trailing_dots_follow_get_file_name_without_extension() {
        assert_eq!(MediaFile::new("/tmp/.bashrc").display_name(), "");
        assert_eq!(MediaFile::new("/tmp/.bashrc").file_type(), ".bashrc");
        assert_eq!(MediaFile::new("/tmp/file.").display_name(), "file.");
        assert_eq!(MediaFile::new("/tmp/file.").file_type(), "");
        assert_eq!(MediaFile::new("/tmp/noext").display_name(), "noext");
        assert_eq!(MediaFile::new("").name(), "");
        assert_eq!(MediaFile::new("").display_name(), "");
    }

    #[test]
    fn folder_names_ignore_trailing_separators() {
        assert_eq!(MediaFolder::new("/tmp/music").name(), "music");
        assert_eq!(MediaFolder::new("/tmp/music/").name(), "music");
        assert_eq!(MediaFolder::new("/tmp/music///").name(), "music");
        assert_eq!(MediaFolder::new("/").name(), "");
        assert_eq!(MediaFolder::new("").name(), "");
        assert_eq!(MediaFolder::new(r"C:\Media\Videos\").name(), "Videos");
        assert_eq!(MediaFolder::new("/tmp/music/").path(), "/tmp/music/");
    }

    #[test]
    fn storage_item_exposes_the_union_surface() {
        let file = StorageItem::from(MediaFile::new("/tmp/clip.mkv"));
        assert!(file.is_file() && !file.is_folder());
        assert_eq!(file.name(), "clip.mkv");
        assert_eq!(file.path(), "/tmp/clip.mkv");
        assert_eq!(file.as_file().map(MediaFile::path), Some("/tmp/clip.mkv"));
        assert!(file.as_folder().is_none());
        assert!(file.clone().into_file().is_some());
        assert!(file.into_folder().is_none());

        let folder = StorageItem::from(MediaFolder::new("/tmp/media"));
        assert!(folder.is_folder() && !folder.is_file());
        assert_eq!(folder.name(), "media");
        assert!(folder.as_file().is_none());
        assert_eq!(folder.as_folder().map(MediaFolder::path), Some("/tmp/media"));
        assert!(folder.clone().into_folder().is_some());
        assert!(folder.into_file().is_none());
    }
}
