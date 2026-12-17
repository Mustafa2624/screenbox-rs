//! Platform identity and capability probes (`Screenbox.Core/Helpers/SystemInformation.cs`).
//!
//! Upstream answers two kinds of question:
//!
//! - **Where am I running?** `DeviceFamily` is `"Windows.Desktop"` or `"Windows.Xbox"`, and `IsDesktop`/`IsXbox` are
//!   derived from it. The UI uses the Xbox answer to switch to gamepad-first layout and to hide mouse affordances.
//! - **Which Windows API contracts are available?** `ApiInformation.IsApiContractPresent` and
//!   `IsMethodPresent` gate code that only compiles against a newer SDK: `KnownFolders.RequestAccessAsync` (contract
//!   10), per-app-folder library access (contract 11) and `StorageLibraryChangeReader.GetLastChangeId`.
//!
//! # The Linux port
//!
//! There is one device family, so [`DEVICE_FAMILY`] is `"Linux"`, [`is_desktop`] is `true` and [`is_xbox`] is
//! `false`. The Xbox branch is kept rather than deleted because the UI code that reads it (P7) is ported as-is, and
//! a port that silently changed a `bool` would be harder to diff.
//!
//! The three capability probes have **no Linux equivalent**: they ask whether a specific Windows API exists. The
//! port answers `false` for all three, which makes every caller take its fallback path — the same path a Windows
//! machine without the contract takes. The functions are kept (rather than dropped) so the call sites in P4/P5 keep
//! their shape and so the reason is documented where they are used. The storage layer that replaces
//! `StorageLibrary` on Linux is P2-B2's [`crate::services::files`] and it does not need a change-id probe.
//!
//! # Logging
//!
//! Upstream's `DefaultLogging` initialises `Microsoft.Extensions.Logging` with a debug provider. That is not ported
//! here: P1-B3 already owns logging in [`crate::runtime::diagnostics::init_logging`], which configures
//! `tracing-subscriber` with the same level filtering plus file rotation and telemetry. There is deliberately no
//! second initialiser.

/// The device family this build targets (`SystemInformation.DeviceFamily`).
pub const DEVICE_FAMILY: &str = "Linux";

/// Whether this is a desktop device (`SystemInformation.IsDesktop`).
///
/// Always `true` on Linux: there is no Xbox build, and the handheld/console layouts upstream switches to do not
/// exist here.
#[must_use]
pub const fn is_desktop() -> bool {
    true
}

/// Whether this is an Xbox (`SystemInformation.IsXbox`).
///
/// Always `false`; see [`is_desktop`].
#[must_use]
pub const fn is_xbox() -> bool {
    false
}

/// Whether `KnownFolders.RequestAccessAsync` is available (`IsKnownFolderRequestAccessSupported`).
///
/// `false`: the probe asks for `Windows.Foundation.UniversalApiContract` version 10, which no Linux system has.
/// Callers fall back to the plain filesystem path.
#[must_use]
pub const fn is_known_folder_request_access_supported() -> bool {
    false
}

/// Whether a library can be opened per-app-folder (`IsKnownFolderAllowedPerAppFolderSupported`).
///
/// `false`: the probe asks for `Windows.Foundation.UniversalApiContract` version 11.
#[must_use]
pub const fn is_known_folder_allowed_per_app_folder_supported() -> bool {
    false
}

/// Whether `StorageLibraryChangeReader.GetLastChangeId` is available (`IsStorageLibraryLastChangeIdSupported`).
///
/// `false`: the probe asks WinRT for a method on a Windows-only type. Library rescans on Linux are driven by
/// inotify and by an explicit user refresh, not by a storage-library change id.
#[must_use]
pub const fn is_storage_library_last_change_id_supported() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_family_is_linux() {
        assert_eq!(DEVICE_FAMILY, "Linux");
    }

    #[test]
    fn the_platform_is_a_desktop_and_never_an_xbox() {
        assert!(is_desktop());
        assert!(!is_xbox());
    }

    #[test]
    fn every_windows_api_contract_probe_is_false() {
        assert!(!is_known_folder_request_access_supported());
        assert!(!is_known_folder_allowed_per_app_folder_supported());
        assert!(!is_storage_library_last_change_id_supported());
    }
}
