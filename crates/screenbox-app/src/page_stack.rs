//! The content frame: the root page stack plus nested tab frames and their snapshot/restore.
//!
//! Upstream `Frame` (`MainPage.xaml` `ContentFrame`) keeps `BackStack`, duplicate-route
//! suppression (`MainPage.xaml.cs:204-219`), and pages that host a child frame (`MusicPage`,
//! `VideosPage` implement `IContentFrame`) snapshot the child frame into
//! `CommonViewModel.NavigationStates[pageType]` on leave and restore it on return
//! (`MusicPage.xaml.cs:46-75`). The pure stack/snapshot primitives live in
//! `screenbox_ui::shell::page_stack`; this module adds the route table, the `Page` trait and the
//! placeholder pages that P7 replaces.

use screenbox_ui::shell::page_stack::{NestedStateStore, PageStack, StackSnapshot};

use crate::routes::{RouteId, RouteParam, title_for};

/// A page in the content frame.
///
/// Real pages (P7) implement navigation lifecycle hooks; P6-B4 supplies a placeholder for every
/// route that accepts any parameter, reports its localized title and owning P7 batch, and takes no
/// interactive controls.
pub trait Page {
    /// The route this page was created for.
    fn route(&self) -> RouteId;
    /// The localized page title (`ContentPageHeader`).
    fn title(&self) -> String;
    /// The owning P7 batch that replaces the placeholder.
    fn owner(&self) -> &'static str;
    /// Whether this page is a placeholder.
    fn is_placeholder(&self) -> bool;
    /// Called when the page is navigated to.
    fn on_navigate(&mut self, param: &RouteParam);
    /// Called when the user navigates back onto this page.
    fn on_back(&mut self);
    /// `IContentFrame.CanGoBack` nested-frame state (default: none).
    fn can_go_back(&self) -> bool {
        false
    }
    /// `IContentFrame.GoBack`; returns whether a nested entry was popped.
    fn go_back(&mut self) -> bool {
        false
    }
}

/// A P6-B4 placeholder page. Shows the localized route title, the placeholder marker text
/// `Placeholder — <Page> (<P7-Bx>)` and accepts any navigation parameter without acting on it.
#[derive(Clone, Debug)]
pub struct PlaceholderPage {
    route: RouteId,
    param: RouteParam,
}

impl PlaceholderPage {
    /// Creates the placeholder for `route`.
    #[must_use]
    pub fn new(route: RouteId) -> Self {
        Self {
            route,
            param: RouteParam::None,
        }
    }

    /// The last navigation parameter (stored so parameter propagation is observable in tests).
    #[must_use]
    pub const fn param(&self) -> &RouteParam {
        &self.param
    }

    /// The placeholder body line (`Placeholder — <Page> (<P7-Bx>)`).
    #[must_use]
    pub fn marker_text(&self) -> String {
        let spec = self.route.spec();
        format!(
            "Placeholder — {} ({})",
            title_for(self.route, &self.param),
            spec.owner
        )
    }
}

impl Page for PlaceholderPage {
    fn route(&self) -> RouteId {
        self.route
    }

    fn title(&self) -> String {
        title_for(self.route, &self.param)
    }

    fn owner(&self) -> &'static str {
        self.route.spec().owner
    }

    fn is_placeholder(&self) -> bool {
        self.route.spec().placeholder
    }

    fn on_navigate(&mut self, param: &RouteParam) {
        self.param = param.clone();
    }

    fn on_back(&mut self) {
        // Placeholders are stateless; a stateless page has nothing to restore.
    }
}

/// Creates the page for `route` (P6-B4: always a [`PlaceholderPage`]).
#[must_use]
pub fn page_for(route: RouteId) -> Box<dyn Page> {
    Box::new(PlaceholderPage::new(route))
}

/// A nested tab frame hosted by a route with tabs (Music, Videos).
#[derive(Clone, Debug, PartialEq, Eq)]
struct NestedFrame {
    parent: RouteId,
    stack: PageStack<RouteId>,
    param: RouteParam,
    back_params: Vec<RouteParam>,
}

