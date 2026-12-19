//! Item selection for list pages (`SelectionViewModel`).
//!
//! A page that supports multi-select needs three things: an ordered, non-overlapping set of selected index ranges, a
//! count, and a tri-state "all selected" flag. Upstream keeps the ranges in an `ObservableCollection<ItemIndexRange>`
//! and maintains the invariant by compacting after every mutation; the port does the same over a plain `Vec`.
//!
//! # Source collection
//!
//! Selection is index-based, so it needs the list it indexes. [`SelectionSource`] is that seam: a length, an item by
//! index (as `Arc<dyn Any>` so a typed getter can downcast), and the index of a given item. It is implemented for
//! `Vec<T>` (value equality) and `ObservableCollection<Arc<T>>` (handle identity), which covers a page's plain list
//! and the recent-media list of shared card handles.
//!
//! # Collection changes
//!
//! Upstream subscribes to `INotifyCollectionChanged` and compacts on every change. A core collection hands out its
//! listeners through `&mut self`, which a page owns, so the page calls [`SelectionViewModel::notify_source_changed`]
//! after it syncs the list; the compaction rule is the same.
//!
//! # Range algebra
//!
//! Ranges are half-open in effect but stored as `(first_index, length)` like WinRT's `ItemIndexRange`. The rules:
//!
//! - a range with length zero, a negative start, or a start at or past the source length is dropped;
//! - a range that runs past the source is truncated to it;
//! - ranges are sorted by start and merged when the next starts at or before `current.last + 1` (adjacent counts as
//!   overlapping, so `[0,3)` and `[3,4)` become `[0,4)`);
//! - deselecting splits a range into a left and a right remainder and does **not** leave selection mode, because the
//!   user may still be selecting.

use std::any::Any;
use std::rc::Rc;

use crate::collections::ObservableCollection;

/// An inclusive range of item indices (`Windows.UI.Xaml.Data.ItemIndexRange`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemIndexRange {
    /// The first selected index.
    pub first_index: i32,
    /// How many indices are selected; at least `1` for a range that selects anything.
    pub length: u32,
}

impl ItemIndexRange {
    /// Creates a range (`new ItemIndexRange(firstIndex, length)`).
    #[must_use]
    pub const fn new(first_index: i32, length: u32) -> Self {
        Self { first_index, length }
    }

    /// The last selected index (`LastIndex`).
    #[must_use]
    pub const fn last_index(self) -> i32 {
        self.first_index
            .saturating_add(self.length as i32)
            .saturating_sub(1)
    }

    /// The range as a half-open `(start, end)` pair, for slicing.
    #[must_use]
    pub const fn bounds(self) -> (i32, i32) {
        (self.first_index, self.last_index())
    }
}

/// The list selection indexes (`IReadOnlyList<object>` upstream).
pub trait SelectionSource {
    /// The number of items.
    fn len(&self) -> usize;

    /// True when there are no items.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The item at `index`, as a type-erased shared handle.
    fn item(&self, index: usize) -> Option<Rc<dyn Any>>;

    /// The index of `item`, compared by value or identity depending on the source.
    fn position_of(&self, item: &dyn Any) -> Option<usize>;
}

impl<T: Clone + PartialEq + 'static> SelectionSource for Vec<T> {
    fn len(&self) -> usize {
        self.len()
    }

    fn item(&self, index: usize) -> Option<Rc<dyn Any>> {
        self.get(index).cloned().map(|item| Rc::new(item) as Rc<dyn Any>)
    }

    fn position_of(&self, item: &dyn Any) -> Option<usize> {
        let item = item.downcast_ref::<T>()?;
        self.iter().position(|candidate| candidate == item)
    }
}

impl<T: Clone + PartialEq + 'static> SelectionSource for ObservableCollection<T> {
    fn len(&self) -> usize {
        ObservableCollection::len(self)
    }

    fn item(&self, index: usize) -> Option<Rc<dyn Any>> {
        self.get(index).cloned().map(|item| Rc::new(item) as Rc<dyn Any>)
    }

    fn position_of(&self, item: &dyn Any) -> Option<usize> {
        let item = item.downcast_ref::<T>()?;
        self.as_slice().iter().position(|candidate| candidate == item)
    }
}

/// Selection state for a list page (`SelectionViewModel`).
pub struct SelectionViewModel {
    selected_ranges: Vec<ItemIndexRange>,
    selected_count: i32,
    is_all_selected: Option<bool>,
    is_selection_mode_active: bool,
    source: Option<Rc<dyn SelectionSource>>,
}

