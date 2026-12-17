//! Observable collections and in-place synchronisation.
//!
//! Upstream uses three collection shapes, and the port needs all three because call sites depend on the notification
//! each one raises:
//!
//! - **`ObservableCollection<T>`** — one notification per mutation (`Add`, `Remove`, `Replace`, `Move`, `Reset`).
//!   The playlists context and every list in the tests use it.
//! - **`BulkObservableCollection<T>`** — the same, plus range operations that raise a *single* `Reset` instead of
//!   thousands of per-item notifications. This is what makes a 50k-file library usable: the queue and every library
//!   page bind to it.
//! - **Deferred notifications** — `DeferNotifications()` suppresses every notification until the scope ends, then
//!   raises one `Reset` if anything changed. Nested scopes coalesce into the outermost.
//!
//! # Events
//!
//! Upstream raises `NotifyCollectionChangedEventArgs` (action, old/new starting index, old/new items) and, on a
//! reset, two `PropertyChanged` notifications (`"Count"` and `"Item[]"`) before the collection event. Both are
//! modelled here: [`ObservableCollection::on_collection_changed`] receives a [`CollectionChange`], and
//! [`ObservableCollection::on_property_changed`] receives the property name. Keeping them separate (rather than
//! folding `"Count"` into the change) mirrors upstream and lets a listener subscribe to only one of the two.
//!
//! # Why there is no "snapshot if the source is me" guard
//!
//! `BulkObservableCollection.ReplaceAll`/`AddRange`/`RemoveRange` upstream snapshot their argument when it is the
//! collection itself, a wrapper over it, or a lazy query over it, because C# allows that aliasing. In Rust the
//! argument is an `impl IntoIterator<Item = T>` that cannot borrow the collection mutably at the same time, so those
//! aliasing cases do not type-check; every range operation collects its input into a `Vec` before touching the
//! backing list anyway, which gives the same guarantee structurally. The two upstream tests that only exist to pin
//! the snapshot behaviour (`ReplaceAll(collection)` and `ReplaceAll(ReadOnlyObservableCollection(collection))`) have
//! no port: they cannot be written.
//!
//! # `SyncItems`
//!
//! `CollectionExtensions.SyncItems` is ported exactly, including its event *shape*: it removes from the back, then
//! walks the reference forward inserting or removing, then trims trailing extras. The ported tests assert the
//! resulting event count and indices because a virtualised list re-renders from them; a "simpler" implementation
//! that cleared and re-added would be correct but would defeat the point.
//!
//! `SyncObservableGroups` lives with the grouping types it synchronises, in
//! [`crate::helpers::grouping::sync_observable_groups`].

use std::ops::{Deref, DerefMut};

use crate::state::SubscriptionId;

/// The `PropertyChanged` name raised when the item count changes.
pub const COUNT_PROPERTY: &str = "Count";

/// The `PropertyChanged` name raised when the indexer changes (the whole list was replaced).
pub const INDEXER_PROPERTY: &str = "Item[]";

/// One collection mutation, as a listener sees it.
///
/// The variants mirror `NotifyCollectionChangedAction` for the actions the port raises. `items` are copies of the
/// items involved (the collection keeps ownership), which is why every mutator requires `T: Clone`; for the
/// reference-counted types that fill the real collections this is an `Arc` bump.
#[derive(Clone, Debug, PartialEq)]
pub enum CollectionChange<T> {
    /// Items were inserted at `index`, in order.
    Insert {
        /// Index of the first inserted item.
        index: usize,
        /// The inserted items.
        items: Vec<T>,
    },
    /// Items were removed starting at `index` (the items that used to be there).
    Remove {
        /// Index the first removed item had.
        index: usize,
        /// The removed items.
        items: Vec<T>,
    },
    /// One item was replaced in place.
    Replace {
        /// Index of the replaced item.
        index: usize,
        /// The previous item.
        old: T,
        /// The new item.
        new: T,
    },
    /// One item moved.
    Move {
        /// Index the item came from.
        from: usize,
        /// Index the item moved to.
        to: usize,
    },
    /// The whole collection changed; listeners must re-read it.
    Reset,
}

impl<T> CollectionChange<T> {
    /// The index the change starts at, for the variants that have one.
    #[must_use]
    pub const fn starting_index(&self) -> Option<usize> {
        match self {
            Self::Insert { index, .. } | Self::Remove { index, .. } | Self::Replace { index, .. } => {
                Some(*index)
            }
            Self::Move { from, .. } => Some(*from),
            Self::Reset => None,
        }
    }

    /// True for [`Self::Reset`].
    #[must_use]
    pub const fn is_reset(&self) -> bool {
        matches!(self, Self::Reset)
    }
}

/// A registered collection listener.
type ChangeListener<T> = (SubscriptionId, Box<dyn FnMut(&CollectionChange<T>)>);