/// A snapshot of the root navigation frame including every entry's parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContentSnapshot {
    stack: StackSnapshot<RouteId>,
    param: RouteParam,
    back_params: Vec<RouteParam>,
}

/// The root content frame with back stack and nested tab frames.
pub struct ContentFrame {
    root: PageStack<RouteId>,
    param: RouteParam,
    back_params: Vec<RouteParam>,
    page: Box<dyn Page>,
    nested: Option<NestedFrame>,
    saved_nested: NestedStateStore<RouteId, StackSnapshot<RouteId>>,
}

impl ContentFrame {
    /// Creates a frame rooted at `root`.
    #[must_use]
    pub fn new(root: RouteId) -> Self {
        let mut frame = Self {
            root: PageStack::new(root),
            param: RouteParam::None,
            back_params: Vec::new(),
            page: page_for(root),
            nested: None,
            saved_nested: NestedStateStore::default(),
        };
        frame.enter_nested_if_needed(root);
        frame
    }

    /// The current root route.
    #[must_use]
    pub fn current(&self) -> RouteId {
        *self.root.current()
    }

    /// The current root route's parameter.
    #[must_use]
    pub const fn current_param(&self) -> &RouteParam {
        &self.param
    }

    /// The current page implementation.
    #[must_use]
    pub fn current_page(&self) -> &dyn Page {
        self.page.as_ref()
    }

    /// The title of the current page.
    #[must_use]
    pub fn title(&self) -> String {
        self.page.title()
    }

    /// The back entries, oldest first.
    #[must_use]
    pub fn back_entries(&self) -> &[RouteId] {
        self.root.back_entries()
    }

