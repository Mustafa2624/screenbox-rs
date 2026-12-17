//! Settings persistence, the descriptor table and the relaunch rule (P3-B3).
//!
//! The contexts themselves are covered in `state_and_messaging.rs`; this file covers the three pieces P3-B3 adds:
//! the JSON file store, the key/type/default table, and `SettingsPageViewModel.CheckForRelaunch`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use screenbox_core::enums::{
    AlbumSortOrder, ElementTheme, MediaPlaybackAutoRepeatMode, PersistedEnum, PlaybackActionKind,
    PlayerAutoResizeOption, SongSortOrder, VideoUpscaleOption,
};
use screenbox_core::settings::{
    ALL_SETTINGS, RelaunchSnapshot, SettingKindName, SettingsContextKind, SettingsFile, relaunch_keys,
};
use screenbox_core::state::{
    GeneralSettingsContext, LibrarySettingsContext, PlaybackSettingsContext, PlayerSettingsContext,
    SettingsStorageExt,
};

// ---------------------------------------------------------------------------
// Temp directories
// ---------------------------------------------------------------------------

/// A directory removed when the test ends (there is no `tempfile` dependency in this crate).
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "screenbox-settings-{label}-{}-{unique}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn settings_path(directory: &TempDir) -> PathBuf {
    directory.join("settings.json")
}

// ---------------------------------------------------------------------------
// SettingsFile
// ---------------------------------------------------------------------------

#[test]
fn a_missing_file_is_empty_storage_and_every_context_reads_its_default() {
    let directory = TempDir::new("missing");
    let store = SettingsFile::open(settings_path(&directory));

    assert!(store.is_empty());
    assert_eq!(store.get_value("Values/Volume", -1), -1);
    assert!(
        !Path::new(&settings_path(&directory)).exists(),
        "opening must not create the file"
    );

    let mut general = GeneralSettingsContext::new(store, None);
    assert_eq!(general.theme(), ElementTheme::Default);
}

#[test]
fn every_supported_value_type_round_trips_through_the_file() {
    let directory = TempDir::new("types");
    let path = settings_path(&directory);

    {
        let store = SettingsFile::open(&path);
        store.set_value("General/ShowRecent", false);
        store.set_value("Values/Volume", 87_i32);
        store.set_value("Dummy/Scale", 0.1_f64);
        store.set_value("Values/GlobalArguments", String::from("-v --no-video"));
        store.set_value("General/Theme", ElementTheme::Dark.to_i32());
    }

    let reloaded = SettingsFile::open(&path);
    assert!(!reloaded.get_value("General/ShowRecent", true));
    assert_eq!(reloaded.get_value("Values/Volume", 100), 87);
    assert_eq!(reloaded.get_value("Dummy/Scale", 1.0), 0.1);
    assert_eq!(
        reloaded.get_value("Values/GlobalArguments", String::new()),
        "-v --no-video"
    );
    assert_eq!(
        reloaded.get_value("General/Theme", ElementTheme::Default.to_i32()),
        ElementTheme::Dark.to_i32()
    );
}

#[test]
fn doubles_round_trip_exactly() {
    let directory = TempDir::new("doubles");
    let path = settings_path(&directory);

    // Values that lose digits under a fixed-precision format; serde_json writes shortest-round-trip.
    let cases = [0.1_f64, 1.0 / 3.0, f64::MIN_POSITIVE, 1e300, -0.0];
    {
        let store = SettingsFile::open(&path);
        for (index, value) in cases.iter().enumerate() {
            store.set_value(&format!("Dummy/{index}"), *value);
        }
    }
    let reloaded = SettingsFile::open(&path);
    for (index, value) in cases.iter().enumerate() {
        let read: f64 = reloaded.get_value(&format!("Dummy/{index}"), 42.0);
        assert_eq!(read.to_bits(), value.to_bits(), "case {index}: {value}");
    }
}

