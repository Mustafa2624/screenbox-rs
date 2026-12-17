//! Logging, tracing and crash diagnostics.
//!
//! Upstream uses `Microsoft.Extensions.Logging` (Debug output in `DEBUG`, Sentry for Error-and-above) and
//! `DefaultLogging.CreateLogger<T>()` for static classes (`Screenbox.Core/Helpers/DefaultLogging.cs`). The Linux
//! port replaces that pipeline with `tracing`:
//!
//! - **Structured logs** to stderr and, in the app, to `$XDG_CACHE_HOME/screenbox/logs/screenbox.log`
//!   (rotated once at 4 MiB to `screenbox.log.1`). The level comes from `RUST_LOG`, else `warn` in E2E test mode
//!   (so `SBX_E2E` markers on stdout are not drowned in framework chatter) and `info` otherwise.
//! - **Telemetry is opt-in and off by default.** Upstream's `SentryTelemetryService` enables itself when
//!   `Secrets.SentryDsn` is non-empty and sends exception/diagnostic reports (no usage tracking) per `PRIVACY.md`.
//!   The port's [`TelemetryService`] is a trait with [`NoopTelemetry`] as the default; a Sentry- or crash-reporter
//!   backend is only wired by the app when the user explicitly configures a DSN. No DSN is compiled into this
//!   crate and no data leaves the machine otherwise.
//! - **A panic hook** logs the panic with location and optional backtrace, flushes the log file and an enabled
//!   telemetry backend, then chains to the previous hook so the default abort/backtrace still happens.
//!
//! `SBX_E2E` markers are deliberately *not* emitted here: they are a stdout contract owned by the app's
//! `e2e` module (P0-B4), not a tracing layer.

use std::any::Any;
use std::fs::{File, OpenOptions};
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::writer::MakeWriterExt;

use crate::runtime::errors::LoggingError;

/// How long the lifecycle waits for an enabled telemetry backend to flush on suspend/shutdown.
///
/// Upstream uses 2 s for `sentry.io` DSNs and 0.5 s for self-hosted ones (`SentryTelemetryService.FlushAsync`).
/// The port keeps the 2 s budget; a backend with a different policy can clamp it.
pub const TELEMETRY_FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

/// Default log-file rotation threshold (4 MiB).
pub const DEFAULT_ROTATE_AT_BYTES: u64 = 4 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Telemetry
// ---------------------------------------------------------------------------

/// Crash/error reporting backend (`ITelemetryService`).
///
/// Only two operations exist upstream: whether reporting is enabled and flushing pending reports before the
/// process exits. The trait is `Send + Sync` because the lifecycle (UI thread) and the panic hook (any thread) both
/// hold it.
pub trait TelemetryService: Send + Sync + 'static {
    /// Whether a backend is configured. `false` means nothing is ever sent and [`flush`](Self::flush) is a no-op.
    fn is_enabled(&self) -> bool;

    /// Blocks until pending reports are sent or `timeout` elapses.
    fn flush(&self, timeout: Duration);
}

/// The default telemetry backend: disabled, sends nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopTelemetry;

impl TelemetryService for NoopTelemetry {
    fn is_enabled(&self) -> bool {
        false
    }

    fn flush(&self, _timeout: Duration) {}
}

// ---------------------------------------------------------------------------
// Logging setup
// ---------------------------------------------------------------------------

/// Options for [`init_logging`].
#[derive(Debug, Clone)]
pub struct LoggingOptions {
    /// Filter used when `RUST_LOG` is not set (for example `"warn"` or `"info"`).
    pub filter: String,
    /// Write log lines to stderr.
    pub stderr: bool,
    /// Colour stderr output (ignored for the log file, which is always plain).
    pub ansi: bool,
    /// Log file to append to. Its parent directory is created when missing.
    pub file: Option<PathBuf>,
    /// Rotate the existing file to `<name>.1` (replacing it) when it is at least this many bytes. `0` disables
    /// rotation.
    pub rotate_at_bytes: u64,
}

impl Default for LoggingOptions {
    fn default() -> Self {
        Self {
            filter: "info".to_string(),
            stderr: true,
            ansi: true,
            file: None,
            rotate_at_bytes: DEFAULT_ROTATE_AT_BYTES,
        }
    }
}

impl LoggingOptions {
    /// The app's defaults: `warn` filter in E2E test mode, `info` otherwise; stderr coloured only on a terminal;
    /// a log file under `log_dir` when one is given (`--print-dirs` runs without a file).
    #[must_use]
    pub fn for_app(test_mode: bool, log_dir: Option<&Path>) -> Self {
        Self {
            filter: if test_mode { "warn" } else { "info" }.to_string(),
            ansi: io::stderr().is_terminal(),
            file: log_dir.map(|dir| dir.join("screenbox.log")),
            ..Self::default()
        }
    }
}

/// Handle to the installed log file, kept for flushing from the panic hook and on shutdown.
#[derive(Clone, Debug, Default)]
pub struct LogHandle {
    file: Option<FileSink>,
}

impl LogHandle {
    /// Flushes buffered log output to the file, if a file sink is active.
    pub fn flush(&self) {
        if let Some(file) = &self.file {
            file.flush();
        }
    }

    /// The log file path, when file logging is active.
    #[must_use]
    pub fn log_path(&self) -> Option<&Path> {
        self.file.as_ref().map(|file| file.path.as_path())
    }
}