    /// `Frame.CanGoBack`.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        self.root.can_go_back()
    }

    /// The active nested tab route when the current page hosts tabs.
    #[must_use]
    pub fn active_tab(&self) -> Option<RouteId> {
        self.nested.as_ref().map(|nested| *nested.stack.current())
    }

    /// The nested frame's back entries.
    #[must_use]
    pub fn nested_back_entries(&self) -> &[RouteId] {
        self.nested
            .as_ref()
            .map_or(&[] as &[RouteId], |nested| nested.stack.back_entries())
    }

    /// `IContentFrame.CanGoBack` for the current page's nested frame.
    #[must_use]
    pub fn nested_can_go_back(&self) -> bool {
        self.nested
            .as_ref()
            .is_some_and(|nested| nested.stack.can_go_back())
    }

    /// Navigates the nested tab frame of the current parent page (`None` if it has no tabs or the
    /// route is not a valid tab of that parent, or equals the current tab).
    pub fn select_tab(&mut self, tab: RouteId) -> bool {
        let Some(nested) = self.nested.as_mut() else {
            return false;
        };
        if !nested.parent.tabs().contains(&tab) {
            return false;
        }
        let changed = nested.stack.navigate(tab);
        if changed {
            // Nested tab navigation does not change the root parameter.
            nested.back_params.push(nested.param.clone());
            nested.param = RouteParam::None;
        }
        changed
    }

    /// Navigates a child page inside the frame hosted by `parent` (`NavigationService.NavigateChild`).
    pub fn navigate_child(&mut self, parent: RouteId, target: RouteId, param: RouteParam) -> bool {
        let Some(nested) = self.nested.as_mut() else {
            return false;
        };
        if nested.parent != parent || target == *nested.stack.current() {
            return false;
        }
        let changed = nested.stack.navigate(target);
        if changed {
            nested.back_params.push(nested.param.clone());
            nested.param = param;
            self.saved_nested.save(nested.parent, nested.stack.snapshot());
        }
        changed
    }

    /// Navigates the root frame to `route` with `param`. Returns `false` only when both the route
    /// and the parameter are unchanged (upstream `ContentFrame.Navigate` pushes a new entry for the
    /// same page type with a different parameter; nav-item duplicate suppression lives in the shell).
    pub fn navigate(&mut self, route: RouteId, param: RouteParam) -> bool {
        if route == self.current() && param == self.param {
            return false;
        }
        self.save_nested();
        let changed = if route == self.current() {
            self.root.navigate_new_entry(route)
        } else {
            self.root.navigate(route)
        };
        if !changed {
            return false;
        }
        self.back_params.push(self.param.clone());
        let max = screenbox_ui::shell::page_stack::MAX_BACK_ENTRIES;
        if self.back_params.len() > max {
            self.back_params.remove(0);
        }
        self.param = param.clone();
        self.page = page_for(route);
        self.page.on_navigate(&param);
        self.nested = None;
        self.enter_nested_if_needed(route);
        true
    }

    /// Pops the root frame's back stack (`Frame.GoBack`). Returns `false` when there is nothing to
    /// go back to.
    pub fn go_back(&mut self) -> bool {
        if !self.root.can_go_back() {
            return false;
        }
        self.save_nested();
        let Some(left) = self.root.go_back() else {
            return false;
        };
        let _ = left;
        let current = self.current();
        self.param = self.back_params.pop().unwrap_or(RouteParam::None);
        self.page = page_for(current);
        self.page.on_navigate(&self.param);
        self.page.on_back();
        self.nested = None;
        self.enter_nested_if_needed(current);
        true
    }

    /// Pops the nested tab frame's back stack (back precedence step 3).
    pub fn nested_go_back(&mut self) -> bool {
        let Some(nested) = self.nested.as_mut() else {
            return false;
        };
        let popped = nested.stack.go_back().is_some();
        if popped {
            nested.param = nested.back_params.pop().unwrap_or(RouteParam::None);
            self.saved_nested.save(nested.parent, nested.stack.snapshot());
        }
        popped
    }

    /// Snapshot of the root navigation state (`Frame.GetNavigationState`), including parameters.
    #[must_use]
    pub fn snapshot(&self) -> ContentSnapshot {
        ContentSnapshot {
            stack: self.root.snapshot(),
            param: self.param.clone(),
            back_params: self.back_params.clone(),
        }
    }

    /// Restores the root navigation state.
    pub fn restore(&mut self, snapshot: ContentSnapshot) {
        self.root.restore(snapshot.stack);
        self.param = snapshot.param;
        self.back_params = snapshot.back_params;
        let current = self.current();
        self.page = page_for(current);
        self.page.on_navigate(&self.param);
        self.nested = None;
        self.enter_nested_if_needed(current);
    }

    fn save_nested(&mut self) {
        if let Some(nested) = self.nested.take() {
            self.saved_nested.save(nested.parent, nested.stack.snapshot());
        }
    }

    fn enter_nested_if_needed(&mut self, route: RouteId) {
        if !route.has_tabs() {
            return;
        }
        let tabs = route.tabs();
        let Some(default_tab) = tabs.first().copied() else {
            return;
        };
        let stack = match self.saved_nested.take(&route) {
            Some(snapshot) => {
                let mut stack = PageStack::new(default_tab);
                stack.restore(snapshot);
                stack
            }
            None => PageStack::new(default_tab),
        };
        self.nested = Some(NestedFrame {
            parent: route,
            stack,
            param: RouteParam::None,
            back_params: Vec::new(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigate_pushes_back_entries_and_suppresses_duplicates() {
        let mut frame = ContentFrame::new(RouteId::Home);
        assert!(!frame.can_go_back());
        assert!(!frame.navigate(RouteId::Home, RouteParam::None));
        assert!(!frame.can_go_back());
        assert!(frame.navigate(RouteId::Music, RouteParam::None));
        assert_eq!(frame.current(), RouteId::Music);
        assert_eq!(frame.back_entries(), &[RouteId::Home]);
        // Same route again is suppressed and pushes no entry.
        assert!(!frame.navigate(RouteId::Music, RouteParam::None));
        assert_eq!(frame.back_entries(), &[RouteId::Home]);
        assert!(frame.navigate(RouteId::Settings, RouteParam::None));
        assert_eq!(frame.back_entries(), &[RouteId::Home, RouteId::Music]);
        assert!(frame.go_back());
        assert_eq!(frame.current(), RouteId::Music);
        assert!(frame.go_back());
        assert_eq!(frame.current(), RouteId::Home);
        assert!(!frame.go_back());
        assert_eq!(frame.current(), RouteId::Home);
    }

    #[test]
    fn placeholder_pages_accept_any_parameter_and_show_title_and_owner() {
        let mut page = PlaceholderPage::new(RouteId::AlbumDetails);
        assert_eq!(page.route(), RouteId::AlbumDetails);
        assert_eq!(page.title(), "Album");
        assert_eq!(page.owner(), "P7-B4");
        assert!(page.is_placeholder());
        let param = RouteParam::NavigationMetadata {
            root_vm: crate::routes::VmKind::Music,
            label: Some("In Rainbows".into()),
        };
        page.on_navigate(&param);
        assert_eq!(page.param(), &param);
        assert_eq!(page.title(), "In Rainbows");
        assert_eq!(page.marker_text(), "Placeholder — In Rainbows (P7-B4)");
        // Any parameter is accepted without panicking or changing the route.
        page.on_navigate(&RouteParam::PlayFiles(true));
        page.on_navigate(&RouteParam::Search { query: "x".into() });
        assert_eq!(page.route(), RouteId::AlbumDetails);
    }

    #[test]
    fn every_route_creates_a_page_with_a_title() {
        for route in RouteId::all() {
            let frame = ContentFrame::new(*route);
            assert_eq!(frame.current(), *route);
            assert!(!frame.title().is_empty());
            assert_eq!(frame.current_page().route(), *route);
        }
    }

    #[test]
    fn nested_tab_state_snapshots_on_leave_and_restores_on_return() {
        let mut frame = ContentFrame::new(RouteId::Home);
        frame.navigate(RouteId::Music, RouteParam::None);
        assert_eq!(frame.active_tab(), Some(RouteId::Songs));
        assert!(frame.select_tab(RouteId::Albums));
        assert_eq!(frame.active_tab(), Some(RouteId::Albums));
        assert_eq!(frame.back_entries(), &[RouteId::Home]);
        // Selecting the same tab is suppressed; an unrelated route is rejected.
        assert!(!frame.select_tab(RouteId::Albums));
        assert!(!frame.select_tab(RouteId::Settings));
        // Leave Music, then return: the Albums tab is restored and no root back entry was added
        // by the tab switches.
        frame.navigate(RouteId::Settings, RouteParam::None);
        assert_eq!(frame.back_entries(), &[RouteId::Home, RouteId::Music]);
        assert_eq!(frame.active_tab(), None);
        frame.navigate(RouteId::Music, RouteParam::None);
        assert_eq!(frame.active_tab(), Some(RouteId::Albums));
        assert_eq!(
            frame.back_entries(),
            &[RouteId::Home, RouteId::Music, RouteId::Settings]
        );
    }

    #[test]
    fn videos_tabs_default_to_folder_view_and_navigate_children_inside_a_parent() {
        let mut frame = ContentFrame::new(RouteId::Videos);
        assert_eq!(frame.active_tab(), Some(RouteId::FolderView));
        assert!(frame.select_tab(RouteId::AllVideos));
        assert_eq!(frame.active_tab(), Some(RouteId::AllVideos));
        // Navigating a child inside the Videos frame pushes a nested back entry; a frame that is
        // not the host or a duplicate child is rejected.
        let param = RouteParam::NavigationMetadata {
            root_vm: crate::routes::VmKind::Videos,
            label: Some("Films".into()),
        };
        assert!(!frame.navigate_child(RouteId::Music, RouteId::FolderListView, param.clone()));
        assert!(!frame.navigate_child(RouteId::Videos, RouteId::AllVideos, RouteParam::None));
        assert!(frame.navigate_child(RouteId::Videos, RouteId::FolderListView, param));
        assert_eq!(frame.active_tab(), Some(RouteId::FolderListView));
        assert!(frame.nested_can_go_back());
        assert!(frame.nested_go_back());
        assert_eq!(frame.active_tab(), Some(RouteId::AllVideos));
        assert!(frame.nested_go_back());
        assert_eq!(frame.active_tab(), Some(RouteId::FolderView));
        assert!(!frame.nested_go_back());
    }

    #[test]
    fn nested_back_uses_the_nested_stack_before_the_root_stack() {
        let mut frame = ContentFrame::new(RouteId::Home);
        frame.navigate(RouteId::Videos, RouteParam::None);
        assert_eq!(frame.active_tab(), Some(RouteId::FolderView));
        assert!(frame.select_tab(RouteId::AllVideos));
        // Tab switches push onto the nested stack: AllVideos -> FolderView.
        assert!(frame.nested_can_go_back());
        assert_eq!(frame.nested_back_entries(), &[RouteId::FolderView]);
        assert_eq!(frame.back_entries(), &[RouteId::Home]);
        assert!(frame.nested_go_back());
        assert_eq!(frame.active_tab(), Some(RouteId::FolderView));
        assert!(!frame.nested_can_go_back());
        assert!(frame.can_go_back());
    }

    #[test]
    fn root_snapshot_and_restore_preserve_history() {
        let mut frame = ContentFrame::new(RouteId::Home);
        frame.navigate(RouteId::Playlists, RouteParam::None);
        frame.navigate(
            RouteId::PlaylistDetails,
            RouteParam::Entity {
                label: "Favourites".into(),
            },
        );
        let snapshot = frame.snapshot();
        frame.navigate(RouteId::Settings, RouteParam::None);
        assert_eq!(frame.current(), RouteId::Settings);
        frame.restore(snapshot);
        assert_eq!(frame.current(), RouteId::PlaylistDetails);
        assert_eq!(frame.back_entries(), &[RouteId::Home, RouteId::Playlists]);
        // Snapshot/restore keeps the parameterized current page title.
        assert_eq!(frame.title(), "Favourites");
    }

    #[test]
    fn go_back_restores_each_entries_parameter_and_title() {
        let mut frame = ContentFrame::new(RouteId::Home);
        frame.navigate(RouteId::Playlists, RouteParam::None);
        frame.navigate(
            RouteId::PlaylistDetails,
            RouteParam::Entity {
                label: "Favourites".into(),
            },
        );
        frame.navigate(RouteId::Settings, RouteParam::None);
        assert!(frame.go_back());
        assert_eq!(frame.current(), RouteId::PlaylistDetails);
        assert_eq!(
            frame.current_param(),
            &RouteParam::Entity {
                label: "Favourites".into()
            }
        );
        assert_eq!(frame.title(), "Favourites");
        assert!(frame.go_back());
        assert_eq!(frame.current(), RouteId::Playlists);
        assert_eq!(frame.current_param(), &RouteParam::None);
    }

    #[test]
    fn same_route_with_a_new_parameter_pushes_a_back_entry() {
        let mut frame = ContentFrame::new(RouteId::Home);
        frame.navigate(RouteId::SearchResult, RouteParam::Search { query: "a".into() });
        assert!(frame.navigate(RouteId::SearchResult, RouteParam::Search { query: "b".into() }));
        assert_eq!(frame.current_param(), &RouteParam::Search { query: "b".into() });
        assert_eq!(frame.back_entries().len(), 2);
        assert!(!frame.navigate(RouteId::SearchResult, RouteParam::Search { query: "b".into() }));
        assert!(frame.go_back());
        assert_eq!(frame.current_param(), &RouteParam::Search { query: "a".into() });
    }
}
