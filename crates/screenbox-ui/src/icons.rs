//! Fluent icon set used by Screenbox UI.
//!
//! One variant per icon glyph referenced by active upstream XAML/C# code (125 total, including the `NavigationView`
//! pane-toggle hamburger and the UI glyphs the P6-B2 design contract requires: check, indeterminate,
//! password reveal, search cancel, home and map drive).
//! Upstream custom fonts win when they cover the codepoint; remaining glyphs come from
//! the MIT-licensed Fluent System Icons font using the closest semantic icon. Each icon
//! remembers the upstream XAML codepoint and the bundled-font glyph/source chosen for it.

use crate::fonts::{self, IconFont};

macro_rules! define_icons {
    ($(
        $(#[$meta:meta])*
        $variant:ident => ($font:ident, $glyph:literal, $upstream:literal)
    ),+ $(,)?) => {
        /// An icon from the Screenbox Fluent icon set.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($(#[$meta])* $variant),+
        }

        impl Icon {
            /// Every icon referenced by the upstream application.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// Number of icons in Icon::ALL.
            pub const COUNT: usize = [$(stringify!($variant)),+].len();

            /// Bundled font that supplies this icon's glyph.
            #[must_use]
            pub const fn font(self) -> IconFont {
                match self { $(Self::$variant => IconFont::$font),+ }
            }

            /// Glyph codepoint rendered from Icon::font.
            #[must_use]
            pub const fn glyph(self) -> char {
                match self { $(Self::$variant => $glyph),+ }
            }

            /// Original glyph codepoint used by upstream XAML/C#.
            #[must_use]
            pub const fn upstream(self) -> char {
                match self { $(Self::$variant => $upstream),+ }
            }

            /// Egui font family for this icon's bundled font.
            #[must_use]
            pub fn family(self) -> egui::FontFamily {
                fonts::icon_family(self.font())
            }

            /// Optical size compensation for fallback glyphs whose ink is smaller than the em box.
            ///
            /// The Shell nav/titlebar glyphs that upstream draws from Segoe Fluent Icons (Home E80F,
            /// MapDrive E8CE, Settings E713, GlobalNavButton E700, Search E721) fall back to
            /// FluentSystemIcons glyphs drawn on a 20 pt grid with padding; at the standard 16 pt
            /// icon size their ink is ~12–14 px instead of the upstream ~15–16 px. Scaling those
            /// fallback glyphs slightly restores the upstream optical weight/size.
            #[must_use]
            pub const fn optical_scale(self) -> f32 {
                match self {
                    Self::Home | Self::MapDrive => 1.25,
                    Self::GlobalNavButton | Self::Search => 1.12,
                    Self::Settings => 1.1,
                    _ => 1.0,
                }
            }
        }
    };
}

