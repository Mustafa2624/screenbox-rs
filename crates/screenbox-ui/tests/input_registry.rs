//! P6-B3 accelerator registry fixture diff, dispatch precedence, repeat policy and OSD tests.

use screenbox_ui::icons::Icon;
use screenbox_ui::input::accelerators::{
    PLAY_PAUSE_HOLD_DELAY_MS, PlayPauseHold, REGISTRY, dispatch, spec_by_id,
};
use screenbox_ui::input::actions::{
    EnabledCondition, InputAction, InputContext, InputDevice, InputEvent, InputScope, OsdKind, OsdMessage,
};
use screenbox_ui::input::gestures::is_touchpad_delta_at;
use screenbox_ui::input::keyboard::{KeyCode, KeyModifiers};
use serde_json::Value;

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/accelerators.json")).expect("fixture json")
}

fn action_fixture_name(action: InputAction) -> String {
    match action {
        InputAction::TogglePane => "TogglePane".into(),
        InputAction::FocusSearch => "FocusSearch".into(),
        InputAction::Back => "Back".into(),
        InputAction::NavigateHome => "NavigateHome".into(),
        InputAction::NavigateMusic => "NavigateMusic".into(),
        InputAction::NavigateVideos => "NavigateVideos".into(),
        InputAction::NavigateNetwork => "NavigateNetwork".into(),
        InputAction::NavigateQueue => "NavigateQueue".into(),
        InputAction::NavigatePlaylists => "NavigatePlaylists".into(),
        InputAction::NavigateSettings => "NavigateSettings".into(),
        InputAction::PlayPause => "PlayPause".into(),
        InputAction::PlayPauseHold => "PlayPauseHold".into(),
        InputAction::PreviousTrack => "PreviousTrack".into(),
        InputAction::NextTrack => "NextTrack".into(),
        InputAction::ToggleMute => "ToggleMute".into(),
        InputAction::ToggleShuffle => "ToggleShuffle".into(),
        InputAction::ToggleRepeat => "ToggleRepeat".into(),
        InputAction::ToggleSubtitle => "ToggleSubtitle".into(),
        InputAction::CycleSubtitleForward => "CycleSubtitleForward".into(),
        InputAction::CycleSubtitleBackward => "CycleSubtitleBackward".into(),
        InputAction::ToggleCompactOverlay => "ToggleCompactOverlay".into(),
        InputAction::ToggleFullscreen => "ToggleFullscreen".into(),
        InputAction::OpenFiles => "OpenFiles".into(),
        InputAction::Properties => "Properties".into(),
        InputAction::SaveFrame => "SaveFrame".into(),
        InputAction::Cast => "Cast".into(),
        InputAction::VolumeUp => "VolumeUp".into(),
        InputAction::VolumeDown => "VolumeDown".into(),
        InputAction::SeekBackward => "SeekBackward".into(),
        InputAction::SeekBackwardDouble => "SeekBackwardDouble".into(),
        InputAction::SeekBackwardSlow => "SeekBackwardSlow".into(),
        InputAction::SeekForward => "SeekForward".into(),
        InputAction::SeekForwardDouble => "SeekForwardDouble".into(),
        InputAction::SeekForwardSlow => "SeekForwardSlow".into(),
        InputAction::RewindStep => "RewindStep".into(),
        InputAction::FastForwardStep => "FastForwardStep".into(),
        InputAction::FrameStepBackward => "FrameStepBackward".into(),
        InputAction::FrameStepForward => "FrameStepForward".into(),
        InputAction::RateUp => "RateUp".into(),
        InputAction::RateDown => "RateDown".into(),
        InputAction::ResizeGrow => "ResizeGrow".into(),
        InputAction::ResizeShrink => "ResizeShrink".into(),
        InputAction::Resize50Percent => "Resize50Percent".into(),
        InputAction::Resize100Percent => "Resize100Percent".into(),
        InputAction::Resize150Percent => "Resize150Percent".into(),
        InputAction::ResizeFit => "ResizeFit".into(),
        InputAction::SeekPercent(n) => format!("SeekPercent({n})"),
        InputAction::SeekStart => "SeekStart".into(),
        InputAction::SeekEnd => "SeekEnd".into(),
        InputAction::EscapePlayer => "EscapePlayer".into(),
        InputAction::RestorePlayer => "RestorePlayer".into(),
        InputAction::MinimizePlayer => "MinimizePlayer".into(),
        InputAction::ShowPlayQueue => "ShowPlayQueue".into(),
        InputAction::ShowPlayerMenu => "ShowPlayerMenu".into(),
        InputAction::HidePlayerControls => "HidePlayerControls".into(),
        InputAction::TogglePlayer => "TogglePlayer".into(),
        InputAction::SelectAll => "SelectAll".into(),
        InputAction::DeleteSelection => "DeleteSelection".into(),
        InputAction::ClearSelection => "ClearSelection".into(),
        InputAction::OpenInFileExplorer => "OpenInFileExplorer".into(),
    }
}

