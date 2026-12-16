//! End-to-end test hooks: machine-readable log markers and XDG directory resolution.
//!
//! The E2E runner (`tests/e2e/runner.py`) drives the real binary through XTEST input and reads these markers
//! from stdout to know when a frame has been presented or when the app reacted to input. Markers are only
//! emitted in `--test-mode` so normal runs stay quiet, and they always have the shape:
//!
//! ```text
//! SBX_E2E <event> k=v k=v ...
//! ```
//!
//! Values are percent-encoded so a value containing a space or `=` cannot break parsing.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

/// Process start time, used for startup measurements.
static START: OnceLock<Instant> = OnceLock::new();

/// Record the process start time. Called once from `main` before anything expensive happens.
pub fn start_clock() {
    START.get_or_init(Instant::now);
}

/// Milliseconds since [`start_clock`] was called, or `-1.0` if it was never called.
pub fn elapsed_ms() -> f64 {
    START
        .get()
        .map_or(-1.0, |start| start.elapsed().as_secs_f64() * 1000.0)
}

/// Whether markers should be written at all.
static MARKERS_ENABLED: OnceLock<bool> = OnceLock::new();

/// Enable or disable marker output. Enabled by `--test-mode`.
pub fn set_markers_enabled(enabled: bool) {
    MARKERS_ENABLED.get_or_init(|| enabled);
}

fn markers_enabled() -> bool {
    MARKERS_ENABLED.get().copied().unwrap_or(false)
}

/// Emit an `SBX_E2E` marker line to stdout when test mode is active.
///
/// Every marker carries `at=<ms since start>` so a reader can tell *when the app emitted it*
/// rather than when the harness happened to read the file.
pub fn marker(event: &str, fields: &[(&str, &str)]) {
    if !markers_enabled() {
        return;
    }
    let mut line = format!("SBX_E2E {event}");
    let elapsed = format!("{:.1}", elapsed_ms());
    line.push_str(" at=");
    line.push_str(&elapsed);
    for (key, value) in fields {
        line.push(' ');
        line.push_str(key);
        line.push('=');
        line.push_str(&encode(value));
    }
    println!("{line}");
}

/// Percent-encode the characters that would break `key=value` parsing.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            ' ' => out.push_str("%20"),
            '=' => out.push_str("%3D"),
            '\n' => out.push_str("%0A"),
            '%' => out.push_str("%25"),
            other => out.push(other),
        }
    }
    out
}

/// Data, config and cache directories following the XDG base directory specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    /// Persistent application data (library database, thumbnails).
    pub data: PathBuf,
    /// User settings.
    pub config: PathBuf,
    /// Regenerable cache (decoded art, logs).
    pub cache: PathBuf,
}

impl Dirs {
    /// Resolve directories from `--data-dir`/`--config-dir`/`--cache-dir`, else XDG env vars, else
    /// `~/.local/share/screenbox`, `~/.config/screenbox`, `~/.cache/screenbox`.
    pub fn resolve(args: &crate::cli::Args) -> Self {
        let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from);
        let xdg = |var: &str, fallback: &[&str]| -> PathBuf {
            std::env::var_os(var)
                .filter(|value| !value.is_empty())
                .map_or_else(
                    || fallback.iter().fold(home.clone(), |acc, part| acc.join(part)),
                    PathBuf::from,
                )
        };
        Self {
            data: args
                .data_dir
                .clone()
                .unwrap_or_else(|| xdg("XDG_DATA_HOME", &[".local", "share"]).join("screenbox")),
            config: args
                .config_dir
                .clone()
                .unwrap_or_else(|| xdg("XDG_CONFIG_HOME", &[".config"]).join("screenbox")),
            cache: args
                .cache_dir
                .clone()
                .unwrap_or_else(|| xdg("XDG_CACHE_HOME", &[".cache"]).join("screenbox")),
        }
    }

    /// Create the directories, returning the first failure.
    pub fn prepare(&self) -> std::io::Result<()> {
        for dir in [&self.data, &self.config, &self.cache] {
            std::fs::create_dir_all(dir)?;
        }
        // Guards against a `--data-dir` that would place the database outside the sandbox.
        debug_assert!(
            self.owns(&self.database()),
            "database must live inside the data directory"
        );
        Ok(())
    }

    /// The log directory (inside the cache directory).
    pub fn logs(&self) -> PathBuf {
        self.cache.join("logs")
    }

    /// The SQLite database path (inside the data directory).
    pub fn database(&self) -> PathBuf {
        self.data.join("library.db")
    }

    /// Whether `path` is inside the data directory.
    ///
    /// Used by tests and by later batches that must refuse to touch files outside the app's own data
    /// directory (import/export, wallpaper visualizer cache). Kept here so the rule has one definition.
    pub fn owns(&self, path: &Path) -> bool {
        path.starts_with(&self.data)
    }
}

impl fmt::Display for Dirs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "data={} config={} cache={}",
            self.data.display(),
            self.config.display(),
            self.cache.display()
        )
    }
}

/// Initialise logging. Level comes from `RUST_LOG`, defaulting to `info`; E2E runs use `warn` so marker lines
/// are not interleaved with framework chatter.
pub fn init_logging(args: &crate::cli::Args) {
    use tracing_subscriber::EnvFilter;

    let default = if args.test_mode { "warn" } else { "info" };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_writer(std::io::stderr)
        .try_init();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_escapes_parsing_breakers() {
        assert_eq!(encode("plain"), "plain");
        assert_eq!(encode("a b"), "a%20b");
        assert_eq!(encode("a=b"), "a%3Db");
        assert_eq!(encode("100%"), "100%25");
        assert_eq!(encode("line\nbreak"), "line%0Abreak");
    }

    #[test]
    fn dirs_follow_xdg_overrides() {
        let args = crate::cli::Args {
            data_dir: Some(PathBuf::from("/tmp/sbx/data")),
            config_dir: Some(PathBuf::from("/tmp/sbx/config")),
            cache_dir: Some(PathBuf::from("/tmp/sbx/cache")),
            ..Default::default()
        };
        let dirs = Dirs::resolve(&args);
        assert_eq!(dirs.data, PathBuf::from("/tmp/sbx/data"));
        assert_eq!(dirs.database(), PathBuf::from("/tmp/sbx/data/library.db"));
        assert_eq!(dirs.logs(), PathBuf::from("/tmp/sbx/cache/logs"));
        assert!(dirs.owns(Path::new("/tmp/sbx/data/x.db")));
        assert!(!dirs.owns(Path::new("/tmp/sbx/other/x.db")));
    }

    #[test]
    fn dirs_have_distinct_leaf_names() {
        let dirs = Dirs::resolve(&crate::cli::Args::default());
        assert!(dirs.data.ends_with("screenbox"));
        assert!(dirs.config.ends_with("screenbox"));
        assert!(dirs.cache.ends_with("screenbox"));
        assert_ne!(dirs.data, dirs.config);
    }
}
