//! Selection range algebra (`SelectionViewModelTests`).

use std::rc::Rc;

use screenbox_core::view_models::{ItemIndexRange, SelectionViewModel};

#[test]
fn select_range_merges_overlapping_and_contiguous_ranges() {
    let mut vm = SelectionViewModel::new();
    vm.select_range(ItemIndexRange::new(0, 3));
    vm.select_range(ItemIndexRange::new(2, 4));
    vm.select_range(ItemIndexRange::new(6, 2));

    assert_eq!(vm.selected_ranges().len(), 1);
    assert_eq!(vm.selected_ranges()[0].first_index, 0);
    assert_eq!(vm.selected_ranges()[0].length, 8);
    assert_eq!(vm.selected_count(), 8);
}

#[test]
fn deselect_range_splits_the_range() {
    let mut vm = SelectionViewModel::new();
    vm.select_range(ItemIndexRange::new(0, 10));

    vm.deselect_range(ItemIndexRange::new(3, 3));

    assert_eq!(vm.selected_ranges().len(), 2);
    assert_eq!(vm.selected_ranges()[0].first_index, 0);
    assert_eq!(vm.selected_ranges()[0].length, 3);
    assert_eq!(vm.selected_ranges()[1].first_index, 6);
    assert_eq!(vm.selected_ranges()[1].length, 4);
    assert_eq!(vm.selected_count(), 7);
    assert!(vm.is_selection_mode_active());
}

#[test]
fn set_ranges_replaces_and_compacts() {
    let mut vm = SelectionViewModel::new();
    vm.set_ranges([ItemIndexRange::new(0, 3), ItemIndexRange::new(2, 4)]);

    assert_eq!(vm.selected_ranges().len(), 1);
    assert_eq!(vm.selected_ranges()[0].first_index, 0);
    assert_eq!(vm.selected_ranges()[0].length, 6);
    assert_eq!(vm.selected_count(), 6);
    assert!(vm.is_selection_mode_active());
}

#[test]
fn get_selected_items_returns_items_from_the_source() {
    let source = vec![
        "Item0".to_string(),
        "Item1".to_string(),
        "Item2".to_string(),
        "Item3".to_string(),
        "Item4".to_string(),
        "Item5".to_string(),
    ];
    let mut vm = SelectionViewModel::new();
    vm.set_items_source(Some(Rc::new(source)));

    vm.select_range(ItemIndexRange::new(1, 2));
    vm.select_range(ItemIndexRange::new(4, 1));

    let selected = vm.get_selected_items::<String>();
    assert_eq!(selected, vec!["Item1", "Item2", "Item4"]);
}

#[test]
fn set_items_source_trims_ranges_when_the_source_shrinks() {
    let first = vec!["Item0", "Item1", "Item2", "Item3", "Item4", "Item5"];
    let mut vm = SelectionViewModel::new();
    vm.set_items_source(Some(Rc::new(first)));
    vm.select_range(ItemIndexRange::new(2, 4));
    assert_eq!(vm.selected_count(), 4);

    let second = vec!["Item0", "Item1", "Item2"];
    vm.set_items_source(Some(Rc::new(second)));

    assert_eq!(vm.selected_ranges().len(), 1);
    assert_eq!(vm.selected_ranges()[0].first_index, 2);
    assert_eq!(vm.selected_ranges()[0].length, 1);
    assert_eq!(vm.selected_count(), 1);
}

#[test]
fn clear_selection_empties_ranges_and_keeps_selection_mode() {
    let mut vm = SelectionViewModel::new();
    vm.select_range(ItemIndexRange::new(0, 2));
    assert!(vm.is_selection_mode_active());
    assert!(!vm.selected_ranges().is_empty());

    vm.clear_selection();

    assert!(vm.is_selection_mode_active());
    assert!(vm.selected_ranges().is_empty());
    assert_eq!(vm.selected_count(), 0);
}

#[test]
fn is_all_selected_is_tristate_over_the_source() {
    let source = vec!["a", "b", "c"];
    let mut vm = SelectionViewModel::new();
    vm.set_items_source(Some(Rc::new(source)));

    assert_eq!(vm.is_all_selected(), Some(false));
    vm.select_range(ItemIndexRange::new(0, 1));
    assert_eq!(vm.is_all_selected(), None);
    vm.select_range(ItemIndexRange::new(1, 2));
    assert_eq!(vm.is_all_selected(), Some(true));
    vm.clear_selection();
    assert_eq!(vm.is_all_selected(), Some(false));
}

#[test]
fn select_item_and_deselect_item_find_the_item_by_value() {
    let source = vec!["a".to_string(), "b".to_string()];
    let mut vm = SelectionViewModel::new();
    vm.set_items_source(Some(Rc::new(source)));

    vm.select_item(&"b".to_string());
    assert_eq!(vm.selected_count(), 1);
    assert_eq!(vm.get_selected_items::<String>(), vec!["b".to_string()]);

    vm.deselect_item(&"b".to_string());
    assert_eq!(vm.selected_count(), 0);
}

#[test]
fn disable_selection_mode_clears_and_leaves_the_mode() {
    let mut vm = SelectionViewModel::new();
    vm.select_range(ItemIndexRange::new(0, 3));
    assert!(vm.is_selection_mode_active());

    vm.disable_selection_mode();

    assert!(!vm.is_selection_mode_active());
    assert!(vm.selected_ranges().is_empty());
}
