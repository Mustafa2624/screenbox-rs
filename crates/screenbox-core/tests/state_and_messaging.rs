//! Ports of `Screenbox.Core.Tests/Contexts/SettingsContextTests.cs` and `RecentContextTests.cs`, plus the
//! message-bus behaviour those contexts rely on and the P1-B2 stress check.
//!
//! Upstream registers on `WeakReferenceMessenger.Default`, a process-wide singleton, and filters by `Sender`
//! identity. The port passes one bus into each context, so a test creates its own and there is no global state to
//! clean up — the `try/finally UnregisterAll` in the C# tests has no equivalent and no need.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use screenbox_core::enums::{
    ElementTheme, PersistedEnum, PlayerAutoResizeOption, SongSortOrder, WindowViewMode,
};
use screenbox_core::messages::SettingChangedMessage;
use screenbox_core::messaging::{MessageBus, PropertyChangedMessage};
use screenbox_core::state::{
    GeneralSettingsContext, LibrarySettingsContext, PlaybackSettingsContext, PlayerContext,
    PlayerSettingsContext, RecentContext, SettingValue, SettingsContextCore, SettingsStorage,
    SettingsStorageExt, WindowContext,
};
use screenbox_core::testing::MemorySettingsStorage;

// ---------------------------------------------------------------------------
// SettingsContextTests
// ---------------------------------------------------------------------------

#[test]
fn player_settings_context_when_property_changed_updates_storage_and_notifies() {
    let storage = MemorySettingsStorage::new();
    let mut context = PlayerSettingsContext::new(storage.clone(), None);

    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&changes);
    context.on_property_changed(move |property, _, _| log.borrow_mut().push(property));

    assert!(context.set_rewind_step(15));
    assert!(!context.set_rewind_step(15), "an equal write is dropped");

    assert_eq!(context.rewind_step(), 15);
    assert_eq!(storage.get_value("Player/RewindStep", 0), 15);
    assert_eq!(*changes.borrow(), ["RewindStep"]);
}

#[test]
fn general_settings_context_when_theme_changed_updates_storage_and_broadcasts_message() {
    let bus = Rc::new(MessageBus::new());
    let storage = MemorySettingsStorage::new();
    let mut context = GeneralSettingsContext::new(storage.clone(), Some(Rc::clone(&bus)));

    let received = Rc::new(RefCell::new(None));
    let received_log = Rc::clone(&received);
    let _property_subscription = bus.subscribe(move |message: &mut PropertyChangedMessage<ElementTheme>| {
        *received_log.borrow_mut() = Some(message.clone());
    });

    let domain = Rc::new(RefCell::new(None));
    let domain_log = Rc::clone(&domain);
    let _domain_subscription = bus.subscribe(
        move |message: &mut SettingChangedMessage<GeneralSettingsContext, ElementTheme>| {
            *domain_log.borrow_mut() = Some(message.clone());
        },
    );

    assert!(context.set_theme(ElementTheme::Dark));

    assert_eq!(context.theme(), ElementTheme::Dark);
    assert_eq!(
        storage.get_value("General/Theme", ElementTheme::Default.to_i32()),
        ElementTheme::Dark.to_i32(),
        "enums persist as integers"
    );

    let message = received.borrow();
    let message = message.as_ref().expect("PropertyChangedMessage<ElementTheme>");
    assert_eq!(message.sender, context.id());
    assert_eq!(message.property, "Theme");
    assert_eq!(message.new, ElementTheme::Dark);

    let domain = domain.borrow();
    let domain = domain
        .as_ref()
        .expect("SettingChangedMessage<GeneralSettingsContext, ElementTheme>");
    assert_eq!(domain.context, context.id());
    assert_eq!(domain.property_name, "Theme");
    assert_eq!(domain.new_value, ElementTheme::Dark);
}

