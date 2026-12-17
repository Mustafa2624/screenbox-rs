//! Library cache queries (`DatabaseService.LibraryCache.cs`).
//!
//! The cache is a whole-snapshot replacement per media type (ADR-0001): `save_music_cache` deletes the music
//! folder rows and music `media_records` rows, then inserts the new ones in a single transaction. `INSERT OR
//! REPLACE` on `media_records` is kept because the path is the primary key and the same path can appear twice in
//! one snapshot (last wins), exactly as upstream's upsert does.
//!
//! Column notes verified against the C#:
//! - `date_added` stores `DateAdded.UtcDateTime.Ticks`, which is [`DateTimeOffset::utc_ticks`] — the offset is
//!   dropped, so a value written with a non-UTC offset is stored as its instant.
//! - `duration_ticks` stores [`TimeSpan::ticks`] (signed).
//! - `year`, `track_number`, `bitrate`, `width`, `height`, `video_bitrate` are unsigned in the DTO but stored as
//!   SQLite `INTEGER` (i64); they round-trip through `i64` and clamp only if a file ever carried more than
//!   `i64::MAX`, which no tag can.
//! - Music rows leave the seven video columns NULL and video rows leave the seven music columns NULL, because
//!   each `INSERT OR REPLACE` names only its own column list.
//! - `LoadLibraryCacheAsync` reads the fixed 19-column order below, not `SELECT *`, so the mapping is stable if a
//!   future migration adds columns.

use rusqlite::{Connection, Row};
use screenbox_core::enums::{MediaPlaybackType, RecentItemKind};
use screenbox_core::models::{
    MusicCacheRecordDto, RawCacheLoadResultDto, RawMediaRecordDto, RecentEntryDto, VideoCacheRecordDto,
};
use screenbox_core::time::{DateTimeOffset, TimeSpan};

/// Reads cached library folders and media records for `media_type` (`LoadLibraryCacheAsync`).
pub(crate) fn load_library_cache(
    connection: &Connection,
    media_type: MediaPlaybackType,
) -> Result<RawCacheLoadResultDto, rusqlite::Error> {
    let media_type_value = media_type.as_i32();

    let mut folder_statement =
        connection.prepare("SELECT path FROM library_folders WHERE media_type = ?1;")?;
    let folder_paths: Vec<String> = folder_statement
        .query_map([media_type_value], |row| row.get::<_, String>(0))?
        .collect::<Result<_, _>>()?;

    let mut record_statement = connection.prepare(SELECT_MEDIA_RECORDS_BY_TYPE_SQL)?;
    let records: Vec<RawMediaRecordDto> = record_statement
        .query_map([media_type_value], read_raw_record)?
        .collect::<Result<_, _>>()?;

    Ok(RawCacheLoadResultDto {
        folder_paths,
        records,
    })
}

/// Replaces the music cache (`SaveMusicCacheAsync`).
pub(crate) fn save_music_cache(
    connection: &mut Connection,
    folder_paths: &[String],
    records: &[MusicCacheRecordDto],
) -> Result<(), rusqlite::Error> {
    let transaction = connection.transaction()?;
    replace_folders(&transaction, MediaPlaybackType::Music, folder_paths)?;

    {
        let mut statement = transaction.prepare(UPSERT_MUSIC_MEDIA_RECORD_SQL)?;
        for record in records {
            statement.execute(rusqlite::params![
                record.path,
                record.title,
                MediaPlaybackType::Music.as_i32(),
                record.date_added.utc_ticks(),
                record.duration.ticks(),
                i64::from(record.year),
                record.artist,
                record.album,
                record.album_artist,
                record.composers,
                record.genre,
                i64::from(record.track_number),
                i64::from(record.bitrate),
            ])?;
        }
    }

    transaction.commit()
}

