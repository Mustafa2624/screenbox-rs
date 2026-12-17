//! Linux filesystem integration: XDG paths, pickers, the OS shell and [`FsFilesService`] (P2-B2).
//!
//! This module replaces WinRT's storage layer. Upstream reaches the filesystem through `StorageFile`,
//! `StorageFolder`, `StorageApplicationPermissions` and the shell pickers; the port reaches it through paths and
//! three small boundaries:
//!
//! | Concern | Module |
//! |---|---|
//! | XDG data/config/cache/pictures layout, DB and cache paths | [`paths`] |
//! | Open/save/folder dialogs | [`picker`] |
//! | File manager, "open with" | [`shell`] |
//! | Folder listing and neighbouring-file queries | [`query`] |
//! | The service itself | [`service`] |
//!
//! The contract lives in `screenbox_core::services::{FilesService, QueryOptions, ...}` so the core stays free of
//! OS code; [`service::FsFilesService`] is the implementation the composition root registers for
//! `IFilesService`.
//!
//! # Storage model
//!
//! `screenbox_core::models::{MediaFile, MediaFolder, StorageItem}` are the port's `StorageFile`/`StorageFolder`/
//! `IStorageItem`: a path plus derived name/extension/content-type. There is no capability object, no MRU list and
//! no future-access token; a token is a path (see [`service`] and the contract docs).
//!
//! # What is intentionally different
//!
//! - **Pickers are a chooser, not a grant.** A portal dialog returns a path; the path is all the permission there is.
//! - **No `StorageFile` cache.** Paths are cheap to copy, so `FileMediaSource` needs no weak/pinned handle
//!   (dropped in P2-B1).
//! - **`ContentType` is the image subset only.** Only `image*` affects classification; the full manifest MIME table
//!   lives in `screenbox-app` for display.
//! - **No shell namespace.** A folder listing is `readdir` plus the supported-format filter, sorted by name.

pub mod paths;
pub mod picker;
pub mod query;
pub mod service;
pub mod shell;

pub use paths::XdgDirs;
pub use picker::{FakePicker, FilePicker, PickerCall, PickerRequest, RfdPicker, SaveRequest};
pub use query::DirectoryQuery;
pub use service::{FsFilesService, is_resolvable_path, path_uri};
pub use shell::{DesktopShell, FakeShell, ShellError, ShellInvocation, ShellRequest, SystemShell, file_uri};