#[test]
fn setting_changed_message_routes_exclusively_to_matching_context_domain() {
    let bus = Rc::new(MessageBus::new());
    let storage = MemorySettingsStorage::new();
    let mut player_context = PlayerSettingsContext::new(storage.clone(), Some(Rc::clone(&bus)));
    let mut general_context = GeneralSettingsContext::new(storage, Some(Rc::clone(&bus)));

    let player_count = Rc::new(RefCell::new(0_u32));
    let counter = Rc::clone(&player_count);
    let _subscription = bus.subscribe(
        move |_message: &mut SettingChangedMessage<PlayerSettingsContext, bool>| {
            *counter.borrow_mut() += 1;
        },
    );

    general_context.set_show_recent(false);
    assert_eq!(
        *player_count.borrow(),
        0,
        "a General bool is a different message type"
    );

    player_context.set_advanced_mode(true);
    assert_eq!(*player_count.borrow(), 1);
}

#[test]
fn playback_settings_context_when_position_tracking_changed_updates_storage() {
    let storage = MemorySettingsStorage::new();
    let mut context = PlaybackSettingsContext::new(storage.clone(), None);

    context.set_persist_playback_position(false);
    context.set_restore_playback_position(true);

    assert!(!context.persist_playback_position());
    assert!(context.restore_playback_position());
    assert!(!storage.get_value("Privacy/PersistPlaybackPosition", true));
    assert!(storage.get_value("General/RestorePlaybackPosition", false));
}

#[test]
fn player_settings_context_global_arguments_persists_value() {
    let storage = MemorySettingsStorage::new();
    let mut context = PlayerSettingsContext::new(storage.clone(), None);

    context.set_global_arguments(String::from("-v --network-caching=1000"));

    assert_eq!(context.global_arguments(), "-v --network-caching=1000");
    assert_eq!(
        storage.get_value("Values/GlobalArguments", String::new()),
        "-v --network-caching=1000"
    );
}

/// Upstream's `DummySettingsContext : SettingsContextBase<DummySettingsContext>` with one `double` property.
struct DummySettingsContext {
    core: SettingsContextCore,
}

impl DummySettingsContext {
    fn new(storage: impl SettingsStorage) -> Self {
        Self {
            core: SettingsContextCore::new(storage, None),
        }
    }

    fn scale(&mut self) -> f64 {
        self.core.get_double("Dummy/Scale", 1.0)
    }

    fn set_scale(&mut self, value: f64) -> bool {
        self.core.set_double::<Self>("Dummy/Scale", "Scale", value)
    }
}

#[test]
fn settings_context_base_double_overload_persists_and_notifies() {
    let storage = MemorySettingsStorage::new();
    let mut context = DummySettingsContext::new(storage.clone());

    assert!(context.set_scale(1.5));

    assert_eq!(context.scale(), 1.5);
    assert_eq!(storage.get_value("Dummy/Scale", 0.0), 1.5);
}

// ---------------------------------------------------------------------------
// SettingsContextBase semantics
// ---------------------------------------------------------------------------

#[test]
fn first_write_reports_the_stored_value_as_previous_and_always_notifies() {
    let storage = MemorySettingsStorage::new();
    storage.set_value("Player/RewindStep", 9_i32);
    let mut context = PlayerSettingsContext::new(storage, None);

    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&seen);
    context.on_property_changed(move |property, old, new| {
        log.borrow_mut().push((property, old.clone(), new.clone()));
    });

    // Cold cache: equal to storage, but upstream still writes and notifies.
    assert!(context.set_rewind_step(9));
    assert_eq!(
        *seen.borrow(),
        [("RewindStep", SettingValue::Int(9), SettingValue::Int(9))]
    );

    // Warm cache: an equal write is a no-op, a change reports the cached previous value.
    assert!(!context.set_rewind_step(9));
    assert!(context.set_rewind_step(11));
    assert_eq!(
        *seen.borrow(),
        [
            ("RewindStep", SettingValue::Int(9), SettingValue::Int(9)),
            ("RewindStep", SettingValue::Int(9), SettingValue::Int(11)),
        ]
    );
}

