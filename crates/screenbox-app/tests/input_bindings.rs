//! P6-B3 app binding tests: UI <-> core enum mapping, registry dispatch into a deterministic
//! target, hold state, gesture action mapping and OSD command mapping.

use screenbox_app::input_bindings::{
    InputBindings, InputTarget, core_osd, from_core_action, to_core_action, to_core_osd,
};
use screenbox_core::enums::{PlaybackActionKind as CoreActionKind, PlaybackCommandKind as CoreCommandKind};
use screenbox_ui::input::actions::{
    InputAction, InputContext, InputEvent, OsdKind, OsdMessage, PlaybackActionKind as UiActionKind,
};
use screenbox_ui::input::gestures::{GestureSettings, PlaybackEffect};
use screenbox_ui::input::keyboard::{KeyCode, KeyModifiers};

#[test]
fn ui_gesture_actions_round_trip_to_core_with_upstream_values() {
    for (ui, core, value) in [
        (UiActionKind::None, CoreActionKind::None, 0),
        (UiActionKind::PlayPause, CoreActionKind::PlayPause, 1),
        (UiActionKind::Rewind, CoreActionKind::Rewind, 2),
        (UiActionKind::FastForward, CoreActionKind::FastForward, 3),
        (UiActionKind::DecreaseVolume, CoreActionKind::DecreaseVolume, 4),
        (UiActionKind::IncreaseVolume, CoreActionKind::IncreaseVolume, 5),
        (UiActionKind::DecreaseRate, CoreActionKind::DecreaseRate, 6),
        (UiActionKind::IncreaseRate, CoreActionKind::IncreaseRate, 7),
        (UiActionKind::PreviousTrack, CoreActionKind::PreviousTrack, 8),
        (UiActionKind::NextTrack, CoreActionKind::NextTrack, 9),
        (UiActionKind::PreviousChapter, CoreActionKind::PreviousChapter, 10),
        (UiActionKind::NextChapter, CoreActionKind::NextChapter, 11),
    ] {
        assert_eq!(to_core_action(ui), core);
        assert_eq!(from_core_action(core), ui);
        assert_eq!(core.as_i32(), value, "{core:?} keeps upstream value");
        assert_eq!(ui.upstream_value(), value as u8);
    }
    assert_eq!(CoreActionKind::COUNT, UiActionKind::COUNT);
}

#[test]
fn osd_kinds_map_to_core_commands() {
    let pairs = [
        (OsdKind::Play, CoreCommandKind::Play),
        (OsdKind::Pause, CoreCommandKind::Pause),
        (OsdKind::Rewind, CoreCommandKind::Rewind),
        (OsdKind::FastForward, CoreCommandKind::FastForward),
        (OsdKind::Next, CoreCommandKind::Next),
        (OsdKind::Previous, CoreCommandKind::Previous),
        (OsdKind::Volume, CoreCommandKind::Volume),
        (OsdKind::Mute, CoreCommandKind::Mute),
        (OsdKind::RateUp, CoreCommandKind::RateUp),
        (OsdKind::RateDown, CoreCommandKind::RateDown),
    ];
    for (ui, core) in pairs {
        assert_eq!(to_core_osd(ui, false), core);
    }
    assert_eq!(to_core_osd(OsdKind::PlayPause, true), CoreCommandKind::Pause);
    assert_eq!(to_core_osd(OsdKind::PlayPause, false), CoreCommandKind::Play);
    let (command, value) = core_osd(OsdMessage::infinite(OsdKind::RateUp, Some(2.0)), true);
    assert_eq!(command, CoreCommandKind::RateUp);
    assert_eq!(value, Some(2.0));
}

#[test]
fn bindings_dispatch_shortcuts_into_a_deterministic_target() {
    let bindings = InputBindings::new(GestureSettings::desktop());
    let mut target = InputTarget::default();
    let shell = InputContext::default();
    assert_eq!(
        bindings.handle_key(
            &InputEvent::press_with(KeyCode::Letter('E'), KeyModifiers::CTRL),
            &shell,
            &mut target
        ),
        Some(InputAction::TogglePane)
    );
    assert_eq!(
        bindings.handle_key(
            &InputEvent::press_with(KeyCode::Letter('H'), KeyModifiers::CTRL),
            &shell,
            &mut target
        ),
        Some(InputAction::NavigateHome)
    );
    let player = InputContext {
        player_visible: true,
        controls_visible: true,
        active_item: true,
        media_present: true,
        can_seek: true,
        playing: true,
        ..InputContext::default()
    };
    assert_eq!(
        bindings.handle_key(&InputEvent::press(KeyCode::Letter('P')), &player, &mut target),
        Some(InputAction::PlayPause)
    );
    assert_eq!(
        bindings.handle_key(&InputEvent::press(KeyCode::Space), &player, &mut target),
        Some(InputAction::PlayPauseHold)
    );
    assert_eq!(
        target.actions,
        vec![
            InputAction::TogglePane,
            InputAction::NavigateHome,
            InputAction::PlayPause,
            InputAction::PlayPauseHold
        ]
    );
    // Disabled shortcut does not reach the target.
    let empty_player = InputContext::default();
    assert!(
        bindings
            .handle_key(
                &InputEvent::press(KeyCode::Letter('P')),
                &empty_player,
                &mut target
            )
            .is_none()
    );
    assert_eq!(target.actions.len(), 4);
}

#[test]
fn bindings_hold_and_gesture_actions_use_core_mapping() {
    let mut bindings = InputBindings::new(GestureSettings::desktop());
    let _ = bindings.hold_press(0, true, true, 1.0);
    assert_eq!(bindings.hold_tick(499, 1.0).set_rate, None);
    let started = bindings.hold_tick(500, 1.0);
    assert_eq!(started.set_rate, Some(2.0));
    assert_eq!(
        started.osd.map(|osd| to_core_osd(osd.kind, true)),
        Some(CoreCommandKind::RateUp)
    );
    let released = bindings.hold_release(800, 2.0);
    assert_eq!(released.set_rate, Some(1.0));
    assert_eq!(
        released.osd.map(|osd| to_core_osd(osd.kind, true)),
        Some(CoreCommandKind::RateDown)
    );

    let kind = InputBindings::settings_action(CoreActionKind::IncreaseVolume);
    assert_eq!(kind, UiActionKind::IncreaseVolume);
    let effect = bindings.gesture_action(kind, 5.0, false, 1.0);
    assert_eq!(effect.effect, Some(PlaybackEffect::VolumeDelta(5)));
    let effect = bindings.gesture_action(UiActionKind::PlayPause, 5.0, false, 1.0);
    assert_eq!(effect.effect, Some(PlaybackEffect::TogglePlayPause));
}
