//! The shell's navigation item model: the exact upstream `MainPage.xaml:103-200` items, their
//! icons, labels, access keys, tooltips and accelerator hints.
//!
//! The labels come from the en-US string table (`Resources.resw`), the access keys and shortcuts
//! from the same source the accelerator registry uses, so a string or shortcut can never drift
//! between the pane, the tooltip and the input system.

use crate::icons::Icon;
use crate::input::accelerators::{REGISTRY, spec_by_id, spec_display_text};
use crate::input::keyboard::format_tooltip;
use crate::widgets::navigation::NavItem;

/// A top-level shell destination (`MainPage.xaml:102-200`). The id is the upstream `Tag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShellNavItem {
    Home,
    Music,
    Videos,
    Network,
    PlayQueue,
    Playlists,
    Settings,
}

impl ShellNavItem {
    /// The main `MenuItems` in upstream order (separator between Network and Play Queue is drawn
    /// by [`main_items`], not represented in this enum).
    pub const MAIN: [Self; 6] = [
        Self::Home,
        Self::Music,
        Self::Videos,
        Self::Network,
        Self::PlayQueue,
        Self::Playlists,
    ];

    /// The upstream `Tag` string.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Music => "music",
            Self::Videos => "videos",
            Self::Network => "network",
            Self::PlayQueue => "queue",
            Self::Playlists => "playlists",
            Self::Settings => "settings",
        }
    }

    /// Resolves a tag back to the item.
    #[must_use]
    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::MAIN
            .into_iter()
            .chain(std::iter::once(Self::Settings))
            .find(|item| item.tag() == tag)
    }

    /// The item's icon (upstream glyph register): Home Home E80F, Music Audio E8D6, Videos
    /// MoviesGlyph E8B2, Network MapDrive E8CE, Play Queue PlaylistMusicGlyph E93F (RTL
    /// PlaylistMusicMirroredGlyph F006F), Playlists PlaylistGlyph F00A8, Settings Setting E713
    /// fallback.
    #[must_use]
    pub const fn icon(self) -> Icon {
        match self {
            Self::Home => Icon::Home,
            Self::Music => Icon::Audio,
            Self::Videos => Icon::Movies,
            Self::Network => Icon::MapDrive,
            Self::PlayQueue => Icon::PlaylistMusic,
            Self::Playlists => Icon::Playlist,
            Self::Settings => Icon::Settings,
        }
    }

    /// Right-to-left icon variant for the Play Queue item (`PlaylistMusicMirrored`).
    #[must_use]
    pub const fn rtl_icon(self) -> Icon {
        match self {
            Self::PlayQueue => Icon::PlaylistMusicMirrored,
            other => other.icon(),
        }
    }

    /// The localized label key (`Resources.Home`, `Resources.MusicLibrary`, ...).
    #[must_use]
    pub const fn label_key(self) -> screenbox_i18n::Key {
        use screenbox_i18n::Key;
        match self {
            Self::Home => Key::Home,
            Self::Music => Key::MusicLibrary,
            Self::Videos => Key::VideoLibrary,
            Self::Network => Key::Network,
            Self::PlayQueue => Key::PlayQueue,
            Self::Playlists => Key::Playlists,
            Self::Settings => Key::Settings,
        }
    }

    /// The localized label.
    #[must_use]
    pub fn label(self) -> &'static str {
        screenbox_i18n::lookup(self.label_key())
    }

    /// The access-key resource key (`KeyboardResources.NavigationItem*Key`).
    #[must_use]
    pub fn access_key(self) -> &'static str {
        use screenbox_i18n::Key;
        match self {
            Self::Home => screenbox_i18n::lookup(Key::NavigationItemHomeKey),
            Self::Music => screenbox_i18n::lookup(Key::NavigationItemMusicKey),
            Self::Videos => screenbox_i18n::lookup(Key::NavigationItemVideosKey),
            Self::Network => screenbox_i18n::lookup(Key::NavigationItemNetworkKey),
            Self::PlayQueue => screenbox_i18n::lookup(Key::NavigationItemQueueKey),
            Self::Playlists => screenbox_i18n::lookup(Key::NavigationItemPlaylistKey),
            Self::Settings => screenbox_i18n::lookup(Key::NavigationItemSettingsKey),
        }
    }

    /// The registry id of this item's first accelerator (`MainPage.xaml` KeyboardAccelerator).
    #[must_use]
    pub const fn accelerator_id(self) -> &'static str {
        match self {
            Self::Home => "shell.navigate_home",
            Self::Music => "shell.navigate_music",
            Self::Videos => "shell.navigate_videos",
            Self::Network => "shell.navigate_network",
            Self::PlayQueue => "shell.navigate_queue",
            Self::Playlists => "shell.navigate_playlists",
            Self::Settings => "shell.navigate_settings",
        }
    }

    /// The localized tooltip with the first accelerator, upstream `AcceleratorService`:
    /// `"{label} ({accelerator})"` (e.g. `Home (Ctrl+H)`).
    #[must_use]
    pub fn tooltip(self) -> Option<String> {
        let spec = spec_by_id(self.accelerator_id())?;
        let accelerator = spec_display_text(spec);
        Some(format_tooltip(self.label(), Some(&accelerator), true))
    }
}

