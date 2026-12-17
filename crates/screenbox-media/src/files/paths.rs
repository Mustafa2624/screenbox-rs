//! XDG base directories and the app's Linux path layout (T2.2.1).
//!
//! Upstream's locations come from WinRT: `ApplicationData.Current.LocalFolder` (database, migration files),
//! `ApplicationData.Current.TemporaryFolder` (snapshot scratch), `KnownFolders.PicturesLibrary` (frame captures),
//! `KnownLibraryId` (picker start location). On Linux the equivalents are the XDG base directories and the XDG
//! user directories:
//!
//! | Purpose | Upstream | Port |
//! |---|---|---|
//! | Data (DB, app files) | `LocalFolder` | `$XDG_DATA_HOME/screenbox` (default `~/.local/share/screenbox`) |
//! | Settings | `RoamingFolder` / `LocalSettings` | `$XDG_CONFIG_HOME/screenbox` (default `~/.config/screenbox`) |
//! | Cache (logs, collages) | `TemporaryFolder`, `ApplicationData.Current.LocalCacheFolder` | `$XDG_CACHE_HOME/screenbox` (default `~/.cache/screenbox`) |
//! | Logs | `LocalState` log files | `<cache>/logs` |
//! | Database | `LocalFolder/screenbox.db` | `<data>/screenbox.db` |
//! | Snapshot scratch | `TemporaryFolder/snapshot_<ticks>` | `<cache>/snapshot_<ticks>` (removed after use) |
//! | Playlist collages | app temp/cache | `<cache>/PlaylistThumbnails` (P2-B4 uses it) |
//! | Frame captures | `SaveFolder/Screenbox` (Pictures library) | `$XDG_PICTURES_DIR/Screenbox` or `~/Pictures/Screenbox` |
//! | Frame captures fallback | `KnownFolders.AppCaptures` | `<data>/Captures` (a directory `screenbox-media` owns) |
//!
//! Every variable follows the XDG rules: an unset *or empty* variable falls back to the default, and a relative
//! XDG directory is ignored in favour of the default (the spec requires absolute paths). `HOME` missing entirely
//! is the only case where the fallback is relative (`.`), so pure path-building never fails.
//!
//! # Test overrides
//!
//! The resolver reads the process environment. Tests that must not touch the user's real directories run in a
//! child process (see the integration tests) or call [`XdgDirs::from_lookup`] with their own lookup function;
//! `screenbox-app`'s `--data-dir`/`--config-dir`/`--cache-dir` translate to [`XdgDirs`] through
//! [`XdgDirs::with_overrides`].

use std::path::{Path, PathBuf};

/// Resolves an environment variable by name.
///
/// `XdgDirs::resolve` uses [`std::env::var_os`]; tests pass a map.
pub type EnvLookup<'a> = &'a dyn Fn(&str) -> Option<std::ffi::OsString>;

/// The resolved XDG base directories for Screenbox.
///
/// `data`, `config` and `cache` are the *application* directories (already suffixed with `screenbox`), because
/// every consumer wants the app's directory, not the base. The unsuffixed bases are not exposed: the only other
/// location the port reads is `XDG_PICTURES_DIR` (and its siblings), which is a user directory, not a base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XdgDirs {
    /// `$XDG_DATA_HOME/screenbox`.
    pub data: PathBuf,
    /// `$XDG_CONFIG_HOME/screenbox`.
    pub config: PathBuf,
    /// `$XDG_CACHE_HOME/screenbox`.
    pub cache: PathBuf,
    /// The user's home directory (`$HOME`, or `.` when unset).
    pub home: PathBuf,
    /// `$XDG_PICTURES_DIR`, or `$HOME/Pictures`.
    pub pictures: PathBuf,
    /// `$XDG_DOCUMENTS_DIR`, or `$HOME/Documents`.
    pub documents: PathBuf,
    /// `$XDG_DOWNLOAD_DIR`, or `$HOME/Downloads`.
    pub downloads: PathBuf,
    /// `$XDG_MUSIC_DIR`, or `$HOME/Music`.
    pub music: PathBuf,
    /// `$XDG_VIDEOS_DIR`, or `$HOME/Videos`.
    pub videos: PathBuf,
    /// `$XDG_DESKTOP_DIR`, or `$HOME/Desktop`.
    pub desktop: PathBuf,
}