#[test]
fn extracted_fixture_accounts_for_all_81_declarations_and_matches_registry() {
    let fixture = fixture();
    assert_eq!(
        fixture["xaml_count"].as_u64(),
        Some(80),
        "80 active XAML declarations"
    );
    assert_eq!(
        fixture["xaml_grep_count"].as_u64(),
        Some(81),
        "81 <KeyboardAccelerator occurrences (one is commented out upstream)"
    );
    let commented = fixture["commented"].as_array().expect("commented array");
    assert_eq!(commented.len(), 1);
    assert_eq!(
        commented[0]["source"].as_str(),
        Some("Screenbox/Controls/PlayerControls.xaml:371")
    );
    assert_eq!(commented[0]["key"].as_str(), Some("Space"));
    assert!(
        commented[0]["note"]
            .as_str()
            .unwrap_or("")
            .contains("player.space_hold")
    );

    let xaml = fixture["xaml"].as_array().expect("xaml array");
    let code_behind = fixture["code_behind"].as_array().expect("code behind array");
    assert_eq!(xaml.len(), 80);
    assert_eq!(code_behind.len(), 16);
    assert_eq!(REGISTRY.len(), 96, "80 XAML + 16 code-behind registry entries");

    let mut seen_ids = std::collections::BTreeSet::new();
    let rows = xaml
        .iter()
        .map(|row| (row, false))
        .chain(code_behind.iter().map(|row| (row, true)));
    for (row, expected_code_behind) in rows {
        let id = row["id"].as_str().expect("id");
        assert!(seen_ids.insert(id.to_owned()), "duplicate fixture id {id}");
        let spec = spec_by_id(id).unwrap_or_else(|| panic!("missing registry spec {id}"));
        assert_eq!(spec.source, row["source"].as_str().unwrap(), "{id} source");
        assert_eq!(
            spec.modifiers,
            KeyModifiers::from_xaml(row["modifiers"].as_str().unwrap_or("")),
            "{id} modifiers"
        );
        assert_eq!(
            Some(spec.key),
            KeyCode::from_xaml(row["key"].as_str().unwrap()),
            "{id} key"
        );
        assert_eq!(
            format!("{:?}", spec.scope),
            row["scope"].as_str().unwrap(),
            "{id} scope"
        );
        assert_eq!(
            action_fixture_name(spec.action),
            row["action"].as_str().unwrap(),
            "{id} action"
        );
        assert_eq!(
            format!("{:?}", spec.enabled),
            row["enabled"].as_str().unwrap(),
            "{id} enabled"
        );
        assert_eq!(
            format!("{:?}", spec.repeat),
            row["repeat"].as_str().unwrap(),
            "{id} repeat"
        );
        let label = spec.label_key.map(|key| format!("{key:?}"));
        assert_eq!(label.as_deref(), row["label_key"].as_str(), "{id} label_key");
        assert_eq!(
            spec.display_override,
            row["display_override"].as_str(),
            "{id} display_override"
        );
        assert_eq!(spec.code_behind, expected_code_behind, "{id} code_behind flag");
    }
    // Every registry entry is covered by the fixture.
    for spec in REGISTRY {
        assert!(
            seen_ids.contains(spec.id),
            "registry id {} missing from fixture",
            spec.id
        );
    }
    // The commented Space declaration is handled by the code-behind PlayerPage preview hold.
    let space = spec_by_id("player.space_hold").expect("space hold spec");
    assert_eq!(space.key, KeyCode::Space);
    assert_eq!(space.action, InputAction::PlayPauseHold);
}

