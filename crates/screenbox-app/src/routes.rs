//! The page route table: all 24 upstream pages (22 view-model pages + `MainPage` + `PlayerPage`),
//! their localized titles, owning P7 batches, navigation-item selection and nested tab routes.
//!
//! Upstream source of truth: `Screenbox/App.xaml.cs:169-191` (22-entry view-model → page map),
//! `Screenbox/Pages/MainPage.xaml.cs:16-24` (`_pages` tag map), `MainPage.xaml.cs:274-303`
//! (`ContentFrame_Navigated` selection sync), `MusicPage.xaml.cs:38-44` / `VideosPage.xaml.cs:38-44`
//! (nested tab frames) and `CommonViewModel.cs:126-150` (`NavigationMetadata` root types).

use screenbox_i18n::Key;
use screenbox_ui::shell::navigation::ShellNavItem;

/// Every route in the application.
///
/// 22 view-model-backed pages from `App.xaml.cs` plus `Main` (the shell) and `Player` (the player
/// overlay page).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RouteId {
    /// `MainPage` — the shell itself.
    Main,
    /// `PlayerPage` — the full-window/minimal player overlay.
    Player,
    /// `HomePage`.
    Home,
    /// `PlaylistsPage`.
    Playlists,
    /// `PlaylistDetailsPage`.
    PlaylistDetails,
    /// `VideosPage`.
    Videos,
    /// `AllVideosPage` (Videos tab `all`).
    AllVideos,
    /// `MusicPage`.
    Music,
    /// `SongsPage` (Music tab `songs`).
    Songs,
    /// `ArtistsPage` (Music tab `artists`).
    Artists,
    /// `AlbumsPage` (Music tab `albums`).
    Albums,
    /// `NetworkPage`.
    Network,
    /// `PlayQueuePage`.
    PlayQueue,
    /// `SettingsPage`.
    Settings,
    /// `AlbumDetailsPage`.
    AlbumDetails,
    /// `ArtistDetailsPage`.
    ArtistDetails,
    /// `SearchResultPage`.
    SearchResult,
    /// `ArtistSearchResultPage`.
    ArtistSearchResult,
    /// `AlbumSearchResultPage`.
    AlbumSearchResult,
    /// `SongSearchResultPage`.
    SongSearchResult,
    /// `VideoSearchResultPage`.
    VideoSearchResult,
    /// `PlaylistSearchResultPage`.
    PlaylistSearchResult,
    /// `FolderViewPage` (Videos tab `folders` / network folder browsing).
    FolderView,
    /// `FolderListViewPage`.
    FolderListView,
}

/// The 22 view-model page kinds (the keys of `App.xaml.cs`'s page map).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum VmKind {
    /// `HomePageViewModel`.
    Home,
    /// `PlaylistsPageViewModel`.
    Playlists,
    /// `PlaylistDetailsPageViewModel`.
    PlaylistDetails,
    /// `VideosPageViewModel`.
    Videos,
    /// `AllVideosPageViewModel`.
    AllVideos,
    /// `MusicPageViewModel`.
    Music,
    /// `SongsPageViewModel`.
    Songs,
    /// `ArtistsPageViewModel`.
    Artists,
    /// `AlbumsPageViewModel`.
    Albums,
    /// `NetworkPageViewModel`.
    Network,
    /// `PlayQueuePageViewModel`.
    PlayQueue,
    /// `SettingsPageViewModel`.
    Settings,
    /// `AlbumDetailsPageViewModel`.
    AlbumDetails,
    /// `ArtistDetailsPageViewModel`.
    ArtistDetails,
    /// `SearchResultPageViewModel`.
    SearchResult,
    /// `ArtistSearchResultPageViewModel`.
    ArtistSearchResult,
    /// `AlbumSearchResultPageViewModel`.
    AlbumSearchResult,
    /// `SongSearchResultPageViewModel`.
    SongSearchResult,
    /// `VideoSearchResultPageViewModel`.
    VideoSearchResult,
    /// `PlaylistSearchResultPageViewModel`.
    PlaylistSearchResult,
    /// `FolderViewPageViewModel`.
    FolderView,
    /// `FolderListViewPageViewModel`.
    FolderListView,
}

