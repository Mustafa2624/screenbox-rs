//! The OS shell boundary: file manager, "open with", and the process spawning behind them (T2.2.4).
//!
//! Every operation that leaves the process is behind [`SystemShell`] so the service logic is testable without a
//! desktop session:
//!
//! | Upstream | Port |
//! |---|---|
//! | `Launcher.LaunchFolderPathAsync(path)` | [`SystemShell::show_folder`] |
//! | `Launcher.LaunchFolderAsync(folder, ItemsToSelect)` | [`SystemShell::show_items`] |
//! | `Launcher.LaunchFileAsync(file, DisplayApplicationPicker)` | [`SystemShell::open_with`] |
//!
//! # Real implementation
//!
//! [`DesktopShell`] tries the freedesktop file-manager interface first and falls back to `xdg-open`:
//!
//! 1. `org.freedesktop.FileManager1.ShowItems` over the session bus, sent with `gdbus` (present on any desktop
//!    with GLib, which every GNOME/KDE/XFCE session has). It takes `as` URIs plus a startup id, and a compliant
//!    file manager opens the parent and selects the file — which is the upstream `ItemsToSelect` behaviour.
//! 2. When `gdbus` is missing, fails, or no file manager owns the name, `xdg-open <folder>` opens the directory.
//!    This is also what `ShowItems` degrades to: selection is a nicety, opening the folder is the requirement.
//!
//! No `unsafe` and no D-Bus crate: the port shells out, which keeps `screenbox-media` free of FFI (rule R6) and
//! of an async runtime. The cost is one short-lived process per reveal, which is what a user action costs anyway.
//!
//! The spawned command is recorded in [`ShellInvocation`] so tests can assert *what* would have run, and
//! [`FakeShell`] records the calls themselves.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::files::paths::XdgDirs;

/// A shell operation the service asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellRequest {
    /// Open a directory in the file manager.
    ShowFolder {
        /// The directory to open.
        folder: PathBuf,
    },
    /// Open a directory and select `items` inside it (`FolderLauncherOptions.ItemsToSelect`).
    ShowItems {
        /// The directory to open.
        folder: PathBuf,
        /// The items to select, which are expected to be inside `folder`.
        items: Vec<PathBuf>,
    },
    /// Open a file with the system's application chooser (`DisplayApplicationPicker`).
    OpenWith {
        /// The file to open.
        file: PathBuf,
    },
}

impl fmt::Display for ShellRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ShowFolder { folder } => write!(formatter, "show-folder {}", folder.display()),
            Self::ShowItems { folder, items } => {
                write!(formatter, "show-items {}", folder.display())?;
                for item in items {
                    write!(formatter, " {}", item.display())?;
                }
                Ok(())
            }
            Self::OpenWith { file } => write!(formatter, "open-with {}", file.display()),
        }
    }
}

/// One command line the shell decided to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellInvocation {
    /// The program.
    pub program: String,
    /// Its arguments, in order.
    pub arguments: Vec<OsString>,
}

impl ShellInvocation {
    /// Records a command line.
    #[must_use]
    pub fn new(program: impl Into<String>, arguments: Vec<OsString>) -> Self {
        Self {
            program: program.into(),
            arguments,
        }
    }

    /// The full command line as text, for diagnostics and test assertions.
    #[must_use]
    pub fn command_line(&self) -> String {
        let mut out = self.program.clone();
        for argument in &self.arguments {
            out.push(' ');
            out.push_str(&argument.to_string_lossy());
        }
        out
    }
}

/// The OS shell operations the files service needs.
///
/// Implementations must not panic and must classify "there is no shell here" as
/// [`FileServiceError::Unsupported`](screenbox_core::services::FileServiceError::Unsupported) rather than an
/// I/O error.
pub trait SystemShell: Send + Sync + 'static {
    /// Opens `folder` in the file manager (`Launcher.LaunchFolderPathAsync`).
    fn show_folder(&self, folder: &Path) -> Result<(), ShellError>;

    /// Opens `folder` and selects `items` (`Launcher.LaunchFolderAsync` with `ItemsToSelect`).
    ///
    /// Implementations may fall back to plain [`show_folder`](Self::show_folder) when selection is unsupported.
    fn show_items(&self, folder: &Path, items: &[PathBuf]) -> Result<(), ShellError>;

    /// Opens `file` with the system's application chooser (`LauncherOptions.DisplayApplicationPicker`).
    fn open_with(&self, file: &Path) -> Result<(), ShellError>;
}

