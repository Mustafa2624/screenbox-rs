//! SQLite persistence for the Screenbox Linux port.
//!
//! Implements `screenbox_core::services::DatabaseService` (upstream `IDatabaseService`) with bundled SQLite
//! through `rusqlite`. Owns the database schema, startup recovery, the library cache, playlists, recent media and
//! playback progress. The on-disk format is upstream's `screenbox.db` schema, so a database copied from a
//! Windows install opens here (its paths simply will not resolve on Linux).
//!
//! # Structure
//!
//! | Module | Upstream source | Responsibility |
//! |---|---|---|
//! | [`schema`] | `DatabaseService.Schema.cs` (tables) | the six `CREATE TABLE` statements, cache drift check, `user_version` |
//! | `init` | `DatabaseService.cs` + `EnsureInitializedAsync` | connection setup, single-flight retryable initialization |
//! | `recovery` | `DatabaseService.Schema.cs` (salvage/quarantine) | playlist salvage, corrupt-file quarantine, fresh DB restore |
//! | [`migrate_legacy`] | `TryImportLegacyPlaylistsAsync` | `Playlists/*.json` import and legacy artifact cleanup |
//! | [`bind`] | `SqlParameterDto` + `ExecuteNonQuery` | named-parameter binding for `SqlValue`/`SqlParameter` |
//! | [`cache`] | `DatabaseService.LibraryCache.cs` | music/video cache snapshots, row readers |
//! | [`playlists`] | `DatabaseService.Playlists.cs` | durable playlist save/load/list/delete |
//! | [`progress`] | `DatabaseService.PlaybackProgress.cs` | full-snapshot playback positions |
//! | [`recent`] | `DatabaseService.Recent.cs` | recent entries upsert/load/delete/clear |
//!
//! The trait is synchronous (`screenbox-core` has no async runtime); callers that need not block the UI run these
//! on a blocking thread. [`SqliteDatabase`] is the production implementation: construct it with the database folder
//! (`DbFolderPath`), call [`DatabaseService::initialize`] once at startup, and every other method opens its own
//! connection with a 5 s busy timeout.
//!
//! ADR-0001 is visible in the code: `library_folders`, `media_records`, `playback_progress` and `recent_entries`
//! are cache tables that may be dropped and recreated on schema drift; `playlists` and `playlist_items` are durable
//! and are only ever salvaged and restored, never dropped.

#![forbid(unsafe_code)]

mod error;
mod init;
mod recovery;

pub mod bind;
pub mod cache;
pub mod migrate_legacy;
pub mod playlists;
pub mod progress;
pub mod recent;
pub mod schema;

use std::path::{Path, PathBuf};

use screenbox_core::enums::MediaPlaybackType;
use screenbox_core::models::{
    MediaPlaybackProgress, MusicCacheRecordDto, PlaylistRecordDto, RawCacheLoadResultDto, RecentEntryDto,
    VideoCacheRecordDto,
};
use screenbox_core::runtime::errors::DatabaseError;
use screenbox_core::services::DatabaseService;

use crate::init::Database;

/// The production [`DatabaseService`] backed by `screenbox.db` in a folder.
///
/// Mirrors upstream's `DatabaseService` with `DbFolderPath` fixed at construction: the folder holds
/// `screenbox.db` and, for a first run after an upgrade from the JSON era, the legacy `Playlists/` folder and
/// `songs.bin`/`videos.bin` artifacts. All methods are `&self`; the initialization latch is the only shared mutable
/// state and is guarded internally.
pub struct SqliteDatabase {
    database: Database,
}

impl SqliteDatabase {
    /// Creates the database layer for `folder` (upstream `DbFolderPath`).
    ///
    /// No I/O happens until [`DatabaseService::initialize`]; the folder is created at that point if missing.
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            database: Database::new(folder),
        }
    }

    /// The database folder (`DbFolderPath`).
    #[must_use]
    pub fn folder(&self) -> &Path {
        self.database.folder()
    }

    /// The database file path (`<folder>/screenbox.db`).
    #[must_use]
    pub fn db_path(&self) -> &Path {
        self.database.db_path()
    }

    /// Runs `body` against a fresh operational connection (5 s busy timeout, foreign keys on).
    ///
    /// Every trait method goes through here so connection setup — busy timeout, foreign-key pragma, error mapping —
    /// lives in one place.
    fn with_connection<T>(
        &self,
        body: impl FnOnce(&rusqlite::Connection) -> Result<T, rusqlite::Error>,
    ) -> Result<T, DatabaseError> {
        let connection = init::connect(self.database.db_path())?;
        body(&connection).map_err(error::query)
    }

    /// Runs `body` against a fresh connection inside a transaction, mapping failures to `DatabaseError::Query`.
    fn with_transaction<T>(
        &self,
        body: impl FnOnce(&mut rusqlite::Connection) -> Result<T, rusqlite::Error>,
    ) -> Result<T, DatabaseError> {
        let mut connection = init::connect(self.database.db_path())?;
        body(&mut connection).map_err(error::query)
    }
}