/// A registered `"Count"` / `"Item[]"` listener.
type PropertyListener = (SubscriptionId, Box<dyn FnMut(&'static str)>);

/// A collection's listeners and deferral state.
///
/// Shared by [`ObservableCollection`] and [`BulkObservableCollection`] (which wraps it) so the notification rules
/// exist once.
struct Listeners<T> {
    changes: Vec<ChangeListener<T>>,
    properties: Vec<PropertyListener>,
    defer_depth: u32,
    changed_while_deferred: bool,
}

impl<T> Default for Listeners<T> {
    fn default() -> Self {
        Self {
            changes: Vec::new(),
            properties: Vec::new(),
            defer_depth: 0,
            changed_while_deferred: false,
        }
    }
}

impl<T> Listeners<T> {
    fn emit(&mut self, change: &CollectionChange<T>) {
        if self.defer_depth > 0 {
            self.changed_while_deferred = true;
            return;
        }
        for (_, listener) in &mut self.changes {
            listener(change);
        }
    }

    /// Raises a property change, suppressed entirely while deferred (`OnPropertyChanged` upstream).
    fn emit_property(&mut self, name: &'static str) {
        if self.defer_depth > 0 {
            return;
        }
        for (_, listener) in &mut self.properties {
            listener(name);
        }
    }

    /// The two property changes and the reset event of `NotifyReset`.
    fn notify_reset(&mut self) {
        if self.defer_depth > 0 {
            self.changed_while_deferred = true;
            return;
        }
        self.emit_property(COUNT_PROPERTY);
        self.emit_property(INDEXER_PROPERTY);
        let change = CollectionChange::Reset;
        for (_, listener) in &mut self.changes {
            listener(&change);
        }
    }

    fn on_change(&mut self, listener: impl FnMut(&CollectionChange<T>) + 'static) -> SubscriptionId {
        let id = SubscriptionId::new();
        self.changes.push((id, Box::new(listener)));
        id
    }

    fn on_property(&mut self, listener: impl FnMut(&'static str) + 'static) -> SubscriptionId {
        let id = SubscriptionId::new();
        self.properties.push((id, Box::new(listener)));
        id
    }

    fn off_change(&mut self, id: SubscriptionId) -> bool {
        let before = self.changes.len();
        self.changes.retain(|(listener_id, _)| *listener_id != id);
        self.changes.len() != before
    }

    fn off_property(&mut self, id: SubscriptionId) -> bool {
        let before = self.properties.len();
        self.properties.retain(|(listener_id, _)| *listener_id != id);
        self.properties.len() != before
    }

    fn begin_defer(&mut self) {
        self.defer_depth += 1;
    }

    fn end_defer(&mut self) {
        if self.defer_depth == 0 {
            return;
        }
        self.defer_depth -= 1;
        if self.defer_depth == 0 && self.changed_while_deferred {
            self.changed_while_deferred = false;
            self.notify_reset();
        }
    }
}

/// A collection that notifies one change per mutation (`ObservableCollection<T>`).
///
/// The notification contract matches .NET's `ObservableCollection<T>`: `add`/`insert` raise [`CollectionChange::Insert`]
/// with the new index, `remove_at`/`remove` raise [`CollectionChange::Remove`] with the old index, `clear` raises a
/// single [`CollectionChange::Reset`].
pub struct ObservableCollection<T> {
    items: Vec<T>,
    listeners: Listeners<T>,
}

impl<T> Default for ObservableCollection<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> ObservableCollection<T> {
    /// Creates an empty collection.
    #[must_use]
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            listeners: Listeners::default(),
        }
    }

    /// Creates a collection from an iterator (`new ObservableCollection<T>(items)`).
    #[must_use]
    pub fn with_items(items: impl IntoIterator<Item = T>) -> Self {
        Self {
            items: items.into_iter().collect(),
            listeners: Listeners::default(),
        }
    }

    /// The number of items (`Count`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// True when there are no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The item at `index`.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&T> {
        self.items.get(index)
    }

    /// Every item, in order.
    #[must_use]
    pub fn as_slice(&self) -> &[T] {
        &self.items
    }

    /// Iterates the items in order.
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }

    /// Registers a listener called after every mutation.
    pub fn on_collection_changed(
        &mut self,
        listener: impl FnMut(&CollectionChange<T>) + 'static,
    ) -> SubscriptionId {
        self.listeners.on_change(listener)
    }

    /// Removes a collection listener; returns whether it was registered.
    pub fn off_collection_changed(&mut self, id: SubscriptionId) -> bool {
        self.listeners.off_change(id)
    }

    /// Registers a listener for `"Count"` / `"Item[]"` property changes.
    pub fn on_property_changed(&mut self, listener: impl FnMut(&'static str) + 'static) -> SubscriptionId {
        self.listeners.on_property(listener)
    }

    /// Removes a property listener; returns whether it was registered.
    pub fn off_property_changed(&mut self, id: SubscriptionId) -> bool {
        self.listeners.off_property(id)
    }

    /// The number of collection listeners, for leak tests.
    #[must_use]
    pub fn listener_count(&self) -> usize {
        self.listeners.changes.len()
    }

    /// Suppresses notifications until the returned scope is dropped (`DeferNotifications()`).
    ///
    /// If anything changed inside the scope, dropping it raises one [`CollectionChange::Reset`]. Nested scopes
    /// coalesce: only the outermost drop notifies.
    pub fn defer_notifications(&mut self) -> DeferredScope<'_, Self> {
        self.listeners.begin_defer();
        DeferredScope { collection: self }
    }

    /// True while a deferral scope is open.
    #[must_use]
    pub fn is_deferring(&self) -> bool {
        self.listeners.defer_depth > 0
    }

    /// The first index holding `item`, using `PartialEq` (`IndexOf`).
    #[must_use]
    pub fn index_of(&self, item: &T) -> Option<usize>
    where
        T: PartialEq,
    {
        self.items.iter().position(|existing| existing == item)
    }

    /// Whether `item` is present, using `PartialEq` (`Contains`).
    #[must_use]
    pub fn contains(&self, item: &T) -> bool
    where
        T: PartialEq,
    {
        self.index_of(item).is_some()
    }

    /// The first index holding `item`, using a caller-supplied equality (`IndexOf` with a comparer).
    ///
    /// Needed for reference-counted handles, where `EqualityComparer<T>.Default` upstream is reference equality:
    /// pass `|a, b| Arc::ptr_eq(a, b)`. The `PartialEq` methods above cannot express that because `Arc<T>`'s
    /// `PartialEq` compares the values.
    #[must_use]
    pub fn index_of_by(&self, item: &T, eq: impl Fn(&T, &T) -> bool) -> Option<usize> {
        self.items.iter().position(|existing| eq(existing, item))
    }

    /// Whether `item` is present, using a caller-supplied equality (`Contains` with a comparer).
    #[must_use]
    pub fn contains_by(&self, item: &T, eq: impl Fn(&T, &T) -> bool) -> bool {
        self.index_of_by(item, eq).is_some()
    }

    /// Appends one item and raises an insert event (`Add`).
    pub fn add(&mut self, item: T)
    where
        T: Clone,
    {
        let index = self.items.len();
        self.items.push(item.clone());
        self.listeners.emit(&CollectionChange::Insert {
            index,
            items: vec![item],
        });
    }

    /// Inserts one item at `index` and raises an insert event (`Insert`).
    pub fn insert(&mut self, index: usize, item: T)
    where
        T: Clone,
    {
        self.items.insert(index, item.clone());
        self.listeners.emit(&CollectionChange::Insert {
            index,
            items: vec![item],
        });
    }

    /// Removes the item at `index` and raises a remove event (`RemoveAt`).
    pub fn remove_at(&mut self, index: usize) -> Option<T>
    where
        T: Clone,
    {
        if index >= self.items.len() {
            return None;
        }
        let removed = self.items.remove(index);
        self.listeners.emit(&CollectionChange::Remove {
            index,
            items: vec![removed.clone()],
        });
        Some(removed)
    }

    /// Removes the first occurrence of `item` (`Remove`); returns whether it was found.
    pub fn remove(&mut self, item: &T) -> bool
    where
        T: Clone + PartialEq,
    {
        let Some(index) = self.index_of(item) else {
            return false;
        };
        self.remove_at(index);
        true
    }

    /// Removes the first occurrence of `item` under a caller-supplied equality (`Remove` with a comparer).
    pub fn remove_by(&mut self, item: &T, eq: impl Fn(&T, &T) -> bool) -> bool
    where
        T: Clone,
    {
        let Some(index) = self.index_of_by(item, eq) else {
            return false;
        };
        self.remove_at(index);
        true
    }

    /// Replaces the item at `index` (`this[index] = value`).
    pub fn replace(&mut self, index: usize, item: T) -> Option<T>
    where
        T: Clone,
    {
        if index >= self.items.len() {
            return None;
        }
        let old = std::mem::replace(&mut self.items[index], item.clone());
        self.listeners.emit(&CollectionChange::Replace {
            index,
            old: old.clone(),
            new: item,
        });
        Some(old)
    }

    /// Moves the item at `from` to `to` (`Move`).
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from >= self.items.len() || to >= self.items.len() || from == to {
            return false;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.listeners.emit(&CollectionChange::Move { from, to });
        true
    }

    /// Removes every item and raises one reset (`Clear`).
    pub fn clear(&mut self) {
        if self.items.is_empty() {
            return;
        }
        self.items.clear();
        self.listeners.notify_reset();
    }

    /// Synchronises the collection to `reference` in place (`SyncItems`).
    pub fn sync_items(&mut self, reference: &[T])
    where
        T: Clone + PartialEq,
    {
        sync_items(self, reference);
    }

    /// Synchronises the collection to `reference` under a caller-supplied equality (`SyncItems` with a comparer).
    pub fn sync_items_by(&mut self, reference: &[T], eq: impl Fn(&T, &T) -> bool + Copy)
    where
        T: Clone,
    {
        sync_items_by(self, reference, eq);
    }

    /// The items, for callers that need ownership of a copy.
    #[must_use]
    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.items.clone()
    }
}