define_icons! {
    /// upstream U+E627; Fluent System Icons fallback rewind U+F675.
    Rewind => (FluentSystemIcons, '\u{F675}', '\u{E627}'),
    /// upstream U+E628; Fluent System Icons fallback fast_forward U+F3FF.
    FastForward => (FluentSystemIcons, '\u{F3FF}', '\u{E628}'),
    /// upstream U+E62E in ScreenboxFluentIcons.
    PauseSolid => (FluentIcons, '\u{E62E}', '\u{E62E}'),
    /// upstream U+E70D; Fluent System Icons fallback chevron_down U+F2A4.
    ChevronDown => (FluentSystemIcons, '\u{F2A4}', '\u{E70D}'),
    /// upstream U+E70E; Fluent System Icons fallback chevron_up U+F2B7.
    ChevronUp => (FluentSystemIcons, '\u{F2B7}', '\u{E70E}'),
    /// upstream U+E710; Fluent System Icons fallback add U+F10A.
    Add => (FluentSystemIcons, '\u{F10A}', '\u{E710}'),
    /// upstream U+E712; Fluent System Icons fallback more_horizontal U+E825.
    More => (FluentSystemIcons, '\u{E825}', '\u{E712}'),
    /// upstream U+E713; Fluent System Icons fallback settings U+F6AA.
    Settings => (FluentSystemIcons, '\u{F6AA}', '\u{E713}'),
    /// upstream U+E71C; Fluent System Icons fallback filter U+F407.
    Filter => (FluentSystemIcons, '\u{F407}', '\u{E71C}'),
    /// upstream U+E721; Fluent System Icons fallback search U+F690.
    Search => (FluentSystemIcons, '\u{F690}', '\u{E721}'),
    /// upstream U+E73E; Fluent System Icons fallback checkmark_24_regular U+F296 (`CheckBox` tick).
    Check => (FluentSystemIcons, '\u{F296}', '\u{E73E}'),
    /// upstream U+E738; Fluent System Icons fallback subtract_16_regular U+EBD0 (`CheckBox` indeterminate).
    Indeterminate => (FluentSystemIcons, '\u{EBD0}', '\u{E738}'),
    /// upstream U+E7B3; Fluent System Icons fallback eye_20_regular U+E5F3 (`PasswordBox` reveal).
    PasswordReveal => (FluentSystemIcons, '\u{E5F3}', '\u{E7B3}'),
    /// upstream U+E711; Fluent System Icons fallback dismiss_16_regular U+F369 (search clear button).
    Cancel => (FluentSystemIcons, '\u{F369}', '\u{E711}'),
    /// upstream U+E80F; Fluent System Icons fallback home_20_regular U+F481 (Home nav item).
    Home => (FluentSystemIcons, '\u{F481}', '\u{E80F}'),
    /// upstream U+E8CE; Fluent System Icons fallback map_20_regular U+F52E (Network nav item).
    MapDrive => (FluentSystemIcons, '\u{F52E}', '\u{E8CE}'),
    /// upstream U+E72B; Fluent System Icons fallback arrow_left U+F15C.
    Back => (FluentSystemIcons, '\u{F15C}', '\u{E72B}'),
    /// Pane-toggle hamburger (`NavigationView` `GlobalNavButton`, U+E700); not the back arrow.
    GlobalNavButton => (FluentSystemIcons, '\u{F561}', '\u{E700}'),
    /// upstream U+E73F; Fluent System Icons fallback full_screen_minimize U+E688.
    FullScreenExit => (FluentSystemIcons, '\u{E688}', '\u{E73F}'),
    /// upstream U+E740; Fluent System Icons fallback full_screen_maximize U+E685.
    FullScreen => (FluentSystemIcons, '\u{E685}', '\u{E740}'),
    /// upstream U+E74A; Fluent System Icons fallback arrow_up U+F19C.
    MoveUp => (FluentSystemIcons, '\u{F19C}', '\u{E74A}'),
    /// upstream U+E74B; Fluent System Icons fallback arrow_down U+F149.
    MoveDown => (FluentSystemIcons, '\u{F149}', '\u{E74B}'),
    /// upstream U+E74D in ScreenboxFluentIcons.
    Delete => (FluentIcons, '\u{E74D}', '\u{E74D}'),
    /// upstream U+E74F; Fluent System Icons fallback speaker_mute U+EB4B.
    Mute => (FluentSystemIcons, '\u{EB4B}', '\u{E74F}'),
    /// upstream U+E756; Fluent System Icons fallback developer_board U+F35C.
    AdvancedMode => (FluentSystemIcons, '\u{F35C}', '\u{E756}'),
    /// upstream U+E75A; Fluent System Icons fallback options U+F588.
    OnScreenControls => (FluentSystemIcons, '\u{F588}', '\u{E75A}'),
    /// upstream U+E762; Fluent System Icons fallback multiselect_ltr U+E84D.
    Multiselect => (FluentSystemIcons, '\u{E84D}', '\u{E762}'),
    /// upstream U+E767; Fluent System Icons fallback speaker_settings U+F708.
    VolumeBoost => (FluentSystemIcons, '\u{F708}', '\u{E767}'),
    /// upstream U+E768 in ScreenboxFluentIcons.
    Play => (FluentIcons, '\u{E768}', '\u{E768}'),
    /// upstream U+E769 in ScreenboxFluentIcons.
    Pause => (FluentIcons, '\u{E769}', '\u{E769}'),
    /// upstream U+E774; Fluent System Icons fallback globe U+F45B.
    Globe => (FluentSystemIcons, '\u{F45B}', '\u{E774}'),
    /// upstream U+E77B in ScreenboxFluentIcons.
    Contact => (FluentIcons, '\u{E77B}', '\u{E77B}'),
    /// upstream U+E795 in ScreenboxFluentIcons.
    Filters => (FluentIcons, '\u{E795}', '\u{E795}'),
    /// upstream U+E799; Fluent System Icons fallback resize_video U+F66F.
    AspectRatio => (FluentSystemIcons, '\u{F66F}', '\u{E799}'),
    /// upstream U+E7AC; Fluent System Icons fallback open U+F583.
    OpenWith => (FluentSystemIcons, '\u{F583}', '\u{E7AC}'),
    /// upstream U+E7F4; Fluent System Icons fallback video U+F84D.
    RendererVideo => (FluentSystemIcons, '\u{F84D}', '\u{E7F4}'),
    /// upstream U+E7F5; Fluent System Icons fallback speaker_2 U+EB43.
    RendererAudio => (FluentSystemIcons, '\u{EB43}', '\u{E7F5}'),
    /// upstream U+E838 in ScreenboxFluentIcons.
    FolderOpen => (FluentIcons, '\u{E838}', '\u{E838}'),
    /// upstream U+E88E; Fluent System Icons fallback usb U+F0BA1.
    RemovableStorage => (FluentSystemIcons, '\u{F0BA1}', '\u{E88E}'),
    /// upstream U+E892; Fluent System Icons fallback previous U+F629.
    Previous => (FluentSystemIcons, '\u{F629}', '\u{E892}'),
    /// upstream U+E893; Fluent System Icons fallback next U+F56A.
    Next => (FluentSystemIcons, '\u{F56A}', '\u{E893}'),
    /// upstream U+E894; Fluent System Icons fallback dismiss U+F36A.
    Clear => (FluentSystemIcons, '\u{F36A}', '\u{E894}'),
    /// upstream U+E8A5; Fluent System Icons fallback document U+F379.
    Document => (FluentSystemIcons, '\u{F379}', '\u{E8A5}'),
    /// upstream U+E8A7; Fluent System Icons fallback window_new U+EE7B.
    OpenNewWindow => (FluentSystemIcons, '\u{EE7B}', '\u{E8A7}'),
    /// upstream U+E8AC; Fluent System Icons fallback rename U+F66A.
    Rename => (FluentSystemIcons, '\u{F66A}', '\u{E8AC}'),
    /// upstream U+E8B1 in ScreenboxFluentIcons.
    Shuffle => (FluentIcons, '\u{E8B1}', '\u{E8B1}'),
    /// upstream U+E8B2 in ScreenboxFluentIcons.
    Movies => (FluentIcons, '\u{E8B2}', '\u{E8B2}'),
    /// upstream U+E8B5; Fluent System Icons fallback arrow_import U+F15A.
    ImportPlaylist => (FluentSystemIcons, '\u{F15A}', '\u{E8B5}'),
    /// upstream U+E8B7 in ScreenboxFluentIcons.
    Folder => (FluentIcons, '\u{E8B7}', '\u{E8B7}'),
    /// upstream U+E8CB; Fluent System Icons fallback arrow_sort U+F18B.
    Sort => (FluentSystemIcons, '\u{F18B}', '\u{E8CB}'),
    /// upstream U+E8CD; Fluent System Icons fallback virtual_network U+F0AEF.
    Network => (FluentSystemIcons, '\u{F0AEF}', '\u{E8CD}'),
    /// upstream U+E8D6 in ScreenboxFluentIcons.
    Audio => (FluentIcons, '\u{E8D6}', '\u{E8D6}'),
    /// upstream U+E8ED in ScreenboxFluentIcons.
    RepeatOne => (FluentIcons, '\u{E8ED}', '\u{E8ED}'),
    /// upstream U+E8EE in ScreenboxFluentIcons.
    RepeatAll => (FluentIcons, '\u{E8EE}', '\u{E8EE}'),
    /// upstream U+E8F4 in ScreenboxFluentIcons.
    NewFolder => (FluentIcons, '\u{E8F4}', '\u{E8F4}'),
    /// upstream U+E90F; Fluent System Icons fallback wrench U+F8C1.
    Repair => (FluentSystemIcons, '\u{F8C1}', '\u{E90F}'),
    /// upstream U+E91B; Fluent System Icons fallback image U+F489.
    Photo => (FluentSystemIcons, '\u{F489}', '\u{E91B}'),
    /// upstream U+E93C in ScreenboxFluentIcons.
    MusicAlbum => (FluentIcons, '\u{E93C}', '\u{E93C}'),
    /// upstream U+E93D in ScreenboxFluentIcons.
    StatusPlaying => (FluentIcons, '\u{E93D}', '\u{E93D}'),
    /// upstream U+E93F in ScreenboxFluentIcons.
    PlaylistMusic => (FluentIcons, '\u{E93F}', '\u{E93F}'),
    /// upstream U+E946; Fluent System Icons fallback info U+F4A4.
    Properties => (FluentSystemIcons, '\u{F4A4}', '\u{E946}'),
    /// upstream U+E96E; Fluent System Icons fallback chevron_down U+F2A4.
    SplitButtonChevron => (FluentSystemIcons, '\u{F2A4}', '\u{E96E}'),
    /// upstream U+E972; Fluent System Icons fallback chevron_down U+F2A4.
    FlyoutChevron => (FluentSystemIcons, '\u{F2A4}', '\u{E972}'),
    /// upstream U+E973; Fluent System Icons fallback chevron_left U+F2AB.
    ChevronLeftMed => (FluentSystemIcons, '\u{F2AB}', '\u{E973}'),
    /// upstream U+E974; Fluent System Icons fallback chevron_right U+F2B1.
    ChevronRightMed => (FluentSystemIcons, '\u{F2B1}', '\u{E974}'),
    /// upstream U+E76C (the 12 pt `BreadcrumbBar`/submenu separator); Fluent System Icons fallback
    /// chevron_right_16_regular U+F2B0. `E76C` in the bundled Fluent System Icons file maps to an
    /// unrelated dashed glyph, so the semantic fallback is the 16 pt chevron drawn at 12 pt.
    ChevronRight => (FluentSystemIcons, '\u{F2B0}', '\u{E76C}'),
    /// upstream U+E992; Fluent System Icons fallback speaker_0 U+F6F9.
    Volume0 => (FluentSystemIcons, '\u{F6F9}', '\u{E992}'),
    /// upstream U+E993; Fluent System Icons fallback speaker_1 U+F6FB.
    Volume1 => (FluentSystemIcons, '\u{F6FB}', '\u{E993}'),
    /// upstream U+E994; Fluent System Icons fallback speaker_2 U+EB43.
    Volume2 => (FluentSystemIcons, '\u{EB43}', '\u{E994}'),
    /// upstream U+E995; Fluent System Icons fallback speaker_2 U+EB43.
    Volume3 => (FluentSystemIcons, '\u{EB43}', '\u{E995}'),
    /// upstream U+EA20 in ScreenboxFluentIcons.
    SingleSelect => (FluentIcons, '\u{EA20}', '\u{EA20}'),
    /// upstream U+EA66 in ScreenboxFluentIcons.
    SingleSelectMirrored => (FluentIcons, '\u{EA66}', '\u{EA66}'),
    /// upstream U+EA69; Fluent System Icons fallback movies_and_tv U+F55A.
    Media => (FluentSystemIcons, '\u{F55A}', '\u{EA69}'),
    /// upstream U+EA98; Fluent System Icons fallback multiselect_rtl U+E850.
    MultiselectRtl => (FluentSystemIcons, '\u{E850}', '\u{EA98}'),
    /// upstream U+EB24 in ScreenboxFluentIcons.
    AutoRacing => (FluentIcons, '\u{EB24}', '\u{EB24}'),
    /// upstream U+EC15; Fluent System Icons fallback cast U+F26D.
    Cast => (FluentSystemIcons, '\u{F26D}', '\u{EC15}'),
    /// upstream U+EC48 in ScreenboxFluentIcons.
    SpeedOff => (FluentIcons, '\u{EC48}', '\u{EC48}'),
    /// upstream U+EC49 in ScreenboxFluentIcons.
    SpeedMedium => (FluentIcons, '\u{EC49}', '\u{EC49}'),
    /// upstream U+EC4A in ScreenboxFluentIcons.
    SpeedHigh => (FluentIcons, '\u{EC4A}', '\u{EC4A}'),
    /// upstream U+EC50; Fluent System Icons fallback folder_open U+F42F.
    OpenInExplorer => (FluentSystemIcons, '\u{F42F}', '\u{EC50}'),
    /// upstream U+ED1F; Fluent System Icons fallback closed_caption U+F2E3.
    AudioAndCaptions => (FluentSystemIcons, '\u{F2E3}', '\u{ED1F}'),
    /// upstream U+ED3C; Fluent System Icons fallback rewind U+F675.
    RewindSetting => (FluentSystemIcons, '\u{F675}', '\u{ED3C}'),
    /// upstream U+ED3D; Fluent System Icons fallback fast_forward U+F3FF.
    FastForwardSetting => (FluentSystemIcons, '\u{F3FF}', '\u{ED3D}'),
    /// upstream U+EDA4; Fluent System Icons fallback gesture U+F452.
    Gestures => (FluentSystemIcons, '\u{F452}', '\u{EDA4}'),
    /// upstream U+EDE1; Fluent System Icons fallback arrow_export U+F0281.
    ExportPlaylist => (FluentSystemIcons, '\u{F0281}', '\u{EDE1}'),
    /// upstream U+EE47 in ScreenboxFluentIcons.
    MiniExpand2Mirrored => (FluentIcons, '\u{EE47}', '\u{EE47}'),
    /// upstream U+EE49 in ScreenboxFluentIcons.
    MiniContract2Mirrored => (FluentIcons, '\u{EE49}', '\u{EE49}'),
    /// upstream U+EE71 in ScreenboxFluentIcons.
    ImageExport => (FluentIcons, '\u{EE71}', '\u{EE71}'),
    /// upstream U+EF3B; Fluent System Icons fallback history U+F47F.
    PlaybackHistory => (FluentSystemIcons, '\u{F47F}', '\u{EF3B}'),
    /// upstream U+F2B7; Fluent System Icons fallback local_language U+F4F4.
    AppLanguage => (FluentSystemIcons, '\u{F4F4}', '\u{F2B7}'),
    /// upstream U+F2CE in ScreenboxFluentIcons.
    FolderList => (FluentIcons, '\u{F2CE}', '\u{F2CE}'),
    /// upstream U+F2CF in ScreenboxFluentIcons.
    FolderListMirrored => (FluentIcons, '\u{F2CF}', '\u{F2CF}'),
    /// upstream U+F30C in ScreenboxFluentIcons.
    ImagePixel => (FluentIcons, '\u{F30C}', '\u{F30C}'),
    /// upstream U+F5B0 in ScreenboxFluentIcons.
    PlaySolid => (FluentIcons, '\u{F5B0}', '\u{F5B0}'),
    /// upstream U+F5E7 in ScreenboxFluentIcons.
    RepeatOff => (FluentIcons, '\u{F5E7}', '\u{F5E7}'),
    /// upstream U+F5EB in ScreenboxFluentIcons.
    PlayAdd => (FluentIcons, '\u{F5EB}', '\u{F5EB}'),
    /// upstream U+F5ED; Fluent System Icons fallback window_multiple U+F0B61.
    MultipleInstances => (FluentSystemIcons, '\u{F0B61}', '\u{F5ED}'),
    /// upstream U+F8AA; Fluent System Icons fallback add U+F10A.
    Increase => (FluentSystemIcons, '\u{F10A}', '\u{F8AA}'),
    /// upstream U+F8AB; Fluent System Icons fallback subtract U+EBD1.
    Decrease => (FluentSystemIcons, '\u{EBD1}', '\u{F8AB}'),
    /// upstream U+F0021 in ScreenboxFluentIcons.
    ShuffleMirrored => (FluentIcons, '\u{F0021}', '\u{F0021}'),
    /// upstream U+F0022 in ScreenboxFluentIcons.
    MoviesOff => (FluentIcons, '\u{F0022}', '\u{F0022}'),
    /// upstream U+F002A in ScreenboxFluentIcons.
    ShuffleOff => (FluentIcons, '\u{F002A}', '\u{F002A}'),
    /// upstream U+F002B in ScreenboxFluentIcons.
    ShuffleOffMirrored => (FluentIcons, '\u{F002B}', '\u{F002B}'),
    /// upstream U+F0036 in ScreenboxFluentIcons.
    AudioOff => (FluentIcons, '\u{F0036}', '\u{F0036}'),
    /// upstream U+F003F in ScreenboxFluentIcons.
    NewFolderMirrored => (FluentIcons, '\u{F003F}', '\u{F003F}'),
    /// upstream U+F004D in ScreenboxFluentIcons.
    RepeatOneMirrored => (FluentIcons, '\u{F004D}', '\u{F004D}'),
    /// upstream U+F004E; Fluent System Icons fallback arrow_repeat_all U+F172.
    RepeatAllMirrored => (FluentSystemIcons, '\u{F172}', '\u{F004E}'),
    /// upstream U+F006F in ScreenboxFluentIcons.
    PlaylistMusicMirrored => (FluentIcons, '\u{F006F}', '\u{F006F}'),
    /// upstream U+F00A4 in ScreenboxFluentIcons.
    SpeedLow => (FluentIcons, '\u{F00A4}', '\u{F00A4}'),
    /// upstream U+F00A8 in ScreenboxFluentIcons.
    Playlist => (FluentIcons, '\u{F00A8}', '\u{F00A8}'),
    /// upstream U+F00A9 in ScreenboxFluentIcons.
    PlaylistOff => (FluentIcons, '\u{F00A9}', '\u{F00A9}'),
    /// upstream U+F00AA in ScreenboxFluentIcons.
    PlaylistAdd => (FluentIcons, '\u{F00AA}', '\u{F00AA}'),
    /// upstream U+F00AB in ScreenboxMDL2Assets.
    PlaylistAddMirrored => (Mdl2Assets, '\u{F00AB}', '\u{F00AB}'),
    /// upstream U+F00B7 in ScreenboxFluentIcons.
    MoviesLibrary => (FluentIcons, '\u{F00B7}', '\u{F00B7}'),
    /// upstream U+F00B8 in ScreenboxFluentIcons.
    MoviesLibraryMirrored => (FluentIcons, '\u{F00B8}', '\u{F00B8}'),
    /// upstream U+F00B9 in ScreenboxFluentIcons.
    MusicLibrary => (FluentIcons, '\u{F00B9}', '\u{F00B9}'),
    /// upstream U+F00BA in ScreenboxFluentIcons.
    MusicLibraryMirrored => (FluentIcons, '\u{F00BA}', '\u{F00BA}'),
    /// upstream U+F00C2 in ScreenboxFluentIcons.
    PlaylistMusicAdd => (FluentIcons, '\u{F00C2}', '\u{F00C2}'),
    /// upstream U+F00C3 in ScreenboxFluentIcons.
    PlaylistMusicAddMirrored => (FluentIcons, '\u{F00C3}', '\u{F00C3}'),
    /// upstream U+F00F0 in ScreenboxFluentIcons.
    Recent => (FluentIcons, '\u{F00F0}', '\u{F00F0}'),
    /// upstream U+F00F1 in ScreenboxFluentIcons.
    RecentEmpty => (FluentIcons, '\u{F00F1}', '\u{F00F1}'),
    /// upstream U+F010D in ScreenboxFluentIcons.
    MusicVisualizer => (FluentIcons, '\u{F010D}', '\u{F010D}'),
    /// upstream U+F010E in ScreenboxFluentIcons.
    MusicVisualizerMirrored => (FluentIcons, '\u{F010E}', '\u{F010E}'),
    /// upstream U+F0127; Fluent System Icons fallback arrow_repeat_all_off U+F175.
    RepeatOffMirrored => (FluentSystemIcons, '\u{F175}', '\u{F0127}'),
    /// upstream U+F0131 in ScreenboxFluentIcons.
    SystemMediaPlayer => (FluentIcons, '\u{F0131}', '\u{F0131}'),
}
