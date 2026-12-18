//! Version-specific symbol tables and the raw C types they exchange.
//!
//! `v3` targets `libvlc.so.5`, `v4` targets `libvlc.so.12`. The two tables are **not** interchangeable: 4.x changed
//! the arity of the constructors, replaced the event manager with a callback struct, moved `stop` to `stop_async`,
//! and switched every `libvlc_time_t` from milliseconds to microseconds. A symbol that exists in one table and not
//! the other is a compile error, not a runtime surprise.
//!
//! [`Backend`] is decided by probing for `libvlc_media_player_event_manager` (present in 3.x, removed in 4.x), never
//! by parsing the version string.

pub mod types;
pub mod v3;
pub mod v4;

mod macros;

pub(crate) use macros::api_table;

pub use types::*;

/// Which libvlc ABI is loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Backend {
    /// VLC 3.x — `libvlc.so.5`, event manager, millisecond time units.
    Vlc3,
    /// VLC 4.x — `libvlc.so.12`, constructor callbacks, microsecond time units.
    Vlc4,
}

impl Backend {
    /// The `libvlc.so` major version this backend expects.
    #[must_use]
    pub const fn soversion(self) -> u32 {
        match self {
            Self::Vlc3 => 5,
            Self::Vlc4 => 12,
        }
    }

    /// Human-readable backend name for diagnostics (`"libvlc 3.x"`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Vlc3 => "libvlc 3.x",
            Self::Vlc4 => "libvlc 4.x",
        }
    }

    /// The unit of every `libvlc_time_t` in this ABI: 3.x reports milliseconds, 4.x microseconds.
    #[must_use]
    pub const fn time_unit(self) -> TimeUnit {
        match self {
            Self::Vlc3 => TimeUnit::Milliseconds,
            Self::Vlc4 => TimeUnit::Microseconds,
        }
    }
}

/// Unit of a `libvlc_time_t` value, so callers never have to remember which backend produced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimeUnit {
    /// VLC 3.x.
    Milliseconds,
    /// VLC 4.x.
    Microseconds,
}

impl TimeUnit {
    /// Convert a raw libvlc time into microseconds (the port's canonical unit).
    #[must_use]
    pub const fn to_micros(self, value: i64) -> i64 {
        match self {
            Self::Milliseconds => value.saturating_mul(1_000),
            Self::Microseconds => value,
        }
    }

    /// Convert microseconds into this unit, rounding towards zero.
    #[must_use]
    pub const fn from_micros(self, micros: i64) -> i64 {
        match self {
            Self::Milliseconds => micros / 1_000,
            Self::Microseconds => micros,
        }
    }

    /// Convert a raw value into microseconds, mapping any negative "unknown" sentinel to `None`.
    ///
    /// libvlc reports "unknown" as a negative number (`-1`); a plain multiplication would turn `-1 ms` into
    /// `-1000 µs` and lose that meaning, so read paths use this instead of [`TimeUnit::to_micros`].
    #[must_use]
    pub const fn to_micros_opt(self, value: i64) -> Option<i64> {
        if value < 0 {
            None
        } else {
            Some(self.to_micros(value))
        }
    }

    /// Convert a raw libvlc time into milliseconds, rounding towards zero.
    ///
    /// The port keeps chapter and title descriptions in milliseconds (upstream's
    /// `ChapterDescription.TimeOffset`/`Duration` unit), so 4.x microseconds are divided here once.
    #[must_use]
    pub const fn to_millis(self, value: i64) -> i64 {
        match self {
            Self::Milliseconds => value,
            Self::Microseconds => value / 1_000,
        }
    }
}

/// Errors produced while resolving a libvlc runtime or one of its symbol tables.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// A candidate directory named by the environment does not exist.
    #[error("libvlc directory does not exist: {path}")]
    DirectoryMissing {
        /// The directory that was tried.
        path: std::path::PathBuf,
    },

    /// `dlopen` refused the library (missing file, wrong architecture, unresolved dependency, …).
    #[error("cannot load {path}: {source}")]
    OpenFailed {
        /// Absolute path handed to `dlopen`.
        path: std::path::PathBuf,
        /// The loader's message.
        #[source]
        source: libloading::Error,
    },

    /// The directory exists but contains no `libvlccore.so.<n>`.
    #[error("no libvlccore.so in {path} (libvlc cannot be loaded without it)")]
    CoreMissing {
        /// The directory that was searched.
        path: std::path::PathBuf,
    },

    /// The directory has a core but no `libvlc.so.<soversion>` for either supported ABI.
    #[error("no libvlc.so.5 or libvlc.so.12 in {path}")]
    LibraryMissing {
        /// The directory that was searched.
        path: std::path::PathBuf,
    },

    /// The library loaded but the ABI could not be identified.
    #[error("cannot determine the libvlc ABI of {path}: {reason}")]
    UnknownAbi {
        /// The library that was loaded.
        path: std::path::PathBuf,
        /// Why the probe was inconclusive.
        reason: String,
    },

    /// Every candidate directory was tried and none produced a usable runtime.
    ///
    /// Carries the per-candidate reasons joined into one message, because the question after a failed load is always
    /// "which directories did it look in, and what was wrong with each?".
    #[error("no usable libvlc found: {detail}")]
    NoRuntime {
        /// Semicolon-joined `path: reason` pairs, one per candidate.
        detail: String,
    },

    /// The library loaded but is missing symbols the table requires.
    #[error("{} is missing {} required symbol(s): {}", backend.label(), missing.len(), missing.join(", "))]
    MissingSymbols {
        /// The ABI that was selected.
        backend: Backend,
        /// The loaded library.
        path: std::path::PathBuf,
        /// Every symbol that failed to resolve, sorted.
        missing: Vec<String>,
    },
}

/// Look up one symbol and copy it out as a plain function pointer.
///
/// The returned pointer is only valid while the [`libloading::Library`] it came from stays loaded, which
/// [`crate::loader::Libvlc`] guarantees for the process lifetime.
pub(crate) fn resolve<T: Copy>(lib: &libloading::Library, name: &str) -> Result<T, ()> {
    // SAFETY: `name` is a static symbol name from a table below and `T` is the exact C signature of that symbol,
    // written out by hand from the matching header. Reading the symbol is a `dlsym` call; copying the function
    // pointer out of the `Symbol` guard is sound because fn pointers are `Copy` and the library outlives the table.
    unsafe {
        let mut bytes = Vec::with_capacity(name.len() + 1);
        bytes.extend_from_slice(name.as_bytes());
        bytes.push(0);
        lib.get::<T>(&bytes).map(|symbol| *symbol).map_err(|_| ())
    }
}

/// Resolve every symbol in `names`, returning the complete list of missing ones.
pub(crate) fn missing_symbols(lib: &libloading::Library, names: &[&str]) -> Vec<String> {
    let mut missing = Vec::new();
    for name in names {
        // The concrete type does not matter for presence: `dlsym` either finds the address or it does not.
        if resolve::<*const core::ffi::c_void>(lib, name).is_err() {
            missing.push((*name).to_owned());
        }
    }
    missing.sort();
    missing
}