impl XdgDirs {
    /// The application directory name under each base.
    pub const APP_DIR: &'static str = "screenbox";

    /// Resolves from the process environment.
    #[must_use]
    pub fn resolve() -> Self {
        Self::from_lookup(&|key| std::env::var_os(key))
    }

    /// Resolves using `lookup` instead of the process environment.
    ///
    /// Empty and relative values of the three base variables are ignored, as the XDG spec requires. A relative
    /// user-directory value is likewise ignored, since a picker start location must be absolute.
    #[must_use]
    pub fn from_lookup(lookup: EnvLookup<'_>) -> Self {
        let home = lookup("HOME")
            .filter(|value| !value.is_empty())
            .map_or_else(|| PathBuf::from("."), PathBuf::from);
        let base = |variable: &str, fallback: &[&str]| -> PathBuf {
            lookup(variable)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| fallback.iter().fold(home.clone(), |acc, part| acc.join(part)))
        };
        let user_dir = |variable: &str, fallback: &str| -> PathBuf {
            lookup(variable)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
        };
        let data = base("XDG_DATA_HOME", &[".local", "share"]).join(Self::APP_DIR);
        let config = base("XDG_CONFIG_HOME", &[".config"]).join(Self::APP_DIR);
        let cache = base("XDG_CACHE_HOME", &[".cache"]).join(Self::APP_DIR);
        Self {
            data,
            config,
            cache,
            documents: user_dir("XDG_DOCUMENTS_DIR", "Documents"),
            downloads: user_dir("XDG_DOWNLOAD_DIR", "Downloads"),
            music: user_dir("XDG_MUSIC_DIR", "Music"),
            pictures: user_dir("XDG_PICTURES_DIR", "Pictures"),
            videos: user_dir("XDG_VIDEOS_DIR", "Videos"),
            desktop: user_dir("XDG_DESKTOP_DIR", "Desktop"),
            home,
        }
    }

    /// The user directory a picker start location maps to.
    ///
    /// The directories were resolved with the rest of the environment, so this needs no lookup of its own; a
    /// location with no user directory (`ComputerFolder`, `HomeGroup`) starts at [`home`](Self::home).
    #[must_use]
    pub fn user_directory(&self, location: screenbox_core::services::PickerLocationId) -> &Path {
        use screenbox_core::services::PickerLocationId;
        match location {
            PickerLocationId::DocumentsLibrary => &self.documents,
            PickerLocationId::Downloads => &self.downloads,
            PickerLocationId::MusicLibrary => &self.music,
            PickerLocationId::PicturesLibrary => &self.pictures,
            PickerLocationId::VideosLibrary => &self.videos,
            PickerLocationId::Desktop => &self.desktop,
            PickerLocationId::ComputerFolder | PickerLocationId::HomeGroup => &self.home,
        }
    }

    /// Replaces the three application directories (`--data-dir`/`--config-dir`/`--cache-dir`).
    ///
    /// `pictures` stays as resolved from the environment, matching the app: there is no `--pictures-dir` flag.
    #[must_use]
    pub fn with_overrides(
        mut self,
        data: Option<PathBuf>,
        config: Option<PathBuf>,
        cache: Option<PathBuf>,
    ) -> Self {
        if let Some(data) = data {
            self.data = data;
        }
        if let Some(config) = config {
            self.config = config;
        }
        if let Some(cache) = cache {
            self.cache = cache;
        }
        self
    }

    /// The SQLite database file (`LocalFolder/screenbox.db`).
    #[must_use]
    pub fn database(&self) -> PathBuf {
        self.data.join("screenbox.db")
    }

    /// The settings file (`$XDG_CONFIG_HOME/screenbox/settings.json`, P3-B3).
    #[must_use]
    pub fn settings(&self) -> PathBuf {
        self.config.join("settings.json")
    }

    /// The log directory (`<cache>/logs`).
    #[must_use]
    pub fn logs(&self) -> PathBuf {
        self.cache.join("logs")
    }

    /// The playlist collage cache (`<cache>/PlaylistThumbnails`, P2-B4).
    #[must_use]
    pub fn playlist_thumbnails(&self) -> PathBuf {
        self.cache.join("PlaylistThumbnails")
    }

    /// The default frame-capture destination (`<Pictures>/Screenbox`, upstream's `SaveFolder/Screenbox`).
    #[must_use]
    pub fn frame_capture_folder(&self) -> PathBuf {
        self.pictures.join("Screenbox")
    }

    /// The frame-capture fallback when the pictures directory is unusable (upstream `KnownFolders.AppCaptures`).
    ///
    /// `<data>/Captures` is inside the directory the app owns, so no extra permission is ever needed.
    #[must_use]
    pub fn app_captures(&self) -> PathBuf {
        self.data.join("Captures")
    }

    /// Creates the data, config and cache directories (and their parents).
    ///
    /// The database path's parent is created as part of `data`. Returns the first failure.
    pub fn prepare(&self) -> std::io::Result<()> {
        for dir in [&self.data, &self.config, &self.cache] {
            std::fs::create_dir_all(dir)?;
        }
        debug_assert!(
            self.owns(&self.database()),
            "database must live inside the data directory"
        );
        Ok(())
    }

    /// Whether `path` is inside the data directory.
    #[must_use]
    pub fn owns(&self, path: &Path) -> bool {
        path.starts_with(&self.data)
    }

    /// Whether `path` is inside one of the three application directories.
    #[must_use]
    pub fn owns_any(&self, path: &Path) -> bool {
        [&self.data, &self.config, &self.cache]
            .iter()
            .any(|dir| path.starts_with(dir))
    }
}