#[test]
fn the_file_is_a_flat_object_with_the_upstream_keys() {
    let directory = TempDir::new("shape");
    let path = settings_path(&directory);

    let store = SettingsFile::open(&path);
    store.set_value("Player/RewindStep", 15_i32);
    store.set_value("General/Language", String::from("en-US"));

    let text = std::fs::read_to_string(&path).expect("read settings file");
    let value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
    let object = value.as_object().expect("a JSON object");
    assert_eq!(object.len(), 2);
    assert_eq!(object["Player/RewindStep"], serde_json::json!(15));
    assert_eq!(object["General/Language"], serde_json::json!("en-US"));
    assert!(text.ends_with('\n'), "the file ends with a newline");
}

#[test]
fn a_write_replaces_the_file_and_leaves_no_temp_file() {
    let directory = TempDir::new("atomic");
    let path = settings_path(&directory);

    let store = SettingsFile::open(&path);
    store.set_value("Values/Volume", 50_i32);
    store.set_value("Values/Volume", 60_i32);

    let entries: Vec<String> = std::fs::read_dir(&directory.path)
        .expect("read dir")
        .map(|entry| entry.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, ["settings.json"], "no temp file is left behind");
    assert_eq!(SettingsFile::open(&path).get_value("Values/Volume", 0), 60);
}

#[test]
fn a_malformed_file_is_quarantined_and_the_store_starts_empty() {
    let directory = TempDir::new("corrupt");
    let path = settings_path(&directory);
    std::fs::write(&path, "{ this is not json").expect("write corrupt file");

    let store = SettingsFile::open(&path);

    assert!(store.is_empty());
    assert_eq!(store.get_value("Values/Volume", 100), 100);
    assert!(!path.exists(), "the corrupt file is moved aside");
    let backup = directory.join("settings.json.corrupt");
    assert!(backup.exists());
    assert_eq!(
        std::fs::read_to_string(&backup).expect("read backup"),
        "{ this is not json"
    );

    // The store is usable: the next write creates a fresh, valid file.
    store.set_value("Values/Volume", 40_i32);
    assert_eq!(SettingsFile::open(&path).get_value("Values/Volume", 0), 40);
}

#[test]
fn a_json_array_is_quarantined_like_malformed_json() {
    let directory = TempDir::new("array");
    let path = settings_path(&directory);
    std::fs::write(&path, "[1, 2, 3]").expect("write array");

    let store = SettingsFile::open(&path);

    assert!(store.is_empty());
    assert!(directory.join("settings.json.corrupt").exists());
}

#[test]
fn a_second_corruption_overwrites_the_previous_backup() {
    let directory = TempDir::new("corrupt-twice");
    let path = settings_path(&directory);
    std::fs::write(directory.join("settings.json.corrupt"), "first").expect("seed backup");
    std::fs::write(&path, "not json either").expect("write corrupt file");

    let store = SettingsFile::open(&path);

    assert!(store.is_empty());
    // POSIX `rename` replaces the destination, which is the same "latest corruption wins" behaviour the database
    // quarantine has; the timestamped name is only for a rename that cannot overwrite.
    assert_eq!(
        std::fs::read_to_string(directory.join("settings.json.corrupt")).expect("read backup"),
        "not json either"
    );
}

#[test]
fn a_backup_that_cannot_be_overwritten_uses_the_timestamped_name() {
    let directory = TempDir::new("corrupt-blocked");
    let path = settings_path(&directory);
    // A directory at the backup path makes `rename` fail, so the timestamped fallback is taken.
    std::fs::create_dir_all(directory.join("settings.json.corrupt")).expect("block the backup name");
    std::fs::write(&path, "not json either").expect("write corrupt file");

    let store = SettingsFile::open(&path);

    assert!(store.is_empty());
    assert!(!path.exists(), "the corrupt file was still moved aside");
    let timestamped: Vec<_> = std::fs::read_dir(&directory.path)
        .expect("read dir")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("settings.json.corrupt.")
        })
        .collect();
    assert_eq!(timestamped.len(), 1);
    assert_eq!(
        std::fs::read_to_string(timestamped[0].path()).expect("read fallback backup"),
        "not json either"
    );
}