impl Default for SelectionViewModel {
    fn default() -> Self {
        Self::new()
    }
}

impl SelectionViewModel {
    /// Creates an empty selection (`new SelectionViewModel()`).
    #[must_use]
    pub fn new() -> Self {
        Self {
            selected_ranges: Vec::new(),
            selected_count: 0,
            is_all_selected: Some(false),
            is_selection_mode_active: false,
            source: None,
        }
    }

    /// The selected ranges, ordered and non-overlapping (`SelectedRanges`).
    #[must_use]
    pub fn selected_ranges(&self) -> &[ItemIndexRange] {
        &self.selected_ranges
    }

    /// How many items are selected (`SelectedCount`).
    #[must_use]
    pub const fn selected_count(&self) -> i32 {
        self.selected_count
    }

    /// `Some(true)` when everything is selected, `Some(false)` when nothing is, `None` when mixed (`IsAllSelected`).
    #[must_use]
    pub const fn is_all_selected(&self) -> Option<bool> {
        self.is_all_selected
    }

    /// Whether selection mode is active (`IsSelectionModeActive`).
    #[must_use]
    pub const fn is_selection_mode_active(&self) -> bool {
        self.is_selection_mode_active
    }

    /// Sets the source collection and re-validates the selection (`SetItemsSource`).
    pub fn set_items_source(&mut self, source: Option<Rc<dyn SelectionSource>>) {
        self.source = source;
        self.compact_ranges();
        self.refresh_selection_state();
    }

    /// The source collection, if one was set.
    #[must_use]
    pub fn source(&self) -> Option<&Rc<dyn SelectionSource>> {
        self.source.as_ref()
    }

    /// Compacts after the page changed the source list (`SourceCollection_OnCollectionChanged`).
    pub fn notify_source_changed(&mut self) {
        self.compact_ranges();
        self.refresh_selection_state();
    }

    /// Replaces the selection from an external list (`SetRanges`), enabling selection mode when non-empty.
    pub fn set_ranges(&mut self, ranges: impl IntoIterator<Item = ItemIndexRange>) {
        let new_ranges = self.compact(ranges);
        if !self.is_selection_mode_active && !new_ranges.is_empty() {
            self.is_selection_mode_active = true;
        }
        self.selected_ranges = new_ranges;
        self.selected_count = range_total(&self.selected_ranges);
        self.refresh_selection_state();
    }