impl std::fmt::Display for XdgDirs {
    /// `data=<data> config=<config> cache=<cache>`, the `--print-dirs` line.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "data={} config={} cache={}",
            self.data.display(),
            self.config.display(),
            self.cache.display()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::OsString;

    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let map: HashMap<String, OsString> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), OsString::from(*value)))
            .collect();
        move |key: &str| map.get(key).cloned()
    }

    fn resolve(pairs: &[(&str, &str)]) -> XdgDirs {
        let lookup = lookup(pairs);
        XdgDirs::from_lookup(&lookup)
    }

    #[test]
    fn defaults_follow_the_xdg_base_directory_spec() {
        let dirs = resolve(&[("HOME", "/home/zara")]);
        assert_eq!(dirs.data, PathBuf::from("/home/zara/.local/share/screenbox"));
        assert_eq!(dirs.config, PathBuf::from("/home/zara/.config/screenbox"));
        assert_eq!(dirs.cache, PathBuf::from("/home/zara/.cache/screenbox"));
        assert_eq!(dirs.pictures, PathBuf::from("/home/zara/Pictures"));
        assert_eq!(
            dirs.database(),
            PathBuf::from("/home/zara/.local/share/screenbox/screenbox.db")
        );
        assert_eq!(
            dirs.settings(),
            PathBuf::from("/home/zara/.config/screenbox/settings.json")
        );
        assert_eq!(dirs.logs(), PathBuf::from("/home/zara/.cache/screenbox/logs"));
        assert_eq!(
            dirs.playlist_thumbnails(),
            PathBuf::from("/home/zara/.cache/screenbox/PlaylistThumbnails")
        );
        assert_eq!(
            dirs.frame_capture_folder(),
            PathBuf::from("/home/zara/Pictures/Screenbox")
        );
        assert_eq!(
            dirs.app_captures(),
            PathBuf::from("/home/zara/.local/share/screenbox/Captures")
        );
    }

    #[test]
    fn xdg_variables_override_the_defaults() {
        let dirs = resolve(&[
            ("HOME", "/home/zara"),
            ("XDG_DATA_HOME", "/srv/data"),
            ("XDG_CONFIG_HOME", "/srv/config"),
            ("XDG_CACHE_HOME", "/srv/cache"),
            ("XDG_PICTURES_DIR", "/srv/pics"),
        ]);
        assert_eq!(dirs.data, PathBuf::from("/srv/data/screenbox"));
        assert_eq!(dirs.config, PathBuf::from("/srv/config/screenbox"));
        assert_eq!(dirs.cache, PathBuf::from("/srv/cache/screenbox"));
        assert_eq!(dirs.pictures, PathBuf::from("/srv/pics"));
        assert_eq!(dirs.database(), PathBuf::from("/srv/data/screenbox/screenbox.db"));
        assert_eq!(dirs.frame_capture_folder(), PathBuf::from("/srv/pics/Screenbox"));
        assert_eq!(dirs.app_captures(), PathBuf::from("/srv/data/screenbox/Captures"));
    }

    #[test]
    fn empty_or_relative_xdg_values_fall_back_to_defaults() {
        let dirs = resolve(&[
            ("HOME", "/home/zara"),
            ("XDG_DATA_HOME", ""),
            ("XDG_CONFIG_HOME", "relative/config"),
            ("XDG_CACHE_HOME", "."),
            ("XDG_PICTURES_DIR", "relative/pics"),
        ]);
        assert_eq!(dirs.data, PathBuf::from("/home/zara/.local/share/screenbox"));
        assert_eq!(dirs.config, PathBuf::from("/home/zara/.config/screenbox"));
        assert_eq!(dirs.cache, PathBuf::from("/home/zara/.cache/screenbox"));
        assert_eq!(dirs.pictures, PathBuf::from("/home/zara/Pictures"));
    }

    #[test]
    fn missing_home_stays_relative_instead_of_failing() {
        let dirs = resolve(&[]);
        assert_eq!(dirs.home, PathBuf::from("."));
        assert_eq!(dirs.data, PathBuf::from("./.local/share/screenbox"));
        assert_eq!(dirs.config, PathBuf::from("./.config/screenbox"));
        assert_eq!(dirs.cache, PathBuf::from("./.cache/screenbox"));
        assert_eq!(dirs.pictures, PathBuf::from("./Pictures"));
    }

    #[test]
    fn overrides_replace_only_the_three_app_directories() {
        let dirs = resolve(&[("HOME", "/home/zara"), ("XDG_PICTURES_DIR", "/home/zara/Imagery")])
            .with_overrides(
                Some(PathBuf::from("/tmp/sbx/data")),
                Some(PathBuf::from("/tmp/sbx/config")),
                Some(PathBuf::from("/tmp/sbx/cache")),
            );
        assert_eq!(dirs.data, PathBuf::from("/tmp/sbx/data"));
        assert_eq!(dirs.config, PathBuf::from("/tmp/sbx/config"));
        assert_eq!(dirs.cache, PathBuf::from("/tmp/sbx/cache"));
        assert_eq!(dirs.database(), PathBuf::from("/tmp/sbx/data/screenbox.db"));
        assert_eq!(dirs.pictures, PathBuf::from("/home/zara/Imagery"));

        let partial = dirs
            .clone()
            .with_overrides(None, Some(PathBuf::from("/tmp/cfg")), None);
        assert_eq!(partial.data, dirs.data);
        assert_eq!(partial.config, PathBuf::from("/tmp/cfg"));
        assert_eq!(partial.cache, dirs.cache);
    }

    #[test]
    fn owns_checks_the_data_directory_and_ownership_of_any_app_dir() {
        let dirs = resolve(&[("HOME", "/home/zara")]);
        assert!(dirs.owns(&dirs.database()));
        assert!(dirs.owns(Path::new("/home/zara/.local/share/screenbox/Captures/x.png")));
        assert!(!dirs.owns(Path::new("/home/zara/.local/share/screenbox-other/x")));
        assert!(!dirs.owns(&dirs.settings()));
        assert!(dirs.owns_any(&dirs.settings()));
        assert!(dirs.owns_any(&dirs.logs()));
        assert!(!dirs.owns_any(Path::new("/home/zara/Pictures/Screenbox/x.png")));
    }

    #[test]
    fn prepare_creates_the_three_application_directories() {
        let root = std::env::temp_dir().join(format!("sbx-xdg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dirs = resolve(&[("HOME", "/home/unused")]).with_overrides(
            Some(root.join("data")),
            Some(root.join("config")),
            Some(root.join("cache")),
        );
        dirs.prepare().expect("prepare");
        assert!(dirs.data.is_dir() && dirs.config.is_dir() && dirs.cache.is_dir());
        // Idempotent, like `create_dir_all`.
        dirs.prepare().expect("prepare again");
        std::fs::remove_dir_all(&root).ok();
    }
}
