//! Ports of `Screenbox.Core.Tests/Helpers/BulkObservableCollectionTests.cs` and
//! `CollectionExtensionsTests.cs`.
//!
//! Test names follow the upstream names so a reader can diff the two suites. Two upstream tests have no port
//! because Rust's type system makes their subject impossible:
//!
//! - `ReplaceAll_WhenSameInstance_IsNoOp` — the argument is `impl IntoIterator`, which cannot be the collection
//!   itself (that would need a simultaneous shared and mutable borrow).
//! - `ReplaceAll_WhenReadOnlyWrapperOverSelf_PreservesItems` / `AddRange_WhenReadOnlyWrapperOverSelf_…` — there is
//!   no read-only wrapper that borrows the same backing store.
//!
//! Both are replaced by `replace_all_from_a_filtered_copy` below, which pins the same behaviour (collect the
//! argument before mutating) with an expression that does type-check.
//!
//! `SyncObservableGroups` is deferred to P2-B5 with the grouping types.

use std::cell::RefCell;
use std::rc::Rc;

use screenbox_core::collections::{
    BulkObservableCollection, COUNT_PROPERTY, CollectionChange, INDEXER_PROPERTY, ObservableCollection,
    clear_items,
};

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

// ---------------------------------------------------------------------------
// BulkObservableCollectionTests
// ---------------------------------------------------------------------------

#[test]
fn replace_all_replaces_contents_and_emits_single_reset_event() {
    let mut collection = bulk(&[]);
    collection.add("old1".to_string());
    collection.add("old2".to_string());
    let (changes, properties) = watch(&mut collection);

    collection.replace_all(owned(&["a", "b", "c", "d"]));

    assert_eq!(collection.as_slice(), owned(&["a", "b", "c", "d"]));
    assert_eq!(changes.borrow().len(), 1);
    assert_eq!(changes.borrow()[0], CollectionChange::Reset);
    assert!(properties.borrow().contains(&COUNT_PROPERTY));
    assert!(properties.borrow().contains(&INDEXER_PROPERTY));
}

#[test]
fn replace_all_from_a_filtered_copy_replaces_with_the_filtered_items() {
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
fn add_range_with_multiple_items_emits_single_reset_event() {
    let mut collection = bulk(&["a"]);
    let (changes, _) = watch(&mut collection);

    collection.add_range(owned(&["b", "c", "d"]));

    assert_eq!(collection.as_slice(), owned(&["a", "b", "c", "d"]));
    assert_eq!(changes.borrow().len(), 1);
    assert_eq!(changes.borrow()[0], CollectionChange::Reset);
}

#[test]
fn add_range_with_single_item_emits_single_insert_event() {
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
fn add_range_with_empty_sequence_emits_no_events() {
    let mut collection = bulk(&["a"]);
    let (changes, _) = watch(&mut collection);

    collection.add_range(Vec::<String>::new());

    assert!(changes.borrow().is_empty());
}

#[test]
fn remove_range_removes_matching_items_and_emits_single_reset_event() {
    let mut collection = bulk(&["a", "b", "c", "d", "b"]);
    let (changes, _) = watch(&mut collection);

    collection.remove_range(owned(&["b", "d"]));

    assert_eq!(collection.as_slice(), owned(&["a", "c"]));
    assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
}

#[test]
fn remove_range_when_no_items_match_emits_no_events() {
    let mut collection = bulk(&["a", "b"]);
    let (changes, _) = watch(&mut collection);

    collection.remove_range(owned(&["x", "y"]));

    assert_eq!(collection.as_slice(), owned(&["a", "b"]));
    assert!(changes.borrow().is_empty());
}

#[test]
fn defer_notifications_coalesces_multiple_mutations_into_single_reset() {
    let mut collection = bulk(&["a", "b"]);
    let (changes, _) = watch(&mut collection);

    {
        let mut scope = collection.defer_notifications();
        scope.add("c".to_string());
        scope.remove(&"a".to_string());
        scope.insert(0, "z".to_string());
        assert!(changes.borrow().is_empty(), "nothing escapes the scope");
    }

    assert_eq!(collection.as_slice(), owned(&["z", "b", "c"]));
    assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
}

#[test]
fn defer_notifications_when_no_mutation_occurs_emits_no_events() {
    let mut collection = bulk(&["a"]);
    let (changes, _) = watch(&mut collection);

    drop(collection.defer_notifications());

    assert!(changes.borrow().is_empty());
}

#[test]
fn defer_notifications_nested_scopes_emit_reset_only_on_outermost_drop() {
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

#[test]
fn clear_emits_one_reset_and_clearing_an_empty_collection_emits_nothing() {
    let mut collection = bulk(&["a", "b", "c"]);
    let (changes, properties) = watch(&mut collection);
    collection.clear();
    assert!(collection.is_empty());
    assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
    assert_eq!(properties.borrow().len(), 2, "Count and Item[] once");

    changes.borrow_mut().clear();
    collection.clear();
    assert!(changes.borrow().is_empty(), "an empty clear is a no-op");
}

#[test]
fn single_item_mutations_raise_per_item_events() {
    let mut collection = bulk(&["a"]);
    let (changes, _) = watch(&mut collection);

    collection.add("b".to_string());
    collection.insert(0, "z".to_string());
    assert!(collection.remove(&"a".to_string()));
    collection.replace(1, "c".to_string());
    assert!(collection.move_item(1, 0));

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
                old: "b".to_string(),
                new: "c".to_string(),
            },
            CollectionChange::Move { from: 1, to: 0 },
        ]
    );
    assert_eq!(collection.as_slice(), owned(&["c", "z"]));
}

