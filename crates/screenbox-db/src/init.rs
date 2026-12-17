//! Opening connections and the single-flight initialization (`DatabaseService.cs` + the top of `Schema.cs`).
//!
//! Upstream holds one `SqliteConnectionString` and opens a fresh pooled connection per method. The port does the
//! same: [`Database::connect`] opens one connection with [`OPEN_FLAGS`] and a 5 s busy timeout (the connection
//! string's `DefaultTimeout = 5`), and every trait method runs on its own connection. Connection pooling is not
//! used (rusqlite has none without an extra crate, and `Microsoft.Data.Sqlite`'s pool is what upstream clears in
//! recovery) — each operation is a handful of statements, so the open cost is negligible next to the schema work
//! that only runs once.
//!
//! **Initialization is single-flight and retryable.** The first caller runs the schema pass; concurrent callers
//! wait on the same [`OnceLock`]-free latch. A failure clears the latch so the next call tries again — upstream
//! clears `_initializationTask` for exactly this reason, and the transient-lock test depends on the retry
//! succeeding after the lock is released. (A `OnceLock` would poison permanently and break that contract.)

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use screenbox_core::runtime::errors::DatabaseError;

use crate::error;
use crate::migrate_legacy;
use crate::recovery;
use crate::schema::{self, SchemaError};

/// The database file name inside the database folder (`DbFileName`).
pub(crate) const DB_FILE_NAME: &str = "screenbox.db";

/// Busy timeout matching the connection string's `DefaultTimeout = 5` seconds.
pub(crate) const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Read-write, create if missing. A URI filename is not accepted, matching `Data Source=<path>` without `Mode=Uri`.
pub(crate) const OPEN_FLAGS: OpenFlags = OpenFlags::SQLITE_OPEN_READ_WRITE
    .union(OpenFlags::SQLITE_OPEN_CREATE)
    .union(OpenFlags::SQLITE_OPEN_NO_MUTEX);

/// Opens a read-only connection with no busy timeout — the salvage reader, which must see whatever is physically
/// readable in the corrupt file (`Mode = ReadOnly`, no pool).
pub(crate) fn open_read_only(path: &Path) -> Result<Connection, rusqlite::Error> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY.union(OpenFlags::SQLITE_OPEN_NO_MUTEX),
    )
}

/// Opens a normal operational connection with the 5 s busy timeout and `PRAGMA foreign_keys = ON`.
pub(crate) fn connect(path: &Path) -> Result<Connection, DatabaseError> {
    let connection = Connection::open_with_flags(path, OPEN_FLAGS).map_err(error::query)?;
    connection.busy_timeout(BUSY_TIMEOUT).map_err(error::query)?;
    connection
        .execute_batch("PRAGMA foreign_keys=ON;")
        .map_err(error::query)?;
    Ok(connection)
}

/// The shared state of the database layer: the folder, the resolved file path, and the initialization latch.
pub(crate) struct Database {
    folder: PathBuf,
    db_path: PathBuf,
    init: Mutex<InitState>,
}

/// The initialization latch: `Done` once the schema pass has succeeded; a failure leaves it `Pending` so the next
/// call retries.
#[derive(Default)]
struct InitState {
    /// Set after a successful [`Database::initialize`]; a failure does not set it.
    done: bool,
}

impl Database {
    /// Creates the layer for `folder` (the upstream `DbFolderPath`). No I/O happens until [`Self::initialize`].
    pub(crate) fn new(folder: impl Into<PathBuf>) -> Self {
        let folder = folder.into();
        let db_path = folder.join(DB_FILE_NAME);
        Self {
            folder,
            db_path,
            init: Mutex::new(InitState::default()),
        }
    }

    /// The folder holding `screenbox.db` and the legacy migration artifacts.
    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    /// The database file path.
    pub(crate) fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// Ensures the database exists and its schema is current (`InitializeAsync` → `EnsureInitializedAsync`).
    ///
    /// The check-then-run is serialized so two threads racing at startup do not both run the schema pass. A
    /// successful pass sets `done`; a failed one leaves it clear and returns the typed error, so a retry runs the
    /// pass again. Upstream's single-flight stores the `Task` so a *concurrent* caller awaits the same one; here
    /// the mutex makes the second caller simply observe `done` after the first finishes — the observable contract
    /// (the schema pass runs once on success, again after a failure) is the same.
    pub(crate) fn initialize(&self) -> Result<(), DatabaseError> {
        let mut state = self
            .init
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.done {
            return Ok(());
        }

        // The schema pass touches the filesystem; a failed attempt must not leave `done` set.
        self.initialize_core()?;
        state.done = true;
        Ok(())
    }