#[test]
fn one_wrongly_typed_entry_does_not_reject_the_rest_of_the_file() {
    let directory = TempDir::new("wrong-type");
    let path = settings_path(&directory);
    std::fs::write(
        &path,
        r#"{"Values/Volume": true, "Player/RewindStep": 9, "Dummy/List": [1], "Dummy/Null": null}"#,
    )
    .expect("write settings");

    let store = SettingsFile::open(&path);

    // The volume is a bool, so an i32 read gets the caller's default — upstream's `value is T` rule.
    assert_eq!(store.get_value("Values/Volume", 100), 100);
    // The bool itself is still stored and readable as a bool.
    assert!(store.get_value("Values/Volume", true));
    // The well-typed neighbour is untouched.
    assert_eq!(store.get_value("Player/RewindStep", 0), 9);
    // Arrays and nulls are not settings values at all.
    assert!(!store.contains("Dummy/List"));
    assert!(!store.contains("Dummy/Null"));
}

#[test]
fn a_file_that_cannot_be_read_falls_back_to_defaults_without_quarantining() {
    let directory = TempDir::new("unreadable");
    let path = settings_path(&directory);
    std::fs::create_dir_all(&path).expect("a directory where the file should be");

    let store = SettingsFile::open(&path);

    assert!(store.is_empty());
    assert!(path.is_dir(), "a read failure is not treated as corruption");
}

