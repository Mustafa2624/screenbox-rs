//! Legacy JSON playlist import and cleanup (`TryImportLegacyPlaylistsAsync`, `TryDeleteLegacyMigrationArtifacts`).
//!
//! Before the SQLite database existed, upstream stored playlists as one JSON file per playlist in a `Playlists/`
//! folder inside the app's local data folder, plus two binary library caches (`songs.bin`, `videos.bin`). A fresh
//! database imports the JSON files once, then deletes the legacy artifacts. The import runs inside the schema
//! transaction and is skipped as soon as the `playlists` table has any row — including one restored from
//! corruption salvage, so a user with real playlists is never overwritten by stale legacy files.
//!
//! The JSON is the `PlaylistRecordDto` contract (`System.Text.Json`, PascalCase, no comments) which the port's
//! serde model already matches; see `models/dto.rs`.

use std::path::Path;

use rusqlite::Connection;
use screenbox_core::models::PlaylistRecordDto;
use screenbox_core::time::DateTimeOffset;

use crate::schema::{self, SchemaError};

/// Name of the legacy playlist folder inside the database folder (`LegacyPlaylistsFolderName`).
pub(crate) const LEGACY_PLAYLISTS_FOLDER_NAME: &str = "Playlists";

/// Legacy binary cache files deleted after a successful migration (`LegacyLocalFileNames`).
pub(crate) const LEGACY_LOCAL_FILE_NAMES: [&str; 2] = ["songs.bin", "videos.bin"];

/// Imports `Playlists/*.json` into the `playlists`/`playlist_items` tables if the database has no playlists yet.
///
/// Returns `true` when legacy cleanup may proceed: either there was nothing to import (the table already has
/// rows, the folder is missing, or it holds no JSON files), or every file imported cleanly. Returns `false` when
/// any file failed to read or deserialize, or had a blank id — the good files are still imported (upstream does
/// not roll back partial success) but the legacy files are kept so the failed ones are not lost.
pub(crate) fn import_legacy_playlists(
    connection: &Connection,
    db_folder: &Path,
) -> Result<bool, SchemaError> {
    if schema::table_has_rows(connection, "playlists").map_err(SchemaError::from)? {
        return Ok(true);
    }

    let playlists_dir = db_folder.join(LEGACY_PLAYLISTS_FOLDER_NAME);
    let json_files = match list_json_files(&playlists_dir) {
        Ok(Some(files)) => files,
        // The folder does not exist: nothing to migrate, and legacy bin files (if any) can be cleaned up.
        Ok(None) => return Ok(true),
        Err(error) => {
            tracing::warn!(error = %error, "failed to enumerate legacy playlist files");
            return Ok(false);
        }
    };
    if json_files.is_empty() {
        return Ok(true);
    }

    let mut has_import_failure = false;
    for file_path in json_files {
        let json = match std::fs::read_to_string(&file_path) {
            Ok(json) => json,
            Err(error) => {
                tracing::error!(
                    error = %error,
                    file_type = file_path.extension().and_then(|e| e.to_str()).unwrap_or(""),
                    "failed to read legacy playlist file"
                );
                has_import_failure = true;
                continue;
            }
        };
        let playlist: PlaylistRecordDto = match serde_json::from_str(&json) {
            Ok(playlist) => playlist,
            Err(error) => {
                tracing::error!(
                    error = %error,
                    file_type = file_path.extension().and_then(|e| e.to_str()).unwrap_or(""),
                    "failed to deserialize legacy playlist file"
                );
                has_import_failure = true;
                continue;
            }
        };
        if playlist.id.trim().is_empty() {
            has_import_failure = true;
            continue;
        }

        write_imported_playlist(connection, &playlist).map_err(SchemaError::from)?;
    }

    Ok(!has_import_failure)
}

/// Writes one imported legacy playlist with its items (`TryImportLegacyPlaylistsAsync` body).
///
/// Blank display names fall back to the id; a `default` `LastUpdated` (0001-01-01) becomes now instead of being
/// stored as zero ticks, since the list is ordered newest-first and a zero timestamp would bury the playlist.
/// Blank item paths are skipped, but the `sort_order` written for an item is its original index — a skipped item
/// leaves a gap, matching upstream's `for (int i = 0; ...)` with `continue`.
fn write_imported_playlist(
    connection: &Connection,
    playlist: &PlaylistRecordDto,
) -> Result<(), rusqlite::Error> {
    let display_name = if playlist.display_name.trim().is_empty() {
        playlist.id.as_str()
    } else {
        playlist.display_name.as_str()
    };
    let last_updated = if playlist.last_updated == DateTimeOffset::MIN {
        DateTimeOffset::now().utc_ticks()
    } else {
        playlist.last_updated.utc_ticks()
    };

    connection.execute(
        "INSERT OR REPLACE INTO playlists (id, display_name, last_updated) VALUES (?1, ?2, ?3);",
        rusqlite::params![playlist.id, display_name, last_updated],
    )?;
    connection.execute(
        "DELETE FROM playlist_items WHERE playlist_id = ?1;",
        rusqlite::params![playlist.id],
    )?;

    for (index, item) in playlist.items.iter().enumerate() {
        if item.path.trim().is_empty() {
            continue;
        }
        let order = i64::try_from(index).unwrap_or(i64::MAX);
        connection.execute(
            "INSERT INTO playlist_items (playlist_id, path, sort_order) VALUES (?1, ?2, ?3);",
            rusqlite::params![playlist.id, item.path, order],
        )?;
    }
    Ok(())
}

/// Lists the `*.json` files in `folder`, or `Ok(None)` when the folder does not exist.
///
/// Upstream's `Directory.GetFiles(dir, "*.json")` matches the extension case-insensitively on Windows and has no
/// specified order. The port matches `.json` case-insensitively (same set of files) and sorts by file name so a
/// run's import order is deterministic. Enumeration errors are returned for the caller to log and retry next
/// startup, matching the `IOException`/`UnauthorizedAccessException` catch.
fn list_json_files(folder: &Path) -> std::io::Result<Option<Vec<std::path::PathBuf>>> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_json = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
        if is_json {
            files.push(path);
        }
    }
    files.sort();
    Ok(Some(files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_folder_is_not_an_error() {
        let missing = std::env::temp_dir().join("screenbox-db-no-such-legacy-folder");
        assert!(matches!(list_json_files(&missing), Ok(None)));
    }
}
