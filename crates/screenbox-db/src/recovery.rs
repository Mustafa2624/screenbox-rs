//! Corruption recovery: salvage durable playlists, quarantine the corrupt file, recreate a fresh database.
//!
//! Ported from `DatabaseService.Schema.cs`: `TrySalvagePlaylists`, `QuarantineCorruptDatabase`,
//! `RecoverCorruptDatabaseAsync` and `RestorePlaylists`. Only reached for SQLite error codes 11 or 26 (see
//! [`crate::schema::SchemaError`]); the recovery flow is deliberately the only code allowed to delete the database
//! file.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, Row};
use screenbox_core::models::RawMediaRecordDto;
use screenbox_core::runtime::errors::DatabaseError;
use screenbox_core::time::{DateTimeOffset, MAX_UTC_TICKS};

use crate::error;
use crate::init::{self, BUSY_TIMEOUT, Database, OPEN_FLAGS};
use crate::migrate_legacy;
use crate::schema::{self, CURRENT_DURABLE_SCHEMA_VERSION, SchemaError};

/// Suffix the corrupt database is moved to (`CorruptBackupSuffix`).
pub(crate) const CORRUPT_BACKUP_SUFFIX: &str = ".corrupt";

/// Runs the full recovery flow.
///
/// Steps, in the order upstream performs them:
/// 1. salvage playlist rows from the corrupt file, read-only, best effort;
/// 2. quarantine the file (`screenbox.db` → `screenbox.db.corrupt`, or a timestamped name if that fails) and
///    remove its `-wal`/`-shm` sidecars;
/// 3. create a brand-new database with all six tables and `user_version = 1`;
/// 4. restore the salvaged playlists, or import the legacy JSON playlists when nothing was salvageable;
/// 5. delete the legacy artifacts if the import completed cleanly.
///
/// An I/O failure in step 2 (the corrupt file cannot be moved) propagates: the caller must be able to keep the
/// original bytes and retry, and the corrupt-database tests assert exactly that. A fresh database is never
/// created until the corrupt file has been moved out of the way.
pub(crate) fn recover(database: &Database) -> Result<(), DatabaseError> {
    let db_path = database.db_path();
    let salvaged = try_salvage_playlists(db_path);
    quarantine_corrupt_database(db_path)
        .map_err(|e| error::initialize_io("could not quarantine the corrupt database file", &e))?;

    let migration_complete = create_and_restore(database, &salvaged)?;

    if migration_complete {
        database.delete_legacy_artifacts();
    }
    Ok(())
}

/// One salvaged playlist: its row plus the item paths in their original order.
struct SalvagedPlaylist {
    id: String,
    display_name: String,
    last_updated: DateTimeOffset,
    items: Vec<RawMediaRecordDto>,
}

/// Reads what is still readable from the corrupt file (`TrySalvagePlaylists`).
///
/// The connection is read-only: recovery must not write to a file it is about to quarantine. Each row is read
/// defensively so one damaged value skips only that row. A query that fails outright still yields whatever rows
/// arrived before the failure, as upstream's `while (reader.Read())` loop does when the exception is caught
/// outside it.
fn try_salvage_playlists(db_path: &Path) -> Vec<SalvagedPlaylist> {
    if !db_path.exists() {
        return Vec::new();
    }

    let connection = match init::open_read_only(db_path) {
        Ok(connection) => connection,
        Err(e) => {
            tracing::warn!(error = %e, "failed to open corrupt database for playlist salvage");
            return Vec::new();
        }
    };

    // Phase 1: playlist rows. Duplicate ids keep the first; blank ids are skipped; blank names become the id.
    let mut by_id: HashMap<String, SalvagedPlaylist> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    if let Err(e) = read_playlist_rows(&connection, &mut by_id, &mut order) {
        tracing::warn!(error = %e, "failed to read all playlist rows from corrupt database");
    }
    if by_id.is_empty() {
        return Vec::new();
    }

    // Phase 2: item rows for the surviving playlists, grouped by playlist id.
    let mut items_by_playlist: HashMap<String, Vec<(String, i64, i64)>> = HashMap::new();
    if let Err(e) = read_playlist_item_rows(&connection, &by_id, &mut items_by_playlist) {
        tracing::warn!(error = %e, "failed to read all playlist item rows from corrupt database");
    }

    // Rebuild each playlist's item list in the order upstream sorts it: `sort_order`, then row id.
    let mut salvaged = Vec::with_capacity(order.len());
    for id in order {
        let Some(mut playlist) = by_id.remove(&id) else {
            continue;
        };
        if let Some(mut rows) = items_by_playlist.remove(&id) {
            rows.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)));
            playlist.items = rows
                .into_iter()
                .map(|(path, _, _)| RawMediaRecordDto {
                    path,
                    ..RawMediaRecordDto::default()
                })
                .collect();
        }
        salvaged.push(playlist);
    }
    salvaged
}

