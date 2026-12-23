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
//!
//! The XDG layout itself lives in [`screenbox_media::files::XdgDirs`]; the app resolves it through
//! `resolve_dirs` so `--print-dirs`, the log directory, the database path and the files service all
//! agree on one definition.

/// Resolves the XDG layout from the CLI overrides and the environment.
///
/// `--data-dir`/`--config-dir`/`--cache-dir` replace the three application directories on top of
/// [`screenbox_media::files::XdgDirs::resolve`], so there is one definition of the layout shared with the
/// files service and later composition.
#[must_use]
pub fn resolve_dirs(args: &crate::cli::Args) -> screenbox_media::files::XdgDirs {
    screenbox_media::files::XdgDirs::resolve().with_overrides(
        args.data_dir.clone(),
        args.config_dir.clone(),
        args.cache_dir.clone(),
    )
}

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

/// Whether markers are enabled (so callers can skip building marker strings in normal runs).
#[must_use]
pub fn enabled() -> bool {
    markers_enabled()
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    #[test]
    fn encode_escapes_parsing_breakers() {
        assert_eq!(encode("plain"), "plain");
        assert_eq!(encode("a b"), "a%20b");
        assert_eq!(encode("a=b"), "a%3Db");
        assert_eq!(encode("100%"), "100%25");
        assert_eq!(encode("line\nbreak"), "line%0Abreak");
    }

    #[test]
    fn resolve_dirs_applies_the_cli_overrides_on_the_xdg_layout() {
        let args = crate::cli::Args {
            data_dir: Some(PathBuf::from("/tmp/sbx/data")),
            config_dir: Some(PathBuf::from("/tmp/sbx/config")),
            cache_dir: Some(PathBuf::from("/tmp/sbx/cache")),
            ..Default::default()
        };
        let dirs = resolve_dirs(&args);
        assert_eq!(dirs.data, Path::new("/tmp/sbx/data"));
        assert_eq!(dirs.config, Path::new("/tmp/sbx/config"));
        assert_eq!(dirs.cache, Path::new("/tmp/sbx/cache"));
        assert_eq!(dirs.database(), PathBuf::from("/tmp/sbx/data/screenbox.db"));
        assert_eq!(dirs.logs(), PathBuf::from("/tmp/sbx/cache/logs"));
        assert!(dirs.owns(Path::new("/tmp/sbx/data/x.db")));
        assert!(!dirs.owns(Path::new("/tmp/sbx/other/x.db")));
        assert_eq!(
            dirs.playlist_thumbnails(),
            Path::new("/tmp/sbx/cache/PlaylistThumbnails")
        );
        assert!(dirs.frame_capture_folder().ends_with("Screenbox"));
        assert_eq!(
            dirs.to_string(),
            "data=/tmp/sbx/data config=/tmp/sbx/config cache=/tmp/sbx/cache"
        );
    }

    #[test]
    fn default_dirs_have_distinct_leaf_names() {
        let dirs = resolve_dirs(&crate::cli::Args::default());
        assert!(dirs.data.ends_with("screenbox"));
        assert!(dirs.config.ends_with("screenbox"));
        assert!(dirs.cache.ends_with("screenbox"));
        assert_ne!(dirs.data, dirs.config);
        assert_ne!(dirs.data, dirs.cache);
        assert_ne!(dirs.config, dirs.cache);
    }
}
