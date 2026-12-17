//! Mapping `rusqlite` failures onto the core's [`DatabaseError`] boundary.
//!
//! `screenbox-core` cannot name `rusqlite::Error` (it depends on no database crate), so the driver error is kept as
//! a message and the variant classifies what happened. Corruption is the one classification the caller acts on:
//! [`DatabaseError`] has a `Corrupt` variant, but recovery is decided *before* the mapping, on the driver error code,
//! because only codes 11 (`SQLITE_CORRUPT`) and 26 (`SQLITE_NOTADB`) trigger salvage and quarantine — a busy or
//! read-only failure must never be treated as corruption.

use rusqlite::ErrorCode;
use screenbox_core::runtime::errors::DatabaseError;

/// True for the two SQLite failures upstream treats as database corruption (`DatabaseService.Schema.cs:142`).
///
/// `SQLITE_NOTADB` (26) is what a file that is not a database reports when it is opened, which is why the check runs
/// around the whole schema pass rather than only around a query.
pub(crate) fn is_corrupt(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

/// A query or statement failure (`DatabaseError::Query`).
pub(crate) fn query(error: rusqlite::Error) -> DatabaseError {
    DatabaseError::Query(error.to_string())
}

/// A schema/open/migration failure (`DatabaseError::Initialize`).
pub(crate) fn initialize(error: rusqlite::Error) -> DatabaseError {
    DatabaseError::Initialize(error.to_string())
}

/// A filesystem failure during initialization, reported as `DatabaseError::Initialize`.
pub(crate) fn initialize_io(context: &str, error: &std::io::Error) -> DatabaseError {
    DatabaseError::Initialize(format!("{context}: {error}"))
}
