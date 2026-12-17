//! Media sources and playlist expansion (`Screenbox.Core/MediaSources`).
//!
//! Upstream's media-source vocabulary is a set of interfaces and three classes. The port keeps the shape but
//! adapts the platform-specific parts:
//!
//! | Upstream | Rust |
//! |---|---|
//! | `IMediaSource` | [`MediaSource`] trait (`location`, `name`, `media_type`) |
//! | `IFileMediaSource` | [`MediaSource::as_file`] → `&FileMediaSource` (the m3u implementation is also a file source) |
//! | `IUriMediaSource` | [`MediaSource::as_uri`] → `&UriMediaSource` |
//! | `IExpandableMediaSource` | [`ExpandableMediaSource`] trait + [`MediaSource::as_expandable`] |
//! | `IMediaSourceFactory` | [`MediaSourceFactory`] trait + [`DefaultMediaSourceFactory`] |
//! | `FileMediaSource` / `UriMediaSource` / `M3uPlaylistMediaSource` | structs of the same names |
//! | `ExpandedMediaItem` | [`ExpandedMediaItem`] |
//!
//! ## WinRT storage handles
//!
//! Upstream's `IFileMediaSource` also exposes a WinRT `StorageFile` cache (`TryGetStorageFile`,
//! `UpdateStorageFile`, `ReleaseStorageFile`) whose weak/pinned lifetime optimises the COM proxy. Linux files are
//! plain paths: there is no proxy to pin, and the path is always available on [`FileMediaSource::path`]. Those
//! three methods (and the four GC-pinning tests in `MediaSourceTests`) are intentionally not ported; [`Token`]
//! remains as an opaque `Option<String>` persistence field for MRU/settings compatibility, and path-based file
//! resolution arrives with the filesystem service in P2-B2.
//!
//! [`Token`]: FileMediaSource::token
//!
//! ## Synchronous expansion with an injected reader
//!
//! `IExpandableMediaSource.ExpandAsync` becomes [`ExpandableMediaSource::expand`], which is synchronous. Rust has
//! no ambient async runtime in the core, and callers (the queue and coordinators) already run parsing off the UI
//! thread. The playlist bytes come from a [`PlaylistReader`] injected into the factory/source, so `screenbox-core`
//! stays I/O-free and tests can supply content in memory; `screenbox-media` provides the filesystem implementation.
//! Cancellation returns [`MediaSourceError::Cancelled`] (upstream throws `OperationCanceledException`); every
//! other failure follows upstream: an unreadable playlist, an HLS manifest or an unusable entry yields an empty
//! list / skips the entry rather than an error.
//!
//! ## Path and URI conventions
//!
//! Upstream runs on Windows, and its tests feed `C:\...` paths. The path helpers treat both `/` and `\` as
//! separators on every host, so `C:\Music\AwesomeSong.mp3` yields name `AwesomeSong.mp3` and type `.mp3` on
//! Linux too.
//!
//! - A Windows drive path (`C:\...`, `C:/...`, `C:...`, legacy `C|/...`) and a POSIX absolute path (`/tmp/...`)
//!   are file paths, not URIs.
//! - An absolute URI with any other scheme (`https://...`, `rtsp://...`, `about:blank`) is a [`UriMediaSource`];
//!   `location` is the original string and `name` is the last path segment, percent-decoded, or empty for opaque
//!   URIs.
//! - A `file:` URI becomes a file path. Percent escapes are decoded. A drive-letter file URI
//!   (`file:///C:/Media/Track01.flac`) is normalized to Windows form (`C:\Media\Track01.flac`), matching the
//!   upstream `Uri.LocalPath` assertion; other local paths keep `/`. A non-local authority (`file://host/share`)
//!   becomes a UNC path.
//!
//! Reference equality in C# (used to compare media sources) maps to `Arc::ptr_eq` on the `Arc<dyn MediaSource>`
//! handles; source types deliberately do not implement value equality.

mod expanded;
mod factory;
mod file;
mod m3u;
pub mod path;
mod uri;

use std::fmt;
use std::sync::Arc;

use crate::enums::MediaPlaybackType;
use crate::helpers::CancellationToken;

