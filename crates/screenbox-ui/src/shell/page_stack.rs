//! The root content-frame back stack: a deterministic route stack with duplicate-route
//! suppression and snapshot/restore for nested frames, independent of any page implementation.
//!
//! Upstream `Frame` (`MainPage.xaml:233-236`) keeps `BackStack`, `CurrentSourcePageType`,
//! `CanGoBack`, `GetNavigationState()` / `SetNavigationState()`; `MainPage.xaml.cs:204-219`
//! suppresses navigating when the target page type equals the current one; `MusicPage.xaml.cs:46-75`
//! and `VideosPage.xaml.cs` snapshot a nested frame's state on leave and restore it on return. The
//! generic stack here is the pure state for both roles.
//!
//! The stack is capped at 64 back entries so a long session cannot grow without bound; a linear
//! back button never needs more. Entries are opaque route identifiers supplied by the app
//! (`screenbox-app::routes`).

/// Maximum number of back entries kept.
pub const MAX_BACK_ENTRIES: usize = 64;

/// One frame's navigation history: the current entry and the entries a back request returns to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageStack<R> {
    current: R,
    back: Vec<R>,
}

impl<R: Clone> PageStack<R> {
    /// Creates the stack rooted at `initial` with no back history.
    #[must_use]
    pub fn new(initial: R) -> Self {
        Self {
            current: initial,
            back: Vec::new(),
        }
    }

    /// The current entry (`Frame.CurrentSourcePageType`).
    #[must_use]
    pub const fn current(&self) -> &R {
        &self.current
    }

    /// The back entries, oldest first (`Frame.BackStack`).
    #[must_use]
    pub fn back_entries(&self) -> &[R] {
        &self.back
    }

    /// `Frame.CanGoBack`.
    #[must_use]
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    /// Navigates to `route`; returns `false` (and does nothing) when the route equals the current
    /// one, matching upstream's duplicate-route suppression (`MainPage.xaml.cs:204-219`
    /// `Type.Equals(preNavPageType, pageType)`).
    pub fn navigate(&mut self, route: R) -> bool
    where
        R: PartialEq,
    {
        if self.current == route {
            return false;
        }
        let previous = std::mem::replace(&mut self.current, route);
        self.back.push(previous);
        if self.back.len() > MAX_BACK_ENTRIES {
            self.back.remove(0);
        }
        true
    }

    /// Navigates to `route` even when it equals the current entry (a new navigation parameter for
    /// the same page type pushes a fresh back entry, upstream `ContentFrame.Navigate`).
    pub fn navigate_new_entry(&mut self, route: R) -> bool {
        let previous = std::mem::replace(&mut self.current, route);
        self.back.push(previous);
        if self.back.len() > MAX_BACK_ENTRIES {
            self.back.remove(0);
        }
        true
    }

    /// `Frame.GoBack`: pops one entry; returns the entry that was left, or `None` when nothing to pop.
    pub fn go_back(&mut self) -> Option<R> {
        let previous = self.back.pop()?;
        let old = std::mem::replace(&mut self.current, previous);
        Some(old)
    }

    /// A snapshot that restores the exact current entry and history (frame navigation state).
    #[must_use]
    pub fn snapshot(&self) -> StackSnapshot<R> {
        StackSnapshot {
            current: self.current.clone(),
            back: self.back.clone(),
        }
    }

    /// Restores from a snapshot obtained with [`Self::snapshot`].
    pub fn restore(&mut self, snapshot: StackSnapshot<R>) {
        self.current = snapshot.current;
        self.back = snapshot.back;
    }
}

/// The serialisable state of a [`PageStack`] (`Frame.GetNavigationState()`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackSnapshot<R> {
    current: R,
    back: Vec<R>,
}

impl<R> StackSnapshot<R> {
    /// The current entry stored in the snapshot.
    #[must_use]
    pub const fn current(&self) -> &R {
        &self.current
    }

    /// The back entries stored in the snapshot, oldest first.
    #[must_use]
    pub fn back(&self) -> &[R] {
        &self.back
    }
}

/// A per-route stack store keyed by route type, like `CommonViewModel.NavigationStates[pageType]`
/// for nested frames (tabs restore their inner frame when the user returns to a parent page).
#[derive(Clone, Debug)]
pub struct NestedStateStore<R, S> {
    states: Vec<(R, S)>,
}

impl<R, S> Default for NestedStateStore<R, S> {
    fn default() -> Self {
        Self { states: Vec::new() }
    }
}