#[test]
fn an_out_of_range_integer_does_not_break_the_other_keys() {
    let directory = TempDir::new("big-int");
    let path = settings_path(&directory);
    std::fs::write(&path, r#"{"Dummy/Big": 4294967296, "Values/Volume": 30}"#).expect("write settings");

    let store = SettingsFile::open(&path);

    // Wider than i32: it is kept (so a rewrite does not silently drop it) but never reads as the i32 the contexts
    // ask for, and it does not take the rest of the file down with it.
    assert!(store.contains("Dummy/Big"));
    assert_eq!(store.get_value("Dummy/Big", 0_i32), 0);
    assert_eq!(store.get_value("Values/Volume", 0), 30);
}

#[test]
fn contexts_share_one_file_and_see_each_others_writes() {
    let directory = TempDir::new("shared");
    let path = settings_path(&directory);

    let first = SettingsFile::open(&path);
    let mut player = PlayerSettingsContext::new(first.clone(), None);
    player.set_rewind_step(20);

    // A second handle over the same file (what a relaunch would open) reads the persisted value.
    let second = SettingsFile::open(&path);
    let mut reloaded = PlayerSettingsContext::new(second, None);
    assert_eq!(reloaded.rewind_step(), 20);

    // And a write through the first handle is visible to the second one's in-memory map only if it was opened
    // after the write; the contract is per-handle snapshot plus immediate persist, like UWP's container.
    player.set_rewind_step(25);
    assert_eq!(SettingsFile::open(&path).get_value("Player/RewindStep", 0), 25);
    assert_eq!(reloaded.rewind_step(), 20, "the older handle keeps its snapshot");
}

#[test]
fn a_settings_file_written_by_the_contexts_reloads_into_the_same_values() {
    let directory = TempDir::new("contexts");
    let path = settings_path(&directory);

    {
        let store = SettingsFile::open(&path);
        let mut general = GeneralSettingsContext::new(store.clone(), None);
        let mut library = LibrarySettingsContext::new(store.clone(), None);
        let mut playback = PlaybackSettingsContext::new(store.clone(), None);
        let mut player = PlayerSettingsContext::new(store, None);

        general.set_theme(ElementTheme::Light);
        general.set_language(String::from("en-US"));
        general.set_show_recent(false);
        library.set_songs_sort_order(SongSortOrder::Artist);
        library.set_albums_sort_order(AlbumSortOrder::Year);
        playback.set_volume(75);
        playback.set_repeat_mode(MediaPlaybackAutoRepeatMode::List);
        player.set_auto_resize(PlayerAutoResizeOption::Always);
        player.set_video_upscale(VideoUpscaleOption::Super);
        player.set_gesture_tap(PlaybackActionKind::PreviousChapter);
        player.set_global_arguments(String::from("-v"));
    }

    let store = SettingsFile::open(&path);
    assert_eq!(store.len(), 11, "only the written keys are persisted");
    let mut general = GeneralSettingsContext::new(store.clone(), None);
    let mut library = LibrarySettingsContext::new(store.clone(), None);
    let mut playback = PlaybackSettingsContext::new(store.clone(), None);
    let mut player = PlayerSettingsContext::new(store, None);

    assert_eq!(general.theme(), ElementTheme::Light);
    assert_eq!(general.language(), "en-US");
    assert!(!general.show_recent());
    assert_eq!(library.songs_sort_order(), SongSortOrder::Artist);
    assert_eq!(library.albums_sort_order(), AlbumSortOrder::Year);
    assert_eq!(playback.volume(), 75);
    assert_eq!(playback.repeat_mode(), MediaPlaybackAutoRepeatMode::List);
    assert_eq!(player.auto_resize(), PlayerAutoResizeOption::Always);
    assert_eq!(player.video_upscale(), VideoUpscaleOption::Super);
    assert_eq!(player.gesture_tap(), PlaybackActionKind::PreviousChapter);
    assert_eq!(player.global_arguments(), "-v");
}

#[test]
fn an_enum_key_stored_as_an_invalid_integer_falls_back_to_the_property_default() {
    let directory = TempDir::new("bad-enum");
    let path = settings_path(&directory);
    std::fs::write(&path, r#"{"Player/AutoResize": 99}"#).expect("write settings");

    let mut player = PlayerSettingsContext::new(SettingsFile::open(&path), None);
    assert_eq!(player.auto_resize(), PlayerAutoResizeOption::Never);
}

// ---------------------------------------------------------------------------
// Descriptor table
// ---------------------------------------------------------------------------

#[test]
fn the_descriptor_table_lists_every_upstream_key_once() {
    // 5 general + 4 library + 6 playback + 20 player = 35, matching the four C# contexts.
    assert_eq!(ALL_SETTINGS.len(), 35);

    let mut keys: Vec<&str> = ALL_SETTINGS.iter().map(|setting| setting.key).collect();
    keys.sort_unstable();
    let count = keys.len();
    keys.dedup();
    assert_eq!(keys.len(), count, "no key appears twice");

    let mut properties: Vec<&str> = ALL_SETTINGS.iter().map(|setting| setting.property).collect();
    properties.sort_unstable();
    let count = properties.len();
    properties.dedup();
    assert_eq!(properties.len(), count, "no property appears twice");

    let per_context = |kind: SettingsContextKind| {
        ALL_SETTINGS
            .iter()
            .filter(|setting| setting.context == kind)
            .count()
    };
    assert_eq!(per_context(SettingsContextKind::General), 5);
    assert_eq!(per_context(SettingsContextKind::Library), 4);
    assert_eq!(per_context(SettingsContextKind::Playback), 6);
    assert_eq!(per_context(SettingsContextKind::Player), 20);
}

#[test]
fn the_descriptor_keys_are_exactly_the_ones_the_contexts_read_and_write() {
    // Every context is driven through its accessors and the key each one touches is read back from storage; the
    // set of touched keys must equal the table's.
    let directory = TempDir::new("descriptor-parity");
    let store = SettingsFile::open(settings_path(&directory));

    let mut general = GeneralSettingsContext::new(store.clone(), None);
    general.set_theme(ElementTheme::Dark);
    general.set_language(String::from("en-US"));
    general.set_show_recent(false);
    general.set_enqueue_all_files_in_folder(true);
    general.set_use_multiple_instances(true);

    let mut library = LibrarySettingsContext::new(store.clone(), None);
    library.set_use_indexer(false);
    library.set_search_removable_storage(false);
    library.set_songs_sort_order(SongSortOrder::Album);
    library.set_albums_sort_order(AlbumSortOrder::Artist);

    let mut playback = PlaybackSettingsContext::new(store.clone(), None);
    playback.set_volume(50);
    playback.set_max_volume(125);
    playback.set_repeat_mode(MediaPlaybackAutoRepeatMode::Track);
    playback.set_subtitle_language(String::from("en"));
    playback.set_persist_playback_position(false);
    playback.set_restore_playback_position(true);

    let mut player = PlayerSettingsContext::new(store.clone(), None);
    player.set_auto_resize(PlayerAutoResizeOption::OnLaunch);
    player.set_show_controls(false);
    player.set_controls_hide_delay(5);
    player.set_show_chapters(false);
    player.set_show_remaining_time(true);
    player.set_rewind_step(10);
    player.set_fast_forward_step(15);
    player.set_frame_capture_folder_token(String::from("token"));
    player.set_gesture_tap(PlaybackActionKind::PlayPause);
    player.set_gesture_swipe_up(PlaybackActionKind::IncreaseVolume);
    player.set_gesture_swipe_down(PlaybackActionKind::DecreaseVolume);
    player.set_gesture_swipe_left(PlaybackActionKind::Rewind);
    player.set_gesture_swipe_right(PlaybackActionKind::FastForward);
    player.set_gesture_slide_vertical(false);
    player.set_gesture_slide_horizontal(false);
    player.set_gesture_press_and_hold(false);
    player.set_lively_active_path(String::from("wallpaper.mp4"));
    player.set_advanced_mode(true);
    player.set_video_upscale(VideoUpscaleOption::Point);
    player.set_global_arguments(String::from("-v"));

    let text = std::fs::read_to_string(settings_path(&directory)).expect("read settings");
    let value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
    let mut written: Vec<&str> = value
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    written.sort_unstable();

    let mut expected: Vec<&str> = ALL_SETTINGS.iter().map(|setting| setting.key).collect();
    expected.sort_unstable();
    assert_eq!(written, expected);
}

#[test]
fn the_descriptor_table_covers_every_context_property() {
    // Spot-check the property names that the descriptors rename (upstream property name ≠ key segment), plus the
    // counts, so a property renamed in the contexts without the table failing is caught.
    let property = |key: &str| {
        ALL_SETTINGS
            .iter()
            .find(|setting| setting.key == key)
            .unwrap_or_else(|| panic!("{key} is missing from the table"))
            .property
    };
    assert_eq!(property("General/EnqueueAllInFolder"), "EnqueueAllFilesInFolder");
    assert_eq!(property("Advanced/MultipleInstances"), "UseMultipleInstances");
    assert_eq!(property("Advanced/IsEnabled"), "AdvancedMode");
    assert_eq!(property("Player/Lively/Path"), "LivelyActivePath");
    assert_eq!(property("Values/Songs/SortOrder"), "SongsSortOrder");
}

#[test]
fn the_descriptor_kinds_match_the_storage_types_the_contexts_write() {
    let kind = |key: &str| {
        ALL_SETTINGS
            .iter()
            .find(|setting| setting.key == key)
            .unwrap_or_else(|| panic!("{key} is missing from the table"))
            .kind
    };
    assert_eq!(kind("General/ShowRecent"), SettingKindName::Bool);
    assert_eq!(kind("Values/Volume"), SettingKindName::Int);
    assert_eq!(kind("General/Language"), SettingKindName::String);
    assert_eq!(kind("General/Theme"), SettingKindName::Enum("ElementTheme"));
    assert_eq!(
        kind("Values/RepeatMode"),
        SettingKindName::Enum("MediaPlaybackAutoRepeatMode")
    );
    assert_eq!(
        kind("Player/Gesture/Tap"),
        SettingKindName::Enum("PlaybackActionKind")
    );
    assert_eq!(
        kind("Player/AutoResize"),
        SettingKindName::Enum("PlayerAutoResizeOption")
    );
    assert_eq!(
        kind("Advanced/VideoUpscale"),
        SettingKindName::Enum("VideoUpscaleOption")
    );

    // `as_str` is what a settings dump or UI help uses; keep it stable.
    assert_eq!(SettingKindName::Bool.as_str(), "bool");
    assert_eq!(SettingKindName::Int.as_str(), "i32");
    assert_eq!(SettingKindName::Double.as_str(), "f64");
    assert_eq!(SettingKindName::String.as_str(), "string");
    assert_eq!(SettingKindName::Enum("ElementTheme").as_str(), "enum");
}

#[test]
fn only_the_four_relaunch_inputs_are_flagged() {
    let mut keys = relaunch_keys();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "Advanced/IsEnabled",
            "Advanced/VideoUpscale",
            "General/Language",
            "Values/GlobalArguments"
        ]
    );
}