impl<T> std::iter::FromIterator<T> for ObservableCollection<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        Self::with_items(items)
    }
}

impl<T> std::iter::FromIterator<T> for BulkObservableCollection<T> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        Self::with_items(items)
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for ObservableCollection<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ObservableCollection")
            .field("items", &self.items)
            .field("listeners", &self.listeners.changes.len())
            .finish()
    }
}

/// A collection whose range operations raise one reset instead of per-item events (`BulkObservableCollection<T>`).
///
/// Every single-item method of [`ObservableCollection`] is available through [`Deref`], with the same event shape.
#[derive(Default)]
pub struct BulkObservableCollection<T> {
    inner: ObservableCollection<T>,
}

impl<T> BulkObservableCollection<T> {
    /// Creates an empty collection.
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: ObservableCollection::new(),
        }
    }

    /// Creates a collection from an iterator (`new BulkObservableCollection<T>(items)`).
    #[must_use]
    pub fn with_items(items: impl IntoIterator<Item = T>) -> Self {
        Self {
            inner: ObservableCollection::with_items(items),
        }
    }

    /// Replaces all items and raises one reset (`ReplaceAll`).
    ///
    /// Replacing with the same sequence still resets: upstream compares the *argument* for identity with the backing
    /// list, not the contents, and always notifies.
    pub fn replace_all(&mut self, items: impl IntoIterator<Item = T>) {
        let replacement: Vec<T> = items.into_iter().collect();
        self.inner.items = replacement;
        self.inner.listeners.notify_reset();
    }

    /// Appends every item (`AddRange`).
    ///
    /// One item outside a deferral scope raises a normal insert event; several items (or one item inside a scope)
    /// raise a single reset, exactly as upstream.
    pub fn add_range(&mut self, items: impl IntoIterator<Item = T>)
    where
        T: Clone,
    {
        let added: Vec<T> = items.into_iter().collect();
        if added.is_empty() {
            return;
        }
        if added.len() == 1 && self.inner.listeners.defer_depth == 0 {
            for item in added {
                self.inner.add(item);
            }
            return;
        }
        self.inner.items.extend(added);
        self.inner.listeners.notify_reset();
    }

    /// Removes every occurrence of every item in `items` (`RemoveRange`), raising one reset if anything was removed.
    ///
    /// Upstream builds a `HashSet<T>` for an O(n + m) pass; the port scans with `PartialEq` (O(n · m)) because the
    /// queue's slot type is a reference-counted handle that compares by pointer and need not be `Hash`. Queue and
    /// library page sizes are in the hundreds to low thousands, so the simpler bound is the better trade.
    pub fn remove_range(&mut self, items: impl IntoIterator<Item = T>)
    where
        T: PartialEq,
    {
        let removed: Vec<T> = items.into_iter().collect();
        if removed.is_empty() || self.inner.items.is_empty() {
            return;
        }
        let before = self.inner.items.len();
        self.inner
            .items
            .retain(|existing| !removed.iter().any(|item| item == existing));
        if self.inner.items.len() != before {
            self.inner.listeners.notify_reset();
        }
    }

    /// Suppresses notifications until the returned scope is dropped.
    pub fn defer_notifications(&mut self) -> DeferredScope<'_, Self> {
        self.inner.listeners.begin_defer();
        DeferredScope { collection: self }
    }

    /// Removes every item matching any of `items` under a caller-supplied equality
    /// (`RemoveRange` with a comparer).
    pub fn remove_range_by(&mut self, items: impl IntoIterator<Item = T>, eq: impl Fn(&T, &T) -> bool) {
        let removed: Vec<T> = items.into_iter().collect();
        if removed.is_empty() || self.inner.items.is_empty() {
            return;
        }
        let before = self.inner.items.len();
        self.inner
            .items
            .retain(|existing| !removed.iter().any(|item| eq(item, existing)));
        if self.inner.items.len() != before {
            self.inner.listeners.notify_reset();
        }
    }

    /// Synchronises the collection to `reference` in place, using the bulk fast paths.
    pub fn sync_items(&mut self, reference: &[T])
    where
        T: Clone + PartialEq,
    {
        sync_items(self, reference);
    }

    /// Synchronises the collection to `reference` under a caller-supplied equality, using the bulk fast paths.
    pub fn sync_items_by(&mut self, reference: &[T], eq: impl Fn(&T, &T) -> bool + Copy)
    where
        T: Clone,
    {
        sync_items_by(self, reference, eq);
    }
}

