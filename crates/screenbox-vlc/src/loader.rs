//! Locating and loading a libvlc runtime, then selecting the ABI to use.
//!
//! # Why `dlopen` and not linking
//!
//! No distribution guarantees a libvlc development package, and the two runtimes this port supports have
//! **different sonames and incompatible ABIs**. A build-time link would pick one at compile time and crash on the
//! other; loading at run time lets the same binary work with either.
//!
//! # Search protocol
//!
//! The first candidate directory that yields a working pair wins. Order:
//!
//! 1. `$SCREENBOX_LIBVLC_DIR` — explicit override, also what the test harness and `--services-check` set.
//! 2. `$LIBVLC_PATH` — the variable VLC's own ecosystem uses (LibVLCSharp, `vlc.py`).
//! 3. `pkg-config --variable=libdir libvlc` — only when `pkg-config` exists **and** knows `libvlc`; its absence is
//!    not an error.
//! 4. The two development bundles this machine has, if present.
//! 5. The system loader's default search path (`libvlc.so.5`, then `libvlc.so.12`).
//!
//! # Loading a candidate
//!
//! In a directory, `libvlccore.so.<n>` is `dlopen`ed with `RTLD_GLOBAL` **first**. This is mandatory, not an
//! optimisation: `libvlc.so.5` is linked against `libvlccore.so.9` by soname only and fails to load when the core is
//! not already in the global namespace and the directory is not on `LD_LIBRARY_PATH`. Then `libvlc.so.5` and
//! `libvlc.so.12` are tried in that order.
//!
//! The ABI is decided by probing for `libvlc_media_player_event_manager`, which exists in 3.x and was removed in
//! 4.x. The version string is recorded for diagnostics but never parsed.
//!
//! # Plugin path
//!
//! `VLC_PLUGIN_PATH` is set to `<dir>/vlc/plugins` when that directory exists and the variable is unset. Without it
//! `libvlc_new` still succeeds and playback fails later with "no suitable decoder module" — a deferred failure the
//! caller sees as an ordinary `EncodedError` event, not as a load error.

use std::ffi::{CString, OsString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use libloading::os::unix::{Library as UnixLibrary, RTLD_GLOBAL, RTLD_NOW};

use crate::abi::v3::V3Api;
use crate::abi::v4::V4Api;
use crate::abi::{Backend, LoadError};

/// Sonames tried, in order, inside every candidate directory.
const LIBVLC_SONAMES: [&str; 2] = ["libvlc.so.5", "libvlc.so.12"];

/// Core sonames tried, in order, before the player library.
const CORE_SONAMES: [&str; 2] = ["libvlccore.so.9", "libvlccore.so"];

/// The symbol whose presence distinguishes 3.x (has an event manager) from 4.x (does not).
const ABI_PROBE_SYMBOL: &str = "libvlc_media_player_event_manager";

/// A loaded libvlc runtime with its symbol table.
///
/// The libraries stay mapped for the whole process: unloading libvlc while any object it created is still alive is
/// undefined, and the process is about to exit anyway. `Libvlc` therefore holds the handles and never drops them.
pub struct Libvlc {
    backend: Backend,
    version: String,
    changeset: String,
    directory: Option<PathBuf>,
    library_path: PathBuf,
    plugin_path: Option<PathBuf>,
    api: Api,
}

/// The resolved symbol table, one variant per ABI.
///
/// The variants are boxed because the tables are large (≈120 function pointers each) and `Libvlc` is stored in a
/// `OnceLock` for the process lifetime; boxing keeps the enum small.
enum Api {
    /// VLC 3.x.
    V3(Box<V3Api>),
    /// VLC 4.x.
    V4(Box<V4Api>),
}

impl std::fmt::Debug for Libvlc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Libvlc")
            .field("backend", &self.backend)
            .field("version", &self.version)
            .field("changeset", &self.changeset)
            .field("library_path", &self.library_path)
            .field("plugin_path", &self.plugin_path)
            .finish_non_exhaustive()
    }
}