    /// The selected items, downcast to `T` (`GetSelectedItems<T>`).
    ///
    /// Ranges are clamped to the current source length, so a selection that outlived a shrink yields only the items
    /// that still exist.
    #[must_use]
    pub fn get_selected_items<T: Clone + 'static>(&self) -> Vec<T> {
        let Some(source) = &self.source else {
            return Vec::new();
        };
        let count = source.len();
        if count == 0 || self.selected_ranges.is_empty() {
            return Vec::new();
        }
        let mut items = Vec::new();
        for range in &self.selected_ranges {
            let start = range.first_index.max(0) as usize;
            let end = (range.last_index() as usize).min(count.saturating_sub(1));
            for index in start..=end {
                if let Some(item) = source.item(index)
                    && let Ok(item) = Rc::downcast::<T>(item)
                {
                    items.push((*item).clone());
                }
            }
        }
        items
    }

    /// Selects `range`, merging it into the existing selection (`SelectRange`).
    pub fn select_range(&mut self, range: ItemIndexRange) {
        if range.length == 0 {
            return;
        }
        let mut ranges = self.selected_ranges.clone();
        ranges.push(range);
        let new_ranges = self.compact(ranges);
        self.is_selection_mode_active = true;
        self.selected_ranges = new_ranges;
        self.selected_count = range_total(&self.selected_ranges);
        self.refresh_selection_state();
    }

    /// Deselects `range`, splitting the overlapping ranges (`DeselectRange`).
    pub fn deselect_range(&mut self, range: ItemIndexRange) {
        if range.length == 0 || self.selected_ranges.is_empty() {
            return;
        }
        let mut remaining = Vec::with_capacity(self.selected_ranges.len() + 1);
        for existing in &self.selected_ranges {
            // Fully outside.
            if existing.last_index() < range.first_index || existing.first_index > range.last_index() {
                remaining.push(*existing);
                continue;
            }
            // Left portion.
            if existing.first_index < range.first_index {
                remaining.push(ItemIndexRange::new(
                    existing.first_index,
                    (range.first_index - existing.first_index) as u32,
                ));
            }
            // Right portion.
            if existing.last_index() > range.last_index() {
                remaining.push(ItemIndexRange::new(
                    range.last_index() + 1,
                    (existing.last_index() - range.last_index()) as u32,
                ));
            }
        }
        self.selected_ranges = remaining;
        self.selected_count = range_total(&self.selected_ranges);
        // Selection mode stays on: the user may still want to select something else.
        self.refresh_selection_state();
    }

    /// Selects one item and enables selection mode (`SelectItem`).
    pub fn select_item<T: 'static>(&mut self, item: &T) {
        if let Some(index) = self.get_item_index(item) {
            self.select_range(ItemIndexRange::new(index, 1));
        }
    }

    /// Deselects one item (`DeselectItem`).
    pub fn deselect_item<T: 'static>(&mut self, item: &T) {
        if let Some(index) = self.get_item_index(item) {
            self.deselect_range(ItemIndexRange::new(index, 1));
        }
    }

    /// The index of `item` in the source, if it is there (`GetItemIndex`).
    #[must_use]
    pub fn get_item_index<T: 'static>(&self, item: &T) -> Option<i32> {
        let source = self.source.as_ref()?;
        let index = source.position_of(item as &dyn Any)?;
        i32::try_from(index).ok()
    }

    /// Clears the selection, keeping selection mode on (`ClearSelection`).
    pub fn clear_selection(&mut self) {
        self.selected_ranges.clear();
        self.selected_count = 0;
        self.refresh_selection_state();
    }

    /// Clears the selection and leaves selection mode (`DisableSelectionMode`).
    pub fn disable_selection_mode(&mut self) {
        self.is_selection_mode_active = false;
        self.clear_selection();
    }

    /// Compacts and normalizes `ranges` without mutating the selection (`GetCompactRanges`).
    #[must_use]
    pub fn compact(&self, ranges: impl IntoIterator<Item = ItemIndexRange>) -> Vec<ItemIndexRange> {
        let source_count = self
            .source
            .as_ref()
            .map_or(i32::MAX, |source| i32::try_from(source.len()).unwrap_or(i32::MAX));

        let mut valid: Vec<ItemIndexRange> = Vec::new();
        for range in ranges {
            if range.length == 0 || range.first_index < 0 || range.first_index >= source_count {
                continue;
            }
            if range.last_index() < source_count {
                valid.push(range);
                continue;
            }
            let length = source_count - range.first_index;
            if length > 0 {
                valid.push(ItemIndexRange::new(range.first_index, length as u32));
            }
        }

        if valid.is_empty() {
            return Vec::new();
        }

        valid.sort_by_key(|range| range.first_index);
        let mut merged: Vec<ItemIndexRange> = Vec::with_capacity(valid.len());
        let mut current = valid[0];
        for next in &valid[1..] {
            if next.first_index <= current.last_index().saturating_add(1) {
                let new_last = current.last_index().max(next.last_index());
                current =
                    ItemIndexRange::new(current.first_index, (new_last - current.first_index + 1) as u32);
            } else {
                merged.push(current);
                current = *next;
            }
        }
        merged.push(current);
        merged
    }

    fn compact_ranges(&mut self) {
        if self.selected_ranges.is_empty() {
            self.selected_count = 0;
            return;
        }
        self.selected_ranges = self.compact(self.selected_ranges.clone());
        self.selected_count = range_total(&self.selected_ranges);
    }

    fn refresh_selection_state(&mut self) {
        let Some(source) = &self.source else {
            return;
        };
        let total = i32::try_from(source.len()).unwrap_or(i32::MAX);
        let selected = self.selected_count;
        if selected < 0 || selected > total {
            return;
        }
        self.is_all_selected = if selected == 0 {
            Some(false)
        } else if selected == total {
            Some(true)
        } else {
            None
        };
    }
}

fn range_total(ranges: &[ItemIndexRange]) -> i32 {
    ranges
        .iter()
        .map(|range| i32::try_from(range.length).unwrap_or(i32::MAX))
        .fold(0, i32::saturating_add)
}

impl std::fmt::Debug for SelectionViewModel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SelectionViewModel")
            .field("ranges", &self.selected_ranges)
            .field("selected_count", &self.selected_count)
            .field("all_selected", &self.is_all_selected)
            .field("selection_mode", &self.is_selection_mode_active)
            .finish_non_exhaustive()
    }
}