/// Replaces the video cache (`SaveVideoCacheAsync`).
pub(crate) fn save_video_cache(
    connection: &mut Connection,
    folder_paths: &[String],
    records: &[VideoCacheRecordDto],
) -> Result<(), rusqlite::Error> {
    let transaction = connection.transaction()?;
    replace_folders(&transaction, MediaPlaybackType::Video, folder_paths)?;

    {
        let mut statement = transaction.prepare(UPSERT_VIDEO_MEDIA_RECORD_SQL)?;
        for record in records {
            statement.execute(rusqlite::params![
                record.path,
                record.title,
                MediaPlaybackType::Video.as_i32(),
                record.date_added.utc_ticks(),
                record.duration.ticks(),
                i64::from(record.year),
                record.subtitle,
                record.producers,
                record.writers,
                i64::from(record.width),
                i64::from(record.height),
                i64::from(record.video_bitrate),
            ])?;
        }
    }

    transaction.commit()
}

/// Replaces the folder rows of one media type, then the `media_records` rows of that type
/// (the DELETE + `INSERT OR IGNORE` prefix shared by both saves).
fn replace_folders(
    transaction: &rusqlite::Transaction<'_>,
    media_type: MediaPlaybackType,
    folder_paths: &[String],
) -> Result<(), rusqlite::Error> {
    transaction.execute(
        "DELETE FROM library_folders WHERE media_type = ?1;",
        [media_type.as_i32()],
    )?;
    {
        let mut insert = transaction
            .prepare("INSERT OR IGNORE INTO library_folders (path, media_type) VALUES (?1, ?2);")?;
        for path in folder_paths {
            insert.execute(rusqlite::params![path, media_type.as_i32()])?;
        }
    }
    transaction.execute(
        "DELETE FROM media_records WHERE media_type = ?1;",
        [media_type.as_i32()],
    )?;
    Ok(())
}

/// Reads one row of [`SELECT_MEDIA_RECORDS_BY_TYPE_SQL`] into a [`RawMediaRecordDto`] (`ReadRawRecord`).
///
/// Every nullable column falls back to the DTO's default for that column: empty string for text, `0` for numbers,
/// `Unknown` for `media_type`, `DateTimeOffset::MinValue` for `date_added`, `TimeSpan::Zero` for duration.
pub(crate) fn read_raw_record(row: &Row<'_>) -> Result<RawMediaRecordDto, rusqlite::Error> {
    Ok(RawMediaRecordDto {
        path: row.get::<_, String>(0)?,
        title: text_or_empty(row, 1)?,
        media_type: MediaPlaybackType::from_i32(int32_or_zero(row, 2)?).unwrap_or(MediaPlaybackType::Unknown),
        date_added: date_or_default(row, 3)?,
        duration: duration_or_default(row, 4)?,
        year: unsigned_or_zero(row, 5)?,
        artist: text_or_empty(row, 6)?,
        album: text_or_empty(row, 7)?,
        album_artist: text_or_empty(row, 8)?,
        composers: text_or_empty(row, 9)?,
        genre: text_or_empty(row, 10)?,
        track_number: unsigned_or_zero(row, 11)?,
        bitrate: unsigned_or_zero(row, 12)?,
        subtitle: text_or_empty(row, 13)?,
        producers: text_or_empty(row, 14)?,
        writers: text_or_empty(row, 15)?,
        width: unsigned_or_zero(row, 16)?,
        height: unsigned_or_zero(row, 17)?,
        video_bitrate: unsigned_or_zero(row, 18)?,
    })
}

/// A nullable text column, empty string for NULL (`reader.IsDBNull(i) ? string.Empty : reader.GetString(i)`).
fn text_or_empty(row: &Row<'_>, index: usize) -> Result<String, rusqlite::Error> {
    Ok(row.get::<_, Option<String>>(index)?.unwrap_or_default())
}

/// A nullable integer column read as `i32`, zero for NULL (`reader.IsDBNull(i) ? 0 : reader.GetInt32(i)`).
fn int32_or_zero(row: &Row<'_>, index: usize) -> Result<i32, rusqlite::Error> {
    Ok(row
        .get::<_, Option<i64>>(index)?
        .map_or(0, |value| i32::try_from(value).unwrap_or(0)))
}

