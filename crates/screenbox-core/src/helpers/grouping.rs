//! Grouping data structures (`ListGrouping`, `ObservableGroup`) and the in-place group sync
//! (`CollectionExtensions.SyncObservableGroups`).
//!
//! Every library page groups its items and shows a sticky header per group. The groups are themselves an
//! observable list, because a refresh replaces the *set* of groups while leaving most of them untouched, and a
//! virtualised list that re-rendered everything on each refresh would be unusable.
//!
//! # Two shapes
//!
//! - [`ListGrouping`] is a plain snapshot: a key plus a `Vec`. The page view models build a `Vec` of these from a
//!   `GroupBy` and hand it to [`sync_observable_groups`], including the empty groups that fill the alphabet index.
//! - [`ObservableGroup`] is the live shape bound to the UI: a key plus a [`BulkObservableCollection`]. Its item
//!   list raises its own events, so refreshing three of a hundred groups costs three item-level syncs rather than
//!   one group-level reset.
//!
//! # Why `ObservableGroup` compares by identity
//!
//! Upstream's group types are classes, so `EqualityComparer<T>.Default` inside `SyncItems` compares by
//! **reference**: a group that survives a refresh must compare equal to itself and unequal to a same-key group
//! created fresh. Rust has no object identity for a plain struct, so the item collection lives behind an
//! `Rc<RefCell<…>>`: [`Clone`] aliases it and [`PartialEq`] is `Rc::ptr_eq`. That reproduces upstream's semantics
//! and is what makes the group list emit the minimal set of events.
//!
//! Because the item collection is shared, mutating a cloned group mutates the one in the list. That is deliberate:
//! [`sync_observable_groups`] hands the surviving groups back to their item sync this way. A group is therefore
//! single-threaded, like every other observable collection in this crate.
//!
//! # Deviations
//!
//! - Upstream keys its dictionaries with `ToDictionary`, which throws on a duplicate key. The port keeps the first
//!   group for a key and lets [`sync_items_by`] drop the extra one; a duplicate
//!   key is a caller bug either way, and panicking in a UI refresh path is worse than collapsing.
//! - Upstream's generic overload takes `Func<TKey, IEnumerable<TValue>, TGroup>` so a page can supply
//!   `ObservableMediaGroup` and friends. The port has one group type parameterised by its item type, so the factory
//!   argument has no job: P5-B3 aliases `ObservableGroup<String, MediaViewModel>` and the like.

use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;

use crate::collections::{BulkObservableCollection, ObservableList, sync_items_by};
use crate::helpers::StringKey;

/// A key plus a snapshot of its items (`IGrouping<TKey, TValue>` from `GroupBy`; `ListGrouping` upstream).
///
/// Built by the page view models, consumed by [`sync_observable_groups`]. The empty groups that fill the alphabet
/// index are these too — an empty `ListGrouping` is a valid "no items in this bucket" entry.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct ListGrouping<K, V> {
    key: K,
    items: Vec<V>,
}

impl<K, V> ListGrouping<K, V> {
    /// Creates an empty group (`new ListGrouping<TKey, TValue>(key)`).
    #[must_use]
    pub fn new(key: K) -> Self {
        Self {
            key,
            items: Vec::new(),
        }
    }

    /// Creates a group from its items (`new ListGrouping<TKey, TValue>(key, list)`).
    #[must_use]
    pub fn with_items(key: K, items: impl IntoIterator<Item = V>) -> Self {
        Self {
            key,
            items: items.into_iter().collect(),
        }
    }

    /// The group key.
    #[must_use]
    pub fn key(&self) -> &K {
        &self.key
    }

    /// The group's items.
    #[must_use]
    pub fn items(&self) -> &[V] {
        &self.items
    }

    /// The number of items.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// True when the group has no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Iterates the items.
    pub fn iter(&self) -> std::slice::Iter<'_, V> {
        self.items.iter()
    }

    /// Splits the group into its key and items.
    #[must_use]
    pub fn into_parts(self) -> (K, Vec<V>) {
        (self.key, self.items)
    }
}