fn context_for(spec: &screenbox_ui::input::AcceleratorSpec) -> InputContext {
    let mut ctx = InputContext::default();
    if spec.scope == InputScope::Popup {
        ctx.menu_open = true;
    }
    if spec.scope == InputScope::Dialog {
        ctx.dialog_open = true;
    }
    match spec.enabled {
        EnabledCondition::Always => {}
        EnabledCondition::MediaPresent => ctx.media_present = true,
        EnabledCondition::PlayerVisible => {
            ctx.player_visible = true;
            ctx.media_present = true;
            ctx.active_item = true;
            ctx.can_seek = true;
        }
        EnabledCondition::PlayerVisibleAndMedia => {
            ctx.player_visible = true;
            ctx.media_present = true;
            ctx.active_item = true;
            ctx.can_seek = true;
        }
        EnabledCondition::PlayerVisibleNotCompact => {
            ctx.player_visible = true;
            ctx.media_present = true;
            ctx.active_item = true;
            ctx.can_seek = true;
        }
        EnabledCondition::PlayerVisiblePausedCanSeek => {
            ctx.player_visible = true;
            ctx.media_present = true;
            ctx.active_item = true;
            ctx.paused = true;
            ctx.can_seek = true;
        }
        EnabledCondition::PlayerVisibleMinimal => {
            ctx.player_visible = true;
            ctx.player_minimal = true;
            ctx.media_present = true;
        }
        EnabledCondition::PlayerVisibleFullscreen => {
            ctx.player_visible = true;
            ctx.player_fullscreen = true;
            ctx.media_present = true;
        }
        EnabledCondition::PlayerVisibleDefaultControls => {
            ctx.player_visible = true;
            ctx.controls_visible = true;
            ctx.media_present = true;
        }
        EnabledCondition::ActiveItem => {
            ctx.active_item = true;
            ctx.media_present = true;
            ctx.player_visible = true;
            ctx.controls_visible = true;
        }
        EnabledCondition::ActiveItemAndMedia => {
            ctx.active_item = true;
            ctx.media_present = true;
        }
        EnabledCondition::MediaPresentNotCompactFullscreen => {
            ctx.media_present = true;
            ctx.active_item = true;
        }
        EnabledCondition::SubtitleSingleTrack => {
            ctx.player_visible = true;
            ctx.subtitle_tracks = 1;
        }
        EnabledCondition::SelectionRemoveVisible => {
            ctx.selection_visible = true;
            ctx.selection_remove_visible = true;
        }
        EnabledCondition::SelectionVisible => ctx.selection_visible = true,
        EnabledCondition::ListHasItems => ctx.list_has_items = true,
        EnabledCondition::MoreMenuOpen => {
            ctx.more_menu_open = true;
            ctx.menu_open = true;
        }
        EnabledCondition::MediaMenuOpenWithLocation => {
            ctx.media_menu_open = true;
            ctx.has_file_location = true;
            ctx.menu_open = true;
        }
        EnabledCondition::PlaylistDeleteMenuOpen => {
            ctx.playlist_delete_menu_open = true;
            ctx.menu_open = true;
        }
        EnabledCondition::QueueNonEmpty => ctx.queue_nonempty = true,
        EnabledCondition::QueueNonEmptyAndPlayerVisible => {
            ctx.queue_nonempty = true;
            ctx.player_visible = true;
        }
        EnabledCondition::QueueNonEmptyAndPlayerOrNavExpanded => {
            ctx.queue_nonempty = true;
            ctx.nav_expanded = true;
        }
    }
    ctx
}

#[test]
fn every_registry_entry_dispatches_its_typed_action_when_enabled() {
    for spec in REGISTRY {
        let ctx = context_for(spec);
        let event = InputEvent {
            key: spec.key,
            modifiers: spec.modifiers,
            pressed: true,
            repeat: false,
            device: if spec.key.display().starts_with("Gamepad") {
                InputDevice::Gamepad
            } else {
                InputDevice::Keyboard
            },
        };
        let dispatched = dispatch(&event, &ctx)
            .unwrap_or_else(|| panic!("{} ({:?}) did not dispatch", spec.id, spec.action));
        assert_eq!(
            dispatched.action, spec.action,
            "{} dispatched {:?}, expected {:?}",
            spec.id, dispatched.action, spec.action
        );
        assert_eq!(
            dispatched.spec.scope, spec.scope,
            "{} selected wrong scope {:?}",
            spec.id, dispatched.spec.scope
        );
    }
}