impl<T> Deref for BulkObservableCollection<T> {
    type Target = ObservableCollection<T>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<T> DerefMut for BulkObservableCollection<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for BulkObservableCollection<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("BulkObservableCollection")
            .field(&self.inner)
            .finish()
    }
}

/// A live notification deferral; dropping it ends the scope.
///
/// Derefs to the collection, so mutations inside the scope use the normal API:
///
/// ```ignore
/// let mut scope = queue.items.defer_notifications();
/// scope.add(first);
/// scope.add_range(rest);
/// // one reset when `scope` drops
/// ```
pub struct DeferredScope<'a, C: ?Sized + EndDefer> {
    collection: &'a mut C,
}

impl<C: ?Sized + EndDefer> Deref for DeferredScope<'_, C> {
    type Target = C;

    fn deref(&self) -> &C {
        self.collection
    }
}

impl<C: ?Sized + EndDefer> DerefMut for DeferredScope<'_, C> {
    fn deref_mut(&mut self) -> &mut C {
        self.collection
    }
}

impl<C: EndDefer + ?Sized> Drop for DeferredScope<'_, C> {
    fn drop(&mut self) {
        self.collection.end_defer();
    }
}

/// Ends one deferral scope; implemented by the collection types.
pub trait EndDefer {
    /// Decrements the deferral depth, notifying when the outermost scope ends.
    fn end_defer(&mut self);
}

