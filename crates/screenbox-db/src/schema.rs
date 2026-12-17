//! The database schema: the six `CREATE TABLE` statements, the cache-table drift check and `PRAGMA user_version`.
//!
//! Ported from `Screenbox.Core/Services/DatabaseService.Schema.cs`. The SQL text is copied verbatim from the C#
//! raw-string constants (including the column alignment inside each statement) because `sqlite_master.sql` stores
//! the statement as it was written, and `tests/database.rs` diffs the dump against that text as a golden snapshot.
//!
//! Two classes of table (ADR-0001):
//!
//! - **Cache** — `library_folders`, `media_records`, `playback_progress`, `recent_entries`. Rebuildable, so a column
//!   set that does not match the expected list is dropped and recreated. Drift is compared as a *set* of
//!   case-insensitive names, not as an ordered list: adding, removing or renaming a column is drift, reordering is
//!   not (upstream's `HashSet<string>.SetEquals`).
//! - **Durable** — `playlists`, `playlist_items`. Only ever created with `IF NOT EXISTS`; a cache rebuild must never
//!   drop them. `PRAGMA user_version` tracks their version so a future migration can run sequentially with
//!   `ALTER TABLE` (never `DROP`). A version *newer* than this build understands is left untouched with a warning.
//!
//! There are no indexes or triggers: the six statements below are the whole schema (verified against
//! `Schema.cs:630–696`).

use std::collections::HashSet;

use rusqlite::Connection;

/// The durable schema version this build writes (`CurrentDurableSchemaVersion`).
pub const CURRENT_DURABLE_SCHEMA_VERSION: i64 = 1;

/// `library_folders` (cache): one row per configured library folder.
pub const CREATE_LIBRARY_FOLDERS_SQL: &str = "CREATE TABLE IF NOT EXISTS library_folders (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    path       TEXT    UNIQUE NOT NULL,
    media_type INTEGER        NOT NULL
);";

/// `media_records` (cache): music and video tags in one flat row.
pub const CREATE_MEDIA_RECORDS_SQL: &str = "CREATE TABLE IF NOT EXISTS media_records (
    path          TEXT PRIMARY KEY,
    title         TEXT,
    media_type    INTEGER,
    date_added    INTEGER,
    duration_ticks INTEGER,
    year          INTEGER,
    artist        TEXT,
    album         TEXT,
    album_artist  TEXT,
    composers     TEXT,
    genre         TEXT,
    track_number  INTEGER,
    bitrate       INTEGER,
    subtitle      TEXT,
    producers     TEXT,
    writers       TEXT,
    width         INTEGER,
    height        INTEGER,
    video_bitrate INTEGER
);";

/// `playback_progress` (cache): the saved position for each media location.
pub const CREATE_PLAYBACK_PROGRESS_SQL: &str = "CREATE TABLE IF NOT EXISTS playback_progress (
    location      TEXT    PRIMARY KEY,
    position_ticks INTEGER NOT NULL
);";

/// `recent_entries` (cache): the "recently played" list.
pub const CREATE_RECENT_ENTRIES_SQL: &str = "CREATE TABLE IF NOT EXISTS recent_entries (
    id          TEXT    PRIMARY KEY,
    kind        INTEGER NOT NULL,
    source_id   TEXT    NOT NULL,
    title       TEXT    NOT NULL,
    subtitle    TEXT,
    token       TEXT,
    last_played INTEGER NOT NULL
);";

/// `playlists` (durable): playlist identity and ordering key.
pub const CREATE_PLAYLISTS_SQL: &str = "CREATE TABLE IF NOT EXISTS playlists (
    id           TEXT PRIMARY KEY,
    display_name TEXT    NOT NULL,
    last_updated INTEGER NOT NULL
);";

/// `playlist_items` (durable): one row per item, cascading on playlist delete.
pub const CREATE_PLAYLIST_ITEMS_SQL: &str = "CREATE TABLE IF NOT EXISTS playlist_items (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    playlist_id TEXT    NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    path        TEXT    NOT NULL,
    sort_order  INTEGER NOT NULL
);";

/// One replaceable (cache) table: name, create statement, and the exact expected column names.
pub(crate) struct ReplaceableTable {
    /// Table name, as used in `PRAGMA table_info` and `DROP TABLE`.
    pub(crate) name: &'static str,
    /// The `CREATE TABLE IF NOT EXISTS` statement.
    pub(crate) create_sql: &'static str,
    /// The expected column names, in the order the create statement declares them.
    pub(crate) columns: &'static [&'static str],
}

/// The four cache tables, in the order the schema pass ensures them.
pub(crate) const REPLACEABLE_TABLES: &[ReplaceableTable] = &[
    ReplaceableTable {
        name: "library_folders",
        create_sql: CREATE_LIBRARY_FOLDERS_SQL,
        columns: &["id", "path", "media_type"],
    },
    ReplaceableTable {
        name: "media_records",
        create_sql: CREATE_MEDIA_RECORDS_SQL,
        columns: &[
            "path",
            "title",
            "media_type",
            "date_added",
            "duration_ticks",
            "year",
            "artist",
            "album",
            "album_artist",
            "composers",
            "genre",
            "track_number",
            "bitrate",
            "subtitle",
            "producers",
            "writers",
            "width",
            "height",
            "video_bitrate",
        ],
    },
    ReplaceableTable {
        name: "playback_progress",
        create_sql: CREATE_PLAYBACK_PROGRESS_SQL,
        columns: &["location", "position_ticks"],
    },
    ReplaceableTable {
        name: "recent_entries",
        create_sql: CREATE_RECENT_ENTRIES_SQL,
        columns: &[
            "id",
            "kind",
            "source_id",
            "title",
            "subtitle",
            "token",
            "last_played",
        ],
    },
];