#[test]
fn precedence_dialog_menu_text_input_and_ime() {
    // Dialog blocks all shell/player shortcuts.
    let mut ctx = InputContext {
        dialog_open: true,
        player_visible: true,
        active_item: true,
        media_present: true,
        ..InputContext::default()
    };
    assert!(
        dispatch(
            &InputEvent::press_with(KeyCode::Letter('E'), KeyModifiers::CTRL),
            &ctx
        )
        .is_none()
    );
    assert!(dispatch(&InputEvent::press(KeyCode::Letter('P')), &ctx).is_none());
    ctx.dialog_open = false;
    assert_eq!(
        dispatch(
            &InputEvent::press_with(KeyCode::Letter('E'), KeyModifiers::CTRL),
            &ctx
        )
        .map(|d| d.action),
        Some(InputAction::TogglePane)
    );

    // Open menu only allows popup entries; shell shortcuts are blocked, menu-item mirrors fire.
    ctx.menu_open = true;
    assert!(
        dispatch(
            &InputEvent::press_with(KeyCode::Letter('E'), KeyModifiers::CTRL),
            &ctx
        )
        .is_none()
    );
    ctx.more_menu_open = true;
    let full = dispatch(&InputEvent::press(KeyCode::Letter('F')), &ctx).expect("menu F");
    assert_eq!(full.spec.id, "more.fullscreen_f");
    assert_eq!(full.action, InputAction::ToggleFullscreen);
    ctx.menu_open = false;
    ctx.more_menu_open = false;
    let full = dispatch(&InputEvent::press(KeyCode::Letter('F')), &ctx).expect("player F");
    assert_eq!(full.spec.id, "player.fullscreen_button_f");

    // Text input: bare keys blocked, Ctrl and function keys survive, IME blocks everything.
    ctx.focused_text_input = true;
    assert!(dispatch(&InputEvent::press(KeyCode::Letter('F')), &ctx).is_none());
    assert!(dispatch(&InputEvent::press(KeyCode::Space), &ctx).is_none());
    assert!(dispatch(&InputEvent::press(KeyCode::Delete), &ctx).is_none());
    assert_eq!(
        dispatch(
            &InputEvent::press_with(KeyCode::Letter('H'), KeyModifiers::CTRL),
            &ctx
        )
        .map(|d| d.action),
        Some(InputAction::NavigateHome)
    );
    assert_eq!(
        dispatch(&InputEvent::press(KeyCode::Function(11)), &ctx).map(|d| d.action),
        Some(InputAction::ToggleFullscreen)
    );
    ctx.ime_composing = true;
    assert!(
        dispatch(
            &InputEvent::press_with(KeyCode::Letter('E'), KeyModifiers::CTRL),
            &ctx
        )
        .is_none()
    );
}

#[test]
fn disabled_conditions_block_action_and_osd() {
    let ctx = InputContext::default();
    assert!(dispatch(&InputEvent::press(KeyCode::Letter('P')), &ctx).is_none());
    assert!(
        dispatch(
            &InputEvent::press_with(KeyCode::Letter('S'), KeyModifiers::CTRL),
            &ctx
        )
        .is_none()
    );
    assert!(dispatch(&InputEvent::press(KeyCode::Delete), &ctx).is_none());
    let media_menu = InputContext {
        menu_open: true,
        media_menu_open: true,
        ..ctx
    };
    assert!(dispatch(&InputEvent::press(KeyCode::Function(3)), &media_menu).is_none());
    let with_location = InputContext {
        has_file_location: true,
        ..media_menu
    };
    assert_eq!(
        dispatch(&InputEvent::press(KeyCode::Function(3)), &with_location).map(|d| d.action),
        Some(InputAction::OpenInFileExplorer)
    );
    // Gamepad on the shell requires a non-empty queue.
    assert!(dispatch(&InputEvent::gamepad(KeyCode::GamepadX), &ctx).is_none());
    let queue = InputContext {
        queue_nonempty: true,
        ..ctx
    };
    assert_eq!(
        dispatch(&InputEvent::gamepad(KeyCode::GamepadX), &queue).map(|d| d.action),
        Some(InputAction::PlayPause)
    );
    // Paused player permits frame stepping only with can_seek.
    let paused = InputContext {
        player_visible: true,
        paused: true,
        can_seek: false,
        ..ctx
    };
    assert!(dispatch(&InputEvent::press(KeyCode::OemPeriod), &paused).is_none());
    let seekable = InputContext {
        can_seek: true,
        ..paused
    };
    assert_eq!(
        dispatch(&InputEvent::press(KeyCode::OemPeriod), &seekable).map(|d| d.action),
        Some(InputAction::FrameStepForward)
    );
}

