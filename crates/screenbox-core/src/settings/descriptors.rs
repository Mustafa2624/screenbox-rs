//! The settings descriptor table: every key, its storage type, default and owning context.
//!
//! Upstream has no table: each settings context declares `private const string …Key` and a property pair, and the
//! mapping is implicit in the C# property. The port needs the facts in one enumerable place — the JSON store and
//! the relaunch rule both work from key strings, and a typo in one of the 35 literals would otherwise persist a
//! brand-new key that nothing reads. [`ALL_SETTINGS`] is that place, and a test checks it against the context
//! accessors so the two cannot drift.
//!
//! Source of truth: `Screenbox.Core/Contexts/Settings/{General,Library,Playback,Player}SettingsContext.cs`. Keys
//! are verbatim (including the odd `Advanced/`/`General/` prefixes that upstream uses for settings that are not
//! really general or advanced).

/// Which settings context a setting belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SettingsContextKind {
    /// `GeneralSettingsContext`.
    General,
    /// `LibrarySettingsContext`.
    Library,
    /// `PlaybackSettingsContext`.
    Playback,
    /// `PlayerSettingsContext`.
    Player,
}

impl SettingsContextKind {
    /// The upstream class name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::General => "GeneralSettingsContext",
            Self::Library => "LibrarySettingsContext",
            Self::Playback => "PlaybackSettingsContext",
            Self::Player => "PlayerSettingsContext",
        }
    }
}

/// The storage type a setting is persisted as.
///
/// Enums are stored as their `i32` form, as upstream's `Set<TEnum>` casts them; the descriptor names the enum so a
/// reader knows the integer's domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingKindName {
    /// `bool`.
    Bool,
    /// `i32`.
    Int,
    /// `f64`.
    Double,
    /// `String`.
    String,
    /// An enum persisted as `i32`.
    Enum(&'static str),
}

impl SettingKindName {
    /// The JSON kind the store writes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int => "i32",
            Self::Double => "f64",
            Self::String => "string",
            Self::Enum(_) => "enum",
        }
    }
}

/// One setting: key, storage type, default and owning context.
#[derive(Clone, Copy, Debug)]
pub struct SettingDescriptor {
    /// The verbatim upstream key string.
    pub key: &'static str,
    /// The C# property name (`SettingChangedMessage.PropertyName`).
    pub property: &'static str,
    /// The storage type.
    pub kind: SettingKindName,
    /// The default when storage has no usable value, as a readable literal.
    pub default: &'static str,
    /// Which context reads and writes it.
    pub context: SettingsContextKind,
    /// The upstream source file and line of the key constant.
    pub source: &'static str,
    /// Whether changing the setting asks the user to relaunch (`SettingsPageViewModel.CheckForRelaunch`).
    pub relaunch: bool,
}