/// Static data for one route.
#[derive(Clone, Copy, Debug)]
pub struct RouteSpec {
    /// The route.
    pub id: RouteId,
    /// The view model that owns the page, when it has one.
    pub vm: Option<VmKind>,
    /// Localized title key (`Resources.*`).
    pub title_key: Key,
    /// Owning P7 batch that replaces the placeholder page.
    pub owner: &'static str,
    /// Fixed top-level navigation item this route highlights (top-level pages and nested tabs).
    /// Detail/search/folder pages resolve their highlight from [`RouteParam::NavigationMetadata`].
    pub nav_parent: Option<ShellNavItem>,
    /// Whether the page is a P6-B4 placeholder.
    pub placeholder: bool,
}

/// A parameter passed to a page on navigation.
///
/// Placeholder pages accept any variant and ignore it (`MainPageViewModel`'s upstream parameters
/// include `NavigationMetadata` and `SearchResult`; P6-B4 never needs the payload).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RouteParam {
    /// No parameter.
    #[default]
    None,
    /// `OnFileActivated`: `MainPage` is navigated with `true` so the player opens on startup.
    PlayFiles(bool),
    /// `NavigationMetadata(RootViewModelType, Parameter)`: the root page a detail/folder page
    /// belongs to, for nav-item highlighting.
    NavigationMetadata {
        /// The root view-model type (`typeof(MusicPageViewModel)` etc.).
        root_vm: VmKind,
        /// Display label of the entity (e.g. album name), used by placeholder titles.
        label: Option<String>,
    },
    /// A search query for the search-result pages.
    Search {
        /// The trimmed search text.
        query: String,
    },
    /// A named entity (album/artist/playlist/folder) for a detail page.
    Entity {
        /// Display label of the entity.
        label: String,
    },
}

impl RouteParam {
    /// A short display label for placeholder titles, when the parameter carries one.
    #[must_use]
    pub fn label(&self) -> Option<&str> {
        match self {
            Self::NavigationMetadata { label, .. } => label.as_deref(),
            Self::Entity { label } => Some(label.as_str()),
            Self::Search { query } => Some(query.as_str()),
            Self::None | Self::PlayFiles(_) => None,
        }
    }
}

/// All 24 routes in declaration order.
pub const ALL_ROUTES: [RouteId; 24] = [
    RouteId::Main,
    RouteId::Player,
    RouteId::Home,
    RouteId::Playlists,
    RouteId::PlaylistDetails,
    RouteId::Videos,
    RouteId::AllVideos,
    RouteId::Music,
    RouteId::Songs,
    RouteId::Artists,
    RouteId::Albums,
    RouteId::Network,
    RouteId::PlayQueue,
    RouteId::Settings,
    RouteId::AlbumDetails,
    RouteId::ArtistDetails,
    RouteId::SearchResult,
    RouteId::ArtistSearchResult,
    RouteId::AlbumSearchResult,
    RouteId::SongSearchResult,
    RouteId::VideoSearchResult,
    RouteId::PlaylistSearchResult,
    RouteId::FolderView,
    RouteId::FolderListView,
];