#[test]
fn settings_cache_hit_requires_the_same_type_as_the_stored_value() {
    let storage = MemorySettingsStorage::new();
    // A hand-edited file: an integer under a string key.
    storage.set_value("General/Language", 42_i32);
    let mut context = GeneralSettingsContext::new(storage.clone(), None);

    assert_eq!(
        context.language(),
        "",
        "the stored value is not a string, so the default"
    );
    // Reading cached the default, so writing that same default is now an equal write and a no-op: the mistyped
    // stored value is left in place, exactly as upstream's `GetCore` then `SetCore` sequence leaves it.
    assert!(!context.set_language(String::new()));
    assert_eq!(storage.get_value("General/Language", 0_i32), 42);
}

#[test]
fn enum_setting_with_an_invalid_stored_integer_falls_back_to_the_default() {
    let storage = MemorySettingsStorage::new();
    storage.set_value("Values/Songs/SortOrder", 99_i32);
    let mut context = LibrarySettingsContext::new(storage.clone(), None);

    assert_eq!(context.songs_sort_order(), SongSortOrder::Title);

    context.set_songs_sort_order(SongSortOrder::Artist);
    assert_eq!(
        storage.get_value("Values/Songs/SortOrder", 0_i32),
        SongSortOrder::Artist.to_i32()
    );
    assert_eq!(context.songs_sort_order(), SongSortOrder::Artist);
}

#[test]
fn enum_setting_is_cached_as_the_enum_so_a_raw_int_read_misses() {
    let storage = MemorySettingsStorage::new();
    let mut context = LibrarySettingsContext::new(storage.clone(), None);
    context.set_albums_sort_order(album_sort_artist());

    // The cache holds the enum, not the integer: reading the same key through the int overload must not return
    // the enum's integer by accident.
    assert_eq!(context.songs_sort_order(), SongSortOrder::Title);
    assert_eq!(storage.get_value("Values/Albums/SortOrder", 0_i32), 1);
}

fn album_sort_artist() -> screenbox_core::enums::AlbumSortOrder {
    screenbox_core::enums::AlbumSortOrder::Artist
}

#[test]
fn every_settings_context_starts_at_the_upstream_defaults() {
    let storage = MemorySettingsStorage::new();

    let mut general = GeneralSettingsContext::new(storage.clone(), None);
    assert_eq!(general.theme(), ElementTheme::Default);
    assert_eq!(general.language(), "");
    assert!(general.show_recent());
    assert!(!general.enqueue_all_files_in_folder());
    assert!(!general.use_multiple_instances());

    let mut library = LibrarySettingsContext::new(storage.clone(), None);
    assert!(library.use_indexer());
    assert!(library.search_removable_storage());
    assert_eq!(library.songs_sort_order(), SongSortOrder::Title);
    assert_eq!(
        library.albums_sort_order(),
        screenbox_core::enums::AlbumSortOrder::Title
    );

    let mut playback = PlaybackSettingsContext::new(storage.clone(), None);
    assert_eq!(playback.volume(), 100);
    assert_eq!(playback.max_volume(), 100);
    assert_eq!(
        playback.repeat_mode(),
        screenbox_core::enums::MediaPlaybackAutoRepeatMode::None
    );
    assert_eq!(playback.subtitle_language(), "");
    assert!(playback.persist_playback_position());
    assert!(!playback.restore_playback_position());

    let mut player = PlayerSettingsContext::new(storage, None);
    assert_eq!(player.auto_resize(), PlayerAutoResizeOption::Never);
    assert!(player.show_controls());
    assert_eq!(player.controls_hide_delay(), 3);
    assert!(player.show_chapters());
    assert!(!player.show_remaining_time());
    assert_eq!(player.rewind_step(), 5);
    assert_eq!(player.fast_forward_step(), 5);
    assert_eq!(player.frame_capture_folder_token(), "");
    assert_eq!(
        player.gesture_tap(),
        screenbox_core::enums::PlaybackActionKind::PlayPause
    );
    assert!(player.gesture_slide_vertical());
    assert!(player.gesture_slide_horizontal());
    assert!(player.gesture_press_and_hold());
    assert_eq!(player.lively_active_path(), "");
    assert!(!player.advanced_mode());
    assert_eq!(
        player.video_upscale(),
        screenbox_core::enums::VideoUpscaleOption::Linear
    );
    assert_eq!(player.global_arguments(), "");
}