pub use expanded::ExpandedMediaItem;
pub use factory::{DefaultMediaSourceFactory, MediaSourceFactory};
pub use file::FileMediaSource;
pub use m3u::M3uPlaylistMediaSource;
pub use uri::{UriMediaSource, is_non_file_uri};

/// Converts a location to the local path it names, when it names one.
///
/// - A Windows drive path (`C:\...`) is already a path and is returned unchanged.
/// - A `file:` URI is decoded; a Windows drive file URI becomes Windows form.
/// - Anything else — a relative path, a non-file URI — is returned unchanged, because the caller's next step is
///   "treat this as a path", which is only wrong for a URI the caller would not have asked about.
///
/// This is the conversion a file service needs when a dropped item or a command-line argument arrives as a URI.
/// [`MediaSourceError::InvalidUri`] is returned only for a malformed `file:` URI.
pub fn local_path_for(location: &str) -> Result<String, MediaSourceError> {
    if path::is_windows_drive_path(location) {
        return Ok(location.to_string());
    }
    match uri::split_scheme(location) {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("file") && !rest.is_empty() => {
            uri::file_uri_to_path(location)
        }
        _ => Ok(location.to_string()),
    }
}

/// A media source's identity and intrinsic capabilities (`IMediaSource`).
pub trait MediaSource: fmt::Debug + fmt::Display + Send + Sync {
    /// The canonical location or identifier, e.g. a file path or URI string (`Location`).
    fn location(&self) -> &str;

    /// The display name, e.g. a file name including its extension or the last URI path segment (`Name`).
    fn name(&self) -> &str;

    /// The inferred playback type (`MediaType`).
    fn media_type(&self) -> MediaPlaybackType;

    /// Borrows this source as a file-backed source (`IFileMediaSource`); the m3u source is file-backed too.
    fn as_file(&self) -> Option<&FileMediaSource> {
        None
    }

    /// Borrows this source as a URI-backed source (`IUriMediaSource`).
    fn as_uri(&self) -> Option<&UriMediaSource> {
        None
    }

    /// Borrows this source as an expandable playlist/container (`IExpandableMediaSource`).
    fn as_expandable(&self) -> Option<&dyn ExpandableMediaSource> {
        None
    }
}

/// A source that expands into child media items (`IExpandableMediaSource`).
///
/// Upstream returns `Task<IReadOnlyList<ExpandedMediaItem>>`; the port is synchronous and uses the reader the
/// source was built with.
pub trait ExpandableMediaSource: MediaSource {
    /// Expands the container into its child media sources.
    ///
    /// Returns an empty vector for an unreadable playlist, an HLS manifest or a playlist with no usable entries,
    /// mirroring upstream; cancellation is the only error.
    fn expand(
        &self,
        cancellation_token: &CancellationToken,
    ) -> Result<Vec<ExpandedMediaItem>, MediaSourceError>;
}

/// Supplies the raw bytes of playlist files to [`M3uPlaylistMediaSource::expand`].
///
/// Implementations live outside the core (the Linux filesystem one is in `screenbox-media`); the port only needs
/// "read this path or report it unavailable", mirroring `FilesService.ResolveFileAsync` + the direct path
/// fallback in upstream `M3uPlaylistMediaSource`.
pub trait PlaylistReader: Send + Sync {
    /// Reads the whole playlist at `path`, or `None` when it does not exist or cannot be read.
    fn read_playlist(&self, path: &str) -> Option<Vec<u8>>;
}

/// Errors from constructing or expanding a media source.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MediaSourceError {
    /// The location argument was empty or whitespace (upstream `ArgumentException.ThrowIfNullOrWhiteSpace`).
    #[error("media source location must not be empty")]
    EmptyLocation,
    /// A URI argument was not a valid absolute URI.
    #[error("invalid media URI: {0}")]
    InvalidUri(String),
    /// Expansion was cancelled through its [`CancellationToken`].
    #[error("media source expansion was cancelled")]
    Cancelled,
}

/// Type alias for a shared media source. Downstream code stores sources behind `Arc<dyn MediaSource>`, which
/// gives the reference identity the C# classes have.
pub type SharedMediaSource = Arc<dyn MediaSource>;
