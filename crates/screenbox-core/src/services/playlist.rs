//! User playlists: persistence, append and M3U8 export (`PlaylistService`, P3-B4).
//!
//! Upstream `PlaylistService` is a thin layer over two collaborators: `IDatabaseService` stores a
//! [`PlaylistRecordDto`] and its items, and `IPlaylistThumbnailService` owns the collage cache that must be dropped
//! when a playlist is deleted. The port keeps that split and nothing else — the service holds no state.
//!
//! | Upstream | Port |
//! |---|---|
//! | `IPlaylistService` | [`PlaylistService`] (trait) |
//! | `PlaylistService` | [`DefaultPlaylistService`] |
//! | `SavePlaylistAsync` / `LoadPlaylistAsync` / `ListPlaylistsAsync` | same names, synchronous |
//! | `DeletePlaylistAsync` | same, DB delete then `delete_thumbnail` |
//! | `AddToPlaylistAsync(id, items)` | [`PlaylistService::add_to_playlist`] |
//! | `ExportPlaylistItemsAsync(items, file)` | [`PlaylistService::export_playlist_items`] + [`format_m3u8`] |
//! | `ImportPlaylistItemsAsync(file)` | **deferred** — it is `QueueService.ParseQueueAsync` (P4-B6) |
//!
//! # Why the import is not here
//!
//! Upstream's import is three lines that delegate to `IQueueService.ParseQueueAsync(StorageFile)`, which expands
//! any playlist/container through the media source factory. The port has no `QueueService` yet (it is 534 lines and
//! belongs to P4-B6), and inventing a seam for it here would give this service a dependency upstream does not have.
//! The import result is already reachable without it: `MediaSourceFactory::create` turns a `.m3u`/`.m3u8` path into
//! an `M3uPlaylistMediaSource`, whose `expand` returns the same `ExpandedMediaItem` list the queue would hold. P7-B5
//! calls that directly; P4-B6 owns the queue-level variant.
//!
//! # Export format (exact rules)
//!
//! `StringBuilder` + `AppendLine` produce this on Linux (upstream's `Environment.NewLine`):
//!
//! ```text
//! #EXTM3U\n
//! #EXTINF:<seconds>,<title>\n
//! <path>\n
//! ```
//!
//! - An item whose `Location` is blank/whitespace or exactly `about:blank` is skipped, header included only once.
//! - `seconds` is `(int)Math.Round(Duration.TotalSeconds)` when the duration is positive — banker's rounding
//!   (`round_ties_even`, so 0.5 s → 0 and 1.5 s → 2) — and `-1` otherwise (zero or negative).
//! - `title` is `item.Name` verbatim; a comma in it is not escaped (upstream does not escape either).
//! - `path` is `Uri.TryCreate(Location, Absolute)`'s `AbsoluteUri` when that succeeds, else the raw location. In
//!   the port that means: a rooted Windows drive path becomes `file:///C:/...` and a UNC path becomes
//!   `file://server/share/...`, both with `Uri`-style percent escapes; anything else (a POSIX path, a
//!   `file:`/`http(s):`/`rtsp:` URI) is written verbatim. Re-serialising an already-absolute URI would only change
//!   text .NET also leaves alone, and a POSIX path is not an absolute URI to `Uri.TryCreate` either, so both keep
//!   the input.
//! - The bytes are UTF-8 with no BOM (`Encoding.UTF8.GetBytes`; `FileIO.WriteBytesAsync` writes no preamble).

use std::fmt::Write as _;
use std::fs;
use std::sync::Arc;

use crate::media_source::path;
use crate::models::{MediaRecordSource, PlaylistRecordDto, RawMediaRecordDto};
use crate::runtime::errors::DatabaseError;
use crate::services::{DatabaseService, PlaylistThumbnailService};
use crate::time::{DateTimeOffset, TimeSpan};

/// The location upstream treats as "no media" when exporting (`about:blank`).
pub const ABOUT_BLANK: &str = "about:blank";

