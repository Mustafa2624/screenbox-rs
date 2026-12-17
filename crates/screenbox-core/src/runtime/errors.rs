//! Error types at service, registry and lifecycle boundaries.
//!
//! Upstream keeps a single `Exception` hierarchy and lets WinRT/`Microsoft.Extensions.DependencyInjection` surface
//! failures as `InvalidOperationException` or `AggregateException`. The port makes each boundary explicit with a
//! `thiserror` enum, and gives user-facing failures a **resource key** instead of a sentence: `screenbox-core` does
//! not depend on `screenbox-i18n`, so the app (or any UI layer) translates [`ResourceKey`] through the string table.
//!
//! The keys are the upstream `.resw` names verbatim (`CriticalError`, `CriticalErrorMoreInformation`,
//! `FailedToInitializeNotificationTitle`, ...). English is the only bundled locale in this port, but the keys stay
//! structured so translations can be dropped in later without touching the errors.

use std::fmt;
use std::path::PathBuf;

/// A localized message identified by its string-table key (`IStringKey` for messages).
///
/// The wrapped string is a resource name from `Screenbox/Strings/en-US/Resources.resw`, never display text. The UI
/// resolves it with `screenbox_i18n::from_key_name` / `lookup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ResourceKey(&'static str);

impl ResourceKey {
    /// Wraps a resource name. `const` so the known keys below are compile-time constants.
    #[must_use]
    pub const fn new(key: &'static str) -> Self {
        Self(key)
    }

    /// The resource name, for `screenbox-i18n` lookup.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for ResourceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// A failure that can be shown to the user through the string table.
pub trait UserMessage {
    /// The resource key to display.
    fn resource_key(&self) -> ResourceKey;

    /// Extra diagnostic text that is not localized (paths, backend messages). Not shown verbatim in place of the
    /// resource; the UI shows the translated key first and may append this detail in a details panel.
    fn detail(&self) -> Option<String> {
        None
    }
}

/// `CriticalError` ("Critical error").
pub const CRITICAL_ERROR: ResourceKey = ResourceKey::new("CriticalError");
/// `CriticalErrorMoreInformation` ("For more information about this issue...").
pub const CRITICAL_ERROR_MORE_INFORMATION: ResourceKey = ResourceKey::new("CriticalErrorMoreInformation");
/// `FailedToInitializeNotificationTitle` ("Failed to initialize").
pub const FAILED_TO_INITIALIZE: ResourceKey = ResourceKey::new("FailedToInitializeNotificationTitle");
/// `FailedToLoadMediaNotificationTitle` ("Unable to load media").
pub const FAILED_TO_LOAD_MEDIA: ResourceKey = ResourceKey::new("FailedToLoadMediaNotificationTitle");

// ---------------------------------------------------------------------------
// Database boundary
// ---------------------------------------------------------------------------

/// A failure reported by an [`IDatabaseService`](crate::services::DatabaseService) implementation.
///
/// The core cannot name `rusqlite::Error`, so the database crate keeps the driver error as the message; the variants
/// classify what happened so callers can decide between degrading (cache load) and surfacing a warning.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DatabaseError {
    /// Opening, schema setup or migration failed.
    #[error("database initialization failed: {0}")]
    Initialize(String),
    /// The synchronous implementation is not wired (placeholder in tests or before P3).
    #[error("database is unavailable: {0}")]
    Unavailable(String),
    /// A read or write query failed.
    #[error("database query failed: {0}")]
    Query(String),
    /// SQLite reported corruption and recovery could not salvage the file.
    #[error("database is corrupt: {0}")]
    Corrupt(String),
    /// The WAL checkpoint on shutdown failed.
    #[error("database checkpoint failed: {0}")]
    Checkpoint(String),
}

impl UserMessage for DatabaseError {
    fn resource_key(&self) -> ResourceKey {
        CRITICAL_ERROR
    }

    fn detail(&self) -> Option<String> {
        Some(self.to_string())
    }
}

// ---------------------------------------------------------------------------
// Runtime / service boundary
// ---------------------------------------------------------------------------

/// A service-boundary failure, used by lifecycle steps and as the common error of runtime services.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeError {
    /// Persistence failed.
    #[error(transparent)]
    Database(#[from] DatabaseError),
    /// The playback backend failed to start or was rejected.
    #[error("playback failed: {0}")]
    Playback(String),
    /// A media source could not be expanded or read.
    #[error("media source failed: {0}")]
    Media(String),
    /// Reading or writing a file (settings, playlist export, cache) failed.
    #[error("storage failed: {0}")]
    Storage(String),
    /// A value needed at startup is missing or contradictory.
    #[error("invalid configuration: {0}")]
    Configuration(String),
    /// Work was abandoned because shutdown or a newer request cancelled it. Not an error the user should see.
    #[error("operation cancelled")]
    Cancelled,
}