impl<K, V> IntoIterator for ListGrouping<K, V> {
    type Item = V;
    type IntoIter = std::vec::IntoIter<V>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}

impl<'a, K, V> IntoIterator for &'a ListGrouping<K, V> {
    type Item = &'a V;
    type IntoIter = std::slice::Iter<'a, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

/// A key plus a live item collection (`ObservableGroup<TKey, TValue>` from the MVVM toolkit; `ObservableMediaGroup`
/// and friends upstream).
///
/// Cloning aliases the same item collection; equality is that alias relationship. See the [module docs](self).
#[derive(Debug)]
pub struct ObservableGroup<K, V> {
    key: K,
    items: Rc<RefCell<BulkObservableCollection<V>>>,
}

impl<K, V> Clone for ObservableGroup<K, V>
where
    K: Clone,
{
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            items: Rc::clone(&self.items),
        }
    }
}

impl<K, V> PartialEq for ObservableGroup<K, V> {
    /// Identity, not contents: two groups are equal only when they share one item collection.
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.items, &other.items)
    }
}

impl<K, V> Eq for ObservableGroup<K, V> {}

impl<K, V> ObservableGroup<K, V> {
    /// Creates an empty group (`new ObservableGroup<TKey, TValue>(key)`).
    #[must_use]
    pub fn new(key: K) -> Self {
        Self {
            key,
            items: Rc::new(RefCell::new(BulkObservableCollection::new())),
        }
    }

    /// Creates a group holding `items` (`new ObservableGroup<TKey, TValue>(key, items)`).
    #[must_use]
    pub fn with_items(key: K, items: impl IntoIterator<Item = V>) -> Self {
        Self {
            key,
            items: Rc::new(RefCell::new(BulkObservableCollection::with_items(items))),
        }
    }

    /// The group key.
    #[must_use]
    pub fn key(&self) -> &K {
        &self.key
    }

    /// Borrows the item collection for reading.
    #[must_use]
    pub fn items(&self) -> Ref<'_, BulkObservableCollection<V>> {
        self.items.borrow()
    }

    /// Borrows the item collection for mutation.
    ///
    /// Panics if the collection is already borrowed — the same borrow rule as any `RefCell`, and the same
    /// constraint upstream has on a UI thread that must not re-enter a collection notification.
    #[must_use]
    pub fn items_mut(&self) -> RefMut<'_, BulkObservableCollection<V>> {
        self.items.borrow_mut()
    }

    /// The number of items.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.borrow().len()
    }

    /// True when the group has no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<K, V> ObservableGroup<K, V>
where
    V: Clone + PartialEq,
{
    /// Synchronises the group's items in place (`ObservableGroup.SyncItems`), emitting the minimal events.
    pub fn sync_items(&self, reference: &[V]) {
        self.items.borrow_mut().sync_items(reference);
    }
}

impl<V> StringKey for ObservableGroup<String, V> {
    fn key(&self) -> &str {
        &self.key
    }
}

impl<K, V> From<ListGrouping<K, V>> for ObservableGroup<K, V> {
    fn from(group: ListGrouping<K, V>) -> Self {
        let (key, items) = group.into_parts();
        Self::with_items(key, items)
    }
}