/// The shell's navigation items, built once and cached for the whole process.
///
/// `NavItem<'_>` borrows its label, tooltip and access-key strings; the strings come from the
/// static en-US table except the tooltips, which are formatted once here (upstream builds them
/// in `AcceleratorService`), so rendering a frame never allocates or leaks.
#[derive(Debug)]
pub struct ShellNavModel {
    main: &'static [NavItem<'static>],
    footer: &'static [NavItem<'static>],
    tooltips: &'static [Option<String>],
}

static NAV_LTR: std::sync::OnceLock<ShellNavStorage> = std::sync::OnceLock::new();
static NAV_RTL: std::sync::OnceLock<ShellNavStorage> = std::sync::OnceLock::new();

#[derive(Debug)]
struct ShellNavStorage {
    main: Vec<NavItem<'static>>,
    footer: Vec<NavItem<'static>>,
    tooltips: Vec<Option<String>>,
}

fn build_nav(rtl: bool) -> ShellNavStorage {
    let mut tooltips: Vec<Option<String>> = Vec::new();
    let mut main: Vec<NavItem<'static>> = Vec::new();
    for (index, item) in ShellNavItem::MAIN.into_iter().enumerate() {
        if index == 4 {
            main.push(NavItem::separator());
        }
        let label = item.label();
        let icon = if rtl { item.rtl_icon() } else { item.icon() };
        let access = item.access_key();
        // `Box::leak` here runs once per process for a handful of short strings; that is what
        // makes the tooltip `&'static str` for the cached `NavItem` table.
        let tooltip: &'static str = Box::leak(item.tooltip().unwrap_or_default().into_boxed_str());
        main.push(
            NavItem::new(item.tag(), label, icon)
                .access_key(access)
                .tooltip(tooltip),
        );
        tooltips.push(item.tooltip());
    }
    let settings = ShellNavItem::Settings;
    let tooltip: &'static str = Box::leak(settings.tooltip().unwrap_or_default().into_boxed_str());
    let footer = vec![
        NavItem::new(settings.tag(), settings.label(), settings.icon())
            .access_key(settings.access_key())
            .tooltip(tooltip),
    ];
    tooltips.push(settings.tooltip());
    ShellNavStorage {
        main,
        footer,
        tooltips,
    }
}

impl ShellNavModel {
    /// The model for left-to-right layout.
    #[must_use]
    pub fn ltr() -> Self {
        let storage = NAV_LTR.get_or_init(|| build_nav(false));
        Self::from_storage(storage)
    }

    /// The model for right-to-left layout (Play Queue uses the mirrored glyph).
    #[must_use]
    pub fn rtl() -> Self {
        let storage = NAV_RTL.get_or_init(|| build_nav(true));
        Self::from_storage(storage)
    }

    /// Builds the model for the requested direction.
    #[must_use]
    pub fn new(rtl: bool) -> Self {
        if rtl { Self::rtl() } else { Self::ltr() }
    }

    fn from_storage(storage: &'static ShellNavStorage) -> Self {
        Self {
            main: &storage.main,
            footer: &storage.footer,
            tooltips: &storage.tooltips,
        }
    }

    /// The main items including the Network/Play Queue separator.
    #[must_use]
    pub fn main(&self) -> &'static [NavItem<'static>] {
        self.main
    }

    /// The footer items (the Settings item).
    #[must_use]
    pub fn footer(&self) -> &'static [NavItem<'static>] {
        self.footer
    }

    /// The localized tooltip strings in build order (main items, then settings).
    #[must_use]
    pub fn tooltips(&self) -> &'static [Option<String>] {
        self.tooltips
    }
}

/// The pane button access-key strings (`KeyboardResources`): toggle `NE`, search `NF`, back `B`,
/// close `B`.
#[must_use]
pub fn button_access_keys() -> (&'static str, &'static str, &'static str, &'static str) {
    use screenbox_i18n::Key;
    (
        screenbox_i18n::lookup(Key::NavigationTogglePaneButtonKey),
        screenbox_i18n::lookup(Key::NavigationPaneAutoSuggestButtonKey),
        screenbox_i18n::lookup(Key::NavigationBackButtonKey),
        screenbox_i18n::lookup(Key::NavigationCloseButtonKey),
    )
}