/// A nullable integer column read as `u32`, zero for NULL (`(uint)reader.GetInt64(i)`).
///
/// .NET's unchecked `(uint)long` keeps the low 32 bits; the port clamps out-of-range values to `0`, which no
/// legitimate row can hit (the writer stores `u32` values widened to `i64`).
fn unsigned_or_zero(row: &Row<'_>, index: usize) -> Result<u32, rusqlite::Error> {
    Ok(row
        .get::<_, Option<i64>>(index)?
        .and_then(|value| u32::try_from(value).ok())
        .unwrap_or(0))
}

/// A nullable UTC-ticks column, `DateTimeOffset::MIN` for NULL (`default` in C#).
///
/// A row whose tick count is out of range cannot be represented and is returned as the default rather than
/// failing the whole cache load: the cache is rebuildable, and one bad row must not stop the library opening.
fn date_or_default(row: &Row<'_>, index: usize) -> Result<DateTimeOffset, rusqlite::Error> {
    let Some(ticks) = row.get::<_, Option<i64>>(index)? else {
        return Ok(DateTimeOffset::default());
    };
    Ok(DateTimeOffset::from_utc(ticks).unwrap_or_default())
}

/// A nullable tick-count column, `TimeSpan::ZERO` for NULL (`TimeSpan.Zero` / `default`).
fn duration_or_default(row: &Row<'_>, index: usize) -> Result<TimeSpan, rusqlite::Error> {
    Ok(row
        .get::<_, Option<i64>>(index)?
        .map_or(TimeSpan::ZERO, TimeSpan::from_ticks))
}

/// Reads one row of [`SELECT_PLAYLIST_ITEMS_WITH_METADATA_SQL`] (`ReadPlaylistItems`).
///
/// The JOIN is a LEFT JOIN, so a playlist item whose path has no `media_records` row still comes back, with the
/// metadata columns NULL. The title then falls back to the file name (`Path.GetFileName`, splitting on both
/// separators), or the whole path when the file name is blank (a path ending in a separator).
pub(crate) fn read_playlist_item(row: &Row<'_>) -> Result<RawMediaRecordDto, rusqlite::Error> {
    let path: String = row.get(0)?;
    let fallback_title = {
        let file_name = screenbox_core::media_source::path::file_name(&path);
        if file_name.trim().is_empty() {
            path.clone()
        } else {
            file_name.to_owned()
        }
    };
    let title = row.get::<_, Option<String>>(1)?.unwrap_or(fallback_title);
    Ok(RawMediaRecordDto {
        path,
        title,
        media_type: MediaPlaybackType::from_i32(
            row.get::<_, Option<i64>>(2)?
                .map_or(0, |value| i32::try_from(value).unwrap_or(0)),
        )
        .unwrap_or(MediaPlaybackType::Unknown),
        date_added: date_or_default(row, 3)?,
        duration: duration_or_default(row, 4)?,
        year: unsigned_or_zero(row, 5)?,
        artist: text_or_empty(row, 6)?,
        album: text_or_empty(row, 7)?,
        album_artist: text_or_empty(row, 8)?,
        composers: text_or_empty(row, 9)?,
        genre: text_or_empty(row, 10)?,
        track_number: unsigned_or_zero(row, 11)?,
        subtitle: text_or_empty(row, 12)?,
        producers: text_or_empty(row, 13)?,
        writers: text_or_empty(row, 14)?,
        bitrate: unsigned_or_zero(row, 15)?,
        width: unsigned_or_zero(row, 16)?,
        height: unsigned_or_zero(row, 17)?,
        video_bitrate: unsigned_or_zero(row, 18)?,
    })
}