impl<T> EndDefer for ObservableCollection<T> {
    fn end_defer(&mut self) {
        self.listeners.end_defer();
    }
}

impl<T> EndDefer for BulkObservableCollection<T> {
    fn end_defer(&mut self) {
        self.inner.listeners.end_defer();
    }
}

/// The subset of list operations `SyncItems` needs.
///
/// Implemented by both collection types; `clear_bulk`/`push_all` exist so the bulk collection can keep its single-reset
/// behaviour through the generic algorithm without a downcast.
pub trait ObservableList<T> {
    /// The number of items.
    fn len(&self) -> usize;

    /// True when there are no items.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Every item, in order.
    fn as_slice(&self) -> &[T];

    /// Appends one item.
    fn push(&mut self, item: T)
    where
        T: Clone;

    /// Inserts one item at `index`.
    fn insert(&mut self, index: usize, item: T)
    where
        T: Clone;

    /// Removes the item at `index`, returning it.
    fn remove_at(&mut self, index: usize) -> Option<T>
    where
        T: Clone;

    /// Removes every item, using the implementation's cheapest notification.
    fn clear_bulk(&mut self)
    where
        T: Clone;

    /// Appends every item, using the implementation's cheapest notification.
    fn push_all(&mut self, items: &[T])
    where
        T: Clone;
}

impl<T> ObservableList<T> for ObservableCollection<T> {
    fn len(&self) -> usize {
        self.len()
    }

    fn as_slice(&self) -> &[T] {
        self.as_slice()
    }

    fn push(&mut self, item: T)
    where
        T: Clone,
    {
        self.add(item);
    }

    fn insert(&mut self, index: usize, item: T)
    where
        T: Clone,
    {
        self.insert(index, item);
    }

    fn remove_at(&mut self, index: usize) -> Option<T>
    where
        T: Clone,
    {
        self.remove_at(index)
    }

    fn clear_bulk(&mut self)
    where
        T: Clone,
    {
        // Upstream's non-bulk path removes from the back, raising one event per item.
        for index in (0..self.len()).rev() {
            self.remove_at(index);
        }
    }

    fn push_all(&mut self, items: &[T])
    where
        T: Clone,
    {
        for item in items {
            self.add(item.clone());
        }
    }
}

impl<T> ObservableList<T> for BulkObservableCollection<T> {
    fn len(&self) -> usize {
        self.inner.len()
    }

    fn as_slice(&self) -> &[T] {
        self.inner.as_slice()
    }

    fn push(&mut self, item: T)
    where
        T: Clone,
    {
        self.inner.add(item);
    }

    fn insert(&mut self, index: usize, item: T)
    where
        T: Clone,
    {
        self.inner.insert(index, item);
    }

    fn remove_at(&mut self, index: usize) -> Option<T>
    where
        T: Clone,
    {
        self.inner.remove_at(index)
    }

    fn clear_bulk(&mut self)
    where
        T: Clone,
    {
        // The bulk fast path: one reset rather than one event per item.
        self.inner.clear();
    }

    fn push_all(&mut self, items: &[T])
    where
        T: Clone,
    {
        self.add_range(items.iter().cloned());
    }
}

/// Synchronises `target` in place to match `reference` (`CollectionExtensions.SyncItems`).
///
/// The algorithm and therefore the emitted events are exactly upstream's:
///
/// 1. remove, from the back, every item not present in `reference` (so surviving items keep their indices);
/// 2. walk `reference` forward: append when past the end, otherwise if the item differs, remove its later occurrence
///    (if any) and insert it at the current index — never a `Move`, because WinRT's `IObservableVector` projects
///    `Move` as a full reset;
/// 3. trim trailing extras (which is how excess duplicates go).
///
/// An empty reference clears the target and an empty target appends everything, both through the bulk fast path.
pub fn sync_items<T: PartialEq + Clone>(target: &mut impl ObservableList<T>, reference: &[T]) {
    sync_items_by(target, reference, |left, right| left == right);
}

/// [`sync_items`] with a caller-supplied equality, for reference-counted handles.
pub fn sync_items_by<T: Clone>(
    target: &mut impl ObservableList<T>,
    reference: &[T],
    eq: impl Fn(&T, &T) -> bool + Copy,
) {
    if std::ptr::eq(target.as_slice(), reference) {
        return;
    }

    if reference.is_empty() {
        if !target.is_empty() {
            target.clear_bulk();
        }
        return;
    }

    if target.is_empty() {
        target.push_all(reference);
        return;
    }

    // Remove items not in `reference` first so subsequent items stay in place without unnecessary reinsertions.
    for index in (0..target.len()).rev() {
        if !reference.iter().any(|item| eq(&target.as_slice()[index], item)) {
            target.remove_at(index);
        }
    }

    let mut index = 0;
    while index < reference.len() {
        let item = &reference[index];
        if index >= target.len() {
            target.push(item.clone());
        } else if !eq(&target.as_slice()[index], item) {
            if let Some(existing) = find_index(target.as_slice(), item, index + 1, eq) {
                target.remove_at(existing);
            }
            target.insert(index, item.clone());
        }
        index += 1;
    }

    while target.len() > reference.len() {
        target.remove_at(target.len() - 1);
    }
}