// ---------------------------------------------------------------------------
// Relaunch rule (SettingsPageViewModel.CheckForRelaunch)
// ---------------------------------------------------------------------------

fn snapshot(language: &str, advanced: bool, upscale: i32, arguments: &str) -> RelaunchSnapshot {
    RelaunchSnapshot::capture(language, advanced, upscale, arguments)
}

#[test]
fn an_unchanged_settings_page_does_not_ask_for_a_relaunch() {
    let initial = snapshot("", false, 0, "");
    assert!(!initial.relaunch_required(&snapshot("", false, 0, "")));
}

#[test]
fn changing_the_language_or_the_upscaler_always_asks_for_a_relaunch() {
    let initial = snapshot("", false, 0, "");
    assert!(initial.relaunch_required(&snapshot("fr-FR", false, 0, "")));
    assert!(initial.relaunch_required(&snapshot("", false, 2, "")));
    // Both, from a non-default baseline.
    let initial = snapshot("en-US", true, 1, "-v");
    assert!(initial.relaunch_required(&snapshot("de-DE", true, 1, "-v")));
    assert!(initial.relaunch_required(&snapshot("en-US", true, 0, "-v")));
}

#[test]
fn enabling_advanced_mode_prompts_only_when_arguments_are_set() {
    let initial = snapshot("", false, 0, "");
    // On, no arguments: nothing libvlc needs at startup, so no prompt.
    assert!(!initial.relaunch_required(&snapshot("", true, 0, "")));
    // On with arguments: they have to be passed to libvlc at creation.
    assert!(initial.relaunch_required(&snapshot("", true, 0, "--no-video")));
}