/// The line terminator `StringBuilder.AppendLine` uses on Linux (`Environment.NewLine`).
pub const NEWLINE: &str = "\n";

/// A failure reported by a [`PlaylistService`].
///
/// Upstream throws three different exception types; the port classifies them so a caller can tell "the user asked
/// for something impossible" from "the database failed" without matching on message text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlaylistServiceError {
    /// The playlist id was empty or whitespace (`ArgumentException` in `AddToPlaylistAsync`).
    #[error("playlist id must not be empty or whitespace")]
    BlankPlaylistId,
    /// No playlist with this id exists (`InvalidOperationException` in `AddToPlaylistAsync`).
    #[error("playlist '{0}' was not found")]
    PlaylistNotFound(String),
    /// The database rejected the operation.
    #[error(transparent)]
    Database(#[from] DatabaseError),
    /// The export file could not be written.
    #[error("failed to write playlist file: {0}")]
    Io(String),
}

/// User playlist persistence and export (`IPlaylistService`).
///
/// Every method is synchronous: the database layer is synchronous (P3-B1) and an export is one buffered write, so
/// the caller runs these on its blocking pool. `Send + Sync` because playlist pages load and save off the UI thread.
pub trait PlaylistService: Send + Sync + 'static {
    /// Saves (or replaces) a playlist and all its items (`SavePlaylistAsync`).
    fn save_playlist(&self, playlist: &PlaylistRecordDto) -> Result<(), PlaylistServiceError>;

    /// Loads one playlist with its items (`LoadPlaylistAsync`); `None` when the id is unknown.
    fn load_playlist(&self, id: &str) -> Result<Option<PlaylistRecordDto>, PlaylistServiceError>;

    /// Lists every playlist with its items, newest `last_updated` first (`ListPlaylistsAsync`).
    fn list_playlists(&self) -> Result<Vec<PlaylistRecordDto>, PlaylistServiceError>;

    /// Deletes a playlist, its items (cascade) and its cached collage (`DeletePlaylistAsync`).
    fn delete_playlist(&self, id: &str) -> Result<(), PlaylistServiceError>;

    /// Appends `items` to an existing playlist and saves it (`AddToPlaylistAsync`).
    ///
    /// - A blank id is [`PlaylistServiceError::BlankPlaylistId`]; an unknown id is
    ///   [`PlaylistServiceError::PlaylistNotFound`].
    /// - An empty `items` slice returns `Ok(())` **before** the playlist is loaded, so appending nothing to a
    ///   missing playlist is not an error — that is upstream's order.
    /// - Each item becomes a [`RawMediaRecordDto::from_media`] row and `last_updated` is set to now.
    ///
    /// Upstream skips `null` entries (`if (m is null) continue;`). A slice of `Arc`s cannot hold a null, so the
    /// port's callers filter their optional items before calling; the rule is vacuous here rather than lost. The
    /// `ArgumentNullException` for a null `items` list is vacuous for the same reason (a `&[T]` is never null), and
    /// an empty slice is the same early return upstream performs.
    fn add_to_playlist(
        &self,
        playlist_id: &str,
        items: &[Arc<dyn MediaRecordSource>],
    ) -> Result<(), PlaylistServiceError>;

    /// Writes `items` as an M3U8 file at `path` (`ExportPlaylistItemsAsync`).
    ///
    /// The file is created or truncated; the bytes are [`format_m3u8`]'s UTF-8 output. Upstream writes through a
    /// `StorageFile` handed back by the save picker; the port takes the resolved path (P2-B2 turns the picker result
    /// into a [`MediaFile`](crate::models::MediaFile) whose `path()` is passed here).
    fn export_playlist_items(
        &self,
        items: &[Arc<dyn MediaRecordSource>],
        path: &str,
    ) -> Result<(), PlaylistServiceError>;
}