impl RouteId {
    /// Every route.
    #[must_use]
    pub const fn all() -> &'static [RouteId; 24] {
        &ALL_ROUTES
    }

    /// The stable marker/debug name (`playlist_details`, ...).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Player => "player",
            Self::Home => "home",
            Self::Playlists => "playlists",
            Self::PlaylistDetails => "playlist_details",
            Self::Videos => "videos",
            Self::AllVideos => "all_videos",
            Self::Music => "music",
            Self::Songs => "songs",
            Self::Artists => "artists",
            Self::Albums => "albums",
            Self::Network => "network",
            Self::PlayQueue => "play_queue",
            Self::Settings => "settings",
            Self::AlbumDetails => "album_details",
            Self::ArtistDetails => "artist_details",
            Self::SearchResult => "search_result",
            Self::ArtistSearchResult => "artist_search_result",
            Self::AlbumSearchResult => "album_search_result",
            Self::SongSearchResult => "song_search_result",
            Self::VideoSearchResult => "video_search_result",
            Self::PlaylistSearchResult => "playlist_search_result",
            Self::FolderView => "folder_view",
            Self::FolderListView => "folder_list_view",
        }
    }

    /// Resolves a stable route name (`home`, `playlist_details`, ...); unknown names return
    /// `None` and the caller logs/navigates nowhere (unknown route safety).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::all().iter().copied().find(|route| route.name() == name)
    }

    /// The owning view-model kind, if any.
    #[must_use]
    pub const fn vm_kind(self) -> Option<VmKind> {
        Some(match self {
            Self::Main | Self::Player => return None,
            Self::Home => VmKind::Home,
            Self::Playlists => VmKind::Playlists,
            Self::PlaylistDetails => VmKind::PlaylistDetails,
            Self::Videos => VmKind::Videos,
            Self::AllVideos => VmKind::AllVideos,
            Self::Music => VmKind::Music,
            Self::Songs => VmKind::Songs,
            Self::Artists => VmKind::Artists,
            Self::Albums => VmKind::Albums,
            Self::Network => VmKind::Network,
            Self::PlayQueue => VmKind::PlayQueue,
            Self::Settings => VmKind::Settings,
            Self::AlbumDetails => VmKind::AlbumDetails,
            Self::ArtistDetails => VmKind::ArtistDetails,
            Self::SearchResult => VmKind::SearchResult,
            Self::ArtistSearchResult => VmKind::ArtistSearchResult,
            Self::AlbumSearchResult => VmKind::AlbumSearchResult,
            Self::SongSearchResult => VmKind::SongSearchResult,
            Self::VideoSearchResult => VmKind::VideoSearchResult,
            Self::PlaylistSearchResult => VmKind::PlaylistSearchResult,
            Self::FolderView => VmKind::FolderView,
            Self::FolderListView => VmKind::FolderListView,
        })
    }

    /// Static route data.
    #[must_use]
    pub const fn spec(self) -> RouteSpec {
        let vm = self.vm_kind();
        match self {
            Self::Main => RouteSpec {
                id: self,
                vm,
                title_key: Key::Home,
                owner: "P7-B1",
                nav_parent: None,
                placeholder: false,
            },
            Self::Player => RouteSpec {
                id: self,
                vm,
                title_key: Key::SettingsCategoryPlayer,
                owner: "P7-B10",
                nav_parent: None,
                placeholder: true,
            },
            Self::Home => RouteSpec {
                id: self,
                vm,
                title_key: Key::Home,
                owner: "P7-B2",
                nav_parent: Some(ShellNavItem::Home),
                placeholder: true,
            },
            Self::Playlists => RouteSpec {
                id: self,
                vm,
                title_key: Key::Playlists,
                owner: "P7-B5",
                nav_parent: Some(ShellNavItem::Playlists),
                placeholder: true,
            },
            Self::PlaylistDetails => RouteSpec {
                id: self,
                vm,
                title_key: Key::Playlists,
                owner: "P7-B5",
                nav_parent: None,
                placeholder: true,
            },
            Self::Videos => RouteSpec {
                id: self,
                vm,
                title_key: Key::VideoLibrary,
                owner: "P7-B3",
                nav_parent: Some(ShellNavItem::Videos),
                placeholder: true,
            },
            Self::AllVideos => RouteSpec {
                id: self,
                vm,
                title_key: Key::AllVideos,
                owner: "P7-B3",
                nav_parent: Some(ShellNavItem::Videos),
                placeholder: true,
            },
            Self::Music => RouteSpec {
                id: self,
                vm,
                title_key: Key::MusicLibrary,
                owner: "P7-B4",
                nav_parent: Some(ShellNavItem::Music),
                placeholder: true,
            },
            Self::Songs => RouteSpec {
                id: self,
                vm,
                title_key: Key::Songs,
                owner: "P7-B4",
                nav_parent: Some(ShellNavItem::Music),
                placeholder: true,
            },
            Self::Artists => RouteSpec {
                id: self,
                vm,
                title_key: Key::Artists,
                owner: "P7-B4",
                nav_parent: Some(ShellNavItem::Music),
                placeholder: true,
            },
            Self::Albums => RouteSpec {
                id: self,
                vm,
                title_key: Key::Albums,
                owner: "P7-B4",
                nav_parent: Some(ShellNavItem::Music),
                placeholder: true,
            },
            Self::Network => RouteSpec {
                id: self,
                vm,
                title_key: Key::Network,
                owner: "P7-B7",
                nav_parent: Some(ShellNavItem::Network),
                placeholder: true,
            },
            Self::PlayQueue => RouteSpec {
                id: self,
                vm,
                title_key: Key::PlayQueue,
                owner: "P7-B8",
                nav_parent: Some(ShellNavItem::PlayQueue),
                placeholder: true,
            },
            Self::Settings => RouteSpec {
                id: self,
                vm,
                title_key: Key::Settings,
                owner: "P7-B9",
                nav_parent: Some(ShellNavItem::Settings),
                placeholder: true,
            },
            Self::AlbumDetails => RouteSpec {
                id: self,
                vm,
                title_key: Key::PropertyAlbum,
                owner: "P7-B4",
                nav_parent: None,
                placeholder: true,
            },
            Self::ArtistDetails => RouteSpec {
                id: self,
                vm,
                title_key: Key::Artist,
                owner: "P7-B4",
                nav_parent: None,
                placeholder: true,
            },
            Self::SearchResult => RouteSpec {
                id: self,
                vm,
                title_key: Key::SearchResultHeader,
                owner: "P7-B6",
                nav_parent: None,
                placeholder: true,
            },
            Self::ArtistSearchResult => RouteSpec {
                id: self,
                vm,
                title_key: Key::SearchResultArtistHeader,
                owner: "P7-B6",
                nav_parent: None,
                placeholder: true,
            },
            Self::AlbumSearchResult => RouteSpec {
                id: self,
                vm,
                title_key: Key::SearchResultAlbumHeader,
                owner: "P7-B6",
                nav_parent: None,
                placeholder: true,
            },
            Self::SongSearchResult => RouteSpec {
                id: self,
                vm,
                title_key: Key::SearchResultSongHeader,
                owner: "P7-B6",
                nav_parent: None,
                placeholder: true,
            },
            Self::VideoSearchResult => RouteSpec {
                id: self,
                vm,
                title_key: Key::SearchResultVideoHeader,
                owner: "P7-B6",
                nav_parent: None,
                placeholder: true,
            },
            Self::PlaylistSearchResult => RouteSpec {
                id: self,
                vm,
                title_key: Key::SearchResultPlaylistHeader,
                owner: "P7-B6",
                nav_parent: None,
                placeholder: true,
            },
            Self::FolderView => RouteSpec {
                id: self,
                vm,
                title_key: Key::Folder,
                owner: "P7-B3",
                nav_parent: None,
                placeholder: true,
            },
            Self::FolderListView => RouteSpec {
                id: self,
                vm,
                title_key: Key::Folder,
                owner: "P7-B3",
                nav_parent: None,
                placeholder: true,
            },
        }
    }

    /// The root navigation item highlighted when this route is shown with `param`, mirroring
    /// `MainPage.xaml.cs:278-288`: a top-level page type selects its own item, else a
    /// `NavigationMetadata` parameter selects the item of its `RootViewModelType`, else selection
    /// is cleared.
    #[must_use]
    pub fn selected_nav(self, param: &RouteParam) -> Option<ShellNavItem> {
        if let Some(item) = self.spec().nav_parent {
            return Some(item);
        }
        if let RouteParam::NavigationMetadata { root_vm, .. } = param {
            return nav_for_vm(*root_vm);
        }
        None
    }

    /// The top-level navigation item for a top-level route (`home`, `music`, ...).
    #[must_use]
    pub const fn top_nav(self) -> Option<ShellNavItem> {
        match self {
            Self::Home => Some(ShellNavItem::Home),
            Self::Music => Some(ShellNavItem::Music),
            Self::Videos => Some(ShellNavItem::Videos),
            Self::Network => Some(ShellNavItem::Network),
            Self::PlayQueue => Some(ShellNavItem::PlayQueue),
            Self::Playlists => Some(ShellNavItem::Playlists),
            Self::Settings => Some(ShellNavItem::Settings),
            _ => None,
        }
    }

    /// Whether this route is one of the root-level tab parents (Music, Videos) whose page hosts
    /// a nested tab frame.
    #[must_use]
    pub const fn has_tabs(self) -> bool {
        matches!(self, Self::Music | Self::Videos)
    }

    /// The nested tab routes hosted inside this parent route, in upstream tab order.
    #[must_use]
    pub const fn tabs(self) -> &'static [RouteId] {
        match self {
            Self::Music => &[RouteId::Songs, RouteId::Albums, RouteId::Artists],
            Self::Videos => &[RouteId::FolderView, RouteId::AllVideos],
            _ => &[],
        }
    }

    /// The tab parent of a nested route, if it is one.
    #[must_use]
    pub const fn tab_parent(self) -> Option<RouteId> {
        match self {
            Self::Songs | Self::Albums | Self::Artists => Some(RouteId::Music),
            Self::AllVideos | Self::FolderView | Self::FolderListView => Some(RouteId::Videos),
            _ => None,
        }
    }
}

