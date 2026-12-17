//! Playlist persistence (`DatabaseService.Playlists.cs`).
//!
//! A playlist is a row in the durable `playlists` table plus ordered rows in `playlist_items`. Saving replaces
//! the whole playlist and all its items in one transaction (`INSERT OR REPLACE` on the playlist, `DELETE` of its
//! items, then one insert per item with `sort_order = index`), so a save is all-or-nothing.
//!
//! Loading joins each item with `media_records` so a playlist opened before the library cache has been populated
//! still shows the tags that are known, and falls back to the file name when there is no library row. The column
//! order in the JOIN differs from the library-cache read (`bitrate` is after the video text tags here); the row
//! reader in the cache module follows this order.

use rusqlite::Connection;
use screenbox_core::models::{PlaylistRecordDto, RawMediaRecordDto};
use screenbox_core::time::DateTimeOffset;

use crate::cache::read_playlist_item;

/// Saves (or replaces) a playlist and its items (`SavePlaylistAsync`).
pub(crate) fn save_playlist(
    connection: &mut Connection,
    playlist: &PlaylistRecordDto,
) -> Result<(), rusqlite::Error> {
    let transaction = connection.transaction()?;
    transaction.execute(
        "INSERT OR REPLACE INTO playlists (id, display_name, last_updated) VALUES (?1, ?2, ?3);",
        rusqlite::params![
            playlist.id,
            playlist.display_name,
            playlist.last_updated.utc_ticks()
        ],
    )?;
    transaction.execute(
        "DELETE FROM playlist_items WHERE playlist_id = ?1;",
        rusqlite::params![playlist.id],
    )?;
    {
        let mut insert = transaction
            .prepare("INSERT INTO playlist_items (playlist_id, path, sort_order) VALUES (?1, ?2, ?3);")?;
        for (index, item) in playlist.items.iter().enumerate() {
            let order = i64::try_from(index).unwrap_or(i64::MAX);
            insert.execute(rusqlite::params![playlist.id, item.path, order])?;
        }
    }
    transaction.commit()
}

/// Loads one playlist and its items (`LoadPlaylistAsync`); `None` when the id is unknown.
pub(crate) fn load_playlist(
    connection: &Connection,
    id: &str,
) -> Result<Option<PlaylistRecordDto>, rusqlite::Error> {
    let mut statement =
        connection.prepare("SELECT id, display_name, last_updated FROM playlists WHERE id = ?1;")?;
    let mut rows = statement.query([id])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let mut playlist = PlaylistRecordDto {
        id: row.get(0)?,
        display_name: row.get(1)?,
        last_updated: DateTimeOffset::from_utc(row.get::<_, i64>(2)?).unwrap_or_default(),
        items: Vec::new(),
    };
    drop(rows);
    playlist.items = read_playlist_items(connection, id)?;
    Ok(Some(playlist))
}

/// Lists every playlist with its items, newest `last_updated` first (`ListPlaylistsAsync`).
///
/// Ties keep SQLite's table order (upstream has no secondary sort key either, so a tie is unspecified there too).
pub(crate) fn list_playlists(connection: &Connection) -> Result<Vec<PlaylistRecordDto>, rusqlite::Error> {
    let mut statement = connection
        .prepare("SELECT id, display_name, last_updated FROM playlists ORDER BY last_updated DESC;")?;
    let mut playlists: Vec<PlaylistRecordDto> = statement
        .query_map([], |row| {
            Ok(PlaylistRecordDto {
                id: row.get(0)?,
                display_name: row.get(1)?,
                last_updated: DateTimeOffset::from_utc(row.get::<_, i64>(2)?).unwrap_or_default(),
                items: Vec::new(),
            })
        })?
        .collect::<Result<_, _>>()?;

    for playlist in &mut playlists {
        playlist.items = read_playlist_items(connection, &playlist.id)?;
    }
    Ok(playlists)
}

/// Deletes a playlist; `playlist_items` cascades through the foreign key (`DeletePlaylistAsync`).
///
/// The cascade relies on `PRAGMA foreign_keys = ON`, which [`crate::init::connect`] sets on every connection.
pub(crate) fn delete_playlist(connection: &Connection, id: &str) -> Result<(), rusqlite::Error> {
    connection.execute("DELETE FROM playlists WHERE id = ?1;", [id])?;
    Ok(())
}

/// Reads one playlist's items, joined with library metadata (`ReadPlaylistItems`).
fn read_playlist_items(
    connection: &Connection,
    playlist_id: &str,
) -> Result<Vec<RawMediaRecordDto>, rusqlite::Error> {
    let mut statement = connection.prepare(SELECT_PLAYLIST_ITEMS_WITH_METADATA_SQL)?;
    let items = statement
        .query_map([playlist_id], read_playlist_item)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(items)
}

/// Playlist items joined with library metadata (`SelectPlaylistItemsWithMetadataSql`).
///
/// Column order: path, then the metadata columns, then `bitrate` after the video text tags — the row reader in the
/// cache module indexes by this order.
pub(crate) const SELECT_PLAYLIST_ITEMS_WITH_METADATA_SQL: &str = "SELECT pi.path,
       mr.title, mr.media_type, mr.date_added, mr.duration_ticks, mr.year,
       mr.artist, mr.album, mr.album_artist, mr.composers, mr.genre, mr.track_number,
       mr.subtitle, mr.producers, mr.writers, mr.bitrate, mr.width, mr.height, mr.video_bitrate
FROM playlist_items pi
LEFT JOIN media_records mr ON mr.path = pi.path
WHERE pi.playlist_id = ?1
ORDER BY pi.sort_order, pi.id;";