/// Synchronises a group list and its groups' items in place (`CollectionExtensions.SyncObservableGroups`).
///
/// The work splits in two, exactly as upstream:
///
/// 1. **The group list.** Every group in `target` whose key also appears in `reference` is reused; every other key
///    gets a fresh [`ObservableGroup`]. The resulting sequence is then synced into `target` with
///    [`sync_items_by`], so groups are removed, inserted or kept individually rather than the whole list being
///    reset.
/// 2. **The surviving groups' items.** Each reused group's item collection is synced to the reference items with
///    its own minimal event stream.
///
/// The caller passes `reference` in the order the UI should show, including any empty groups (the alphabet index
/// fills its gaps this way). Duplicate keys in `target` collapse to the first one; see the [module docs](self).
pub fn sync_observable_groups<K, V>(
    target: &mut impl ObservableList<ObservableGroup<K, V>>,
    reference: &[ListGrouping<K, V>],
) where
    K: Clone + PartialEq,
    V: Clone + PartialEq,
{
    // Existing groups by key, first occurrence wins.
    let mut existing: Vec<(K, ObservableGroup<K, V>)> = Vec::with_capacity(target.len());
    for group in target.as_slice() {
        if !existing.iter().any(|(key, _)| *key == *group.key()) {
            existing.push((group.key().clone(), group.clone()));
        }
    }

    let mut unified: Vec<ObservableGroup<K, V>> = Vec::with_capacity(reference.len());
    // Reused groups paired with the items they must end up holding, applied after the list sync.
    let mut to_sync: Vec<(ObservableGroup<K, V>, Vec<V>)> = Vec::new();

    for group in reference {
        match existing.iter().find(|(key, _)| *key == *group.key()) {
            Some((_, existing_group)) => {
                to_sync.push((existing_group.clone(), group.items().to_vec()));
                unified.push(existing_group.clone());
            }
            None => unified.push(ObservableGroup::with_items(
                group.key().clone(),
                group.items().to_vec(),
            )),
        }
    }

    // Group identity, not contents: a reused group must stay in place even though its items are about to change.
    sync_items_by(target, &unified, |left, right| left == right);

    for (group, items) in to_sync {
        group.sync_items(&items);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::{CollectionChange, ObservableCollection};

    fn group(key: &str, items: &[&str]) -> ListGrouping<String, String> {
        ListGrouping::with_items(key.to_string(), items.iter().map(|item| (*item).to_string()))
    }

    fn target_from(groups: &[(&str, &[&str])]) -> BulkObservableCollection<ObservableGroup<String, String>> {
        BulkObservableCollection::with_items(groups.iter().map(|(key, items)| {
            ObservableGroup::with_items(key.to_string(), items.iter().map(|item| (*item).to_string()))
        }))
    }

    fn keys(target: &BulkObservableCollection<ObservableGroup<String, String>>) -> Vec<String> {
        target
            .as_slice()
            .iter()
            .map(|group| group.key().clone())
            .collect()
    }

    fn items(group: &ObservableGroup<String, String>) -> Vec<String> {
        group.items().as_slice().to_vec()
    }

    type GroupChangeLog = Rc<RefCell<Vec<CollectionChange<ObservableGroup<String, String>>>>>;

    fn watch(target: &mut BulkObservableCollection<ObservableGroup<String, String>>) -> GroupChangeLog {
        let log: GroupChangeLog = Rc::new(RefCell::new(Vec::new()));
        let handle = Rc::clone(&log);
        target.on_collection_changed(move |change| handle.borrow_mut().push(change.clone()));
        log
    }

    #[test]
    fn removing_a_group_and_an_item_emits_one_event_each() {
        // The ported `SyncObservableGroups_WhenGroupAndItemRemoved_ShouldEmitMinimalEvents` case.
        let mut target = target_from(&[("A", &["A1", "A2", "A3"]), ("B", &["B1"]), ("C", &["C1", "C2"])]);
        let group_a = target.as_slice()[0].clone();
        let group_b = target.as_slice()[1].clone();
        let group_events = watch(&mut target);
        let item_events: Rc<RefCell<Vec<CollectionChange<String>>>> = Rc::new(RefCell::new(Vec::new()));
        let handle = Rc::clone(&item_events);
        group_a
            .items_mut()
            .on_collection_changed(move |change| handle.borrow_mut().push(change.clone()));

        sync_observable_groups(
            &mut target,
            &[group("A", &["A1", "A3"]), group("C", &["C1", "C2"])],
        );

        assert_eq!(keys(&target), ["A", "C"]);

        // The group list: exactly one removal, of B, at index 1.
        assert_eq!(group_events.borrow().len(), 1);
        match &group_events.borrow()[0] {
            CollectionChange::Remove {
                index,
                items: removed,
            } => {
                assert_eq!(*index, 1);
                assert_eq!(removed.len(), 1);
                assert_eq!(removed[0].key(), "B");
                assert_eq!(removed[0], group_b);
            }
            other => panic!("expected a removal, got {other:?}"),
        }

        // Group A: exactly one removal, of A2, at index 1.
        assert_eq!(items(&group_a), ["A1", "A3"]);
        assert_eq!(item_events.borrow().len(), 1);
        match &item_events.borrow()[0] {
            CollectionChange::Remove {
                index,
                items: removed,
            } => {
                assert_eq!(*index, 1);
                assert_eq!(removed, &["A2".to_string()]);
            }
            other => panic!("expected a removal, got {other:?}"),
        }
    }

    #[test]
    fn a_surviving_group_keeps_its_identity_and_item_collection() {
        let mut target = target_from(&[("A", &["A1"]), ("B", &["B1"])]);
        let original_a = target.as_slice()[0].clone();

        sync_observable_groups(&mut target, &[group("A", &["A1"]), group("B", &["B1"])]);

        assert_eq!(target.as_slice()[0], original_a);
        assert!(Rc::ptr_eq(&original_a.items, &target.as_slice()[0].items));
    }

    #[test]
    fn groups_are_reordered_without_replacing_them() {
        let mut target = target_from(&[("A", &["A1"]), ("B", &["B1"])]);
        let original_a = target.as_slice()[0].clone();

        sync_observable_groups(&mut target, &[group("B", &["B1"]), group("A", &["A1"])]);

        assert_eq!(keys(&target), ["B", "A"]);
        assert_eq!(target.as_slice()[1], original_a);
    }

    #[test]
    fn a_new_group_is_created_with_its_items() {
        let mut target = target_from(&[("A", &["A1"])]);

        sync_observable_groups(&mut target, &[group("A", &["A1"]), group("B", &["B1", "B2"])]);

        assert_eq!(keys(&target), ["A", "B"]);
        assert_eq!(items(&target.as_slice()[1]), ["B1", "B2"]);
    }

    #[test]
    fn an_empty_reference_removes_every_group() {
        let mut target = target_from(&[("A", &["A1"])]);

        sync_observable_groups(&mut target, &[]);

        assert!(target.is_empty());
    }

    #[test]
    fn an_empty_group_is_a_real_group_not_a_gap() {
        let mut target = target_from(&[("A", &["A1"])]);

        sync_observable_groups(
            &mut target,
            &[group("A", &["A1"]), group("B", &[]), group("C", &[])],
        );

        assert_eq!(keys(&target), ["A", "B", "C"]);
        assert!(target.as_slice()[1].is_empty());
    }

    #[test]
    fn duplicate_target_keys_collapse_to_the_first_group() {
        let mut target = target_from(&[("A", &["A1"]), ("A", &["A2"])]);

        sync_observable_groups(&mut target, &[group("A", &["A1", "A2"])]);

        assert_eq!(keys(&target), ["A"]);
        assert_eq!(items(&target.as_slice()[0]), ["A1", "A2"]);
    }

    #[test]
    fn a_list_grouping_converts_into_an_observable_group() {
        let converted: ObservableGroup<String, String> = group("A", &["A1"]).into();

        assert_eq!(converted.key(), "A");
        assert_eq!(items(&converted), ["A1"]);
    }

    #[test]
    fn groups_expose_the_string_key_trait() {
        fn key_of(group: &impl StringKey) -> &str {
            group.key()
        }

        let observable = ObservableGroup::with_items("Bucket".to_string(), ["x"]);
        assert_eq!(key_of(&observable), "Bucket");
    }

    #[test]
    fn a_list_grouping_supports_iteration_and_length() {
        let grouping = group("A", &["A1", "A2"]);

        assert_eq!(grouping.len(), 2);
        assert!(!grouping.is_empty());
        assert_eq!(grouping.iter().count(), 2);
        assert_eq!(grouping.into_iter().collect::<Vec<_>>(), ["A1", "A2"]);
    }

    #[test]
    fn an_empty_list_grouping_is_empty() {
        let grouping = ListGrouping::<String, String>::new("A".to_string());

        assert!(grouping.is_empty());
        assert!(grouping.items().is_empty());
    }

    #[test]
    fn plain_observable_collections_can_hold_groups() {
        // The page view models keep their group list in an `ObservableCollection` upstream (`GroupedAlbums`), so
        // the sync must work against that shape too.
        let mut target = ObservableCollection::with_items([ObservableGroup::<String, String>::with_items(
            "A".to_string(),
            ["A1".to_string()],
        )]);

        sync_observable_groups(&mut target, &[group("A", &["A1"]), group("B", &["B1"])]);

        assert_eq!(target.len(), 2);
        assert_eq!(target.as_slice()[1].key(), "B");
    }
}
// ---------------------------------------------------------------------------
// Concrete group wrappers (ObservableAlbumGroup, ObservableMediaGroup, ...)
// ---------------------------------------------------------------------------
//
// Upstream's group classes are `BulkObservableCollection<T>` subclasses with a `Key` property and a `ToString()`
// returning the key. The port's [`ObservableGroup`] already holds the live item collection behind an `Rc`, so the
// wrappers below are newtypes over it: cloning or syncing them preserves group identity, and the items stay the
// same live collection a UI binds to. They live here rather than in `view_models` because the pages import them
// from `Helpers` upstream, and the grouping helpers are already in this module.

use std::sync::Arc;

use crate::view_models::{AlbumViewModel, ArtistViewModel, MediaViewModel};

/// An album group (`ObservableAlbumGroup`).
pub type ObservableAlbumGroup = KeyedGroup<Arc<AlbumViewModel>>;

/// A song/media group (`ObservableMediaGroup`).
pub type ObservableMediaGroup = KeyedGroup<Arc<MediaViewModel>>;

/// An artist group (`ObservableArtistGroup`).
pub type ObservableArtistGroup = KeyedGroup<Arc<ArtistViewModel>>;

/// A group keyed by a string with a live item collection: the shared shape of the three observable group classes.
#[derive(Clone, Debug)]
pub struct KeyedGroup<T> {
    inner: ObservableGroup<String, T>,
}

impl<T> PartialEq for KeyedGroup<T> {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl<T> Eq for KeyedGroup<T> {}

impl<T> KeyedGroup<T> {
    /// Creates an empty group (`new ObservableAlbumGroup(key)`).
    #[must_use]
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            inner: ObservableGroup::new(key.into()),
        }
    }

    /// Creates a group from its key and items (`new ObservableAlbumGroup(key, list)`).
    #[must_use]
    pub fn with_items(key: impl Into<String>, items: impl IntoIterator<Item = T>) -> Self {
        Self {
            inner: ObservableGroup::with_items(key.into(), items),
        }
    }

    /// Builds a group from a [`ListGrouping`] (`new ObservableAlbumGroup(group)`).
    #[must_use]
    pub fn from_grouping(grouping: ListGrouping<String, T>) -> Self {
        Self {
            inner: ObservableGroup::from(grouping),
        }
    }

    /// The group key (`Key`).
    #[must_use]
    pub fn key(&self) -> &str {
        self.inner.key()
    }

    /// The live item collection (`Items` upstream; the wrapper *is* the collection there).
    #[must_use]
    pub fn items(&self) -> std::cell::Ref<'_, crate::collections::BulkObservableCollection<T>> {
        self.inner.items()
    }

    /// Borrows the item collection mutably.
    #[must_use]
    pub fn items_mut(&self) -> std::cell::RefMut<'_, crate::collections::BulkObservableCollection<T>> {
        self.inner.items_mut()
    }

    /// The number of items the group holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Whether the group is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// A copy of the group's items.
    #[must_use]
    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.inner.items().as_slice().to_vec()
    }
}