    /// The actual schema pass: open, WAL + foreign_keys off, ensure the four cache tables (dropping drifted ones),
    /// create the durable tables and bump `user_version`, import legacy playlists, commit, restore foreign_keys,
    /// then delete migrated legacy artifacts if the import finished cleanly.
    ///
    /// Corruption (`SQLITE_CORRUPT`/`SQLITE_NOTADB`) anywhere in the pass enters [`recovery::recover`]; every other
    /// error propagates untouched and leaves the file alone. That is why the recovery branch wraps the whole
    /// sequence rather than just the open: a truncated header can open fine and only fail on the first `CREATE`.
    fn initialize_core(&self) -> Result<(), DatabaseError> {
        if !self.folder.exists() {
            std::fs::create_dir_all(&self.folder)
                .map_err(|e| error::initialize_io("could not create the database folder", &e))?;
        }
        match self.ensure_schema() {
            Ok(()) => Ok(()),
            Err(SchemaError::Other(e)) => Err(e),
            Err(SchemaError::Corrupt) => {
                tracing::error!(
                    path = %self.db_path.display(),
                    "database corruption detected; attempting playlist salvage and recovery"
                );
                self.recover_corrupt()
            }
        }
    }

    /// One healthy schema/migration pass (`EnsureSchemaAsync`).
    fn ensure_schema(&self) -> Result<(), SchemaError> {
        let mut connection =
            Connection::open_with_flags(&self.db_path, OPEN_FLAGS).map_err(SchemaError::from)?;
        connection.busy_timeout(BUSY_TIMEOUT).map_err(SchemaError::from)?;

        // The migration transaction runs with foreign keys off so a cache rebuild cannot cascade into durable
        // rows; they are turned back on afterwards for the connection's remaining life.
        connection
            .execute_batch("PRAGMA journal_mode=WAL;")
            .map_err(SchemaError::from)?;
        connection
            .execute_batch("PRAGMA foreign_keys=OFF;")
            .map_err(SchemaError::from)?;

        let transaction = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(SchemaError::from)?;
        for table in schema::REPLACEABLE_TABLES {
            schema::ensure_replaceable_table(&transaction, table).map_err(SchemaError::from)?;
        }
        schema::ensure_durable_schema(&transaction).map_err(SchemaError::from)?;
        let migration_complete = migrate_legacy::import_legacy_playlists(&transaction, &self.folder)?;
        transaction.commit().map_err(SchemaError::from)?;
        connection
            .execute_batch("PRAGMA foreign_keys=ON;")
            .map_err(SchemaError::from)?;

        if migration_complete {
            self.delete_legacy_artifacts();
        }
        Ok(())
    }

    /// The recovery pass after [`Self::initialize_core`] saw corruption.
    fn recover_corrupt(&self) -> Result<(), DatabaseError> {
        recovery::recover(self)
    }

    /// Deletes the legacy migration artifacts after a successful import (`TryDeleteLegacyMigrationArtifacts`):
    /// `songs.bin`, `videos.bin` and the `Playlists/` folder. Missing files are fine; a deletion failure is logged
    /// and swallowed — the migration itself already succeeded, and the next startup will see the rows and skip.
    pub(crate) fn delete_legacy_artifacts(&self) {
        for name in migrate_legacy::LEGACY_LOCAL_FILE_NAMES {
            let path = self.folder.join(name);
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => tracing::warn!(file = name, error = %e, "failed to delete legacy artifact"),
            }
        }
        let legacy_folder = self.folder.join(migrate_legacy::LEGACY_PLAYLISTS_FOLDER_NAME);
        match std::fs::remove_dir_all(&legacy_folder) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                tracing::warn!(folder = "Playlists", error = %e, "failed to delete legacy folder")
            }
        }
    }
}