#[test]
fn disabling_advanced_mode_prompts_when_arguments_were_set_or_removed() {
    let with_arguments = snapshot("", true, 0, "--no-video");
    // Off while arguments remain: libvlc must stop receiving them.
    assert!(with_arguments.relaunch_required(&snapshot("", false, 0, "--no-video")));

    // Off after the arguments were cleared in the same visit: the running libvlc still has them.
    assert!(with_arguments.relaunch_required(&snapshot("", false, 0, "")));

    // Off with no arguments before or after is not a prompt — upstream's `whenOff` requires either a removal or
    // arguments still set.
    let idle = snapshot("", true, 0, "");
    assert!(!idle.relaunch_required(&snapshot("", false, 0, "")));
}

#[test]
fn editing_arguments_prompts_only_while_advanced_mode_is_on() {
    let advanced = snapshot("", true, 0, "-v");
    assert!(advanced.relaunch_required(&snapshot("", true, 0, "-vv")));

    let simple = snapshot("", false, 0, "");
    // Arguments cannot be edited with advanced mode off in the UI; if they change anyway, the rule ignores them
    // exactly as upstream's `whenOnAndChanged = AdvancedMode && argsChanged` does.
    assert!(!simple.relaunch_required(&snapshot("", false, 0, "-v")));
}