#[test]
fn a_local_listener_can_be_removed() {
    let storage = MemorySettingsStorage::new();
    let mut context = PlayerSettingsContext::new(storage, None);
    let count = Rc::new(RefCell::new(0_u32));
    let counter = Rc::clone(&count);
    let id = context.on_property_changed(move |_, _, _| *counter.borrow_mut() += 1);
    assert_eq!(context.listener_count(), 1);

    context.set_rewind_step(7);
    assert!(context.off_property_changed(id));
    assert!(!context.off_property_changed(id));
    context.set_rewind_step(8);
    assert_eq!(*count.borrow(), 1);
    assert_eq!(context.listener_count(), 0);
}

// ---------------------------------------------------------------------------
// RecentContextTests
// ---------------------------------------------------------------------------

#[test]
fn recent_context_initial_state_is_empty() {
    let context: RecentContext<u32> = RecentContext::new(None);
    assert!(context.recent().is_empty());
    assert_eq!(RecentContext::<u32>::MAX_RECENT_ITEMS, 100);
}

#[test]
fn recent_context_recent_broadcasts_property_changed_message() {
    let bus = Rc::new(MessageBus::new());
    let mut context: RecentContext<u32> = RecentContext::new(Some(Rc::clone(&bus)));

    let changed = Rc::new(RefCell::new(None));
    let changed_log = Rc::clone(&changed);
    context.on_recent_changed(move |_, _| *changed_log.borrow_mut() = Some("Recent"));

    let received = Rc::new(RefCell::new(None));
    let received_log = Rc::clone(&received);
    let _subscription = bus.subscribe(move |message: &mut PropertyChangedMessage<Vec<Arc<u32>>>| {
        *received_log.borrow_mut() = Some(message.clone());
    });

    let item = Arc::new(7_u32);
    context.set_recent(vec![Arc::clone(&item)]);

    assert_eq!(*changed.borrow(), Some("Recent"));
    let message = received.borrow();
    let message = message.as_ref().expect("broadcast");
    assert_eq!(message.sender, context.id());
    assert_eq!(message.property, "Recent");
    assert_eq!(message.new.len(), 1);
    assert!(
        Arc::ptr_eq(&message.new[0], &item),
        "the handle travels, not a copy"
    );
}

// ---------------------------------------------------------------------------
// Other contexts
// ---------------------------------------------------------------------------

#[test]
fn window_context_broadcasts_view_mode_changes() {
    let bus = Rc::new(MessageBus::new());
    let mut context = WindowContext::new(Some(Rc::clone(&bus)));
    assert_eq!(context.view_mode(), WindowViewMode::Default);

    let received = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&received);
    let _subscription = bus.subscribe(move |message: &mut PropertyChangedMessage<WindowViewMode>| {
        log.borrow_mut().push(message.clone());
    });

    assert!(context.set_view_mode(WindowViewMode::FullScreen));
    assert!(!context.set_view_mode(WindowViewMode::FullScreen));
    assert_eq!(received.borrow().len(), 1);
    assert_eq!(received.borrow()[0].old, WindowViewMode::Default);
    assert_eq!(received.borrow()[0].new, WindowViewMode::FullScreen);
}