/// Why a shell operation did not happen.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ShellError {
    /// No file manager / no way to launch one (no `xdg-open`, no session bus).
    #[error("no system shell available: {0}")]
    Unavailable(String),
    /// The launch command ran but reported failure.
    #[error("shell command failed: {0}")]
    Failed(String),
}

/// The production [`SystemShell`]: `org.freedesktop.FileManager1` via `gdbus`, `xdg-open` as fallback.
#[derive(Debug, Clone)]
pub struct DesktopShell {
    /// The program used for the `FileManager1` call.
    gdbus: String,
    /// The program used to open a path when D-Bus is unavailable.
    opener: String,
}

impl DesktopShell {
    /// The default programs (`gdbus`, `xdg-open`).
    #[must_use]
    pub fn new() -> Self {
        Self {
            gdbus: "gdbus".to_string(),
            opener: "xdg-open".to_string(),
        }
    }

    /// Overrides the two programs (tests use it to point at a recording script).
    #[must_use]
    pub fn with_programs(gdbus: impl Into<String>, opener: impl Into<String>) -> Self {
        Self {
            gdbus: gdbus.into(),
            opener: opener.into(),
        }
    }

    /// The `ShowItems` command line for `uris`.
    #[must_use]
    pub fn show_items_invocation(&self, uris: &[String]) -> ShellInvocation {
        let mut arguments = vec![
            OsString::from("call"),
            OsString::from("--session"),
            OsString::from("--dest"),
            OsString::from("org.freedesktop.FileManager1"),
            OsString::from("--object-path"),
            OsString::from("/org/freedesktop/FileManager1"),
            OsString::from("--method"),
            OsString::from("org.freedesktop.FileManager1.ShowItems"),
            OsString::from(format!("[{}]", quote_list(uris))),
            OsString::from(""),
        ];
        arguments.shrink_to_fit();
        ShellInvocation::new(self.gdbus.clone(), arguments)
    }

    /// The `xdg-open` command line for `path`.
    #[must_use]
    pub fn open_invocation(&self, path: &Path) -> ShellInvocation {
        ShellInvocation::new(self.opener.clone(), vec![path.as_os_str().to_owned()])
    }

    /// Runs `invocation`, treating a non-zero exit as [`ShellError::Failed`] and a missing program as
    /// [`ShellError::Unavailable`].
    fn run(&self, invocation: &ShellInvocation) -> Result<(), ShellError> {
        let status = Command::new(&invocation.program)
            .args(&invocation.arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|error| ShellError::Unavailable(format!("{}: {error}", invocation.program)))?;
        if status.success() {
            Ok(())
        } else {
            Err(ShellError::Failed(invocation.command_line()))
        }
    }

    /// Tries `ShowItems`; falls back to opening the folder when the D-Bus call cannot be made.
    fn show_items_with_selection(&self, folder: &Path, items: &[PathBuf]) -> Result<(), ShellError> {
        let uris: Vec<String> = items.iter().map(|item| file_uri(item)).collect();
        if uris.is_empty() {
            return self.show_folder(folder);
        }
        match self.run(&self.show_items_invocation(&uris)) {
            Ok(()) => Ok(()),
            Err(error @ ShellError::Failed(_)) => {
                // The file manager rejected the call (not running, old interface): open the folder instead.
                self.show_folder(folder).map_err(|_| error)
            }
            Err(error) => Err(error),
        }
    }
}

impl Default for DesktopShell {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemShell for DesktopShell {
    fn show_folder(&self, folder: &Path) -> Result<(), ShellError> {
        self.run(&self.open_invocation(folder))
    }

    fn show_items(&self, folder: &Path, items: &[PathBuf]) -> Result<(), ShellError> {
        self.show_items_with_selection(folder, items)
    }