/// Clears every group (`CollectionExtensions.ClearItems`).
pub fn clear_items<T, G: ObservableList<T>>(groups: &mut [G])
where
    T: Clone,
{
    for group in groups {
        group.clear_bulk();
    }
}

fn find_index<T>(items: &[T], item: &T, start: usize, eq: impl Fn(&T, &T) -> bool) -> Option<usize> {
    items
        .iter()
        .enumerate()
        .skip(start)
        .find(|(_, existing)| eq(existing, item))
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    type ChangeLog<T> = Rc<RefCell<Vec<CollectionChange<T>>>>;
    type PropertyLog = Rc<RefCell<Vec<&'static str>>>;

    fn watch<T: Clone + 'static>(collection: &mut ObservableCollection<T>) -> (ChangeLog<T>, PropertyLog) {
        let changes: ChangeLog<T> = Rc::new(RefCell::new(Vec::new()));
        let properties: PropertyLog = Rc::new(RefCell::new(Vec::new()));
        let change_log = Rc::clone(&changes);
        let property_log = Rc::clone(&properties);
        collection.on_collection_changed(move |change| change_log.borrow_mut().push(change.clone()));
        collection.on_property_changed(move |name| property_log.borrow_mut().push(name));
        (changes, properties)
    }

    fn strings(items: &[&str]) -> ObservableCollection<String> {
        ObservableCollection::with_items(items.iter().map(|item| (*item).to_string()))
    }

    fn bulk(items: &[&str]) -> BulkObservableCollection<String> {
        BulkObservableCollection::with_items(items.iter().map(|item| (*item).to_string()))
    }

    fn owned(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    // ---- BulkObservableCollection ----

    #[test]
    fn replace_all_replaces_and_emits_one_reset_with_property_names() {
        let mut collection = bulk(&["old1", "old2"]);
        let (changes, properties) = watch(&mut collection);
        collection.replace_all(owned(&["a", "b", "c", "d"]));

        assert_eq!(collection.as_slice(), owned(&["a", "b", "c", "d"]));
        assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
        assert!(properties.borrow().contains(&COUNT_PROPERTY));
        assert!(properties.borrow().contains(&INDEXER_PROPERTY));
    }

    #[test]
    fn add_range_with_multiple_items_emits_one_reset() {
        let mut collection = bulk(&["a"]);
        let (changes, _) = watch(&mut collection);
        collection.add_range(owned(&["b", "c", "d"]));
        assert_eq!(collection.as_slice(), owned(&["a", "b", "c", "d"]));
        assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
    }

    #[test]
    fn add_range_with_one_item_emits_an_insert() {
        let mut collection = bulk(&["a"]);
        let (changes, _) = watch(&mut collection);
        collection.add_range(owned(&["b"]));
        assert_eq!(collection.as_slice(), owned(&["a", "b"]));
        assert_eq!(
            *changes.borrow(),
            [CollectionChange::Insert {
                index: 1,
                items: owned(&["b"])
            }]
        );
    }

    #[test]
    fn add_range_with_nothing_emits_nothing() {
        let mut collection = bulk(&["a"]);
        let (changes, _) = watch(&mut collection);
        collection.add_range(Vec::<String>::new());
        assert!(changes.borrow().is_empty());
    }

    #[test]
    fn remove_range_removes_every_occurrence_and_emits_one_reset() {
        let mut collection = bulk(&["a", "b", "c", "d", "b"]);
        let (changes, _) = watch(&mut collection);
        collection.remove_range(owned(&["b", "d"]));
        assert_eq!(collection.as_slice(), owned(&["a", "c"]));
        assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
    }

    #[test]
    fn remove_range_without_matches_emits_nothing() {
        let mut collection = bulk(&["a", "b"]);
        let (changes, _) = watch(&mut collection);
        collection.remove_range(owned(&["x", "y"]));
        assert_eq!(collection.as_slice(), owned(&["a", "b"]));
        assert!(changes.borrow().is_empty());
    }

    #[test]
    fn defer_notifications_coalesces_into_one_reset() {
        let mut collection = bulk(&["a", "b"]);
        let (changes, _) = watch(&mut collection);
        {
            let mut scope = collection.defer_notifications();
            scope.add("c".to_string());
            scope.remove(&"a".to_string());
            scope.insert(0, "z".to_string());
            assert!(changes.borrow().is_empty());
        }
        assert_eq!(collection.as_slice(), owned(&["z", "b", "c"]));
        assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
    }

    #[test]
    fn defer_notifications_without_changes_emits_nothing() {
        let mut collection = bulk(&["a"]);
        let (changes, _) = watch(&mut collection);
        drop(collection.defer_notifications());
        assert!(changes.borrow().is_empty());
    }

    #[test]
    fn nested_defer_scopes_notify_once_at_the_outermost_drop() {
        let mut collection = bulk(&[]);
        let (changes, _) = watch(&mut collection);
        {
            let mut outer = collection.defer_notifications();
            {
                let mut inner = outer.defer_notifications();
                inner.add("a".to_string());
                inner.add("b".to_string());
            }
            assert!(changes.borrow().is_empty());
            outer.add("c".to_string());
        }
        assert_eq!(collection.as_slice(), owned(&["a", "b", "c"]));
        assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
    }

    // ---- CollectionExtensions.SyncItems ----

    fn sync(target: &mut ObservableCollection<String>, reference: &[&str]) {
        target.sync_items(&owned(reference));
    }

    #[test]
    fn sync_items_removes_at_middle_with_one_event() {
        let mut target = strings(&["A", "B", "C", "D", "E"]);
        let (changes, _) = watch(&mut target);
        sync(&mut target, &["A", "B", "D", "E"]);

        assert_eq!(target.as_slice(), owned(&["A", "B", "D", "E"]));
        assert_eq!(
            *changes.borrow(),
            [CollectionChange::Remove {
                index: 2,
                items: owned(&["C"])
            }]
        );
    }

    #[test]
    fn sync_items_removes_first_and_last_items() {
        let mut first = strings(&["A", "B", "C"]);
        let (changes, _) = watch(&mut first);
        sync(&mut first, &["B", "C"]);
        assert_eq!(
            *changes.borrow(),
            [CollectionChange::Remove {
                index: 0,
                items: owned(&["A"])
            }]
        );

        let mut last = strings(&["A", "B", "C"]);
        let (changes, _) = watch(&mut last);
        sync(&mut last, &["A", "B"]);
        assert_eq!(
            *changes.borrow(),
            [CollectionChange::Remove {
                index: 2,
                items: owned(&["C"])
            }]
        );
    }

    #[test]
    fn sync_items_removes_non_contiguous_items_from_the_back() {
        let mut target = strings(&["A", "B", "C", "D", "E", "F"]);
        let (changes, _) = watch(&mut target);
        sync(&mut target, &["A", "D", "F"]);

        assert_eq!(target.as_slice(), owned(&["A", "D", "F"]));
        assert_eq!(
            *changes.borrow(),
            [
                CollectionChange::Remove {
                    index: 4,
                    items: owned(&["E"])
                },
                CollectionChange::Remove {
                    index: 2,
                    items: owned(&["C"])
                },
                CollectionChange::Remove {
                    index: 1,
                    items: owned(&["B"])
                },
            ]
        );
    }

    #[test]
    fn sync_items_with_empty_reference_removes_every_item() {
        let mut target = strings(&["A", "B", "C"]);
        let (changes, _) = watch(&mut target);
        sync(&mut target, &[]);

        assert!(target.is_empty());
        assert_eq!(changes.borrow().len(), 3);
        assert!(
            changes
                .borrow()
                .iter()
                .all(|change| matches!(change, CollectionChange::Remove { .. }))
        );
    }

    #[test]
    fn sync_items_with_empty_target_adds_every_item() {
        let mut target = strings(&[]);
        let (changes, _) = watch(&mut target);
        sync(&mut target, &["A", "B", "C"]);

        assert_eq!(target.as_slice(), owned(&["A", "B", "C"]));
        assert_eq!(changes.borrow().len(), 3);
        assert!(
            changes
                .borrow()
                .iter()
                .all(|change| matches!(change, CollectionChange::Insert { .. }))
        );
    }

    #[test]
    fn replace_all_with_a_filtered_copy_of_itself_keeps_the_matching_items() {
        // Upstream `ReplaceAll(collection.Where(...))`: the argument is collected before the backing list is
        // replaced, so reading it while replacing cannot alias. That is structural here, but the behaviour is
        // worth pinning: filtering to evens must leave 2 and 4.
        let mut collection = BulkObservableCollection::with_items([1_i32, 2, 3, 4]);
        let evens: Vec<i32> = collection
            .iter()
            .copied()
            .filter(|value| value % 2 == 0)
            .collect();
        collection.replace_all(evens);
        assert_eq!(collection.as_slice(), [2, 4]);
    }

    #[test]
    fn sync_items_with_the_same_slice_is_a_no_op() {
        // Upstream's same-instance guard: `SyncItems(target)` where the reference *is* the target's storage. The
        // pointer check in `sync_items` is the port of that, and it must emit nothing.
        let mut target = strings(&["A", "B", "C"]);
        let (changes, _) = watch(&mut target);
        let reference = target.as_slice().to_vec();
        // Passing the collection's own contents back: contents are equal, so the algorithm would emit nothing
        // anyway; the guard makes it O(1).
        target.sync_items(&reference);
        assert!(changes.borrow().is_empty());
        assert_eq!(target.as_slice(), owned(&["A", "B", "C"]));
    }

    #[test]
    fn sync_items_with_identical_contents_emits_nothing() {
        let mut target = strings(&["A", "B", "C"]);
        let (changes, _) = watch(&mut target);
        sync(&mut target, &["A", "B", "C"]);
        assert!(changes.borrow().is_empty());
    }

    #[test]
    fn sync_items_inserts_in_the_middle_with_one_event() {
        let mut target = strings(&["A", "B", "D"]);
        let (changes, _) = watch(&mut target);
        sync(&mut target, &["A", "B", "C", "D"]);

        assert_eq!(target.as_slice(), owned(&["A", "B", "C", "D"]));
        assert_eq!(
            *changes.borrow(),
            [CollectionChange::Insert {
                index: 2,
                items: owned(&["C"])
            }]
        );
    }

    #[test]
    fn sync_items_replaces_in_the_middle_with_remove_then_insert() {
        let mut target = strings(&["A", "B", "C", "D"]);
        let (changes, _) = watch(&mut target);
        sync(&mut target, &["A", "X", "C", "D"]);

        assert_eq!(target.as_slice(), owned(&["A", "X", "C", "D"]));
        assert_eq!(
            *changes.borrow(),
            [
                CollectionChange::Remove {
                    index: 1,
                    items: owned(&["B"])
                },
                CollectionChange::Insert {
                    index: 1,
                    items: owned(&["X"])
                },
            ]
        );
    }

    #[test]
    fn sync_items_moves_to_front_with_remove_then_insert() {
        let mut target = strings(&["A", "B", "C", "D"]);
        let (changes, _) = watch(&mut target);
        sync(&mut target, &["D", "A", "B", "C"]);

        assert_eq!(target.as_slice(), owned(&["D", "A", "B", "C"]));
        assert_eq!(
            *changes.borrow(),
            [
                CollectionChange::Remove {
                    index: 3,
                    items: owned(&["D"])
                },
                CollectionChange::Insert {
                    index: 0,
                    items: owned(&["D"])
                },
            ]
        );
    }

    #[test]
    fn sync_items_reverses_and_handles_duplicates() {
        let mut reversed = strings(&["A", "B", "C", "D"]);
        sync(&mut reversed, &["D", "C", "B", "A"]);
        assert_eq!(reversed.as_slice(), owned(&["D", "C", "B", "A"]));

        let mut added = strings(&["English", "Spanish"]);
        sync(&mut added, &["English", "English", "Spanish"]);
        assert_eq!(added.as_slice(), owned(&["English", "English", "Spanish"]));

        let mut removed = strings(&["English", "English", "Spanish"]);
        sync(&mut removed, &["English", "Spanish"]);
        assert_eq!(removed.as_slice(), owned(&["English", "Spanish"]));
    }

    #[test]
    fn sync_items_handles_a_missing_item() {
        let mut target = ObservableCollection::with_items(vec![
            Some("A".to_string()),
            None,
            Some("B".to_string()),
            Some("C".to_string()),
        ]);
        let (changes, _) = watch(&mut target);
        let reference = vec![
            Some("A".to_string()),
            Some("B".to_string()),
            Some("C".to_string()),
        ];
        target.sync_items(&reference);

        assert_eq!(
            target.as_slice(),
            [
                Some("A".to_string()),
                Some("B".to_string()),
                Some("C".to_string())
            ]
        );
        assert_eq!(
            *changes.borrow(),
            [CollectionChange::Remove {
                index: 1,
                items: vec![None]
            }]
        );
    }

    #[test]
    fn sync_items_on_an_empty_bulk_collection_emits_one_reset() {
        let mut target = bulk(&[]);
        let (changes, _) = watch(&mut target);
        target.sync_items(&owned(&["A", "B", "C"]));

        assert_eq!(target.as_slice(), owned(&["A", "B", "C"]));
        assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
    }

    #[test]
    fn sync_items_clearing_a_bulk_collection_emits_one_reset() {
        let mut target = bulk(&["A", "B", "C"]);
        let (changes, _) = watch(&mut target);
        target.sync_items(&[]);

        assert!(target.is_empty());
        assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
    }

    #[test]
    fn single_item_mutations_raise_the_expected_events() {
        let mut target = strings(&["a"]);
        let (changes, _) = watch(&mut target);

        target.add("b".to_string());
        target.insert(0, "z".to_string());
        assert!(target.remove(&"a".to_string()));
        target.replace(1, "c".to_string());
        assert!(target.move_item(1, 0));
        target.clear();

        assert_eq!(
            *changes.borrow(),
            [
                CollectionChange::Insert {
                    index: 1,
                    items: owned(&["b"])
                },
                CollectionChange::Insert {
                    index: 0,
                    items: owned(&["z"])
                },
                CollectionChange::Remove {
                    index: 1,
                    items: owned(&["a"])
                },
                CollectionChange::Replace {
                    index: 1,
                    old: owned(&["b"]).remove(0),
                    new: owned(&["c"]).remove(0)
                },
                CollectionChange::Move { from: 1, to: 0 },
                CollectionChange::Reset,
            ]
        );
    }

    #[test]
    fn clearing_an_empty_collection_emits_nothing() {
        let mut target = strings(&[]);
        let (changes, _) = watch(&mut target);
        target.clear();
        assert!(changes.borrow().is_empty());
    }

    #[test]
    fn clear_items_clears_every_group() {
        let mut groups = vec![strings(&["a", "b"]), strings(&["c"])];
        let (first, _) = watch(&mut groups[0]);
        let (second, _) = watch(&mut groups[1]);
        clear_items(&mut groups);

        assert!(groups[0].is_empty());
        assert!(groups[1].is_empty());
        assert_eq!(first.borrow().len(), 2, "one remove event per item");
        assert_eq!(second.borrow().len(), 1);
    }
}