/// The navigation item for a root view-model kind (`NavigationMetadata.RootViewModelType`).
#[must_use]
pub const fn nav_for_vm(vm: VmKind) -> Option<ShellNavItem> {
    // Upstream `MainPage.xaml.cs:274-303`: only the seven top-level pages exist in `_pages`.
    // Tab and detail/search view-models map to other pages and clear the navigation selection.
    match vm {
        VmKind::Home => Some(ShellNavItem::Home),
        VmKind::Music => Some(ShellNavItem::Music),
        VmKind::Videos => Some(ShellNavItem::Videos),
        VmKind::Network => Some(ShellNavItem::Network),
        VmKind::PlayQueue => Some(ShellNavItem::PlayQueue),
        VmKind::Playlists => Some(ShellNavItem::Playlists),
        VmKind::Settings => Some(ShellNavItem::Settings),
        VmKind::PlaylistDetails
        | VmKind::AllVideos
        | VmKind::Songs
        | VmKind::Artists
        | VmKind::Albums
        | VmKind::AlbumDetails
        | VmKind::ArtistDetails
        | VmKind::FolderView
        | VmKind::FolderListView
        | VmKind::SearchResult
        | VmKind::ArtistSearchResult
        | VmKind::AlbumSearchResult
        | VmKind::SongSearchResult
        | VmKind::VideoSearchResult
        | VmKind::PlaylistSearchResult => None,
    }
}