/// Renders `items` in upstream's M3U8 format (`ExportPlaylistItemsAsync`'s `StringBuilder`).
///
/// Pure and allocation-bounded so the format can be golden-tested without touching the filesystem.
#[must_use]
pub fn format_m3u8(items: &[Arc<dyn MediaRecordSource>]) -> String {
    let mut text = String::from("#EXTM3U");
    text.push_str(NEWLINE);
    for item in items {
        let location = item.location();
        if location.trim().is_empty() || location == ABOUT_BLANK {
            continue;
        }
        let duration = item.duration();
        let seconds = if duration > TimeSpan::ZERO {
            // `(int)Math.Round(TotalSeconds)`: banker's rounding to an integer, then the cast. `as i32` saturates
            // where an out-of-range C# cast is undefined; the result is only reached by absurd durations.
            duration.as_secs_f64().round_ties_even() as i32
        } else {
            -1
        };
        let _ = write!(
            text,
            "#EXTINF:{seconds},{}{NEWLINE}{}{NEWLINE}",
            item.name(),
            export_location(location)
        );
    }
    text
}

/// The `path` line for a location (`Uri.TryCreate(Absolute)` → `AbsoluteUri`, else the raw text).
///
/// Two Windows forms are absolute URIs to .NET's `Uri` parser and are therefore rewritten: a drive path
/// (`C:\a` → `file:///C:/a`) and a UNC path (`\\server\share\a` → `file://server/share/a`). A POSIX path is not an
/// absolute URI (and `Uri` would read it as one only when it starts with `//`), and a `file:`/`http(s):`/`rtsp:` URI
/// is already in URI form, so those are written verbatim. The forward-slash spelling of a UNC path (`//server/share`)
/// is left alone for the same reason: whether .NET parses it as an absolute URI depends on the parser's
/// authority handling, and a playlist that wants URI form already has a `file:` scheme available.
fn export_location(location: &str) -> String {
    if path::is_windows_drive_path(location) && path::is_absolute_path(location) {
        windows_file_uri(location)
    } else if location.starts_with("\\\\") {
        unc_file_uri(location)
    } else {
        location.to_string()
    }
}

/// `new Uri(@"C:\Media\a b.mp3").AbsoluteUri` → `file:///C:/Media/a%20b.mp3`.
///
/// A drive path is a file URI to .NET's `Uri` parser (a one-letter scheme is treated as a drive on Windows), so an
/// exported Windows path is written in URI form. Characters outside the RFC 3986 unreserved set plus `/` and the
/// drive `:` are percent-encoded as UTF-8, which is what `Uri.AbsoluteUri` does for a path.
fn windows_file_uri(location: &str) -> String {
    let mut uri = String::from("file:///");
    push_escaped_uri_path(&mut uri, location, Some(1));
    uri
}

/// `new Uri(@"\\server\share\a b.mp3").AbsoluteUri` → `file://server/share/a%20b.mp3`.
///
/// The host is the first component; the rest is a path with no leading slash of its own.
fn unc_file_uri(location: &str) -> String {
    let mut uri = String::from("file:");
    push_escaped_uri_path(&mut uri, location, None);
    uri
}

/// Appends `path` with `\` → `/` and everything outside the URI path character set percent-encoded as UTF-8.
///
/// `keep_colon_at` is the character index whose `:` is kept (the drive colon in `C:\...`); every other colon is
/// escaped, as `Uri` does for a path segment.
fn push_escaped_uri_path(uri: &mut String, path: &str, keep_colon_at: Option<usize>) {
    for (index, character) in path.chars().enumerate() {
        match character {
            '\\' => uri.push('/'),
            ':' if Some(index) == keep_colon_at => uri.push(':'),
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '.' | '_' | '~' | '/' => uri.push(character),
            other => {
                let mut buffer = [0_u8; 4];
                for byte in other.encode_utf8(&mut buffer).bytes() {
                    let _ = write!(uri, "%{byte:02X}");
                }
            }
        }
    }
}

/// The core [`PlaylistService`] implementation.
///
/// Upstream's constructor also takes `IQueueService`, which only the deferred import uses; the port's constructor
/// therefore takes the two collaborators it actually calls.
#[derive(Clone)]
pub struct DefaultPlaylistService {
    database: Arc<dyn DatabaseService>,
    thumbnails: Arc<dyn PlaylistThumbnailService>,
}