impl<R: PartialEq, S: Clone> NestedStateStore<R, S> {
    /// Stores (or replaces) the snapshot for `key`.
    pub fn save(&mut self, key: R, snapshot: S) {
        if let Some((_, existing)) = self.states.iter_mut().find(|(k, _)| *k == key) {
            *existing = snapshot;
        } else {
            self.states.push((key, snapshot));
        }
    }

    /// Takes the stored snapshot for `key` out of the store (`GetNavigationState` consumes it in
    /// upstream `OnNavigatedFrom`; the next leave stores it again).
    pub fn take(&mut self, key: &R) -> Option<S> {
        let index = self.states.iter().position(|(k, _)| k == key)?;
        Some(self.states.remove(index).1)
    }

    /// Whether a snapshot exists for `key`.
    #[must_use]
    pub fn contains(&self, key: &R) -> bool {
        self.states.iter().any(|(k, _)| k == key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum R {
        Home,
        Music,
        AlbumDetails,
        Videos,
    }

    #[test]
    fn navigate_pushes_and_duplicate_route_is_suppressed() {
        let mut stack = PageStack::new(R::Home);
        assert!(!stack.can_go_back());
        assert!(!stack.navigate(R::Home));
        assert!(!stack.can_go_back());
        assert!(stack.navigate(R::Music));
        assert_eq!(*stack.current(), R::Music);
        assert_eq!(stack.back_entries(), &[R::Home]);
        // Navigating to the current page again does not add a second entry.
        assert!(!stack.navigate(R::Music));
        assert_eq!(stack.back_entries(), &[R::Home]);
        assert!(stack.navigate(R::AlbumDetails));
        assert_eq!(stack.back_entries(), &[R::Home, R::Music]);
        // Navigating back to a page already in the stack still pushes (a fresh entry).
        assert!(stack.navigate(R::Home));
        assert_eq!(stack.back_entries(), &[R::Home, R::Music, R::AlbumDetails]);
    }

    #[test]
    fn go_back_pops_to_the_previous_route() {
        let mut stack = PageStack::new(R::Home);
        assert_eq!(stack.go_back(), None);
        stack.navigate(R::Music);
        stack.navigate(R::Videos);
        assert!(stack.can_go_back());
        // `go_back` returns the entry it left and moves to the previous one.
        assert_eq!(stack.go_back(), Some(R::Videos));
        assert_eq!(*stack.current(), R::Music);
        assert_eq!(stack.go_back(), Some(R::Music));
        assert_eq!(*stack.current(), R::Home);
        // Home was the root, not a back entry: the stack is at Home and cannot go back further.
        assert!(!stack.can_go_back());
        assert_eq!(stack.go_back(), None);
        assert_eq!(*stack.current(), R::Home);
    }

    #[test]
    fn snapshot_and_restore_preserve_history() {
        let mut stack = PageStack::new(R::Home);
        stack.navigate(R::Music);
        stack.navigate(R::AlbumDetails);
        let snapshot = stack.snapshot();
        assert_eq!(*snapshot.current(), R::AlbumDetails);
        assert_eq!(snapshot.back(), &[R::Home, R::Music]);
        stack.navigate(R::Videos);
        assert_eq!(*stack.current(), R::Videos);
        stack.restore(snapshot);
        assert_eq!(*stack.current(), R::AlbumDetails);
        assert_eq!(stack.back_entries(), &[R::Home, R::Music]);
    }

    #[test]
    fn nested_state_store_round_trips_per_route() {
        let mut store: NestedStateStore<R, StackSnapshot<&'static str>> = NestedStateStore::default();
        let mut music: PageStack<&'static str> = PageStack::new("Songs");
        music.navigate("Albums");
        store.save(R::Music, music.snapshot());
        assert!(store.contains(&R::Music));
        assert!(!store.contains(&R::Videos));
        let mut restored: PageStack<&'static str> = PageStack::new("Songs");
        if let Some(snapshot) = store.take(&R::Music) {
            restored.restore(snapshot);
        }
        assert_eq!(*restored.current(), "Albums");
        assert_eq!(restored.back_entries(), &["Songs"]);
        assert!(!store.contains(&R::Music));
        assert_eq!(store.take(&R::Music), None);
    }

    #[test]
    fn back_history_is_capped() {
        let mut stack = PageStack::new(0_u32);
        for route in 1..=(MAX_BACK_ENTRIES as u32 + 10) {
            assert!(stack.navigate(route));
        }
        assert_eq!(stack.back_entries().len(), MAX_BACK_ENTRIES);
        assert_eq!(*stack.back_entries().first().unwrap(), 10);
        assert_eq!(*stack.back_entries().last().unwrap(), MAX_BACK_ENTRIES as u32 + 9);
    }
}