impl std::fmt::Debug for SqliteDatabase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteDatabase")
            .field("db_path", &self.database.db_path())
            .finish()
    }
}

impl DatabaseService for SqliteDatabase {
    fn initialize(&self) -> Result<(), DatabaseError> {
        self.database.initialize()
    }

    fn load_library_cache(
        &self,
        media_type: MediaPlaybackType,
    ) -> Result<RawCacheLoadResultDto, DatabaseError> {
        self.database.initialize()?;
        self.with_connection(|connection| cache::load_library_cache(connection, media_type))
    }

    fn save_music_cache(
        &self,
        folder_paths: &[String],
        records: &[MusicCacheRecordDto],
    ) -> Result<(), DatabaseError> {
        self.database.initialize()?;
        self.with_transaction(|connection| cache::save_music_cache(connection, folder_paths, records))
    }

    fn save_video_cache(
        &self,
        folder_paths: &[String],
        records: &[VideoCacheRecordDto],
    ) -> Result<(), DatabaseError> {
        self.database.initialize()?;
        self.with_transaction(|connection| cache::save_video_cache(connection, folder_paths, records))
    }

    fn replace_playback_progress(&self, snapshot: &[MediaPlaybackProgress]) -> Result<(), DatabaseError> {
        self.database.initialize()?;
        self.with_transaction(|connection| progress::replace_playback_progress(connection, snapshot))
    }

    fn load_playback_progress(&self) -> Result<Vec<MediaPlaybackProgress>, DatabaseError> {
        self.database.initialize()?;
        self.with_connection(progress::load_playback_progress)
    }

    fn save_playlist(&self, playlist: &PlaylistRecordDto) -> Result<(), DatabaseError> {
        self.database.initialize()?;
        self.with_transaction(|connection| playlists::save_playlist(connection, playlist))
    }

    fn load_playlist(&self, id: &str) -> Result<Option<PlaylistRecordDto>, DatabaseError> {
        self.database.initialize()?;
        self.with_connection(|connection| playlists::load_playlist(connection, id))
    }

    fn list_playlists(&self) -> Result<Vec<PlaylistRecordDto>, DatabaseError> {
        self.database.initialize()?;
        self.with_connection(playlists::list_playlists)
    }

    fn delete_playlist(&self, id: &str) -> Result<(), DatabaseError> {
        self.database.initialize()?;
        self.with_connection(|connection| playlists::delete_playlist(connection, id))
    }

    fn load_recent_entries(&self, max_entries: usize) -> Result<Vec<RecentEntryDto>, DatabaseError> {
        self.database.initialize()?;
        self.with_connection(|connection| recent::load_recent_entries(connection, max_entries))
    }

    fn upsert_recent_entry(
        &self,
        entry: &RecentEntryDto,
        replace_entry_id: Option<&str>,
        max_entries: usize,
    ) -> Result<(), DatabaseError> {
        self.database.initialize()?;
        self.with_transaction(|connection| {
            recent::upsert_recent_entry(connection, entry, replace_entry_id, max_entries)
        })
    }

    fn delete_recent_entry(&self, id: &str) -> Result<(), DatabaseError> {
        self.database.initialize()?;
        self.with_connection(|connection| recent::delete_recent_entry(connection, id))
    }

    fn clear_recent_entries(&self) -> Result<(), DatabaseError> {
        self.database.initialize()?;
        self.with_connection(recent::clear_recent_entries)
    }

    fn checkpoint(&self) -> Result<(), DatabaseError> {
        self.database.initialize()?;
        self.with_connection(|connection| connection.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);"))
            .map_err(|e| match e {
                DatabaseError::Query(message) => DatabaseError::Checkpoint(message),
                other => other,
            })
    }
}