impl DefaultPlaylistService {
    /// Creates the service over the database and the collage cache.
    #[must_use]
    pub fn new(database: Arc<dyn DatabaseService>, thumbnails: Arc<dyn PlaylistThumbnailService>) -> Self {
        Self { database, thumbnails }
    }
}

impl PlaylistService for DefaultPlaylistService {
    fn save_playlist(&self, playlist: &PlaylistRecordDto) -> Result<(), PlaylistServiceError> {
        self.database.save_playlist(playlist)?;
        Ok(())
    }

    fn load_playlist(&self, id: &str) -> Result<Option<PlaylistRecordDto>, PlaylistServiceError> {
        Ok(self.database.load_playlist(id)?)
    }

    fn list_playlists(&self) -> Result<Vec<PlaylistRecordDto>, PlaylistServiceError> {
        Ok(self.database.list_playlists()?)
    }

    fn delete_playlist(&self, id: &str) -> Result<(), PlaylistServiceError> {
        // The DB delete comes first: a failure there must not drop a collage that still has a playlist behind it.
        self.database.delete_playlist(id)?;
        self.thumbnails.delete_thumbnail(id);
        Ok(())
    }

    fn add_to_playlist(
        &self,
        playlist_id: &str,
        items: &[Arc<dyn MediaRecordSource>],
    ) -> Result<(), PlaylistServiceError> {
        if playlist_id.trim().is_empty() {
            return Err(PlaylistServiceError::BlankPlaylistId);
        }
        if items.is_empty() {
            return Ok(());
        }
        let mut playlist = self
            .database
            .load_playlist(playlist_id)?
            .ok_or_else(|| PlaylistServiceError::PlaylistNotFound(playlist_id.to_string()))?;
        playlist
            .items
            .extend(items.iter().map(|item| RawMediaRecordDto::from_media(&**item)));
        playlist.last_updated = DateTimeOffset::now();
        self.database.save_playlist(&playlist)?;
        Ok(())
    }

    fn export_playlist_items(
        &self,
        items: &[Arc<dyn MediaRecordSource>],
        path: &str,
    ) -> Result<(), PlaylistServiceError> {
        fs::write(path, format_m3u8(items).into_bytes())
            .map_err(|error| PlaylistServiceError::Io(error.to_string()))
    }
}

impl std::fmt::Debug for DefaultPlaylistService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DefaultPlaylistService")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rooted_windows_drive_path_becomes_a_file_uri() {
        assert_eq!(
            export_location(r"C:\Media\My Song.mp3"),
            "file:///C:/Media/My%20Song.mp3"
        );
        assert_eq!(export_location(r"d:\a\b#c.flac"), "file:///d:/a/b%23c.flac");
    }

    #[test]
    fn paths_and_absolute_uris_are_written_verbatim() {
        assert_eq!(export_location("/tmp/a b.mp3"), "/tmp/a b.mp3");
        assert_eq!(
            export_location("https://example.com/test.mp3"),
            "https://example.com/test.mp3"
        );
        assert_eq!(export_location("file:///tmp/x.mp3"), "file:///tmp/x.mp3");
        assert_eq!(export_location(r"C:relative.mp3"), r"C:relative.mp3");
        assert_eq!(export_location("//server/share/a.mp3"), "//server/share/a.mp3");
    }

    #[test]
    fn a_unc_path_becomes_a_file_uri_with_the_server_as_host() {
        assert_eq!(
            export_location(r"\\server\share\My Song.mp3"),
            "file://server/share/My%20Song.mp3"
        );
        assert_eq!(export_location(r"\\nas\media\a.flac"), "file://nas/media/a.flac");
    }

    #[test]
    fn percent_escapes_encode_utf8() {
        assert_eq!(
            export_location(r"C:\Música\♪.flac"),
            "file:///C:/M%C3%BAsica/%E2%99%AA.flac"
        );
    }
}
