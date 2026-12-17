//! Media-source construction (`MediaSourceFactory`).

use std::sync::Arc;

use super::uri;
use super::{FileMediaSource, MediaSource, MediaSourceError, PlaylistReader, UriMediaSource};
use super::{M3uPlaylistMediaSource, path};

/// Creates media sources from paths or URIs (`IMediaSourceFactory`).
///
/// Upstream also has `Create(StorageFile)`; on Linux files are paths, so [`Self::create`] covers both file paths
/// and URIs and [`Self::create_uri`] corresponds to `Create(Uri)`.
pub trait MediaSourceFactory: Send + Sync {
    /// Creates a source from a path or URI (`Create(string)`).
    ///
    /// - An absolute non-file URI becomes a [`UriMediaSource`].
    /// - A `file:` URI becomes a path and then a file/playlist source.
    /// - A `.m3u`/`.m3u8` path (case-insensitive) becomes an [`M3uPlaylistMediaSource`].
    /// - Everything else becomes a [`FileMediaSource`].
    ///
    /// Returns [`MediaSourceError::EmptyLocation`] for an empty or whitespace-only string.
    fn create(&self, path_or_uri: &str) -> Result<Arc<dyn MediaSource>, MediaSourceError>;

    /// Creates a source from a URI string (`Create(Uri)`).
    ///
    /// A `file:` URI becomes a file/playlist source; other absolute URIs become a [`UriMediaSource`]. Windows
    /// drive paths are accepted as file URIs. Returns [`MediaSourceError::InvalidUri`] for anything that is not
    /// an absolute URI (or a drive path).
    fn create_uri(&self, uri: &str) -> Result<Arc<dyn MediaSource>, MediaSourceError>;
}

/// The core [`MediaSourceFactory`] implementation (`MediaSourceFactory` upstream).
///
/// The upstream constructor takes `IFilesService` for reading playlists; the port takes only the
/// [`PlaylistReader`] capability it actually uses, so the core stays I/O-free.
#[derive(Clone)]
pub struct DefaultMediaSourceFactory {
    reader: Arc<dyn PlaylistReader>,
}

impl DefaultMediaSourceFactory {
    /// Creates a factory whose playlist sources read through `reader`.
    #[must_use]
    pub fn new(reader: Arc<dyn PlaylistReader>) -> Self {
        Self { reader }
    }

    fn create_file(&self, path: &str) -> Arc<dyn MediaSource> {
        create_file(path, &self.reader)
    }
}

impl MediaSourceFactory for DefaultMediaSourceFactory {
    fn create(&self, path_or_uri: &str) -> Result<Arc<dyn MediaSource>, MediaSourceError> {
        create_source(path_or_uri, &self.reader)
    }

    fn create_uri(&self, uri: &str) -> Result<Arc<dyn MediaSource>, MediaSourceError> {
        if uri.trim().is_empty() {
            return Err(MediaSourceError::EmptyLocation);
        }
        if path::is_windows_drive_path(uri) {
            return Ok(self.create_file(uri));
        }
        let Some((scheme, rest)) = uri::split_scheme(uri) else {
            return Err(MediaSourceError::InvalidUri(uri.to_string()));
        };
        if rest.is_empty() {
            return Err(MediaSourceError::InvalidUri(uri.to_string()));
        }
        if scheme.eq_ignore_ascii_case("file") {
            let path = uri::file_uri_to_path(uri)?;
            Ok(self.create_file(&path))
        } else {
            Ok(Arc::new(UriMediaSource::new(uri)?))
        }
    }
}

fn is_m3u_extension(extension: &str) -> bool {
    extension.eq_ignore_ascii_case(".m3u") || extension.eq_ignore_ascii_case(".m3u8")
}

fn create_file(path: &str, reader: &Arc<dyn PlaylistReader>) -> Arc<dyn MediaSource> {
    if is_m3u_extension(path::extension(path)) {
        Arc::new(M3uPlaylistMediaSource::new(path, Arc::clone(reader)))
    } else {
        Arc::new(FileMediaSource::new(path))
    }
}

/// Shared creation logic used by the factory and by playlist expansion for child sources.
pub(crate) fn create_source(
    path_or_uri: &str,
    reader: &Arc<dyn PlaylistReader>,
) -> Result<Arc<dyn MediaSource>, MediaSourceError> {
    if path_or_uri.trim().is_empty() {
        return Err(MediaSourceError::EmptyLocation);
    }
    if path::is_windows_drive_path(path_or_uri) {
        return Ok(create_file(path_or_uri, reader));
    }
    if let Some((scheme, rest)) = uri::split_scheme(path_or_uri)
        && !rest.is_empty()
    {
        if scheme.eq_ignore_ascii_case("file") {
            let path = uri::file_uri_to_path(path_or_uri)?;
            return Ok(create_file(&path, reader));
        }
        return Ok(Arc::new(UriMediaSource::new(path_or_uri)?));
    }
    Ok(create_file(path_or_uri, reader))
}