/// Reads `SELECT id, display_name, last_updated FROM playlists;`, appending in table order to `by_id`/`order`.
fn read_playlist_rows(
    connection: &Connection,
    by_id: &mut HashMap<String, SalvagedPlaylist>,
    order: &mut Vec<String>,
) -> Result<(), rusqlite::Error> {
    let mut statement = connection.prepare("SELECT id, display_name, last_updated FROM playlists;")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        // A NULL id is skipped (`reader.IsDBNull(0)`); a non-text value cannot be a valid id.
        let Some(id) = string_value(row, 0) else {
            continue;
        };
        if id.trim().is_empty() || by_id.contains_key(&id) {
            continue;
        }

        // `TryReadString`: NULL, wrong type or invalid UTF-8 yields `None`, which falls back to the id.
        let display_name = match string_value(row, 1) {
            Some(name) if !name.trim().is_empty() => name,
            _ => id.clone(),
        };
        let last_updated = read_utc_timestamp(row, 2);

        order.push(id.clone());
        by_id.insert(
            id.clone(),
            SalvagedPlaylist {
                id,
                display_name,
                last_updated,
                items: Vec::new(),
            },
        );
    }
    Ok(())
}

/// Reads `SELECT playlist_id, path, sort_order, id FROM playlist_items;` for the surviving playlists.
fn read_playlist_item_rows(
    connection: &Connection,
    by_id: &HashMap<String, SalvagedPlaylist>,
    items_by_playlist: &mut HashMap<String, Vec<(String, i64, i64)>>,
) -> Result<(), rusqlite::Error> {
    let mut statement =
        connection.prepare("SELECT playlist_id, path, sort_order, id FROM playlist_items;")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let Some(playlist_id) = string_value(row, 0) else {
            continue;
        };
        let Some(path) = string_value(row, 1) else {
            continue;
        };
        if playlist_id.trim().is_empty() || path.trim().is_empty() || !by_id.contains_key(&playlist_id) {
            continue;
        }

        // `TryReadInt64OrDefault`: NULL or non-integer becomes `i64::MAX`, so the row sorts last.
        let sort_order = int64_or(row, 2, i64::MAX);
        let row_id = int64_or(row, 3, i64::MAX);
        items_by_playlist
            .entry(playlist_id)
            .or_default()
            .push((path, sort_order, row_id));
    }
    Ok(())
}

/// A text column: `None` for NULL, any non-text storage class, or invalid UTF-8 (the errors `TryReadString`
/// catches as `InvalidCastException`/`FormatException`).
fn string_value(row: &Row<'_>, index: usize) -> Option<String> {
    match row.get_ref(index).ok()? {
        ValueRef::Text(bytes) => std::str::from_utf8(bytes).ok().map(str::to_owned),
        _ => None,
    }
}

/// An integer column, or `default` for NULL or any non-integer value (`TryReadInt64OrDefault`).
fn int64_or(row: &Row<'_>, index: usize, default: i64) -> i64 {
    match row.get_ref(index) {
        Ok(ValueRef::Integer(value)) => value,
        _ => default,
    }
}

/// Reads `last_updated` as UTC ticks, falling back to now for NULL, out-of-range or wrong-typed values
/// (`TryReadUtcTimestamp`).
///
/// The range check is the .NET `DateTimeOffset` one (`0..=MAX_UTC_TICKS`); the partially corrupt test writes
/// `-1`, which lands here and becomes the current instant.
fn read_utc_timestamp(row: &Row<'_>, index: usize) -> DateTimeOffset {
    let ticks = int64_or(row, index, -1);
    if !(0..=MAX_UTC_TICKS).contains(&ticks) {
        return DateTimeOffset::now();
    }
    DateTimeOffset::from_utc_ticks(ticks, 0).unwrap_or_else(|_| DateTimeOffset::now())
}

