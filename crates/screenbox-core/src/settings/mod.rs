//! Settings persistence and the metadata the settings UI needs (P3-B3).
//!
//! Upstream stores settings in the UWP `ApplicationData.Current.LocalSettings` container — an `IPropertySet` keyed by
//! strings like `"General/Theme"` holding `bool`/`int`/`double`/`string` values, with enums written as their integer
//! form. On Linux the equivalent is a JSON object in `$XDG_CONFIG_HOME/screenbox/settings.json`, which is what
//! [`SettingsFile`] implements behind the same [`SettingsStorage`](crate::state::SettingsStorage) trait the contexts
//! already use.
//!
//! | Piece | Upstream | Port |
//! |---|---|---|
//! | Storage | `SettingsStorage` over `IPropertySet` | [`SettingsFile`] (JSON, atomic replace) |
//! | Test storage | `MemorySettingsStorage` | [`MemorySettingsStorage`](crate::testing::MemorySettingsStorage) |
//! | Contexts | `SettingsContextBase<TSelf>` + 4 contexts | [`state`](crate::state) (P1-B2) |
//! | Key/type/default table | implicit in the C# properties | [`ALL_SETTINGS`] |
//! | Relaunch prompt | `SettingsPageViewModel.CheckForRelaunch` | [`RelaunchSnapshot::relaunch_required`] |
//!
//! The store takes its path from the caller rather than resolving XDG itself: `screenbox-core` depends on no other
//! workspace crate, and `XdgDirs` lives in `screenbox-media`. `screenbox-app` passes
//! `XdgDirs::resolve().settings()`.

mod descriptors;
mod relaunch;
mod store;

pub use descriptors::{
    ALL_SETTINGS, SettingDescriptor, SettingKindName, SettingsContextKind, all_settings, relaunch_keys,
};
pub use relaunch::RelaunchSnapshot;
pub use store::SettingsFile;
