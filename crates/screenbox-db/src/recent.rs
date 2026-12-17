//! Recent-media persistence (`DatabaseService.Recent.cs`).
//!
//! `recent_entries` is a cache table (ADR-0001) with one row per dedupe key (`QueueOrigin::entry_id`). Loading
//! LEFT JOINs `media_records` only for `SingleMedia` entries — a folder, playlist, album or artist entry has no
//! library record to attach — orders newest-first and caps at `max_entries`. Upserting optionally deletes a
//! replaced entry (the "upgrade" path: playing a single file from a folder replaces that file's entry with the
//! folder's), then prunes beyond `max_entries` when the cap is positive.

use rusqlite::Connection;
use screenbox_core::enums::RecentItemKind;
use screenbox_core::models::RecentEntryDto;

use crate::cache::read_recent_entry;

/// Loads recent entries ordered by `last_played` descending, up to `max_entries` (`LoadRecentEntriesAsync`).
pub(crate) fn load_recent_entries(
    connection: &Connection,
    max_entries: usize,
) -> Result<Vec<RecentEntryDto>, rusqlite::Error> {
    let mut statement = connection.prepare(SELECT_RECENT_ENTRIES_WITH_METADATA_SQL)?;
    let max = i64::try_from(max_entries).unwrap_or(i64::MAX);
    let entries = statement
        .query_map(
            rusqlite::params![RecentItemKind::SingleMedia.as_i32(), max],
            read_recent_entry,
        )?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(entries)
}

/// Upserts a recent entry, optionally removing `replace_entry_id`, and prunes beyond `max_entries`
/// (`UpsertRecentEntryAsync`).
///
/// `replace_entry_id` is ignored when it is empty or equals the new entry's id (upstream's `IsNullOrEmpty` +
/// `!string.Equals(..., Ordinal)` check): replacing an entry with itself would otherwise delete the row it is about
/// to insert. Pruning is skipped when `max_entries == 0` (a zero cap means "do not prune", not "keep none" — the
/// `if (maxEntries > 0)` guard).
pub(crate) fn upsert_recent_entry(
    connection: &mut Connection,
    entry: &RecentEntryDto,
    replace_entry_id: Option<&str>,
    max_entries: usize,
) -> Result<(), rusqlite::Error> {
    let transaction = connection.transaction()?;

    if let Some(replace) = replace_entry_id
        && !replace.is_empty()
        && replace != entry.id
    {
        transaction.execute(
            "DELETE FROM recent_entries WHERE id = ?1;",
            rusqlite::params![replace],
        )?;
    }

    transaction.execute(
        "INSERT OR REPLACE INTO recent_entries
            (id, kind, source_id, title, subtitle, token, last_played)
        VALUES
            (?1, ?2, ?3, ?4, ?5, ?6, ?7);",
        rusqlite::params![
            entry.id,
            entry.kind.as_i32(),
            entry.source_id,
            entry.title,
            entry.subtitle,
            entry.token,
            entry.last_played.utc_ticks(),
        ],
    )?;

    if max_entries > 0 {
        let max = i64::try_from(max_entries).unwrap_or(i64::MAX);
        transaction.execute(
            "DELETE FROM recent_entries
            WHERE id NOT IN (
                SELECT id FROM recent_entries
                ORDER BY last_played DESC
                LIMIT ?1
            );",
            rusqlite::params![max],
        )?;
    }

    transaction.commit()
}

/// Deletes one recent entry (`DeleteRecentEntryAsync`).
pub(crate) fn delete_recent_entry(connection: &Connection, id: &str) -> Result<(), rusqlite::Error> {
    connection.execute("DELETE FROM recent_entries WHERE id = ?1;", [id])?;
    Ok(())
}

/// Clears every recent entry (`ClearRecentEntriesAsync`).
pub(crate) fn clear_recent_entries(connection: &Connection) -> Result<(), rusqlite::Error> {
    connection.execute("DELETE FROM recent_entries;", [])?;
    Ok(())
}

/// Recent entries joined with library metadata (`SelectRecentEntriesWithMetadataSql`).
///
/// The JOIN condition `re.kind = ?1 AND mr.path = re.source_id` means a non-single entry never matches even when a
/// `media_records` row happens to share its `source_id` (e.g. a folder path).
pub(crate) const SELECT_RECENT_ENTRIES_WITH_METADATA_SQL: &str =
    "SELECT re.id, re.kind, re.source_id, re.title, re.subtitle, re.token, re.last_played,
       mr.path, mr.title, mr.media_type, mr.date_added, mr.duration_ticks, mr.year,
       mr.artist, mr.album, mr.album_artist, mr.composers, mr.genre, mr.track_number,
       mr.subtitle, mr.producers, mr.writers, mr.bitrate, mr.width, mr.height, mr.video_bitrate
FROM recent_entries re
LEFT JOIN media_records mr ON re.kind = ?1 AND mr.path = re.source_id
ORDER BY re.last_played DESC
LIMIT ?2;";