/// Moves the corrupt database out of the way and removes its WAL sidecars (`QuarantineCorruptDatabase`).
///
/// The first attempt overwrites any previous `screenbox.db.corrupt` (upstream passes `overwrite: true`). If that
/// fails, a timestamped `screenbox.db.corrupt.<UtcTicks>` is tried without overwriting. Failure of *both* is
/// returned so the caller keeps the original file: the corrupt bytes are never deleted when the quarantine move
/// cannot complete.
///
/// Sidecars are removed only after the main file was moved; a failure to delete them is logged, not fatal.
pub(crate) fn quarantine_corrupt_database(db_path: &Path) -> io::Result<()> {
    if db_path.exists() {
        let corrupt_backup = backup_path(db_path);
        if let Err(first_error) = std::fs::rename(db_path, &corrupt_backup) {
            tracing::warn!(
                error = %first_error,
                backup = %corrupt_backup.display(),
                "failed to overwrite corrupt database backup; trying timestamped backup"
            );
            let fallback = format!(
                "{}.{}",
                corrupt_backup.to_string_lossy(),
                DateTimeOffset::now().utc_ticks()
            );
            std::fs::rename(db_path, PathBuf::from(fallback))?;
        }
    }

    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", db_path.to_string_lossy()));
        if sidecar.exists()
            && let Err(e) = std::fs::remove_file(&sidecar)
        {
            tracing::warn!(
                file = %sidecar.display(),
                error = %e,
                "failed to delete database sidecar file"
            );
        }
    }
    Ok(())
}

/// The primary backup path: `screenbox.db.corrupt`.
fn backup_path(db_path: &Path) -> PathBuf {
    PathBuf::from(format!("{}{CORRUPT_BACKUP_SUFFIX}", db_path.to_string_lossy()))
}

/// Creates the fresh database after quarantine and fills it (`RecoverCorruptDatabaseAsync`).
///
/// Returns whether the legacy-artifact cleanup should run: it runs when this pass imported the legacy JSON
/// playlists and every file imported cleanly, and not when salvaged playlists were restored (the legacy files
/// are then irrelevant but upstream leaves them alone, so the port does too).
fn create_and_restore(database: &Database, salvaged: &[SalvagedPlaylist]) -> Result<bool, DatabaseError> {
    let mut connection =
        Connection::open_with_flags(database.db_path(), OPEN_FLAGS).map_err(error::initialize)?;
    connection.busy_timeout(BUSY_TIMEOUT).map_err(error::initialize)?;
    connection
        .execute_batch("PRAGMA journal_mode=WAL;")
        .map_err(error::initialize)?;
    connection
        .execute_batch("PRAGMA foreign_keys=OFF;")
        .map_err(error::initialize)?;

    let transaction = connection
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(error::initialize)?;
    schema::create_all_tables(&transaction).map_err(error::initialize)?;
    transaction
        .execute_batch(&format!(
            "PRAGMA user_version = {CURRENT_DURABLE_SCHEMA_VERSION};"
        ))
        .map_err(error::initialize)?;

    let migration_complete = if salvaged.is_empty() {
        migrate_legacy::import_legacy_playlists(&transaction, database.folder()).map_err(|e| match e {
            SchemaError::Other(inner) => inner,
            SchemaError::Corrupt => DatabaseError::Initialize(
                "corrupt database error while importing legacy playlists".to_owned(),
            ),
        })?
    } else {
        restore_playlists(&transaction, salvaged).map_err(error::initialize)?;
        tracing::info!(
            playlist_count = salvaged.len(),
            "restored salvaged playlists after database recovery"
        );
        false
    };

    transaction.commit().map_err(error::initialize)?;
    connection
        .execute_batch("PRAGMA foreign_keys=ON;")
        .map_err(error::initialize)?;
    Ok(migration_complete)
}

/// Writes the salvaged playlists back, items in their rebuilt order (`RestorePlaylists`).
fn restore_playlists(connection: &Connection, salvaged: &[SalvagedPlaylist]) -> Result<(), rusqlite::Error> {
    let mut upsert = connection
        .prepare("INSERT OR REPLACE INTO playlists (id, display_name, last_updated) VALUES (?1, ?2, ?3);")?;
    let mut insert_item = connection
        .prepare("INSERT INTO playlist_items (playlist_id, path, sort_order) VALUES (?1, ?2, ?3);")?;
    for playlist in salvaged {
        upsert.execute(rusqlite::params![
            playlist.id,
            playlist.display_name,
            playlist.last_updated.utc_ticks()
        ])?;
        for (index, item) in playlist.items.iter().enumerate() {
            let index = i64::try_from(index).unwrap_or(i64::MAX);
            insert_item.execute(rusqlite::params![playlist.id, item.path, index])?;
        }
    }
    Ok(())
}
