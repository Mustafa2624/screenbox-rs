//! Playback progress persistence (`DatabaseService.PlaybackProgress.cs`).
//!
//! The whole table is replaced on every save (`ReplacePlaybackProgressAsync`): the caller passes a snapshot of the
//! live progress tracker, so a location that is no longer in the snapshot is intentionally gone. Each position is
//! stored as [`TimeSpan::ticks`] in `position_ticks`.

use rusqlite::Connection;
use screenbox_core::models::MediaPlaybackProgress;
use screenbox_core::time::TimeSpan;

/// Replaces every playback-progress row with `snapshot` (`ReplacePlaybackProgressAsync`).
pub(crate) fn replace_playback_progress(
    connection: &mut Connection,
    snapshot: &[MediaPlaybackProgress],
) -> Result<(), rusqlite::Error> {
    let transaction = connection.transaction()?;
    transaction.execute("DELETE FROM playback_progress;", [])?;
    {
        let mut insert = transaction
            .prepare("INSERT INTO playback_progress (location, position_ticks) VALUES (?1, ?2);")?;
        for item in snapshot {
            insert.execute(rusqlite::params![item.location, item.position.ticks()])?;
        }
    }
    transaction.commit()
}

/// Loads every saved playback position (`LoadPlaybackProgressAsync`).
///
/// No ordering: upstream's query has none either, and the table is keyed by location. The caller builds a map.
pub(crate) fn load_playback_progress(
    connection: &Connection,
) -> Result<Vec<MediaPlaybackProgress>, rusqlite::Error> {
    let mut statement = connection.prepare("SELECT location, position_ticks FROM playback_progress;")?;
    let result = statement
        .query_map([], |row| {
            Ok(MediaPlaybackProgress {
                location: row.get(0)?,
                position: TimeSpan::from_ticks(row.get(1)?),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(result)
}