/// Every setting the application persists, in context order.
///
/// The count is fixed by the port tests: 5 general + 4 library + 6 playback + 20 player = **35**.
///
/// The `relaunch` flag comes from `SettingsPageViewModel.CheckForRelaunch` and is not a simple "key is in this
/// list": it depends on the new value (see [`RelaunchSnapshot::relaunch_required`](crate::settings::RelaunchSnapshot::relaunch_required)). `Advanced/IsEnabled` and
/// `Values/GlobalArguments` participate in the prompt but enabling advanced mode alone does not require a
/// relaunch; their flag is `true` here because they are *inputs* to the rule, and the comment on each makes the
/// distinction clear.
pub const ALL_SETTINGS: &[SettingDescriptor] = &[
    // GeneralSettingsContext.cs
    SettingDescriptor {
        key: "General/Theme",
        property: "Theme",
        kind: SettingKindName::Enum("ElementTheme"),
        default: "Default",
        context: SettingsContextKind::General,
        source: "GeneralSettingsContext.cs:12",
        relaunch: false,
    },
    SettingDescriptor {
        key: "General/Language",
        property: "Language",
        kind: SettingKindName::String,
        default: "\"\"",
        context: SettingsContextKind::General,
        source: "GeneralSettingsContext.cs:13",
        relaunch: true,
    },
    SettingDescriptor {
        key: "General/ShowRecent",
        property: "ShowRecent",
        kind: SettingKindName::Bool,
        default: "true",
        context: SettingsContextKind::General,
        source: "GeneralSettingsContext.cs:14",
        relaunch: false,
    },
    SettingDescriptor {
        key: "General/EnqueueAllInFolder",
        property: "EnqueueAllFilesInFolder",
        kind: SettingKindName::Bool,
        default: "false",
        context: SettingsContextKind::General,
        source: "GeneralSettingsContext.cs:15",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Advanced/MultipleInstances",
        property: "UseMultipleInstances",
        kind: SettingKindName::Bool,
        default: "false",
        context: SettingsContextKind::General,
        source: "GeneralSettingsContext.cs:16",
        relaunch: false,
    },
    // LibrarySettingsContext.cs
    SettingDescriptor {
        key: "Libraries/UseIndexer",
        property: "UseIndexer",
        kind: SettingKindName::Bool,
        default: "true",
        context: SettingsContextKind::Library,
        source: "LibrarySettingsContext.cs:12",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Libraries/SearchRemovableStorage",
        property: "SearchRemovableStorage",
        kind: SettingKindName::Bool,
        default: "true",
        context: SettingsContextKind::Library,
        source: "LibrarySettingsContext.cs:13",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Values/Songs/SortOrder",
        property: "SongsSortOrder",
        kind: SettingKindName::Enum("SongSortOrder"),
        default: "Title",
        context: SettingsContextKind::Library,
        source: "LibrarySettingsContext.cs:14",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Values/Albums/SortOrder",
        property: "AlbumsSortOrder",
        kind: SettingKindName::Enum("AlbumSortOrder"),
        default: "Title",
        context: SettingsContextKind::Library,
        source: "LibrarySettingsContext.cs:15",
        relaunch: false,
    },
    // PlaybackSettingsContext.cs
    SettingDescriptor {
        key: "Values/Volume",
        property: "Volume",
        kind: SettingKindName::Int,
        default: "100",
        context: SettingsContextKind::Playback,
        source: "PlaybackSettingsContext.cs:12",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Values/MaxVolume",
        property: "MaxVolume",
        kind: SettingKindName::Int,
        default: "100",
        context: SettingsContextKind::Playback,
        source: "PlaybackSettingsContext.cs:13",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Values/RepeatMode",
        property: "RepeatMode",
        kind: SettingKindName::Enum("MediaPlaybackAutoRepeatMode"),
        default: "None",
        context: SettingsContextKind::Playback,
        source: "PlaybackSettingsContext.cs:14",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Values/SubtitleLanguage",
        property: "SubtitleLanguage",
        kind: SettingKindName::String,
        default: "\"\"",
        context: SettingsContextKind::Playback,
        source: "PlaybackSettingsContext.cs:15",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Privacy/PersistPlaybackPosition",
        property: "PersistPlaybackPosition",
        kind: SettingKindName::Bool,
        default: "true",
        context: SettingsContextKind::Playback,
        source: "PlaybackSettingsContext.cs:16",
        relaunch: false,
    },
    SettingDescriptor {
        key: "General/RestorePlaybackPosition",
        property: "RestorePlaybackPosition",
        kind: SettingKindName::Bool,
        default: "false",
        context: SettingsContextKind::Playback,
        source: "PlaybackSettingsContext.cs:17",
        relaunch: false,
    },
    // PlayerSettingsContext.cs
    SettingDescriptor {
        key: "Player/AutoResize",
        property: "AutoResize",
        kind: SettingKindName::Enum("PlayerAutoResizeOption"),
        default: "Never",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:15",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/ShowControls",
        property: "ShowControls",
        kind: SettingKindName::Bool,
        default: "true",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:16",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/ControlsHideDelay",
        property: "ControlsHideDelay",
        kind: SettingKindName::Int,
        default: "3",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:17",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/ShowChapters",
        property: "ShowChapters",
        kind: SettingKindName::Bool,
        default: "true",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:18",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Values/ShowRemainingTime",
        property: "ShowRemainingTime",
        kind: SettingKindName::Bool,
        default: "false",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:19",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/RewindStep",
        property: "RewindStep",
        kind: SettingKindName::Int,
        default: "5",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:20",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/FastForwardStep",
        property: "FastForwardStep",
        kind: SettingKindName::Int,
        default: "5",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:21",
        relaunch: false,
    },
    SettingDescriptor {
        key: "General/FrameCaptureFolderToken",
        property: "FrameCaptureFolderToken",
        kind: SettingKindName::String,
        default: "\"\"",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:22",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/Gesture/Tap",
        property: "GestureTap",
        kind: SettingKindName::Enum("PlaybackActionKind"),
        default: "PlayPause",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:23",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/Gesture/SwipeUp",
        property: "GestureSwipeUp",
        kind: SettingKindName::Enum("PlaybackActionKind"),
        default: "IncreaseVolume",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:24",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/Gesture/SwipeDown",
        property: "GestureSwipeDown",
        kind: SettingKindName::Enum("PlaybackActionKind"),
        default: "DecreaseVolume",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:25",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/Gesture/SwipeLeft",
        property: "GestureSwipeLeft",
        kind: SettingKindName::Enum("PlaybackActionKind"),
        default: "Rewind",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:26",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/Gesture/SwipeRight",
        property: "GestureSwipeRight",
        kind: SettingKindName::Enum("PlaybackActionKind"),
        default: "FastForward",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:27",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/Gesture/SlideVertical",
        property: "GestureSlideVertical",
        kind: SettingKindName::Bool,
        default: "true",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:28",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/Gesture/SlideHorizontal",
        property: "GestureSlideHorizontal",
        kind: SettingKindName::Bool,
        default: "true",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:29",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/Gesture/PressAndHold",
        property: "GesturePressAndHold",
        kind: SettingKindName::Bool,
        default: "true",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:30",
        relaunch: false,
    },
    SettingDescriptor {
        key: "Player/Lively/Path",
        property: "LivelyActivePath",
        kind: SettingKindName::String,
        default: "\"\"",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:31",
        relaunch: false,
    },
    SettingDescriptor {
        // Input to the relaunch rule, not a prompt by itself: see `relaunch_required`.
        key: "Advanced/IsEnabled",
        property: "AdvancedMode",
        kind: SettingKindName::Bool,
        default: "false",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:32",
        relaunch: true,
    },
    SettingDescriptor {
        // Input to the relaunch rule, not a prompt by itself.
        key: "Advanced/VideoUpscale",
        property: "VideoUpscale",
        kind: SettingKindName::Enum("VideoUpscaleOption"),
        default: "Linear",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:33",
        relaunch: true,
    },
    SettingDescriptor {
        // Input to the relaunch rule, not a prompt by itself.
        key: "Values/GlobalArguments",
        property: "GlobalArguments",
        kind: SettingKindName::String,
        default: "\"\"",
        context: SettingsContextKind::Player,
        source: "PlayerSettingsContext.cs:34",
        relaunch: true,
    },
];

/// Every descriptor, in context order.
#[must_use]
pub fn all_settings() -> &'static [SettingDescriptor] {
    ALL_SETTINGS
}

/// The keys whose changes can make the settings page ask for a relaunch.
///
/// The actual prompt is value-dependent — see
/// [`RelaunchSnapshot::relaunch_required`](crate::settings::RelaunchSnapshot::relaunch_required) — but these are the
/// only keys it reads.
#[must_use]
pub fn relaunch_keys() -> Vec<&'static str> {
    ALL_SETTINGS
        .iter()
        .filter(|setting| setting.relaunch)
        .map(|setting| setting.key)
        .collect()
}