impl Libvlc {
    /// Which ABI the loaded runtime speaks.
    #[must_use]
    pub fn backend(&self) -> Backend {
        self.backend
    }

    /// The version string libvlc reports (`"3.0.24 Vetinari"`).
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The changeset string libvlc reports.
    #[must_use]
    pub fn changeset(&self) -> &str {
        &self.changeset
    }

    /// The directory the runtime was loaded from, when it was found in one.
    #[must_use]
    pub fn directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }

    /// The absolute path of the `libvlc.so.<n>` that was loaded.
    #[must_use]
    pub fn library_path(&self) -> &Path {
        &self.library_path
    }

    /// The plugin directory that was set in `VLC_PLUGIN_PATH`, if one was found.
    #[must_use]
    pub fn plugin_path(&self) -> Option<&Path> {
        self.plugin_path.as_deref()
    }

    /// The 3.x table, when this is a 3.x runtime.
    ///
    /// Returns `None` for 4.x so a caller cannot reach a symbol the ABI does not have.
    #[must_use]
    pub fn v3(&self) -> Option<&V3Api> {
        match &self.api {
            Api::V3(api) => Some(api),
            Api::V4(_) => None,
        }
    }

    /// The 4.x table, when this is a 4.x runtime.
    #[must_use]
    pub fn v4(&self) -> Option<&V4Api> {
        match &self.api {
            Api::V4(api) => Some(api),
            Api::V3(_) => None,
        }
    }
}

/// Load libvlc once per process and keep it.
///
/// The first successful load wins; later calls return the same runtime. A failed load is retried, because the
/// failure is usually a missing directory that a caller may have created in the meantime (the test harness sets
/// `SCREENBOX_LIBVLC_DIR` before the first call, so this mostly matters for interactive use).
///
/// # Errors
///
/// Returns [`LoadError`] naming the directory or library that failed and why.
pub fn load() -> Result<&'static Libvlc, LoadError> {
    static LOADED: OnceLock<Libvlc> = OnceLock::new();
    if let Some(lib) = LOADED.get() {
        return Ok(lib);
    }

    let lib = load_uncached()?;
    // Another thread may have won the race; either instance is equivalent, so keep the stored one.
    Ok(LOADED.get_or_init(|| lib))
}

/// Load libvlc without consulting the process-wide cache.
///
/// Used by [`load`] and by tests that need to observe the resolution order.
///
/// # Errors
///
/// Same as [`load`].
pub fn load_uncached() -> Result<Libvlc, LoadError> {
    let mut failures = Vec::new();

    for candidate in candidate_directories() {
        match load_from_directory(&candidate) {
            Ok(lib) => return Ok(lib),
            Err(err) => {
                tracing::debug!(target: "screenbox_vlc::loader", %err, "candidate rejected");
                failures.push(err);
            }
        }
    }

    // Last resort: let the system loader search its own path. No directory is known, so no plugin path is set.
    match load_from_system() {
        Ok(lib) => Ok(lib),
        Err(err) => {
            failures.push(err);
            Err(summarize(failures))
        }
    }
}

/// Collapse per-candidate failures into one error that names every path tried.
///
/// A single candidate's error is returned unchanged so the common case (one wrong `SCREENBOX_LIBVLC_DIR`) reads as
/// one sentence; several are joined because "which directory did it look in?" is the question that follows.
fn summarize(mut failures: Vec<LoadError>) -> LoadError {
    match failures.len() {
        1 => failures.remove(0),
        _ => {
            let detail = failures
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ");
            LoadError::NoRuntime { detail }
        }
    }
}