impl UserMessage for RuntimeError {
    fn resource_key(&self) -> ResourceKey {
        match self {
            Self::Database(err) => err.resource_key(),
            Self::Playback(_) | Self::Media(_) => FAILED_TO_LOAD_MEDIA,
            Self::Storage(_) | Self::Configuration(_) | Self::Cancelled => CRITICAL_ERROR,
        }
    }

    fn detail(&self) -> Option<String> {
        match self {
            Self::Cancelled => None,
            other => Some(other.to_string()),
        }
    }
}

/// A `VLCException`-style fatal condition that upstream reports with `CriticalErrorMessage`.
///
/// Upstream's only example is `"Could not create Direct3D11 device : No compatible adapter found."`, which the
/// Windows app maps to `CriticalErrorDirect3D11NotAvailable`. Linux has no Direct3D 11, so the port expresses the
/// conditions themselves ([`NoRenderer`](Self::NoRenderer), [`LibVlcUnavailable`](Self::LibVlcUnavailable)) and maps
/// them to the generic upstream keys — no Windows-only text is shown on Linux.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CriticalError {
    /// No rendering backend could be initialised (no GPU adapter, wgpu surface failure, missing driver).
    #[error("no compatible graphics adapter or renderer is available")]
    NoRenderer,
    /// `libvlc` (or its plugin directory) could not be loaded.
    #[error("libvlc could not be loaded: {0}")]
    LibVlcUnavailable(String),
    /// Any other fatal condition that must interrupt the user.
    #[error("{0}")]
    Other(String),
}

impl CriticalError {
    /// The resource key for the message shown in the critical-error dialog (`CriticalErrorMessage` payload).
    #[must_use]
    pub fn resource_key(&self) -> ResourceKey {
        match self {
            Self::NoRenderer => CRITICAL_ERROR,
            Self::LibVlcUnavailable(_) => FAILED_TO_INITIALIZE,
            Self::Other(_) => CRITICAL_ERROR,
        }
    }
}

impl UserMessage for CriticalError {
    fn resource_key(&self) -> ResourceKey {
        Self::resource_key(self)
    }

    fn detail(&self) -> Option<String> {
        match self {
            Self::NoRenderer => None,
            other => Some(other.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// Registry / lifecycle / logging
// ---------------------------------------------------------------------------

/// A failure while assembling or validating the service registry.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    /// One or more required runtime services were not supplied to the builder.
    #[error("missing required services: {}", .0.join(", "))]
    MissingServices(Vec<&'static str>),
    /// A registration in the compatibility graph is malformed.
    #[error("invalid registration `{service}`: {problem}")]
    InvalidRegistration {
        /// The registration's service name.
        service: &'static str,
        /// What is wrong with it.
        problem: String,
    },
    /// The compatibility graph does not have the expected shape.
    #[error("service graph mismatch: {0}")]
    GraphMismatch(String),
}

/// The lifecycle was driven in an order it does not allow (for example `start` twice, or `suspend` before `start`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LifecycleError {
    /// The action is not valid in the current phase.
    #[error("cannot {action} while the lifecycle is {phase}")]
    WrongPhase {
        /// The attempted action (`start`, `suspend`).
        action: &'static str,
        /// The current phase name.
        phase: &'static str,
    },
}

/// Setting up `tracing` failed.
#[derive(Debug, thiserror::Error)]
pub enum LoggingError {
    /// A global subscriber was already installed (for example by a test harness).
    #[error("logging is already initialized")]
    AlreadyInitialized,
    /// The log file could not be opened or rotated.
    #[error("cannot open log file `{path}`: {source}")]
    OpenLogFile {
        /// The file that could not be opened.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_errors_map_to_upstream_resource_keys() {
        assert_eq!(CriticalError::NoRenderer.resource_key(), CRITICAL_ERROR);
        assert_eq!(
            CriticalError::LibVlcUnavailable("missing".into()).resource_key(),
            FAILED_TO_INITIALIZE
        );
        assert_eq!(CriticalError::NoRenderer.detail(), None);
        assert_eq!(
            CriticalError::LibVlcUnavailable("missing".into())
                .detail()
                .as_deref(),
            Some("libvlc could not be loaded: missing")
        );
    }

    #[test]
    fn runtime_errors_delegate_database_keys() {
        let err = RuntimeError::from(DatabaseError::Corrupt("bad header".into()));
        assert_eq!(err.resource_key(), CRITICAL_ERROR);
        assert_eq!(err.detail().as_deref(), Some("database is corrupt: bad header"));
        assert_eq!(RuntimeError::Cancelled.resource_key(), CRITICAL_ERROR);
        assert_eq!(RuntimeError::Cancelled.detail(), None);
    }

    #[test]
    fn resource_key_displays_its_name() {
        assert_eq!(CRITICAL_ERROR.to_string(), "CriticalError");
        assert_eq!(CRITICAL_ERROR.as_str(), "CriticalError");
    }
}
