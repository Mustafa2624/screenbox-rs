#!/usr/bin/env python3
"""Extract the upstream Screenbox keyboard-accelerator fixture for P6-B3.

Parses every <KeyboardAccelerator> declaration in the upstream XAML tree (81 at commit e267e222) and
adds the curated code-behind key handlers (gamepad, Space hold preview, Alt+Left/XButton1 back) from
the P6-B3 plan table, each with its exact upstream source reference. The JSON fixture is committed at
crates/screenbox-ui/tests/fixtures/accelerators.json and compared against the Rust registry by the
accelerator diff test.

Usage:
    scripts/extract-accelerators.py [--upstream DIR] [--out FILE]
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from xml.etree import ElementTree as ET

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_UPSTREAM = Path("/home/zain/Projects/screenbox")
DEFAULT_OUT = ROOT / "crates" / "screenbox-ui" / "tests" / "fixtures" / "accelerators.json"


def local(tag: str) -> str:
    return tag.rsplit("}", 1)[-1]


def attr(element: ET.Element, name: str) -> str | None:
    for key, value in element.attrib.items():
        if local(key) == name:
            return value
    return None


def find_xaml_files(upstream: Path) -> list[Path]:
    screenbox = upstream / "Screenbox"
    files = sorted(screenbox.rglob("*.xaml"))
    return [path for path in files if "<KeyboardAccelerator" in path.read_text(encoding="utf-8-sig", errors="ignore")]


def parse_xaml(upstream: Path) -> list[dict]:
    rows: list[dict] = []
    tag_re = re.compile(r"<KeyboardAccelerator\b([^>]*?)/?>", re.S)
    attr_re = re.compile(r"([A-Za-z_][\w:.]*)\s*=\s*\"([^\"]*)\"")
    for path in find_xaml_files(upstream):
        text = path.read_text(encoding="utf-8-sig", errors="ignore")
        rel = str(path.relative_to(upstream))
        # ElementTree gives document order and parent/owner context.
        root = ET.fromstring(text)
        parents = {child: parent for parent in root.iter() for child in parent}
        elements = [el for el in root.iter() if local(el.tag) == "KeyboardAccelerator"]
        source_matches = list(tag_re.finditer(text))
        if len(elements) != len(source_matches):
            print(f"warning: {rel}: {len(elements)} XML elements vs {len(source_matches)} source matches", file=sys.stderr)
        for element, match in zip(elements, source_matches):
            line = text.count("\n", 0, match.start()) + 1
            parent = parents.get(element)
            owner = parents.get(parent) if parent is not None else None
            ancestors = []
            cursor = owner
            while cursor is not None:
                ancestors.append(cursor)
                cursor = parents.get(cursor)
            attrs = {local(k): v for k, v in element.attrib.items()}
            owner_attrs = {local(k): v for k, v in (owner.attrib.items() if owner is not None else [])}
            ancestor_tags = [local(el.tag) for el in ancestors]
            rows.append(
                {
                    "source": f"{rel}:{line}",
                    "owner_tag": local(owner.tag) if owner is not None else None,
                    "owner_name": owner_attrs.get("Name") or owner_attrs.get("ToolTip"),
                    "owner_text": owner_attrs.get("Content") or owner_attrs.get("Text") or owner_attrs.get("Tag"),
                    "key": attrs.get("Key"),
                    "modifiers": attrs.get("Modifiers", ""),
                    "invoked": attrs.get("Invoked"),
                    "name": attrs.get("Name"),
                    "enabled": attrs.get("IsEnabled"),
                    "text_override": attrs.get("KeyboardAcceleratorTextOverride"),
                    "context": " > ".join(reversed(ancestor_tags[:4])),
                }
            )
    rows.sort(key=lambda row: (row["source"].split(":")[0], int(row["source"].split(":")[1])))
    return rows


# Curated mapping from the extracted XAML declarations to the typed P6-B3 registry fields.
# Keyed by (source, key, modifiers). The raw source/key/modifiers still come from the XAML parser.
def meta(source, key, modifiers):
    table = {
        ("Screenbox/Controls/PlayQueueControl.xaml:244", "A", "Control"): ("playqueue.select_all", "List", "SelectAll", "ListHasItems", "IgnoreRepeat", "SelectAll", None),
        ("Screenbox/Controls/PlayerControls.xaml:76", "O", "Control"): ("more.open_files", "Popup", "OpenFiles", "MoreMenuOpen", "IgnoreRepeat", "OpenFiles", None),
        ("Screenbox/Controls/PlayerControls.xaml:110", "I", "Control"): ("more.properties", "Popup", "Properties", "MoreMenuOpen", "IgnoreRepeat", "Properties", None),
        ("Screenbox/Controls/PlayerControls.xaml:191", "S", "Shift"): ("more.save_frame", "Popup", "SaveFrame", "MoreMenuOpen", "IgnoreRepeat", "SaveCurrentFrame", None),
        ("Screenbox/Controls/PlayerControls.xaml:203", "K", "Control"): ("more.cast", "Popup", "Cast", "MoreMenuOpen", "IgnoreRepeat", "Cast", None),
        ("Screenbox/Controls/PlayerControls.xaml:290", "M", "Control"): ("more.compact_overlay", "Popup", "ToggleCompactOverlay", "MoreMenuOpen", "IgnoreRepeat", "CompactOverlayToggle_Variant0", None),
        ("Screenbox/Controls/PlayerControls.xaml:306", "F", ""): ("more.fullscreen_f", "Popup", "ToggleFullscreen", "MoreMenuOpen", "IgnoreRepeat", "FullscreenToggle_Variant0", None),
        ("Screenbox/Controls/PlayerControls.xaml:310", "F11", ""): ("more.fullscreen_f11", "Popup", "ToggleFullscreen", "MoreMenuOpen", "IgnoreRepeat", "FullscreenToggle_Variant0", None),
        ("Screenbox/Controls/PlayerControls.xaml:369", "P", ""): ("player.play_pause_p", "Player", "PlayPause", "ActiveItemAndMedia", "IgnoreRepeat", "PlayPause", None),
        ("Screenbox/Controls/PlayerControls.xaml:370", "K", ""): ("player.play_pause_k", "Player", "PlayPause", "ActiveItemAndMedia", "IgnoreRepeat", "PlayPause", None),
        ("Screenbox/Controls/PlayerControls.xaml:371", "P", "Shift"): ("player.previous_track_shift_p", "Player", "PreviousTrack", "ActiveItemAndMedia", "IgnoreRepeat", "PreviousTrack", None),
        ("Screenbox/Controls/PlayerControls.xaml:387", "PageUp", ""): ("player.previous_track_page_up", "Player", "PreviousTrack", "ActiveItemAndMedia", "IgnoreRepeat", "PreviousTrack", None),
        ("Screenbox/Controls/PlayerControls.xaml:391", "N", "Shift"): ("player.next_track_shift_n", "Player", "NextTrack", "ActiveItemAndMedia", "IgnoreRepeat", "NextTrack", None),
        ("Screenbox/Controls/PlayerControls.xaml:405", "PageDown", ""): ("player.next_track_page_down", "Player", "NextTrack", "ActiveItemAndMedia", "IgnoreRepeat", "NextTrack", None),
        ("Screenbox/Controls/PlayerControls.xaml:409", "M", ""): ("player.mute_button", "Player", "ToggleMute", "ActiveItem", "IgnoreRepeat", "MuteToggle_Variant0", None),
        ("Screenbox/Controls/PlayerControls.xaml:511", "S", "Control"): ("player.shuffle", "Player", "ToggleShuffle", "ActiveItem", "IgnoreRepeat", "ShuffleMode_Variant0", None),
        ("Screenbox/Controls/PlayerControls.xaml:532", "R", "Control"): ("player.repeat", "Player", "ToggleRepeat", "ActiveItem", "IgnoreRepeat", "RepeatMode_Variant0", None),
        ("Screenbox/Controls/PlayerControls.xaml:548", "C", ""): ("player.subtitle_toggle", "Player", "ToggleSubtitle", "SubtitleSingleTrack", "IgnoreRepeat", None, None),
        ("Screenbox/Controls/PlayerControls.xaml:562", "C", "Control"): ("player.subtitle_cycle_forward", "Player", "CycleSubtitleForward", "ActiveItemAndMedia", "IgnoreRepeat", None, None),
        ("Screenbox/Controls/PlayerControls.xaml:563", "C", "Control,Shift"): ("player.subtitle_cycle_backward", "Player", "CycleSubtitleBackward", "ActiveItemAndMedia", "IgnoreRepeat", None, None),
        ("Screenbox/Controls/PlayerControls.xaml:567", "M", "Control"): ("player.compact_overlay_button", "Player", "ToggleCompactOverlay", "ActiveItem", "IgnoreRepeat", "CompactOverlayToggle_Variant0", None),
        ("Screenbox/Controls/PlayerControls.xaml:599", "F", ""): ("player.fullscreen_button_f", "Player", "ToggleFullscreen", "PlayerVisible", "IgnoreRepeat", "FullscreenToggle_Variant0", None),
        ("Screenbox/Controls/PlayerControls.xaml:617", "F11", ""): ("player.fullscreen_button_f11", "Player", "ToggleFullscreen", "PlayerVisible", "IgnoreRepeat", "FullscreenToggle_Variant0", None),
        ("Screenbox/Controls/SelectionBarControl.xaml:44", "Delete", ""): ("selection.delete", "List", "DeleteSelection", "SelectionRemoveVisible", "IgnoreRepeat", "Delete", "Del"),
        ("Screenbox/Controls/SelectionBarControl.xaml:110", "Escape", ""): ("selection.clear", "List", "ClearSelection", "SelectionVisible", "IgnoreRepeat", "Clear", None),
        ("Screenbox/Controls/VolumeControl.xaml:59", "M", ""): ("player.mute_toggle", "Player", "ToggleMute", "ActiveItemAndMedia", "IgnoreRepeat", "MuteToggle_Variant0", None),
        ("Screenbox/Flyouts/MediaMenuFlyout.xaml:69", "F3", ""): ("media_menu.open_in_explorer", "Popup", "OpenInFileExplorer", "MediaMenuOpenWithLocation", "IgnoreRepeat", None, None),
        ("Screenbox/Pages/HomePage.xaml:200", "A", "Control"): ("home.select_all", "List", "SelectAll", "ListHasItems", "IgnoreRepeat", "SelectAll", None),
        ("Screenbox/Pages/MainPage.xaml:97", "E", "Control"): ("shell.toggle_pane", "Shell", "TogglePane", "Always", "IgnoreRepeat", None, None),
        ("Screenbox/Pages/MainPage.xaml:100", "F", "Control"): ("shell.focus_search", "Shell", "FocusSearch", "Always", "IgnoreRepeat", "SearchBoxToolTip", None),
        ("Screenbox/Pages/MainPage.xaml:110", "H", "Control"): ("shell.navigate_home", "Shell", "NavigateHome", "Always", "IgnoreRepeat", "Home", None),
        ("Screenbox/Pages/MainPage.xaml:121", "U", "Control"): ("shell.navigate_music", "Shell", "NavigateMusic", "Always", "IgnoreRepeat", "MusicLibrary", None),
        ("Screenbox/Pages/MainPage.xaml:134", "D", "Control"): ("shell.navigate_videos", "Shell", "NavigateVideos", "Always", "IgnoreRepeat", "VideoLibrary", None),
        ("Screenbox/Pages/MainPage.xaml:145", "N", "Control"): ("shell.navigate_network", "Shell", "NavigateNetwork", "Always", "IgnoreRepeat", "Network", None),
        ("Screenbox/Pages/MainPage.xaml:162", "Q", "Control"): ("shell.navigate_queue", "Shell", "NavigateQueue", "Always", "IgnoreRepeat", "PlayQueue", None),
        ("Screenbox/Pages/MainPage.xaml:175", "P", "Control"): ("shell.navigate_playlists", "Shell", "NavigatePlaylists", "Always", "IgnoreRepeat", "Playlists", None),
        ("Screenbox/Pages/MainPage.xaml:196", "G", "Control"): ("shell.navigate_settings", "Shell", "NavigateSettings", "Always", "IgnoreRepeat", "Settings", None),
        ("Screenbox/Pages/MainPage.xaml:220", "F", "Control"): ("autosuggest.focus_search", "Shell", "FocusSearch", "Always", "IgnoreRepeat", "SearchBoxToolTip", None),
        ("Screenbox/Pages/PlayerPage.xaml:123", "{x:Bind helpers:KeyboardAcceleratorHelper.OemPlus}", ""): ("player.volume_up_plus", "Player", "VolumeUp", "MediaPresent", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:124", "Add", ""): ("player.volume_up_add", "Player", "VolumeUp", "MediaPresent", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:125", "{x:Bind helpers:KeyboardAcceleratorHelper.OemMinus}", ""): ("player.volume_down_minus", "Player", "VolumeDown", "MediaPresent", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:126", "Subtract", ""): ("player.volume_down_subtract", "Player", "VolumeDown", "MediaPresent", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:127", "Up", ""): ("player.volume_up_up", "Player", "VolumeUp", "PlayerVisibleAndMedia", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:128", "Down", ""): ("player.volume_down_down", "Player", "VolumeDown", "PlayerVisibleAndMedia", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:130", "Left", ""): ("player.seek_backward", "Player", "SeekBackward", "PlayerVisible", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:131", "Left", "Control"): ("player.seek_backward_double", "Player", "SeekBackwardDouble", "PlayerVisible", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:135", "Left", "Shift"): ("player.seek_backward_slow", "Player", "SeekBackwardSlow", "PlayerVisible", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:139", "Right", ""): ("player.seek_forward", "Player", "SeekForward", "PlayerVisible", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:140", "Right", "Control"): ("player.seek_forward_double", "Player", "SeekForwardDouble", "PlayerVisible", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:144", "Right", "Shift"): ("player.seek_forward_slow", "Player", "SeekForwardSlow", "PlayerVisible", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:148", "J", ""): ("player.rewind_step", "Player", "RewindStep", "MediaPresent", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:149", "L", ""): ("player.fast_forward_step", "Player", "FastForwardStep", "MediaPresent", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:151", "{x:Bind helpers:KeyboardAcceleratorHelper.OemPeriod}", ""): ("player.frame_step_forward", "Player", "FrameStepForward", "PlayerVisiblePausedCanSeek", "IgnoreRepeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:152", "{x:Bind helpers:KeyboardAcceleratorHelper.OemComma}", ""): ("player.frame_step_backward", "Player", "FrameStepBackward", "PlayerVisiblePausedCanSeek", "IgnoreRepeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:154", "{x:Bind helpers:KeyboardAcceleratorHelper.OemPeriod}", "Shift"): ("player.rate_up", "Player", "RateUp", "PlayerVisible", "Repeat", "PlaybackSpeed", None),
        ("Screenbox/Pages/PlayerPage.xaml:158", "{x:Bind helpers:KeyboardAcceleratorHelper.OemComma}", "Shift"): ("player.rate_down", "Player", "RateDown", "PlayerVisible", "Repeat", "PlaybackSpeed", None),
        ("Screenbox/Pages/PlayerPage.xaml:163", "{x:Bind helpers:KeyboardAcceleratorHelper.OemPlus}", "Control"): ("player.resize_grow", "Player", "ResizeGrow", "MediaPresentNotCompactFullscreen", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:167", "{x:Bind helpers:KeyboardAcceleratorHelper.OemMinus}", "Control"): ("player.resize_shrink", "Player", "ResizeShrink", "MediaPresentNotCompactFullscreen", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:171", "Number1", ""): ("player.resize_50", "Player", "Resize50Percent", "MediaPresentNotCompactFullscreen", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:172", "Number2", ""): ("player.resize_100", "Player", "Resize100Percent", "MediaPresentNotCompactFullscreen", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:173", "Number3", ""): ("player.resize_150", "Player", "Resize150Percent", "MediaPresentNotCompactFullscreen", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:174", "Number4", ""): ("player.resize_fit", "Player", "ResizeFit", "MediaPresentNotCompactFullscreen", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:186", "Home", ""): ("player.seek_start", "Player", "SeekStart", "PlayerVisibleAndMedia", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:187", "End", ""): ("player.seek_end", "Player", "SeekEnd", "PlayerVisibleAndMedia", "Repeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:189", "Escape", ""): ("player.escape", "Player", "EscapePlayer", "PlayerVisible", "IgnoreRepeat", None, None),
        ("Screenbox/Pages/PlayerPage.xaml:384", "I", ""): ("player.restore_button", "Player", "RestorePlayer", "PlayerVisibleMinimal", "IgnoreRepeat", "PlayerRestoreKey", None),
        ("Screenbox/Pages/PlayerPage.xaml:528", "I", ""): ("player.minimize_button", "Player", "MinimizePlayer", "PlayerVisibleFullscreen", "IgnoreRepeat", None, None),
        ("Screenbox/Pages/PlaylistsPage.xaml:67", "Delete", ""): ("playlist.delete_menu", "Popup", "DeleteSelection", "PlaylistDeleteMenuOpen", "IgnoreRepeat", "Delete", None),
        ("Screenbox/Pages/PlaylistsPage.xaml:172", "Delete", ""): ("playlist.delete_button", "List", "DeleteSelection", "SelectionRemoveVisible", "IgnoreRepeat", "Delete", None),
        ("Screenbox/Pages/PlaylistsPage.xaml:193", "A", "Control"): ("playlists.select_all", "List", "SelectAll", "ListHasItems", "IgnoreRepeat", "SelectAll", None),
    }
    for digit in range(0, 10):
        table[(f"Screenbox/Pages/PlayerPage.xaml:{176 + digit}", f"NumberPad{digit}", "")] = (
            f"player.seek_percent_{digit * 10}", "Player", f"SeekPercent({digit * 10})", "PlayerVisibleAndMedia", "Repeat", None, None
        )
    if (source, key, modifiers) not in table:
        raise SystemExit(f"missing accelerator metadata for {source} {key} [{modifiers}]")
    entry_id, scope, action, enabled, repeat, label_key, display_override = table[(source, key, modifiers)]
    return {
        "id": entry_id,
        "scope": scope,
        "action": action,
        "enabled": enabled,
        "repeat": repeat,
        "label_key": label_key,
        "display_override": display_override,
    }

# Code-behind / preview key handlers that are not XAML <KeyboardAccelerator> declarations.
CODE_BEHIND = [
    {"id": "shell.back.alt_left", "source": "Screenbox/Pages/MainPage.xaml.cs:208-222", "scope": "Shell", "key": "Left", "modifiers": "Menu", "action": "Back", "enabled": "Always", "repeat": "IgnoreRepeat", "label_key": "Back", "display_override": None, "handler": "CoreDispatcher_AcceleratorKeyActivated"},
    {"id": "shell.back.mouse_xbutton1", "source": "Screenbox/Pages/MainPage.xaml.cs:239-246", "scope": "Shell", "key": "XButton1", "modifiers": "", "action": "Back", "enabled": "Always", "repeat": "IgnoreRepeat", "label_key": None, "display_override": None, "handler": "PointerPressed"},
    {"id": "shell.gamepad.rewind", "source": "Screenbox/Pages/MainPage.xaml.cs:80-88", "scope": "Shell", "key": "GamepadRightThumbstickLeft", "modifiers": "", "action": "RewindStep", "enabled": "QueueNonEmpty", "repeat": "Repeat", "label_key": None, "display_override": None, "handler": "MainPageViewModel.HandleGamepadKey"},
    {"id": "shell.gamepad.rewind_shoulder", "source": "Screenbox/Pages/MainPage.xaml.cs:80-88", "scope": "Shell", "key": "GamepadLeftShoulder", "modifiers": "", "action": "RewindStep", "enabled": "QueueNonEmpty", "repeat": "Repeat", "label_key": None, "display_override": None, "handler": "MainPageViewModel.HandleGamepadKey"},
    {"id": "shell.gamepad.fast_forward", "source": "Screenbox/Pages/MainPage.xaml.cs:80-88", "scope": "Shell", "key": "GamepadRightThumbstickRight", "modifiers": "", "action": "FastForwardStep", "enabled": "QueueNonEmpty", "repeat": "Repeat", "label_key": None, "display_override": None, "handler": "MainPageViewModel.HandleGamepadKey"},
    {"id": "shell.gamepad.fast_forward_shoulder", "source": "Screenbox/Pages/MainPage.xaml.cs:80-88", "scope": "Shell", "key": "GamepadRightShoulder", "modifiers": "", "action": "FastForwardStep", "enabled": "QueueNonEmpty", "repeat": "Repeat", "label_key": None, "display_override": None, "handler": "MainPageViewModel.HandleGamepadKey"},
    {"id": "shell.gamepad.rewind_trigger", "source": "Screenbox/Pages/MainPage.xaml.cs:80-88", "scope": "Shell", "key": "GamepadLeftTrigger", "modifiers": "", "action": "RewindStep", "enabled": "QueueNonEmptyAndPlayerVisible", "repeat": "Repeat", "label_key": None, "display_override": None, "handler": "MainPageViewModel.HandleGamepadKey"},
    {"id": "shell.gamepad.fast_forward_trigger", "source": "Screenbox/Pages/MainPage.xaml.cs:80-88", "scope": "Shell", "key": "GamepadRightTrigger", "modifiers": "", "action": "FastForwardStep", "enabled": "QueueNonEmptyAndPlayerVisible", "repeat": "Repeat", "label_key": None, "display_override": None, "handler": "MainPageViewModel.HandleGamepadKey"},
    {"id": "shell.gamepad.volume_up", "source": "Screenbox/Pages/MainPage.xaml.cs:80-88", "scope": "Shell", "key": "GamepadRightThumbstickUp", "modifiers": "", "action": "VolumeUp", "enabled": "QueueNonEmpty", "repeat": "Repeat", "label_key": None, "display_override": None, "handler": "MainPageViewModel.HandleGamepadKey"},
    {"id": "shell.gamepad.volume_down", "source": "Screenbox/Pages/MainPage.xaml.cs:80-88", "scope": "Shell", "key": "GamepadRightThumbstickDown", "modifiers": "", "action": "VolumeDown", "enabled": "QueueNonEmpty", "repeat": "Repeat", "label_key": None, "display_override": None, "handler": "MainPageViewModel.HandleGamepadKey"},
    {"id": "shell.gamepad.play_pause", "source": "Screenbox/Pages/MainPage.xaml.cs:80-88", "scope": "Shell", "key": "GamepadX", "modifiers": "", "action": "PlayPause", "enabled": "QueueNonEmpty", "repeat": "IgnoreRepeat", "label_key": "PlayPause", "display_override": None, "handler": "MainPageViewModel.HandleGamepadKey"},
    {"id": "shell.gamepad.toggle_player", "source": "Screenbox/Pages/MainPage.xaml.cs:80-88", "scope": "Shell", "key": "GamepadView", "modifiers": "", "action": "TogglePlayer", "enabled": "QueueNonEmptyAndPlayerOrNavExpanded", "repeat": "IgnoreRepeat", "label_key": None, "display_override": None, "handler": "MainPageViewModel.HandleGamepadKey"},
    {"id": "player.gamepad.queue", "source": "Screenbox/Pages/PlayerPage.xaml.cs:73-101", "scope": "Player", "key": "GamepadY", "modifiers": "", "action": "ShowPlayQueue", "enabled": "PlayerVisibleNotCompact", "repeat": "IgnoreRepeat", "label_key": None, "display_override": None, "handler": "PlayerPage gamepad handler"},
    {"id": "player.gamepad.menu", "source": "Screenbox/Pages/PlayerPage.xaml.cs:73-101", "scope": "Player", "key": "GamepadMenu", "modifiers": "", "action": "ShowPlayerMenu", "enabled": "PlayerVisible", "repeat": "IgnoreRepeat", "label_key": None, "display_override": None, "handler": "PlayerPage gamepad handler"},
    {"id": "player.gamepad.hide_controls", "source": "Screenbox/Pages/PlayerPage.xaml.cs:73-101", "scope": "Player", "key": "GamepadB", "modifiers": "", "action": "HidePlayerControls", "enabled": "PlayerVisibleDefaultControls", "repeat": "IgnoreRepeat", "label_key": None, "display_override": None, "handler": "PlayerPage gamepad handler"},
    {"id": "player.space_hold", "source": "Screenbox/Pages/PlayerPage.xaml.cs:471-492", "scope": "Player", "key": "Space", "modifiers": "", "action": "PlayPauseHold", "enabled": "PlayerVisible", "repeat": "IgnoreRepeat", "label_key": "PlayPause", "display_override": None, "handler": "LayoutRoot_OnPreviewKeyDown/Up"},
]

COMMENTED = [
    {
        "source": "Screenbox/Controls/PlayerControls.xaml:371",
        "key": "Space",
        "modifiers": "",
        "note": "commented out upstream; Space is handled by PlayerPage preview keydown/keyup (player.space_hold)",
    }
]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream", type=Path, default=DEFAULT_UPSTREAM)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--print", action="store_true")
    args = parser.parse_args()
    xaml = parse_xaml(args.upstream)
    for row in xaml:
        row.update(meta(row["source"], row["key"], row["modifiers"]))
    fixture = {
        "upstream_commit": "e267e222",
        "xaml_count": len(xaml),
        "xaml_grep_count": len(xaml) + len(COMMENTED),
        "xaml": xaml,
        "commented": COMMENTED,
        "code_behind": CODE_BEHIND,
    }
    if args.print:
        for index, row in enumerate(xaml, 1):
            print(f"{index:2d} {row['source']} key={row['key']} mods={row['modifiers']!r} owner={row['owner_tag']} name={row['name']} text={row['owner_text']!r} ctx={row['context']}")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {args.out}: {len(xaml)} XAML declarations, {len(CODE_BEHIND)} code-behind keys")
    return 0


if __name__ == "__main__":
    sys.exit(main())