/// The root route for a navigation item (`MainPage.xaml.cs:16-24`).
#[must_use]
pub const fn route_for_nav(item: ShellNavItem) -> RouteId {
    match item {
        ShellNavItem::Home => RouteId::Home,
        ShellNavItem::Music => RouteId::Music,
        ShellNavItem::Videos => RouteId::Videos,
        ShellNavItem::Network => RouteId::Network,
        ShellNavItem::PlayQueue => RouteId::PlayQueue,
        ShellNavItem::Playlists => RouteId::Playlists,
        ShellNavItem::Settings => RouteId::Settings,
    }
}

/// Localized title for `route` with the optional navigation parameter.
///
/// Search-result pages substitute `{0}` in `SearchResult*Header` with the query; detail pages use
/// the parameter label when present.
#[must_use]
pub fn title_for(route: RouteId, param: &RouteParam) -> String {
    if route == RouteId::Main {
        return crate::manifest::window_title();
    }
    let key = route.spec().title_key;
    let template = screenbox_i18n::lookup(key);
    if matches!(
        route,
        RouteId::SearchResult
            | RouteId::ArtistSearchResult
            | RouteId::AlbumSearchResult
            | RouteId::SongSearchResult
            | RouteId::VideoSearchResult
            | RouteId::PlaylistSearchResult
    ) {
        let query = match param {
            RouteParam::Search { query } => query.as_str(),
            other => other.label().unwrap_or(""),
        };
        return template.replace("{0}", query);
    }
    if matches!(
        route,
        RouteId::AlbumDetails | RouteId::ArtistDetails | RouteId::PlaylistDetails
    ) && let Some(label) = param.label()
    {
        return label.to_owned();
    }
    template.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_24_routes_have_unique_names_and_non_empty_titles() {
        assert_eq!(ALL_ROUTES.len(), 24);
        let mut names: Vec<&str> = ALL_ROUTES.iter().map(|route| route.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 24);
        for route in ALL_ROUTES {
            let title = title_for(route, &RouteParam::None);
            assert!(!title.is_empty(), "{route:?} has an empty title");
            assert!(!title.starts_with("Resources."), "{route:?} leaked a raw key");
        }
    }

    #[test]
    fn route_table_matches_the_upstream_vm_page_map() {
        // 22 view-model pages + Main + Player.
        let with_vm = ALL_ROUTES
            .iter()
            .filter(|route| route.vm_kind().is_some())
            .count();
        assert_eq!(with_vm, 22);
        assert_eq!(RouteId::Main.vm_kind(), None);
        assert_eq!(RouteId::Player.vm_kind(), None);
        assert_eq!(RouteId::AlbumDetails.vm_kind(), Some(VmKind::AlbumDetails));
        assert_eq!(RouteId::FolderListView.vm_kind(), Some(VmKind::FolderListView));
    }

    #[test]
    fn nav_items_map_to_the_seven_top_level_routes() {
        for item in ShellNavItem::MAIN
            .into_iter()
            .chain(std::iter::once(ShellNavItem::Settings))
        {
            let route = route_for_nav(item);
            assert_eq!(route.top_nav(), Some(item));
            assert_eq!(route.selected_nav(&RouteParam::None), Some(item));
        }
    }

    #[test]
    fn detail_pages_select_their_root_only_through_navigation_metadata() {
        // Direct suggestion navigation passes a plain entity parameter -> selection clears.
        assert_eq!(
            RouteId::AlbumDetails.selected_nav(&RouteParam::Entity {
                label: "Abbey Road".into()
            }),
            None
        );
        // CommonViewModel navigation wraps the entity in NavigationMetadata(MusicPageViewModel) ->
        // Music is highlighted.
        assert_eq!(
            RouteId::AlbumDetails.selected_nav(&RouteParam::NavigationMetadata {
                root_vm: VmKind::Music,
                label: Some("Abbey Road".into()),
            }),
            Some(ShellNavItem::Music)
        );
        assert_eq!(
            RouteId::PlaylistDetails.selected_nav(&RouteParam::NavigationMetadata {
                root_vm: VmKind::Playlists,
                label: Some("Favourites".into()),
            }),
            Some(ShellNavItem::Playlists)
        );
        // Search results clear the selection even with a query parameter.
        assert_eq!(
            RouteId::SearchResult.selected_nav(&RouteParam::Search {
                query: "beethoven".into()
            }),
            None
        );
        // Folder views highlight the root from the metadata (Videos or Network).
        assert_eq!(
            RouteId::FolderView.selected_nav(&RouteParam::NavigationMetadata {
                root_vm: VmKind::Videos,
                label: None,
            }),
            Some(ShellNavItem::Videos)
        );
        assert_eq!(
            RouteId::FolderListView.selected_nav(&RouteParam::NavigationMetadata {
                root_vm: VmKind::Network,
                label: None,
            }),
            Some(ShellNavItem::Network)
        );
    }

    #[test]
    fn nested_tabs_are_music_songs_albums_artists_and_videos_folders_all() {
        assert_eq!(
            RouteId::Music.tabs(),
            &[RouteId::Songs, RouteId::Albums, RouteId::Artists]
        );
        assert_eq!(RouteId::Videos.tabs(), &[RouteId::FolderView, RouteId::AllVideos]);
        for tab in RouteId::Music.tabs().iter().chain(RouteId::Videos.tabs()) {
            assert!(tab.tab_parent().is_some());
            assert!(!tab.has_tabs());
        }
        assert!(RouteId::Home.tabs().is_empty());
        assert!(!RouteId::Home.has_tabs());
    }

    #[test]
    fn search_titles_substitute_the_query_and_entity_titles_use_the_label() {
        let param = RouteParam::Search {
            query: "beethoven".into(),
        };
        assert_eq!(
            title_for(RouteId::SearchResult, &param),
            "Search results for \"beethoven\""
        );
        assert_eq!(
            title_for(
                RouteId::AlbumDetails,
                &RouteParam::Entity {
                    label: "Abbey Road".into()
                }
            ),
            "Abbey Road"
        );
        assert_eq!(title_for(RouteId::AlbumDetails, &RouteParam::None), "Album");
    }

    #[test]
    fn placeholder_owners_cover_the_p7_batches() {
        let owners: std::collections::BTreeSet<&str> = ALL_ROUTES
            .iter()
            .filter(|route| route.spec().placeholder)
            .map(|route| route.spec().owner)
            .collect();
        for owner in [
            "P7-B2", "P7-B3", "P7-B4", "P7-B5", "P7-B6", "P7-B7", "P7-B8", "P7-B9", "P7-B10",
        ] {
            assert!(owners.contains(owner), "missing placeholder owner {owner}");
        }
        assert!(!RouteId::Main.spec().placeholder);
    }

    #[test]
    fn route_names_round_trip_and_unknown_names_are_none() {
        for route in ALL_ROUTES {
            assert_eq!(RouteId::from_name(route.name()), Some(route));
        }
        assert_eq!(RouteId::from_name(""), None);
        assert_eq!(RouteId::from_name("no_such_route"), None);
    }

    #[test]
    fn vm_page_map_is_a_bijection_over_the_22_view_model_pages() {
        let vms = [
            VmKind::Home,
            VmKind::Playlists,
            VmKind::PlaylistDetails,
            VmKind::Videos,
            VmKind::AllVideos,
            VmKind::Music,
            VmKind::Songs,
            VmKind::Artists,
            VmKind::Albums,
            VmKind::Network,
            VmKind::PlayQueue,
            VmKind::Settings,
            VmKind::AlbumDetails,
            VmKind::ArtistDetails,
            VmKind::SearchResult,
            VmKind::ArtistSearchResult,
            VmKind::AlbumSearchResult,
            VmKind::SongSearchResult,
            VmKind::VideoSearchResult,
            VmKind::PlaylistSearchResult,
            VmKind::FolderView,
            VmKind::FolderListView,
        ];
        for vm in vms {
            let route = ALL_ROUTES
                .iter()
                .copied()
                .find(|route| route.vm_kind() == Some(vm))
                .unwrap_or_else(|| panic!("no route for {vm:?}"));
            assert_eq!(route.vm_kind(), Some(vm));
        }
        assert_eq!(ALL_ROUTES.iter().filter(|r| r.vm_kind().is_some()).count(), 22);
    }

    #[test]
    fn nav_for_vm_only_selects_top_level_pages() {
        assert_eq!(nav_for_vm(VmKind::Home), Some(ShellNavItem::Home));
        assert_eq!(nav_for_vm(VmKind::Music), Some(ShellNavItem::Music));
        assert_eq!(nav_for_vm(VmKind::Videos), Some(ShellNavItem::Videos));
        assert_eq!(nav_for_vm(VmKind::Network), Some(ShellNavItem::Network));
        assert_eq!(nav_for_vm(VmKind::PlayQueue), Some(ShellNavItem::PlayQueue));
        assert_eq!(nav_for_vm(VmKind::Playlists), Some(ShellNavItem::Playlists));
        assert_eq!(nav_for_vm(VmKind::Settings), Some(ShellNavItem::Settings));
        for vm in [
            VmKind::Songs,
            VmKind::Albums,
            VmKind::Artists,
            VmKind::AllVideos,
            VmKind::FolderView,
            VmKind::FolderListView,
            VmKind::AlbumDetails,
            VmKind::ArtistDetails,
            VmKind::PlaylistDetails,
            VmKind::SearchResult,
            VmKind::SongSearchResult,
        ] {
            assert_eq!(nav_for_vm(vm), None, "{vm:?}");
        }
    }

    #[test]
    fn titles_cover_every_search_route_and_main() {
        let param = RouteParam::Search { query: "x".into() };
        for route in [
            RouteId::SearchResult,
            RouteId::ArtistSearchResult,
            RouteId::AlbumSearchResult,
            RouteId::SongSearchResult,
            RouteId::VideoSearchResult,
            RouteId::PlaylistSearchResult,
        ] {
            assert!(title_for(route, &param).contains('x'), "{route:?}");
        }
        assert_eq!(
            title_for(RouteId::Main, &RouteParam::None),
            crate::manifest::window_title()
        );
    }
}