/// The column names of `table`, lowercased; empty when the table does not exist (`ReadTableColumns`).
///
/// `PRAGMA table_info` returns no rows for a missing table, which is exactly how upstream distinguishes "create"
/// from "compare": an empty set means there is nothing to drift from.
pub(crate) fn read_table_columns(
    connection: &Connection,
    table: &str,
) -> Result<HashSet<String>, rusqlite::Error> {
    let mut statement = connection.prepare(&format!("PRAGMA table_info({table});"))?;
    let mut rows = statement.query([])?;
    let mut columns = HashSet::new();
    while let Some(row) = rows.next()? {
        // Column 1 is the name; 0 is the ordinal, 2 the declared type.
        columns.insert(row.get::<_, String>(1)?.to_lowercase());
    }
    Ok(columns)
}

/// Creates the table, or drops and recreates it when its column set differs from `table.columns`
/// (`EnsureReplaceableTable`).
///
/// The comparison is a set comparison on lowercased names, so `TITLE` and `title` are the same column, as they are
/// to SQLite itself.
pub(crate) fn ensure_replaceable_table(
    connection: &Connection,
    table: &ReplaceableTable,
) -> Result<(), rusqlite::Error> {
    let actual = read_table_columns(connection, table.name)?;
    if actual.is_empty() {
        connection.execute_batch(table.create_sql)?;
        return Ok(());
    }

    let expected: HashSet<String> = table.columns.iter().map(|name| name.to_lowercase()).collect();
    if actual != expected {
        tracing::info!(
            table = table.name,
            actual = actual.len(),
            expected = expected.len(),
            "cache table column set drifted; recreating"
        );
        connection.execute_batch(&format!("DROP TABLE IF EXISTS {};", table.name))?;
        connection.execute_batch(table.create_sql)?;
    }
    Ok(())
}

/// Creates the durable tables and advances `PRAGMA user_version` to [`CURRENT_DURABLE_SCHEMA_VERSION`]
/// (`EnsureDurableSchema`).
///
/// A newer version is left alone: the durable tables belong to a build that knows more about them than this one,
/// and dropping or rewriting them would lose user playlists.
pub(crate) fn ensure_durable_schema(connection: &Connection) -> Result<(), rusqlite::Error> {
    connection.execute_batch(CREATE_PLAYLISTS_SQL)?;
    connection.execute_batch(CREATE_PLAYLIST_ITEMS_SQL)?;

    let version = read_user_version(connection)?;
    if version < CURRENT_DURABLE_SCHEMA_VERSION {
        // Future durable migrations run sequentially here, using `ALTER TABLE` or SQLite's temp-table
        // copy-and-rename pattern — never `DROP TABLE`.
        connection.execute_batch(&format!(
            "PRAGMA user_version = {CURRENT_DURABLE_SCHEMA_VERSION};"
        ))?;
    } else if version > CURRENT_DURABLE_SCHEMA_VERSION {
        tracing::warn!(
            actual_version = version,
            supported_version = CURRENT_DURABLE_SCHEMA_VERSION,
            "database schema version is newer than this build supports; leaving durable tables untouched"
        );
    }
    Ok(())
}

/// Reads `PRAGMA user_version` (0 when the pragma yields something that is not an integer, as upstream does).
pub(crate) fn read_user_version(connection: &Connection) -> Result<i64, rusqlite::Error> {
    connection.query_row("PRAGMA user_version;", [], |row| row.get::<_, i64>(0))
}

/// True when `table` holds at least one row (`TableHasRows`).
pub(crate) fn table_has_rows(connection: &Connection, table: &str) -> Result<bool, rusqlite::Error> {
    connection
        .query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM {table} LIMIT 1);"),
            [],
            |row| row.get::<_, i64>(0),
        )
        .map(|value| value == 1)
}

/// Creates all six tables without any drift check (the recovery path, `RecoverCorruptDatabaseAsync`).
///
/// Recovery has just deleted the corrupt file, so there is nothing to compare against; the cache tables are created
/// unconditionally rather than dropped first.
pub(crate) fn create_all_tables(connection: &Connection) -> Result<(), rusqlite::Error> {
    for table in REPLACEABLE_TABLES {
        connection.execute_batch(table.create_sql)?;
    }
    connection.execute_batch(CREATE_PLAYLISTS_SQL)?;
    connection.execute_batch(CREATE_PLAYLIST_ITEMS_SQL)?;
    Ok(())
}

/// The outcome of a failed schema or migration pass.
///
/// Corruption is separated from every other failure because only corruption may destroy and recreate the file: a
/// lock, a permission problem or a full disk must leave the database exactly as it was.
#[derive(Debug)]
pub(crate) enum SchemaError {
    /// SQLite reported `SQLITE_CORRUPT` or `SQLITE_NOTADB`.
    Corrupt,
    /// Any other failure, already mapped for the core boundary.
    Other(screenbox_core::runtime::errors::DatabaseError),
}

impl From<rusqlite::Error> for SchemaError {
    fn from(value: rusqlite::Error) -> Self {
        if crate::error::is_corrupt(&value) {
            Self::Corrupt
        } else {
            Self::Other(crate::error::initialize(value))
        }
    }
}