/// Number of registry entries the shell references (sanity check for docs/tests).
#[must_use]
pub fn shell_registry_entries() -> usize {
    REGISTRY
        .iter()
        .filter(|spec| spec.id.starts_with("shell."))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_match_main_page_xaml_order_icons_labels_and_keys() {
        let tags: Vec<&str> = ShellNavItem::MAIN.iter().map(|item| item.tag()).collect();
        assert_eq!(tags, ["home", "music", "videos", "network", "queue", "playlists"]);
        assert_eq!(ShellNavItem::Home.label(), "Home");
        assert_eq!(ShellNavItem::Music.label(), "Music");
        assert_eq!(ShellNavItem::Videos.label(), "Videos");
        assert_eq!(ShellNavItem::Network.label(), "Network");
        assert_eq!(ShellNavItem::PlayQueue.label(), "Play queue");
        assert_eq!(ShellNavItem::Playlists.label(), "Playlists");
        assert_eq!(ShellNavItem::Settings.label(), "Settings");
        assert_eq!(ShellNavItem::Home.icon(), Icon::Home);
        assert_eq!(ShellNavItem::PlayQueue.icon(), Icon::PlaylistMusic);
        assert_eq!(ShellNavItem::PlayQueue.rtl_icon(), Icon::PlaylistMusicMirrored);
        assert_eq!(ShellNavItem::Settings.icon(), Icon::Settings);
        assert_eq!(ShellNavItem::Home.access_key(), "NH");
        assert_eq!(ShellNavItem::Settings.access_key(), "NS");
    }

    #[test]
    fn tooltips_carry_the_first_accelerator_from_the_registry() {
        assert_eq!(ShellNavItem::Home.tooltip().as_deref(), Some("Home (Ctrl+H)"));
        assert_eq!(ShellNavItem::Music.tooltip().as_deref(), Some("Music (Ctrl+U)"));
        assert_eq!(
            ShellNavItem::PlayQueue.tooltip().as_deref(),
            Some("Play queue (Ctrl+Q)")
        );
        assert_eq!(
            ShellNavItem::Settings.tooltip().as_deref(),
            Some("Settings (Ctrl+G)")
        );
        // Every item's accelerator id resolves in the P6-B3 registry.
        for item in ShellNavItem::MAIN
            .into_iter()
            .chain(std::iter::once(ShellNavItem::Settings))
        {
            let spec = spec_by_id(item.accelerator_id()).expect("registry entry exists");
            assert!(!spec_display_text(spec).is_empty());
            assert!(spec.id.starts_with("shell."));
        }
    }

    #[test]
    fn model_includes_the_separator_between_network_and_queue() {
        let model = ShellNavModel::new(false);
        let main = model.main();
        assert_eq!(main.len(), 7);
        assert!(!main[3].separator && main[3].id == "network");
        assert!(main[4].separator);
        assert_eq!(main[5].id, "queue");
        assert_eq!(main[6].id, "playlists");
        assert_eq!(model.footer().len(), 1);
        assert_eq!(model.footer()[0].id, "settings");
        assert_eq!(model.footer()[0].access_key, Some("NS"));
        assert_eq!(model.main()[0].tooltip, Some("Home (Ctrl+H)"));
        let rtl = ShellNavModel::new(true);
        assert_eq!(rtl.main()[5].icon, Icon::PlaylistMusicMirrored);
    }

    #[test]
    fn pane_button_access_keys_come_from_keyboard_resources() {
        let (toggle, search, back, close) = button_access_keys();
        assert_eq!(toggle, "NE");
        assert_eq!(search, "NF");
        assert_eq!(back, "B");
        assert_eq!(close, "B");
    }

    #[test]
    fn registry_has_the_shell_entries() {
        assert_eq!(shell_registry_entries(), 21);
    }

    #[test]
    fn item_tags_round_trip_and_unknown_tags_are_none() {
        let all: Vec<ShellNavItem> = ShellNavItem::MAIN
            .into_iter()
            .chain(std::iter::once(ShellNavItem::Settings))
            .collect();
        for item in &all {
            assert_eq!(ShellNavItem::from_tag(item.tag()), Some(*item));
            assert!(!item.access_key().is_empty());
            assert_eq!(item.access_key().chars().count(), 2);
        }
        assert_eq!(ShellNavItem::from_tag(""), None);
        assert_eq!(ShellNavItem::from_tag("unknown"), None);
        assert_eq!(ShellNavItem::from_tag("HOME"), None);
    }

    #[test]
    fn tooltip_table_and_order_cover_every_item() {
        let model = ShellNavModel::new(false);
        assert_eq!(model.tooltips().len(), 7);
        let order = [
            Some("Home (Ctrl+H)"),
            Some("Music (Ctrl+U)"),
            Some("Videos (Ctrl+D)"),
            Some("Network (Ctrl+N)"),
            Some("Play queue (Ctrl+Q)"),
            Some("Playlists (Ctrl+P)"),
            Some("Settings (Ctrl+G)"),
        ];
        for (index, expected) in order.into_iter().enumerate() {
            assert_eq!(model.tooltips()[index].as_deref(), expected);
        }
    }
}