#[test]
fn repeat_policy_matches_the_table() {
    let ctx = InputContext {
        player_visible: true,
        controls_visible: true,
        active_item: true,
        media_present: true,
        can_seek: true,
        ..InputContext::default()
    };
    // P (play/pause) ignores auto-repeat; volume/seek/rate/resize repeat.
    assert!(dispatch(&InputEvent::press(KeyCode::Letter('P')).repeat(), &ctx).is_none());
    assert!(
        dispatch(
            &InputEvent::press_with(KeyCode::Letter('P'), KeyModifiers::SHIFT).repeat(),
            &ctx
        )
        .is_none()
    );
    assert_eq!(
        dispatch(&InputEvent::press(KeyCode::OemPlus).repeat(), &ctx).map(|d| d.action),
        Some(InputAction::VolumeUp)
    );
    assert_eq!(
        dispatch(&InputEvent::press(KeyCode::Left).repeat(), &ctx).map(|d| d.action),
        Some(InputAction::SeekBackward)
    );
    assert!(
        dispatch(&InputEvent::press(KeyCode::Function(11)).repeat(), &ctx).is_none(),
        "fullscreen toggle ignores auto-repeat"
    );
    assert!(dispatch(&InputEvent::press(KeyCode::Escape).repeat(), &ctx).is_none());
    // Rate repeat is allowed.
    assert_eq!(
        dispatch(
            &InputEvent::press_with(KeyCode::OemPeriod, KeyModifiers::SHIFT).repeat(),
            &ctx
        )
        .map(|d| d.action),
        Some(InputAction::RateUp)
    );
}