impl<T> KeyedGroup<T>
where
    T: Clone + PartialEq,
{
    /// Synchronises the group's items in place (`SyncItems`), emitting the minimal events.
    pub fn sync_items(&self, reference: &[T]) {
        self.inner.sync_items(reference);
    }
}

impl<T: Clone> KeyedGroup<T> {
    /// Synchronises the group's items in place comparing with `eq` (`SyncItems(..., comparer)`).
    pub fn sync_items_by(&self, reference: &[T], eq: &impl Fn(&T, &T) -> bool) {
        crate::collections::sync_items_by(&mut *self.inner.items_mut(), reference, eq);
    }
}

impl<T> From<ListGrouping<String, T>> for KeyedGroup<T> {
    fn from(grouping: ListGrouping<String, T>) -> Self {
        Self::from_grouping(grouping)
    }
}

impl<T: Clone> IntoIterator for &KeyedGroup<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.to_vec().into_iter()
    }
}

impl<T> std::fmt::Display for KeyedGroup<T> {
    /// `ToString()` returns the key.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.key())
    }
}

impl<T> StringKey for KeyedGroup<T> {
    fn key(&self) -> &str {
        self.key()
    }
}

/// A group of an album's songs keyed by the album (`AlbumMediaGroup`).
#[derive(Clone, Debug)]
pub struct AlbumMediaGroup {
    key: Arc<AlbumViewModel>,
    items: Vec<Arc<MediaViewModel>>,
}