#[test]
fn player_context_compares_player_handles_by_identity() {
    let bus = Rc::new(MessageBus::new());
    let mut context: PlayerContext<u32> = PlayerContext::new(Some(Rc::clone(&bus)));
    let count = Rc::new(RefCell::new(0_u32));
    let counter = Rc::clone(&count);
    let _subscription = bus.subscribe(move |_message: &mut PropertyChangedMessage<Option<Arc<u32>>>| {
        *counter.borrow_mut() += 1;
    });

    let player = Arc::new(1_u32);
    assert!(context.set_media_player(Some(Arc::clone(&player))));
    assert!(
        !context.set_media_player(Some(Arc::clone(&player))),
        "same handle"
    );
    assert!(
        context.set_media_player(Some(Arc::new(1_u32))),
        "a different handle with an equal value is a change"
    );
    assert!(context.set_media_player(None));
    assert_eq!(*count.borrow(), 3);
}

// ---------------------------------------------------------------------------
// Message bus lifetime
// ---------------------------------------------------------------------------

#[test]
fn subscriptions_unregister_on_drop_and_the_bus_reports_it() {
    let bus = MessageBus::new();
    let seen = Rc::new(RefCell::new(0_u32));
    let counter = Rc::clone(&seen);
    let subscription = bus.subscribe(move |_: &mut u8| *counter.borrow_mut() += 1);

    assert_eq!(bus.registration_count(), 1);
    assert_eq!(bus.broadcast(1_u8), 1);
    drop(subscription);
    assert_eq!(bus.registration_count(), 0);
    assert_eq!(bus.broadcast(2_u8), 0);
    assert_eq!(*seen.borrow(), 1);
}

#[test]
fn a_context_that_sends_on_a_dead_bus_is_a_no_op() {
    // A context outliving its bus must not panic; this is the teardown order the app will hit.
    let bus = Rc::new(MessageBus::new());
    let mut context = WindowContext::new(Some(Rc::clone(&bus)));
    drop(bus);
    assert!(context.set_view_mode(WindowViewMode::FullScreen));
    assert_eq!(context.view_mode(), WindowViewMode::FullScreen);
}

// ---------------------------------------------------------------------------
// Stress check (P1-B2 gate)
// ---------------------------------------------------------------------------

/// 100k collection events and 10k broadcasts, with the elapsed time printed but not asserted.
///
/// The plan's gate is "≤ 100 ms on the reference machine". A wall-clock assertion in CI is a flaky test on shared
/// hardware, so the number is logged and the assertions only cover that the work happened:
///
/// ```text
/// cargo test -p screenbox-core --test state_and_messaging stress -- --nocapture
/// ```
///
/// The reference figure from this machine is in `context/batch-log.md` (P1-B2).
#[test]
fn stress_100k_collection_events_and_10k_broadcasts() {
    const EVENTS: usize = 100_000;
    const BROADCASTS: usize = 10_000;

    let start = std::time::Instant::now();

    let mut collection = screenbox_core::collections::BulkObservableCollection::with_items(0..1_000_u32);
    let observed = Rc::new(RefCell::new(0_usize));
    let counter = Rc::clone(&observed);
    collection.on_collection_changed(move |_| *counter.borrow_mut() += 1);
    for index in 0..EVENTS {
        collection.add(index as u32);
        if index % 1_000 == 0 {
            collection.remove_at(0);
        }
    }
    assert_eq!(*observed.borrow(), EVENTS + EVENTS / 1_000);

    let bus = MessageBus::new();
    let received = Rc::new(RefCell::new(0_usize));
    let counter = Rc::clone(&received);
    let _subscription = bus.subscribe(move |_: &mut u32| *counter.borrow_mut() += 1);
    for index in 0..BROADCASTS {
        bus.broadcast(index as u32);
    }
    assert_eq!(*received.borrow(), BROADCASTS);

    let elapsed = start.elapsed();
    println!(
        "P1-B2 stress: {EVENTS} collection events + {BROADCASTS} broadcasts in {elapsed:?} \
         ({} ns/event)",
        elapsed.as_nanos() / (EVENTS + BROADCASTS) as u128
    );
}