#[test]
fn mirrored_shortcuts_dispatch_once_and_space_hold_state_machine() {
    // Ctrl+F is mirrored on NavigationViewEx and the AutoSuggestBox; one dispatch yields FocusSearch.
    let ctx = InputContext::default();
    let ctrl_f = dispatch(
        &InputEvent::press_with(KeyCode::Letter('F'), KeyModifiers::CTRL),
        &ctx,
    )
    .expect("Ctrl+F");
    assert_eq!(ctrl_f.action, InputAction::FocusSearch);
    let ctrl_f_matches = REGISTRY
        .iter()
        .filter(|spec| spec.key == KeyCode::Letter('F') && spec.modifiers == KeyModifiers::CTRL)
        .count();
    assert_eq!(ctrl_f_matches, 2, "mirrored Ctrl+F declarations exist");

    // P/K toggle immediately; Space preview press/release goes through the hold state machine.
    let mut player = InputContext {
        player_visible: true,
        controls_visible: true,
        active_item: true,
        media_present: true,
        playing: true,
        gesture_press_and_hold: true,
        ..InputContext::default()
    };
    assert_eq!(
        dispatch(&InputEvent::press(KeyCode::Letter('P')), &player).map(|d| d.action),
        Some(InputAction::PlayPause)
    );
    assert_eq!(
        dispatch(&InputEvent::press(KeyCode::Space), &player).map(|d| d.action),
        Some(InputAction::PlayPauseHold)
    );
    let _ = &mut player;

    let mut hold = PlayPauseHold::new();
    // Short press (< 500 ms): toggle once on release, no rate change.
    let pressed = hold.press(1_000, true, true, 1.0);
    assert!(!pressed.toggle_play_pause && pressed.set_rate.is_none());
    assert!(hold.is_pending());
    let tick = hold.tick(1_400, 1.0);
    assert_eq!(tick, screenbox_ui::input::HoldOutcome::default());
    let released = hold.release(1_400, 1.0);
    assert!(released.toggle_play_pause, "released before delay toggles once");
    assert!(released.osd.is_none());
    hold.release(1_400, 1.0);
    assert!(
        !hold.release(1_400, 1.0).toggle_play_pause,
        "a second release does nothing"
    );

    // Hold past 500 ms: switch to 2.0x with infinite RateUp; release restores 1.0x with RateDown.
    let _ = hold.press(2_000, true, true, 1.0);
    let before = hold.tick(2_000 + PLAY_PAUSE_HOLD_DELAY_MS - 1, 1.0);
    assert_eq!(before.set_rate, None);
    let started = hold.tick(2_000 + PLAY_PAUSE_HOLD_DELAY_MS, 1.0);
    assert_eq!(started.set_rate, Some(2.0));
    let osd = started.osd.expect("rate up osd");
    assert_eq!(osd.kind, OsdKind::RateUp);
    assert!(osd.infinite);
    assert!(hold.is_holding());
    let released = hold.release(3_000, 2.0);
    assert_eq!(released.set_rate, Some(1.0));
    let osd = released.osd.expect("rate down osd");
    assert_eq!(osd.kind, OsdKind::RateDown);
    assert!(!osd.infinite);
    assert!(!hold.is_holding());

    // Holding at >= 2.0x uses 4.0x, and cancel restores like release.
    let _ = hold.press(4_000, true, true, 2.5);
    let started = hold.tick(4_500, 2.5);
    assert_eq!(started.set_rate, Some(4.0));
    let canceled = hold.cancel(4.0);
    assert_eq!(canceled.set_rate, Some(2.5));
    assert_eq!(canceled.osd.map(|osd| osd.kind), Some(OsdKind::RateDown));
    assert!(!hold.is_holding());

    // Disabled press-and-hold or paused: immediate toggle on press, no hold state.
    let _ = hold.press(5_000, false, true, 1.0);
    assert!(hold.press(5_000, false, true, 1.0).toggle_play_pause);
    assert!(!hold.is_pending() && !hold.is_holding());
    assert!(hold.press(6_000, true, false, 1.0).toggle_play_pause);
    assert!(!hold.is_pending());
}

#[test]
fn osd_badge_glyphs_match_glyph_converter() {
    let pairs = [
        (OsdKind::Play, Icon::Play, '\u{E768}'),
        (OsdKind::Pause, Icon::Pause, '\u{E769}'),
        (OsdKind::Rewind, Icon::ChevronLeftMed, '\u{E973}'),
        (OsdKind::FastForward, Icon::ChevronRightMed, '\u{E974}'),
        (OsdKind::Next, Icon::Next, '\u{E893}'),
        (OsdKind::Previous, Icon::Previous, '\u{E892}'),
        (OsdKind::Mute, Icon::Mute, '\u{E74F}'),
        (OsdKind::RateUp, Icon::FastForward, '\u{E628}'),
        (OsdKind::RateDown, Icon::Rewind, '\u{E627}'),
    ];
    for (kind, icon, glyph) in pairs {
        assert_eq!(kind.icon(), icon, "{kind:?} icon");
        assert_eq!(icon.upstream(), glyph, "{kind:?} upstream glyph");
    }
    assert_eq!(OsdKind::Volume.icon().upstream(), '\u{E995}');
    assert_eq!(OsdKind::volume_icon(0, 100), Icon::Mute);
    assert_eq!(OsdKind::volume_icon(25, 100).upstream(), '\u{E992}');
    assert_eq!(OsdKind::volume_icon(50, 100).upstream(), '\u{E993}');
    assert_eq!(OsdKind::volume_icon(75, 100).upstream(), '\u{E994}');
    assert_eq!(OsdKind::volume_icon(100, 100).upstream(), '\u{E995}');
    let volume = OsdMessage::new(OsdKind::Volume, Some(50.0));
    assert_eq!(volume.icon().upstream(), '\u{E993}');
    assert_eq!(OsdMessage::new(OsdKind::Play, None).icon().upstream(), '\u{E768}');
    // The touchpad heuristic is re-exported/available from gestures (used by wheel helpers).
    screenbox_ui::input::gestures::reset_touchpad();
    assert!(is_touchpad_delta_at(15, 100));
    screenbox_ui::input::gestures::reset_touchpad();
}