/// Every directory worth trying, in priority order, without duplicates.
fn candidate_directories() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();

    let mut push = |dir: PathBuf| {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    };

    if let Some(dir) = env_dir("SCREENBOX_LIBVLC_DIR") {
        push(dir);
    }
    if let Some(dir) = env_dir("LIBVLC_PATH") {
        push(dir);
    }
    if let Some(dir) = pkg_config_libdir() {
        push(dir);
    }
    for dir in known_bundle_directories() {
        push(dir);
    }

    dirs
}

/// Read a directory from the environment, ignoring empty values.
fn env_dir(name: &str) -> Option<PathBuf> {
    let value = std::env::var_os(name)?;
    if value.is_empty() {
        return None;
    }
    Some(PathBuf::from(value))
}

/// Ask `pkg-config` where libvlc's libraries live.
///
/// Absence of `pkg-config`, of the `libvlc` module, or a non-zero exit are all normal on this machine and are not
/// errors: the bundle paths and the system search path follow.
fn pkg_config_libdir() -> Option<PathBuf> {
    let output = std::process::Command::new("pkg-config")
        .args(["--variable=libdir", "libvlc"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let dir = String::from_utf8(output.stdout).ok()?;
    let dir = dir.trim();
    if dir.is_empty() {
        None
    } else {
        Some(PathBuf::from(dir))
    }
}

/// The two development bundles used while porting, if they exist.
///
/// Shipping builds resolve through the distribution package instead (P10); these are a developer convenience so
/// `cargo run` works without exporting anything.
fn known_bundle_directories() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    let home = PathBuf::from(home);
    [
        home.join(".local/share/screenbox-rs/dev/vlc3/root/usr/lib"),
        home.join(".local/share/cone-player/usr/lib"),
    ]
    .into_iter()
    .filter(|dir| dir.is_dir())
    .collect()
}

/// Load a runtime from an explicit directory.
///
/// Exposed for tests and for a future `--libvlc-dir` flag; the normal entry point is [`load`].
///
/// # Errors
///
/// [`LoadError`] naming the directory and what was missing inside it.
pub fn load_from_directory(dir: &Path) -> Result<Libvlc, LoadError> {
    if !dir.is_dir() {
        return Err(LoadError::DirectoryMissing {
            path: dir.to_path_buf(),
        });
    }

    preload_core(dir)?;

    let mut tried = Vec::new();
    for soname in LIBVLC_SONAMES {
        let path = dir.join(soname);
        if !path.exists() {
            continue;
        }
        match open_library(&path) {
            Ok(library) => return finish(library, &path, Some(dir)),
            Err(err) => {
                tracing::debug!(target: "screenbox_vlc::loader", %err, "library rejected");
                tried.push(err);
            }
        }
    }

    if tried.is_empty() {
        Err(LoadError::LibraryMissing {
            path: dir.to_path_buf(),
        })
    } else {
        Err(summarize(tried))
    }
}

/// `dlopen` the libvlc core with `RTLD_GLOBAL` so the player library's dependency on it resolves.
///
/// The handle is intentionally leaked: the core must stay mapped for as long as libvlc is loaded.
fn preload_core(dir: &Path) -> Result<(), LoadError> {
    let mut last_error = None;
    for soname in CORE_SONAMES {
        let path = dir.join(soname);
        if !path.exists() {
            continue;
        }
        match open_library_with_global(&path) {
            Ok(library) => {
                std::mem::forget(library);
                tracing::debug!(
                    target: "screenbox_vlc::loader",
                    path = %path.display(),
                    "preloaded libvlccore with RTLD_GLOBAL"
                );
                return Ok(());
            }
            Err(err) => last_error = Some(err),
        }
    }

    Err(last_error.unwrap_or_else(|| LoadError::CoreMissing {
        path: dir.to_path_buf(),
    }))
}

/// Load from the system's default search path.
fn load_from_system() -> Result<Libvlc, LoadError> {
    let mut tried = Vec::new();
    for soname in LIBVLC_SONAMES {
        // SAFETY: `dlopen` with `RTLD_NOW` runs the library's initialisers; libvlc is a well-formed shared library
        // and this is the same call the dynamic linker would make for a linked dependency.
        match unsafe { UnixLibrary::new(soname) } {
            Ok(library) => {
                let library = libloading::Library::from(library);
                let path = PathBuf::from(soname);
                return finish(library, &path, None);
            }
            Err(err) => tried.push(LoadError::OpenFailed {
                path: PathBuf::from(soname),
                source: err,
            }),
        }
    }

    Err(summarize(tried))
}

/// `dlopen` an absolute path with `RTLD_NOW | RTLD_LOCAL`.
fn open_library(path: &Path) -> Result<libloading::Library, LoadError> {
    // SAFETY: `dlopen` runs the library's initialisers; `path` is an existing file we just checked and libvlc is a
    // well-formed shared library.
    unsafe { libloading::Library::new(path) }.map_err(|source| LoadError::OpenFailed {
        path: path.to_path_buf(),
        source,
    })
}

/// `dlopen` an absolute path with `RTLD_NOW | RTLD_GLOBAL`.
fn open_library_with_global(path: &Path) -> Result<UnixLibrary, LoadError> {
    // SAFETY: same contract as `open_library`; `RTLD_GLOBAL` additionally exports the library's symbols to later
    // `dlopen` calls, which is exactly what resolving `libvlccore` for `libvlc` needs.
    unsafe { UnixLibrary::open(Some(path), RTLD_NOW | RTLD_GLOBAL) }.map_err(|source| LoadError::OpenFailed {
        path: path.to_path_buf(),
        source,
    })
}

/// Probe the ABI, resolve the matching table, and read the version strings.
fn finish(
    library: libloading::Library,
    library_path: &Path,
    directory: Option<&Path>,
) -> Result<Libvlc, LoadError> {
    let backend = probe_backend(&library, library_path)?;

    let api = match backend {
        Backend::Vlc3 => Api::V3(Box::new(load_table(
            V3Api::load(&library),
            backend,
            library_path,
        )?)),
        Backend::Vlc4 => Api::V4(Box::new(load_table(
            V4Api::load(&library),
            backend,
            library_path,
        )?)),
    };

    let version = version_string(&library);
    let changeset = changeset_string(&library);
    let plugin_path = directory.and_then(configure_plugin_path);

    tracing::info!(
        target: "screenbox_vlc::loader",
        backend = backend.label(),
        version = %version,
        path = %library_path.display(),
        plugins = ?plugin_path.as_ref().map(|p| p.display().to_string()),
        "libvlc loaded"
    );

    // The library handles are leaked on purpose (see `Libvlc`): unloading libvlc while objects it created are alive
    // is undefined, and it would invalidate every function pointer in `api`.
    std::mem::forget(library);

    Ok(Libvlc {
        backend,
        version,
        changeset,
        directory: directory.map(Path::to_path_buf),
        library_path: library_path.to_path_buf(),
        plugin_path,
        api,
    })
}

/// Turn a table's missing-symbol list into the typed error.
fn load_table<T>(
    result: Result<T, Vec<String>>,
    backend: Backend,
    library_path: &Path,
) -> Result<T, LoadError> {
    result.map_err(|missing| LoadError::MissingSymbols {
        backend,
        path: library_path.to_path_buf(),
        missing,
    })
}

/// Decide the ABI by probing for a symbol 3.x has and 4.x does not.
fn probe_backend(library: &libloading::Library, path: &Path) -> Result<Backend, LoadError> {
    // SAFETY: probing a symbol only reads its address; the type is never called.
    let has_event_manager = unsafe {
        library
            .get::<*const core::ffi::c_void>(b"libvlc_media_player_event_manager\0")
            .is_ok()
    };

    if has_event_manager {
        return Ok(Backend::Vlc3);
    }

    // A 4.x runtime must at least have a symbol only 4.x exports, otherwise this is neither ABI.
    // SAFETY: as above, presence only.
    let has_v4_marker = unsafe {
        library
            .get::<*const core::ffi::c_void>(b"libvlc_abi_version\0")
            .is_ok()
    };

    if has_v4_marker {
        Ok(Backend::Vlc4)
    } else {
        Err(LoadError::UnknownAbi {
            path: path.to_path_buf(),
            reason: format!("neither {ABI_PROBE_SYMBOL} (3.x) nor libvlc_abi_version (4.x) is exported"),
        })
    }
}

/// Read `libvlc_get_version`, tolerating its absence.
fn version_string(library: &libloading::Library) -> String {
    read_string_symbol(library, b"libvlc_get_version\0").unwrap_or_else(|| "unknown".to_owned())
}

/// Read `libvlc_get_changeset`, tolerating its absence.
fn changeset_string(library: &libloading::Library) -> String {
    read_string_symbol(library, b"libvlc_get_changeset\0").unwrap_or_default()
}

/// Call a `const char *(*)(void)` symbol and copy the result into an owned `String`.
fn read_string_symbol(library: &libloading::Library, name: &[u8]) -> Option<String> {
    // SAFETY: both libvlc symbols with these names have signature `const char *(*)(void)` and return a static
    // string owned by libvlc, which stays loaded for the process lifetime.
    unsafe {
        let symbol = library
            .get::<unsafe extern "C" fn() -> *const core::ffi::c_char>(name)
            .ok()?;
        let ptr = symbol();
        if ptr.is_null() {
            return None;
        }
        Some(std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned())
    }
}

/// Point `VLC_PLUGIN_PATH` at `<dir>/vlc/plugins` when that directory exists.
///
/// `std::env::set_var` is unsafe in edition 2024 because it races with concurrent readers; the loader runs once
/// during start-up before any playback thread exists, which is the contract this call relies on.
fn configure_plugin_path(dir: &Path) -> Option<PathBuf> {
    let plugins = dir.join("vlc").join("plugins");
    if !plugins.is_dir() {
        return None;
    }

    if let Some(existing) = std::env::var_os("VLC_PLUGIN_PATH")
        && !existing.is_empty()
    {
        tracing::debug!(
            target: "screenbox_vlc::loader",
            value = %PathBuf::from(&existing).display(),
            "VLC_PLUGIN_PATH already set; leaving it alone"
        );
        return Some(PathBuf::from(existing));
    }

    // SAFETY: called from the single-threaded start-up path, before any libvlc object or playback thread exists.
    unsafe { std::env::set_var("VLC_PLUGIN_PATH", &plugins) };
    Some(plugins)
}

/// Helper for building the `char *const *` argument vector `libvlc_new` expects.
///
/// Keeps the `CString`s alive for as long as the vector of pointers, which is the invariant libvlc requires.
pub(crate) struct Argv {
    _owned: Vec<CString>,
    ptrs: Vec<*const core::ffi::c_char>,
}

impl Argv {
    /// Build an argument vector, dropping entries that contain an interior NUL.
    pub(crate) fn new<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let owned: Vec<CString> = args
            .into_iter()
            .filter_map(|arg| CString::new(arg.as_ref()).ok())
            .collect();
        let mut ptrs: Vec<*const core::ffi::c_char> = owned.iter().map(|arg| arg.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        Self { _owned: owned, ptrs }
    }

    /// The NULL-terminated pointer array.
    pub(crate) fn as_ptr(&self) -> *const *const core::ffi::c_char {
        self.ptrs.as_ptr()
    }

    /// Number of arguments, excluding the NULL terminator.
    pub(crate) fn len(&self) -> usize {
        self._owned.len()
    }
}

/// The current value of `VLC_PLUGIN_PATH`, for diagnostics.
#[must_use]
pub fn plugin_path_env() -> Option<OsString> {
    std::env::var_os("VLC_PLUGIN_PATH")
}