impl AlbumMediaGroup {
    /// Creates an empty group.
    #[must_use]
    pub fn new(key: Arc<AlbumViewModel>) -> Self {
        Self {
            key,
            items: Vec::new(),
        }
    }

    /// Creates a group from `key` and `items`.
    #[must_use]
    pub fn with_items(
        key: Arc<AlbumViewModel>,
        items: impl IntoIterator<Item = Arc<MediaViewModel>>,
    ) -> Self {
        Self {
            key,
            items: items.into_iter().collect(),
        }
    }

    /// The album (`Key`).
    #[must_use]
    pub fn key(&self) -> &Arc<AlbumViewModel> {
        &self.key
    }

    /// The songs.
    #[must_use]
    pub fn items(&self) -> &[Arc<MediaViewModel>] {
        &self.items
    }

    /// The number of songs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the group has no songs.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl std::fmt::Display for AlbumMediaGroup {
    /// `"{Year} - {Name}"` (`ToString`).
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let year = self.key.year().unwrap_or(0);
        write!(formatter, "{year} - {}", self.key.name())
    }
}
/// Synchronises a [`KeyedGroup`] list and its items in place, comparing items with `eq`
/// (`SyncObservableGroups` for the concrete group wrappers).
///
/// The pages' groups hold `Arc` entity handles, and entity equality must be *identity*, not value: two handles for
/// the same path are different library entries. This is the same two-step algorithm as
/// [`sync_observable_groups`], with the item comparison supplied by the caller.
pub fn sync_keyed_groups<T>(
    target: &mut crate::collections::BulkObservableCollection<KeyedGroup<T>>,
    reference: &[ListGrouping<String, T>],
    eq: impl Fn(&T, &T) -> bool,
) where
    T: Clone,
{
    let mut existing: Vec<(String, KeyedGroup<T>)> = Vec::with_capacity(target.len());
    for group in target.as_slice() {
        let key = group.key().to_string();
        if !existing.iter().any(|(candidate, _)| *candidate == key) {
            existing.push((key, group.clone()));
        }
    }

    let mut unified: Vec<KeyedGroup<T>> = Vec::with_capacity(reference.len());
    let mut to_sync: Vec<(KeyedGroup<T>, Vec<T>)> = Vec::new();
    for group in reference {
        match existing.iter().find(|(key, _)| *key == *group.key()) {
            Some((_, existing_group)) => {
                to_sync.push((existing_group.clone(), group.items().to_vec()));
                unified.push(existing_group.clone());
            }
            None => unified.push(KeyedGroup::with_items(
                group.key().clone(),
                group.items().to_vec(),
            )),
        }
    }

    crate::collections::sync_items_by(target, &unified, |left, right| left == right);

    for (group, items) in to_sync {
        group.sync_items_by(&items, &eq);
    }
}