/// Installs the global `tracing` subscriber.
///
/// The filter comes from `RUST_LOG` when set and valid, otherwise from [`LoggingOptions::filter`]. Returns
/// [`LoggingError::AlreadyInitialized`] if a global subscriber is already installed (for example in a test process
/// that initialised logging itself).
pub fn init_logging(options: &LoggingOptions) -> Result<LogHandle, LoggingError> {
    let file = options
        .file
        .as_deref()
        .map(|path| FileSink::open(path, options.rotate_at_bytes))
        .transpose()?;

    let make_filter =
        || EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(&options.filter));

    let result = match (options.stderr, &file) {
        (true, Some(sink)) => tracing_subscriber::fmt()
            .with_env_filter(make_filter())
            .with_writer(io::stderr.and(sink.clone()))
            .with_ansi(false)
            .try_init(),
        (true, None) => tracing_subscriber::fmt()
            .with_env_filter(make_filter())
            .with_writer(io::stderr)
            .with_ansi(options.ansi)
            .try_init(),
        (false, Some(sink)) => tracing_subscriber::fmt()
            .with_env_filter(make_filter())
            .with_writer(sink.clone())
            .with_ansi(false)
            .try_init(),
        (false, None) => tracing_subscriber::fmt()
            .with_env_filter(make_filter())
            .with_writer(io::sink)
            .try_init(),
    };

    result.map_err(|_| LoggingError::AlreadyInitialized)?;
    Ok(LogHandle { file })
}

/// Installs the panic hook: log the panic, flush the log file and telemetry, then run the previous hook.
///
/// The previous hook is chained rather than replaced so the default backtrace/abort behaviour is preserved.
pub fn install_panic_hook(log: &LogHandle, telemetry: Option<Arc<dyn TelemetryService>>) {
    let file = log.file.clone();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = panic_payload_message(info.payload());
        let location = info.location().map_or_else(
            || "unknown".to_string(),
            |location| format!("{}:{}:{}", location.file(), location.line(), location.column()),
        );
        let backtrace = std::env::var_os("RUST_BACKTRACE")
            .is_some()
            .then(std::backtrace::Backtrace::force_capture);
        tracing::error!(
            panic = %payload,
            location = %location,
            backtrace = ?backtrace,
            "unhandled panic"
        );
        if let Some(file) = &file {
            file.flush();
        }
        if let Some(telemetry) = &telemetry
            && telemetry.is_enabled()
        {
            telemetry.flush(TELEMETRY_FLUSH_TIMEOUT);
        }
        previous(info);
    }));
}

/// Formats a panic payload (`&'static str`, `String` from `format!`, or anything else) as text.
#[must_use]
pub fn panic_payload_message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&'static str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("non-string panic payload")
}

// ---------------------------------------------------------------------------
// File sink
// ---------------------------------------------------------------------------

/// A cloneable file sink shared between the subscriber and the panic hook.
#[derive(Clone, Debug)]
struct FileSink {
    path: PathBuf,
    file: Arc<Mutex<File>>,
}

impl FileSink {
    fn open(path: &Path, rotate_at_bytes: u64) -> Result<Self, LoggingError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| LoggingError::OpenLogFile {
                path: path.to_path_buf(),
                source,
            })?;
        }
        if rotate_at_bytes > 0
            && let Ok(metadata) = std::fs::metadata(path)
            && metadata.len() >= rotate_at_bytes
        {
            let mut rotated = path.as_os_str().to_os_string();
            rotated.push(".1");
            let _ = std::fs::rename(path, PathBuf::from(rotated));
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|source| LoggingError::OpenLogFile {
                path: path.to_path_buf(),
                source,
            })?;
        Ok(Self {
            path: path.to_path_buf(),
            file: Arc::new(Mutex::new(file)),
        })
    }

    fn flush(&self) {
        let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = file.flush();
    }
}

impl<'a> MakeWriter<'a> for FileSink {
    type Writer = FileWriter<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        FileWriter(self.file.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// A single log write under the sink's mutex.
struct FileWriter<'a>(std::sync::MutexGuard<'a, File>);

impl Write for FileWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_payloads_are_stringified() {
        let text: &'static str = "static message";
        assert_eq!(panic_payload_message(&text), "static message");
        let owned = String::from("owned message");
        assert_eq!(panic_payload_message(&owned), "owned message");
        assert_eq!(panic_payload_message(&42_u32), "non-string panic payload");
    }

    #[test]
    fn for_app_sets_filter_and_optional_file() {
        let test_mode = LoggingOptions::for_app(true, Some(Path::new("/tmp/sbx/logs")));
        assert_eq!(test_mode.filter, "warn");
        assert_eq!(
            test_mode.file.as_deref(),
            Some(Path::new("/tmp/sbx/logs/screenbox.log"))
        );

        let normal = LoggingOptions::for_app(false, None);
        assert_eq!(normal.filter, "info");
        assert_eq!(normal.file, None);
    }

    #[test]
    fn noop_telemetry_is_disabled() {
        assert!(!NoopTelemetry.is_enabled());
        NoopTelemetry.flush(TELEMETRY_FLUSH_TIMEOUT);
    }

    #[test]
    fn file_sink_creates_parent_and_rotates_at_threshold() {
        let dir = std::env::temp_dir().join(format!(
            "screenbox-log-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("nested").join("screenbox.log");

        let sink = FileSink::open(&path, 8).expect("creates parent and file");
        {
            let mut writer = sink.make_writer();
            writer.write_all(b"12345678").expect("write");
        }
        sink.flush();
        assert_eq!(sink.path, path);
        assert_eq!(std::fs::metadata(&path).expect("metadata").len(), 8);

        // Reopening with the threshold reached moves the old file aside and starts fresh.
        let reopened = FileSink::open(&path, 8).expect("rotates");
        reopened.flush();
        let rotated = PathBuf::from(format!("{}.1", path.display()));
        assert_eq!(std::fs::read(&rotated).expect("rotated exists"), b"12345678");
        assert_eq!(std::fs::metadata(&path).expect("new file").len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