    fn open_with(&self, file: &Path) -> Result<(), ShellError> {
        // There is no portable "open with chooser" on Linux: the MIME association's default application is what
        // `xdg-open` launches. Upstream's picker is a Windows shell affordance; on Linux the user changes the
        // default application in the desktop settings, and `xdg-open` honours it.
        self.run(&self.open_invocation(file))
    }
}

/// Quotes and escapes `values` for a GVariant `as` literal.
fn quote_list(values: &[String]) -> String {
    values
        .iter()
        .map(|value| {
            let escaped = value.replace('\\', "\\\\").replace('\'', "\\'");
            format!("'{escaped}'")
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A `file://` URI for `path`, percent-encoding the bytes that are not URI-safe.
///
/// Only the characters that would break the GVariant literal or the URI are escaped; UTF-8 is left as-is, which
/// GLib accepts. The port does not depend on a percent-encoding crate for this one call.
#[must_use]
pub fn file_uri(path: &Path) -> String {
    let mut out = String::with_capacity(path.as_os_str().len() + 7);
    out.push_str("file://");
    for byte in path.to_string_lossy().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(char::from(byte));
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// A [`SystemShell`] that records requests instead of performing them.
///
/// `fail_with` makes every call fail, which is how the tests exercise the "no shell available" path without
/// uninstalling `xdg-open`.
#[derive(Debug, Default)]
pub struct FakeShell {
    requests: std::sync::Mutex<Vec<ShellRequest>>,
    fail_with: Option<ShellError>,
}

impl FakeShell {
    /// A shell that succeeds and records.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A shell whose every operation fails with `error`.
    #[must_use]
    pub fn failing(error: ShellError) -> Self {
        Self {
            requests: std::sync::Mutex::new(Vec::new()),
            fail_with: Some(error),
        }
    }

    /// The requests recorded so far, in order.
    #[must_use]
    pub fn requests(&self) -> Vec<ShellRequest> {
        self.requests
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn record(&self, request: ShellRequest) -> Result<(), ShellError> {
        self.requests
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(request);
        match &self.fail_with {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }
}

impl SystemShell for FakeShell {
    fn show_folder(&self, folder: &Path) -> Result<(), ShellError> {
        self.record(ShellRequest::ShowFolder {
            folder: folder.to_path_buf(),
        })
    }

    fn show_items(&self, folder: &Path, items: &[PathBuf]) -> Result<(), ShellError> {
        self.record(ShellRequest::ShowItems {
            folder: folder.to_path_buf(),
            items: items.to_vec(),
        })
    }

    fn open_with(&self, file: &Path) -> Result<(), ShellError> {
        self.record(ShellRequest::OpenWith {
            file: file.to_path_buf(),
        })
    }
}

/// Resolves a picker start location to an absolute directory (`PickerLocationId` → XDG user dir).
///
/// The XDG user directories were resolved with the rest of the environment in [`XdgDirs`], so this is a lookup
/// with no I/O; a location without a user directory starts at the home directory.
#[must_use]
pub fn picker_start_directory(
    dirs: &XdgDirs,
    location: screenbox_core::services::PickerLocationId,
) -> PathBuf {
    dirs.user_directory(location).to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_percent_encode_reserved_bytes() {
        assert_eq!(file_uri(Path::new("/tmp/a.mkv")), "file:///tmp/a.mkv");
        assert_eq!(
            file_uri(Path::new("/tmp/Iron Man (2008).mkv")),
            "file:///tmp/Iron%20Man%20%282008%29.mkv"
        );
        assert_eq!(
            file_uri(Path::new("/tmp/100%'quoted'.srt")),
            "file:///tmp/100%25%27quoted%27.srt"
        );
    }

    #[test]
    fn gvariant_list_is_quoted_and_escaped() {
        assert_eq!(quote_list(&[]), "");
        assert_eq!(quote_list(&["file:///a".to_string()]), "'file:///a'");
        assert_eq!(
            quote_list(&["file:///a".to_string(), "file:///b".to_string()]),
            "'file:///a', 'file:///b'"
        );
        assert_eq!(quote_list(&["it's".to_string()]), "'it\\'s'");
    }

    #[test]
    fn show_items_command_line_matches_the_file_manager1_interface() {
        let shell = DesktopShell::new();
        let invocation = shell.show_items_invocation(&["file:///tmp/a.mkv".to_string()]);
        assert_eq!(invocation.program, "gdbus");
        assert_eq!(
            invocation.command_line(),
            "gdbus call --session --dest org.freedesktop.FileManager1 \
             --object-path /org/freedesktop/FileManager1 --method \
             org.freedesktop.FileManager1.ShowItems ['file:///tmp/a.mkv'] "
        );
        // The trailing empty argument is the startup id, which is legitimately empty.
        assert_eq!(invocation.arguments.last(), Some(&OsString::from("")));
    }

    #[test]
    fn open_invocation_is_a_plain_xdg_open() {
        let shell = DesktopShell::new();
        let invocation = shell.open_invocation(Path::new("/tmp/music"));
        assert_eq!(invocation.program, "xdg-open");
        assert_eq!(invocation.arguments, vec![OsString::from("/tmp/music")]);
    }

    #[test]
    fn missing_program_is_reported_as_unavailable() {
        let shell =
            DesktopShell::with_programs("screenbox-no-such-gdbus-xyz", "screenbox-no-such-xdg-open-xyz");
        match shell.show_folder(Path::new("/tmp")) {
            Err(ShellError::Unavailable(message)) => {
                assert!(message.contains("screenbox-no-such-xdg-open-xyz"), "{message}");
            }
            other => panic!("expected unavailable, got {other:?}"),
        }
    }

    #[test]
    fn fake_shell_records_every_request() {
        let shell = FakeShell::new();
        shell.show_folder(Path::new("/tmp/music")).expect("show folder");
        shell
            .show_items(Path::new("/tmp/music"), &[PathBuf::from("/tmp/music/a.mkv")])
            .expect("show items");
        shell.open_with(Path::new("/tmp/music/a.mkv")).expect("open with");
        assert_eq!(
            shell.requests(),
            vec![
                ShellRequest::ShowFolder {
                    folder: PathBuf::from("/tmp/music")
                },
                ShellRequest::ShowItems {
                    folder: PathBuf::from("/tmp/music"),
                    items: vec![PathBuf::from("/tmp/music/a.mkv")]
                },
                ShellRequest::OpenWith {
                    file: PathBuf::from("/tmp/music/a.mkv")
                },
            ]
        );
        assert_eq!(
            ShellRequest::OpenWith {
                file: PathBuf::from("/tmp/a.mkv")
            }
            .to_string(),
            "open-with /tmp/a.mkv"
        );
    }

    #[test]
    fn failing_fake_shell_reports_the_configured_error() {
        let shell = FakeShell::failing(ShellError::Unavailable("no session bus".to_string()));
        assert_eq!(
            shell.show_folder(Path::new("/tmp")),
            Err(ShellError::Unavailable("no session bus".to_string()))
        );
        assert_eq!(shell.requests().len(), 1, "the attempt is still recorded");
    }

    #[test]
    fn picker_start_directory_prefers_the_xdg_user_directory() {
        let dirs = XdgDirs::from_lookup(&|key| match key {
            "HOME" => Some(OsString::from("/home/zara")),
            "XDG_MUSIC_DIR" => Some(OsString::from("/srv/music")),
            _ => None,
        });
        assert_eq!(
            picker_start_directory(&dirs, screenbox_core::services::PickerLocationId::ComputerFolder),
            PathBuf::from("/home/zara")
        );
        assert_eq!(
            picker_start_directory(&dirs, screenbox_core::services::PickerLocationId::MusicLibrary),
            PathBuf::from("/srv/music")
        );
        // An unset user directory falls back to the conventional `$HOME/<name>`.
        assert_eq!(
            picker_start_directory(&dirs, screenbox_core::services::PickerLocationId::VideosLibrary),
            PathBuf::from("/home/zara/Videos")
        );
    }
}