#[test]
fn out_of_range_indices_are_ignored_rather_than_panicking() {
    let mut collection = strings(&["a"]);
    assert!(collection.remove_at(5).is_none());
    assert!(collection.replace(5, "b".to_string()).is_none());
    assert!(!collection.move_item(0, 5));
    assert!(
        !collection.move_item(0, 0),
        "a move to the same index is not a change"
    );
    assert_eq!(collection.as_slice(), owned(&["a"]));
}

// ---------------------------------------------------------------------------
// CollectionExtensionsTests
// ---------------------------------------------------------------------------

fn sync(target: &mut ObservableCollection<String>, reference: &[&str]) {
    target.sync_items(&owned(reference));
}

#[test]
fn sync_items_when_item_removed_at_middle_index_emits_single_remove_event() {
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
fn sync_items_when_item_removed_at_first_index_emits_single_remove_event() {
    let mut target = strings(&["A", "B", "C"]);
    let (changes, _) = watch(&mut target);

    sync(&mut target, &["B", "C"]);

    assert_eq!(target.as_slice(), owned(&["B", "C"]));
    assert_eq!(
        *changes.borrow(),
        [CollectionChange::Remove {
            index: 0,
            items: owned(&["A"])
        }]
    );
}

#[test]
fn sync_items_when_item_removed_at_last_index_emits_single_remove_event() {
    let mut target = strings(&["A", "B", "C"]);
    let (changes, _) = watch(&mut target);

    sync(&mut target, &["A", "B"]);

    assert_eq!(target.as_slice(), owned(&["A", "B"]));
    assert_eq!(
        *changes.borrow(),
        [CollectionChange::Remove {
            index: 2,
            items: owned(&["C"])
        }]
    );
}

#[test]
fn sync_items_when_multiple_non_contiguous_items_removed_emits_only_remove_events() {
    let mut target = strings(&["A", "B", "C", "D", "E", "F"]);
    let (changes, _) = watch(&mut target);

    sync(&mut target, &["A", "D", "F"]);

    assert_eq!(target.as_slice(), owned(&["A", "D", "F"]));
    assert_eq!(changes.borrow().len(), 3);
    let indices: Vec<usize> = changes
        .borrow()
        .iter()
        .map(|change| change.starting_index().expect("an index"))
        .collect();
    assert_eq!(indices, [4, 2, 1]);
    assert!(
        changes
            .borrow()
            .iter()
            .all(|change| matches!(change, CollectionChange::Remove { .. }))
    );
}

#[test]
fn sync_items_when_reference_is_empty_removes_all_items() {
    let mut target = strings(&["A", "B", "C"]);
    let (changes, _) = watch(&mut target);

    sync(&mut target, &[]);

    assert_eq!(target.len(), 0);
    assert_eq!(changes.borrow().len(), 3);
    assert!(
        changes
            .borrow()
            .iter()
            .all(|change| matches!(change, CollectionChange::Remove { .. }))
    );
}

#[test]
fn sync_items_when_target_is_empty_adds_all_items() {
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
fn sync_items_when_collections_are_identical_emits_no_events() {
    let mut target = strings(&["A", "B", "C"]);
    let (changes, _) = watch(&mut target);

    sync(&mut target, &["A", "B", "C"]);

    assert_eq!(target.as_slice(), owned(&["A", "B", "C"]));
    assert!(changes.borrow().is_empty());
}

#[test]
fn sync_items_when_item_inserted_in_middle_emits_single_insert_event() {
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
fn sync_items_when_item_replaced_in_middle_does_not_touch_subsequent_items() {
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
fn sync_items_when_item_moved_to_front_emits_single_remove_and_single_insert() {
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
fn sync_items_when_reversed_matches_reference_order() {
    let mut target = strings(&["A", "B", "C", "D"]);
    sync(&mut target, &["D", "C", "B", "A"]);
    assert_eq!(target.as_slice(), owned(&["D", "C", "B", "A"]));
}

#[test]
fn sync_items_when_duplicate_added_does_not_corrupt_earlier_indices() {
    let mut target = strings(&["English", "Spanish"]);
    sync(&mut target, &["English", "English", "Spanish"]);
    assert_eq!(target.as_slice(), owned(&["English", "English", "Spanish"]));
}

#[test]
fn sync_items_when_excess_duplicate_removed_matches_reference() {
    let mut target = strings(&["English", "English", "Spanish"]);
    sync(&mut target, &["English", "Spanish"]);
    assert_eq!(target.as_slice(), owned(&["English", "Spanish"]));
}

#[test]
fn sync_items_when_items_contain_none_syncs_without_panicking() {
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
fn sync_items_when_bulk_collection_is_empty_emits_single_reset_event() {
    let mut target = bulk(&[]);
    let (changes, _) = watch(&mut target);

    target.sync_items(&owned(&["A", "B", "C"]));

    assert_eq!(target.as_slice(), owned(&["A", "B", "C"]));
    assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
}

#[test]
fn sync_items_when_bulk_collection_cleared_emits_single_reset_event() {
    let mut target = bulk(&["A", "B", "C"]);
    let (changes, _) = watch(&mut target);

    target.sync_items(&[]);

    assert_eq!(target.len(), 0);
    assert_eq!(*changes.borrow(), [CollectionChange::Reset]);
}

#[test]
fn sync_items_by_compares_with_the_supplied_equality() {
    // The queue needs reference equality (`Arc::ptr_eq`) because `Arc<T>`'s `PartialEq` compares values; this is
    // the shape the queue coordinator uses in P5.
    let first = std::sync::Arc::new("A".to_string());
    let second = std::sync::Arc::new("B".to_string());
    let equal_value = std::sync::Arc::new("A".to_string());
    let mut target = ObservableCollection::with_items(vec![
        std::sync::Arc::clone(&first),
        std::sync::Arc::clone(&second),
    ]);

    // A different handle holding an equal value is still a different queue slot.
    target.sync_items_by(
        &[std::sync::Arc::clone(&first), std::sync::Arc::clone(&second)],
        std::sync::Arc::ptr_eq,
    );
    assert_eq!(target.len(), 2);

    target.sync_items_by(
        &[std::sync::Arc::clone(&second), equal_value],
        std::sync::Arc::ptr_eq,
    );
    assert_eq!(target.len(), 2);
    assert!(std::sync::Arc::ptr_eq(&target.as_slice()[0], &second));
}

#[test]
fn clear_items_clears_every_group() {
    let mut groups = vec![strings(&["a", "b"]), strings(&["c"])];
    let (first, _) = watch(&mut groups[0]);
    let (second, _) = watch(&mut groups[1]);

    clear_items(&mut groups);

    assert!(groups[0].is_empty());
    assert!(groups[1].is_empty());
    assert_eq!(first.borrow().len(), 2, "one remove per item");
    assert_eq!(second.borrow().len(), 1);
}

#[test]
fn collection_change_reports_its_starting_index() {
    assert_eq!(
        CollectionChange::Insert {
            index: 3,
            items: vec![1_u8]
        }
        .starting_index(),
        Some(3)
    );
    assert_eq!(
        CollectionChange::Remove {
            index: 1,
            items: vec![1_u8]
        }
        .starting_index(),
        Some(1)
    );
    assert_eq!(
        CollectionChange::<u8>::Move { from: 4, to: 0 }.starting_index(),
        Some(4)
    );
    assert_eq!(CollectionChange::<u8>::Reset.starting_index(), None);
    assert!(CollectionChange::<u8>::Reset.is_reset());
}