/// Reads one row of [`SELECT_RECENT_ENTRIES_WITH_METADATA_SQL`] (`LoadRecentEntriesAsync`).
///
/// Columns 0–6 are the entry itself; columns 7–25 are the joined `media_records` row, present only when the entry
/// is `SingleMedia` and a record with that path exists. When the JOIN missed, `media_record` is `None`. When it
/// hit, the media record's title falls back to the entry's title (not the file name, unlike playlist items), which
/// is what upstream's `reader.IsDBNull(8) ? title : reader.GetString(8)` does.
pub(crate) fn read_recent_entry(row: &Row<'_>) -> Result<RecentEntryDto, rusqlite::Error> {
    let title: String = row.get(3)?;
    let mut entry = RecentEntryDto {
        id: row.get(0)?,
        kind: RecentItemKind::from_i32(row.get::<_, i64>(1).map(|v| i32::try_from(v).unwrap_or(0))?)
            .unwrap_or_default(),
        source_id: row.get(2)?,
        title: title.clone(),
        subtitle: row.get::<_, Option<String>>(4)?,
        token: row.get::<_, Option<String>>(5)?,
        last_played: DateTimeOffset::from_utc(row.get::<_, i64>(6)?).unwrap_or_default(),
        media_record: None,
    };

    // Column 7 is `mr.path`: non-NULL exactly when the LEFT JOIN matched.
    if let Some(record_path) = row.get::<_, Option<String>>(7)? {
        entry.media_record = Some(RawMediaRecordDto {
            path: record_path,
            title: row.get::<_, Option<String>>(8)?.unwrap_or(title),
            media_type: MediaPlaybackType::from_i32(
                row.get::<_, Option<i64>>(9)?
                    .map_or(0, |value| i32::try_from(value).unwrap_or(0)),
            )
            .unwrap_or(MediaPlaybackType::Unknown),
            date_added: date_or_default(row, 10)?,
            duration: duration_or_default(row, 11)?,
            year: unsigned_or_zero(row, 12)?,
            artist: text_or_empty(row, 13)?,
            album: text_or_empty(row, 14)?,
            album_artist: text_or_empty(row, 15)?,
            composers: text_or_empty(row, 16)?,
            genre: text_or_empty(row, 17)?,
            track_number: unsigned_or_zero(row, 18)?,
            subtitle: text_or_empty(row, 19)?,
            producers: text_or_empty(row, 20)?,
            writers: text_or_empty(row, 21)?,
            bitrate: unsigned_or_zero(row, 22)?,
            width: unsigned_or_zero(row, 23)?,
            height: unsigned_or_zero(row, 24)?,
            video_bitrate: unsigned_or_zero(row, 25)?,
        });
    }
    Ok(entry)
}

/// The fixed 19-column read order (`SelectMediaRecordsByTypeSql`).
pub(crate) const SELECT_MEDIA_RECORDS_BY_TYPE_SQL: &str =
    "SELECT path, title, media_type, date_added, duration_ticks, year,
       artist, album, album_artist, composers, genre, track_number, bitrate,
       subtitle, producers, writers, width, height, video_bitrate
FROM media_records
WHERE media_type = ?1;";

/// Music upsert (`UpsertMusicMediaRecordSql`), 13 named columns; the video columns become NULL.
pub(crate) const UPSERT_MUSIC_MEDIA_RECORD_SQL: &str = "INSERT OR REPLACE INTO media_records
    (path, title, media_type, date_added, duration_ticks, year,
     artist, album, album_artist, composers, genre, track_number, bitrate)
VALUES
    (?1, ?2, ?3, ?4, ?5, ?6,
     ?7, ?8, ?9, ?10, ?11, ?12, ?13);";

/// Video upsert (`UpsertVideoMediaRecordSql`), 12 named columns; the music columns become NULL.
pub(crate) const UPSERT_VIDEO_MEDIA_RECORD_SQL: &str = "INSERT OR REPLACE INTO media_records
    (path, title, media_type, date_added, duration_ticks, year,
     subtitle, producers, writers, width, height, video_bitrate)
VALUES
    (?1, ?2, ?3, ?4, ?5, ?6,
     ?7, ?8, ?9, ?10, ?11, ?12);";
