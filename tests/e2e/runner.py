#!/usr/bin/env python3
"""End-to-end test runner for Screenbox.

Each case is a declarative list of steps. The runner launches the real binary on a
private headless X display, injects input with `scripts/input_inject.py`, waits for
`SBX_E2E` markers on stdout, captures screenshots, and asserts on the markers. It is
the same loop the P0-B2 spikes used, made repeatable and machine-checkable.

Usage:
    python3 tests/e2e/runner.py list
    python3 tests/e2e/runner.py run                     # every case
    python3 tests/e2e/runner.py run --case startup
    python3 tests/e2e/runner.py run --display :0        # use an existing X display
    python3 tests/e2e/runner.py run --bin target/debug/screenbox
    python3 tests/e2e/runner.py run --junit tests/e2e/out/junit.xml
    python3 tests/e2e/runner.py run --dry-run           # validate cases, start nothing

Exit codes: 0 all cases passed, 1 a case failed, 2 harness/environment error.

Step reference (each step is a dict in a case's `steps` list):

    {"launch": {"args": ["--test-mode"], "env": {...}}}
    {"wait_marker": {"event": "first_frame", "timeout": 30}}
    {"wait_window": {"title": "Screenbox", "timeout": 20}}
    {"focus": {"title": "Screenbox"}}
    {"key": "ctrl+e"}
    {"type": "beethoven"}
    {"click": [150, 368]}
    {"scroll": ["down", 12], "x": 850, "y": 300}
    {"wait": 0.5}
    {"screenshot": "startup"}                  # -> tests/e2e/out/<case>/<name>.png
    {"expect": {"event": "action", "fields": {"name": "toggle_sidebar"}, "count": 1, "within": 3}}
    {"bench": {"duration": 3, "check": ["idle_rss_mb.empty_library"], "label": "idle"}}
    {"assert_marker_below": {"event": "first_frame", "field": "ms", "limit": 800}}
    {"assert_rss_below_mb": 130}
    {"assert_screenshot_not_blank": "startup.png"}   # catches an all-background frame
    {"assert_screenshot_has_text": "startup.png"}    # catches a missing font atlas (empty boxes)
    # Screenshot stats are computed with a stdlib-only PNG decoder (no Pillow needed).
    {"quit": "close"}                          # sends WM_DELETE_WINDOW (no app quit shortcut exists)
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shlex
import signal
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
SCRIPTS = ROOT / "scripts"
OUT_DIR = ROOT / "tests" / "e2e" / "out"

MARKER_RE = re.compile(r"^SBX_E2E (?P<event>\S+)(?P<rest>(?: \S+=\S*)*)\s*$")


# ---------------------------------------------------------------------------
# marker parsing
# ---------------------------------------------------------------------------

def decode(value: str) -> str:
    return value.replace("%0A", "\n").replace("%3D", "=").replace("%20", " ").replace("%25", "%")


def parse_marker(line: str) -> tuple[str, dict[str, str]] | None:
    """Parse `SBX_E2E <event> k=v ...` into (event, fields)."""
    match = MARKER_RE.match(line)
    if not match:
        return None
    fields: dict[str, str] = {}
    for token in match.group("rest").split():
        key, _, value = token.partition("=")
        fields[key] = decode(value)
    return match.group("event"), fields


@dataclass
class Marker:
    """A parsed marker line plus when it was observed."""

    event: str
    fields: dict[str, str]
    t: float
    line: str


# ---------------------------------------------------------------------------
# cases
# ---------------------------------------------------------------------------

@dataclass
class Case:
    """A single E2E scenario."""

    name: str
    description: str
    steps: list[dict]
    timeout: float = 60.0
    tags: list[str] = field(default_factory=list)


def _click_nav(label: str, route: str, page: str, selected: str, timeout: float = 8) -> list[dict]:
    return [
        {"wait_marker": {"event": "control", "fields": {"label": label}, "timeout": timeout}},
        {"click_control": label},
        {
            "expect": {
                "event": "action",
                "fields": {"name": "navigate", "route": route, "page": page, "selected": selected},
                "within": timeout,
            }
        },
        {
            "expect": {
                "event": "state",
                "fields": {"route": route, "title": page, "selected": selected},
                "within": timeout,
            }
        },
    ]


def _shortcut_nav(combo: str, route: str, page: str, selected: str, timeout: float = 8) -> list[dict]:
    return [
        {"key": combo},
        {
            "expect": {
                "event": "action",
                "fields": {"name": "navigate", "route": route, "page": page, "selected": selected},
                "within": timeout,
            }
        },
        {
            "expect": {
                "event": "state",
                "fields": {"route": route, "title": page, "selected": selected},
                "within": timeout,
            }
        },
    ]


def builtin_cases() -> list[Case]:
    """The cases that ship with the repository."""
    cases: list[Case] = [
        Case(
            name="startup",
            description="Shell window appears at 1280x720 in Expanded state, first frame is presented, markers are well-formed.",
            tags=["smoke"],
            steps=[
                {"launch": {"args": ["--test-mode"]}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "window", "fields": {"created": "1"}, "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"expect": {"event": "first_frame", "within": 1}},
                {"assert_marker_below": {"event": "first_frame", "field": "ms", "limit": 3000}},
                {
                    "expect": {
                        "event": "state",
                        "fields": {
                            "state": "Expanded",
                            "mode": "expanded",
                            "width": "1280",
                            "pane": "1",
                            "route": "home",
                            "title": "Home",
                            "selected": "home",
                            "back": "0",
                            "player": "hidden",
                            "view_mode": "Default",
                        },
                        "within": 5,
                    }
                },
                {"screenshot": "startup"},
                {"assert_screenshot_not_blank": "startup.png"},
                {"assert_screenshot_has_text": "startup.png"},
                {"quit": "close"},
                {"wait_marker": {"event": "quit", "fields": {"reason": "window_closed"}, "timeout": 15}},
            ],
            timeout=90,
        ),
        Case(
            name="input",
            description=(
                "Injected keys route through the accelerator registry: ctrl+e toggles the pane, ctrl+f focuses "
                "search, typed text reaches the search box without firing bare-key shortcuts, ctrl+u/ctrl+d "
                "navigate and alt+left goes back."
            ),
            tags=["input"],
            steps=[
                {"launch": {"args": ["--test-mode"]}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {"key": "ctrl+e"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "toggle_pane", "open": "0"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "state", "fields": {"state": "Compact", "pane": "0"}, "within": 5}},
                {"key": "ctrl+e"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "toggle_pane", "open": "1"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "state", "fields": {"state": "Expanded", "pane": "1"}, "within": 5}},
                {"key": "ctrl+f"},
                {"expect": {"event": "action", "fields": {"name": "focus_search"}, "within": 5}},
                {"type": "beethovenpksm1234"},
                {"expect": {"event": "text", "fields": {"value": "beethovenpksm1234"}, "within": 8}},
                {
                    "expect": {
                        "event": "search_suggestions",
                        "fields": {"count": "0", "query": "beethovenpksm1234", "empty_template": "1"},
                        "within": 5,
                    }
                },
                # Bare shortcut characters typed into the focused search box must not fire input or
                # bare-key player/navigation shortcuts (not just a missing navigate marker).
                {"expect_absent": {"event": "action", "fields": {"name": "navigate"}}},
                {"expect_absent": {"event": "input"}},
                {"expect_absent": {"event": "action", "fields": {"name": "deferred"}}},
                {"key": "ctrl+u"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "navigate", "route": "music", "page": "Music", "selected": "music"},
                        "within": 5,
                    }
                },
                {"key": "ctrl+d"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "navigate", "route": "videos", "page": "Videos", "selected": "videos"},
                        "within": 5,
                    }
                },
                {"key": "alt+Left"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "back", "handled": "1", "stage": "frame", "route": "music"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "state", "fields": {"route": "music", "selected": "music"}, "within": 5}},
                {"screenshot": "input"},
                {"quit": "close"},
            ],
            timeout=90,
        ),
        Case(
            name="click",
            description="Pointer clicks on real shell controls (navigation items) navigate, sync selection and back.",
            tags=["input"],
            steps=[
                {"launch": {"args": ["--test-mode"]}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                *_click_nav("Music", "music", "Music", "music"),
                *_click_nav("Videos", "videos", "Videos", "videos"),
                {"key": "alt+Left"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "back", "handled": "1", "stage": "frame", "route": "music"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "state", "fields": {"route": "music", "selected": "music"}, "within": 5}},
                {"screenshot": "click"},
                {"quit": "close"},
            ],
            timeout=90,
        ),
        Case(
            name="scroll",
            description="Wheel scrolling over the content surface is routed and keeps rendering without a crash.",
            tags=["input", "perf"],
            steps=[
                {"launch": {"args": ["--test-mode"]}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {"wait": 0.5},
                {"scroll": {"dir": "down", "count": 15, "x": 800, "y": 420}},
                {"expect": {"event": "wheel", "fields": {"surface": "list"}, "within": 5}},
                {"scroll": {"dir": "up", "count": 5, "x": 800, "y": 420}},
                {"wait": 1.2},
                {"expect": {"event": "frame", "within": 30}},
                {"screenshot": "scroll"},
                {"quit": "close"},
            ],
            timeout=90,
        ),
        Case(
            name="idle-memory",
            description="Idle RSS stays inside the empty-library memory budget.",
            tags=["perf"],
            steps=[
                {"launch": {"args": ["--test-mode"]}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"wait": 2.0},
                {"bench": {"duration": 4, "check": ["harness.probe_idle_rss_mb.max"], "label": "probe-idle"}},
                {"quit": "close"},
            ],
            timeout=120,
        ),
        Case(
            name="shell_navigation",
            description=(
                "Expanded shell: every sidebar item via click and shortcut, selection/title sync, back stack, "
                "pane toggle (Ctrl+E and button), back button."
            ),
            tags=["shell"],
            steps=[
                {"launch": {"args": ["--test-mode"]}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {
                    "expect": {
                        "event": "state",
                        "fields": {"state": "Expanded", "mode": "expanded", "route": "home", "selected": "home"},
                        "within": 5,
                    }
                },
                *_click_nav("Music", "music", "Music", "music"),
                *_click_nav("Videos", "videos", "Videos", "videos"),
                *_click_nav("Network", "network", "Network", "network"),
                *_click_nav("Play queue", "play_queue", "Play queue", "queue"),
                *_click_nav("Playlists", "playlists", "Playlists", "playlists"),
                *_click_nav("Settings", "settings", "Settings", "settings"),
                *_click_nav("Home", "home", "Home", "home"),
                # Back chain walks the whole click history in reverse.
                {"key": "alt+Left"},
                {"expect": {"event": "state", "fields": {"route": "settings", "selected": "settings"}, "within": 5}},
                {"key": "alt+Left"},
                {"expect": {"event": "state", "fields": {"route": "playlists", "selected": "playlists"}, "within": 5}},
                {"key": "alt+Left"},
                {"expect": {"event": "state", "fields": {"route": "play_queue", "selected": "queue"}, "within": 5}},
                {"key": "alt+Left"},
                {"expect": {"event": "state", "fields": {"route": "network", "selected": "network"}, "within": 5}},
                {"key": "alt+Left"},
                {"expect": {"event": "state", "fields": {"route": "videos", "selected": "videos"}, "within": 5}},
                {"key": "alt+Left"},
                {"expect": {"event": "state", "fields": {"route": "music", "selected": "music"}, "within": 5}},
                {"key": "alt+Left"},
                {"expect": {"event": "state", "fields": {"route": "home", "selected": "home", "back": "0"}, "within": 5}},
                {"key": "alt+Left"},
                {"expect": {"event": "action", "fields": {"name": "back", "handled": "0", "stage": "none"}, "within": 5}},
                # Keyboard shortcuts for all seven top-level destinations.
                *_shortcut_nav("ctrl+u", "music", "Music", "music"),
                *_shortcut_nav("ctrl+d", "videos", "Videos", "videos"),
                *_shortcut_nav("ctrl+n", "network", "Network", "network"),
                *_shortcut_nav("ctrl+q", "play_queue", "Play queue", "queue"),
                *_shortcut_nav("ctrl+p", "playlists", "Playlists", "playlists"),
                *_shortcut_nav("ctrl+g", "settings", "Settings", "settings"),
                *_shortcut_nav("ctrl+h", "home", "Home", "home"),
                # Pane toggle via Ctrl+E and the pane toggle button.
                {"key": "ctrl+e"},
                {"expect": {"event": "action", "fields": {"name": "toggle_pane", "open": "0"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "Compact", "mode": "expanded", "pane": "0"}, "within": 5}},
                {"key": "ctrl+e"},
                {"expect": {"event": "action", "fields": {"name": "toggle_pane", "open": "1"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "Expanded", "pane": "1"}, "within": 5}},
                {"wait_marker": {"event": "control", "fields": {"label": "Toggle navigation pane"}, "timeout": 8}},
                {"click_control": "Toggle navigation pane"},
                {"expect": {"event": "action", "fields": {"name": "toggle_pane", "open": "0"}, "within": 5}},
                {"click_control": "Toggle navigation pane"},
                {"expect": {"event": "action", "fields": {"name": "toggle_pane", "open": "1"}, "within": 5}},
                # Back button in the pane header (enabled only when the root frame can go back).
                *_shortcut_nav("ctrl+u", "music", "Music", "music"),
                {"wait_marker": {"event": "control", "fields": {"label": "Back"}, "timeout": 8}},
                {"click_control": "Back"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "back", "handled": "1", "stage": "frame", "route": "home"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "state", "fields": {"route": "home", "selected": "home", "back": "1"}, "within": 5}},
                {"screenshot": "shell_navigation"},
                {"quit": "close"},
            ],
            timeout=120,
        ),
        Case(
            name="shell_compact",
            description=(
                "Compact (800x600): 48 pt rail, overlay pane with light-dismiss scrim, item selection closes the "
                "overlay, Ctrl+F focuses search in the overlay and submitting closes it and navigates results."
            ),
            tags=["shell"],
            steps=[
                {"launch": {"args": ["--test-mode", "--geometry", "800x600+0+0"], "env": {"SCREENBOX_E2E_SEARCH_FIXTURE": "1"}}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {
                    "expect": {
                        "event": "state",
                        "fields": {"state": "Compact", "mode": "compact", "width": "800", "pane": "0", "route": "home"},
                        "within": 5,
                    }
                },
                {"wait_marker": {"event": "control", "fields": {"label": "Toggle navigation pane"}, "timeout": 8}},
                {"click_control": "Toggle navigation pane"},
                {"expect": {"event": "action", "fields": {"name": "toggle_pane", "open": "1"}, "within": 5}},
                {
                    "expect": {
                        "event": "state",
                        "fields": {"state": "CompactPaneOverlay", "mode": "compact", "pane": "1"},
                        "within": 5,
                    }
                },
                *_click_nav("Music", "music", "Music", "music"),
                {"expect": {"event": "state", "fields": {"state": "Compact", "pane": "0", "route": "music"}, "within": 5}},
                {"click_control": "Toggle navigation pane"},
                {"expect": {"event": "state", "fields": {"state": "CompactPaneOverlay", "pane": "1"}, "within": 5}},
                # Light dismiss: click the scrim over the content.
                {"click": [600, 300]},
                {"expect": {"event": "action", "fields": {"name": "toggle_pane", "open": "0"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "Compact", "pane": "0"}, "within": 5}},
                {"key": "ctrl+f"},
                {"expect": {"event": "action", "fields": {"name": "focus_search"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "CompactPaneOverlay", "pane": "1"}, "within": 5}},
                {"type": "sin"},
                {"expect": {"event": "text", "fields": {"value": "sin"}, "within": 8}},
                {"expect": {"event": "search_suggestions", "fields": {"count": "5", "query": "sin"}, "within": 5}},
                {"key": "Escape"},
                {"expect": {"event": "search", "fields": {"open": "0", "query": "sin"}, "within": 5}},
                {"key": "Enter"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "search_submit", "query": "sin", "results": "5", "route": "search_result"},
                        "within": 5,
                    }
                },
                {
                    "expect": {
                        "event": "state",
                        "fields": {"route": "search_result", "selected": "none", "state": "Compact", "pane": "0"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "text", "fields": {"value": ""}, "within": 5}},
                {"screenshot": "shell_compact"},
                {"quit": "close"},
            ],
            timeout=120,
        ),
        Case(
            name="shell_minimal",
            description=(
                "Minimal (600x360): pane hidden (back + toggle at the top-left), toggle opens the 320 pt overlay pane "
                "with light-dismiss scrim, item selection closes it, Ctrl+F opens/focuses search, suggestion choose "
                "opens the minimal player and closes the pane."
            ),
            tags=["shell"],
            steps=[
                {"launch": {"args": ["--test-mode", "--geometry", "600x360+0+0"], "env": {"SCREENBOX_E2E_SEARCH_FIXTURE": "1"}}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {
                    "expect": {
                        "event": "state",
                        "fields": {"state": "Minimal", "mode": "minimal", "width": "600", "pane": "0", "route": "home"},
                        "within": 5,
                    }
                },
                {"wait_marker": {"event": "control", "fields": {"label": "Toggle navigation pane"}, "timeout": 8}},
                {"click_control": "Toggle navigation pane"},
                {"expect": {"event": "action", "fields": {"name": "toggle_pane", "open": "1"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "Minimal", "mode": "minimal", "pane": "1"}, "within": 5}},
                *_click_nav("Music", "music", "Music", "music"),
                {"expect": {"event": "state", "fields": {"state": "Minimal", "pane": "0", "route": "music"}, "within": 5}},
                {"key": "ctrl+f"},
                {"expect": {"event": "action", "fields": {"name": "focus_search"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "Minimal", "pane": "1"}, "within": 5}},
                {"type": "sin"},
                {"expect": {"event": "text", "fields": {"value": "sin"}, "within": 8}},
                {"expect": {"event": "search_suggestions", "fields": {"count": "5", "query": "sin"}, "within": 5}},
                {"key": "Down"},
                {"expect": {"event": "search_highlight", "fields": {"index": "1", "text": "Sintel"}, "within": 5}},
                {"key": "Enter"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "search_choose", "kind": "Video", "text": "Sintel"},
                        "within": 5,
                    }
                },
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "play_media", "text": "Sintel", "deferred": "1"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "player", "fields": {"visibility": "minimal"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "Minimal", "player": "minimal", "pane": "0"}, "within": 5}},
                {"screenshot": "shell_minimal"},
                {"quit": "close"},
            ],
            timeout=120,
        ),
        Case(
            name="shell_search",
            description=(
                "Expanded shell search: suggestion category icons/accessible names, Up/Down highlight preview, "
                "choose video (play-media placeholder), player collapse/restore and mini bar restore button."
            ),
            tags=["shell", "search"],
            steps=[
                {"launch": {"args": ["--test-mode"], "env": {"SCREENBOX_E2E_SEARCH_FIXTURE": "1"}}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {"key": "ctrl+f"},
                {"expect": {"event": "action", "fields": {"name": "focus_search"}, "within": 5}},
                {"type": "sin"},
                {"expect": {"event": "text", "fields": {"value": "sin"}, "within": 8}},
                {"expect": {"event": "search", "fields": {"open": "1"}, "within": 5}},
                {
                    "expect": {
                        "event": "search_suggestions",
                        "fields": {"count": "5", "query": "sin", "empty_template": "0"},
                        "within": 5,
                    }
                },
                {
                    "expect": {
                        "event": "suggestion",
                        "fields": {
                            "kind": "Song",
                            "text": "Sintel Theme",
                            "accessible": "Song Sintel Theme",
                            "icon": "Audio",
                        },
                        "within": 5,
                    }
                },
                {
                    "expect": {
                        "event": "suggestion",
                        "fields": {
                            "kind": "Album",
                            "text": "Sintel OST",
                            "accessible": "Album Sintel OST",
                            "icon": "MusicAlbum",
                        },
                        "within": 5,
                    }
                },
                {"expect": {"event": "search_highlight", "fields": {"index": "0", "text": "Sintel Theme"}, "within": 5}},
                {"key": "Down"},
                {"expect": {"event": "search_highlight", "fields": {"index": "1", "text": "Sintel"}, "within": 5}},
                {"key": "Enter"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "search_choose", "kind": "Video", "text": "Sintel"},
                        "within": 5,
                    }
                },
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "play_media", "text": "Sintel", "deferred": "1"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "player", "fields": {"visibility": "minimal"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "Expanded", "player": "minimal"}, "within": 5}},
                {"expect": {"event": "text", "fields": {"value": ""}, "within": 5}},
                {"wait_marker": {"event": "control", "fields": {"label": "Restore immersive view"}, "timeout": 8}},
                {"click_control": "Restore immersive view"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "restore_player", "source": "button"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "player", "fields": {"visibility": "visible"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "Hidden", "player": "visible"}, "within": 5}},
                {"screenshot": "shell_player_overlay"},
                # Escape in Default mode hides controls (player stays visible).
                {"key": "Escape"},
                {"expect": {"event": "action", "fields": {"name": "escape_player", "stage": "controls"}, "within": 5}},
                {"expect_absent": {"event": "player", "fields": {"visibility": "minimal"}}},
                {"quit": "close"},
            ],
            timeout=120,
        ),
        Case(
            name="shell_search_details",
            description=(
                "Search choose album -> AlbumDetails placeholder with entity parameter and cleared selection; "
                "submit unmatched query -> SearchResult placeholder with trimmed query and cleared search; "
                "blank submit does nothing."
            ),
            tags=["shell", "search"],
            steps=[
                {"launch": {"args": ["--test-mode"], "env": {"SCREENBOX_E2E_SEARCH_FIXTURE": "1"}}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {"key": "ctrl+f"},
                {"type": "sin"},
                {"expect": {"event": "text", "fields": {"value": "sin"}, "within": 8}},
                {"expect": {"event": "search_suggestions", "fields": {"count": "5"}, "within": 5}},
                {"key": "Down"},
                {"key": "Down"},
                {"key": "Down"},
                {"expect": {"event": "search_highlight", "fields": {"index": "3", "text": "Sintel OST"}, "within": 5}},
                {"key": "Enter"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "search_choose", "kind": "Album", "text": "Sintel OST"},
                        "within": 5,
                    }
                },
                {
                    "expect": {
                        "event": "action",
                        "fields": {
                            "name": "navigate",
                            "route": "album_details",
                            "page": "Sintel OST",
                            "selected": "none",
                            "back": "1",
                            "param": "Sintel OST",
                        },
                        "within": 5,
                    }
                },
                {
                    "expect": {
                        "event": "state",
                        "fields": {"route": "album_details", "title": "Sintel OST", "selected": "none", "back": "1"},
                        "within": 5,
                    }
                },
                {"key": "alt+Left"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "back", "handled": "1", "stage": "frame", "route": "home"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "state", "fields": {"route": "home", "selected": "home"}, "within": 5}},
                {"key": "ctrl+f"},
                {"type": "zzzz"},
                {"expect": {"event": "text", "fields": {"value": "zzzz"}, "within": 8}},
                {
                    "expect": {
                        "event": "search_suggestions",
                        "fields": {"count": "0", "query": "zzzz", "empty_template": "1"},
                        "within": 5,
                    }
                },
                # Enter on the "No results" row chooses the None suggestion: clears without navigating.
                {"key": "Enter"},
                {"expect": {"event": "action", "fields": {"name": "search_noop"}, "within": 5}},
                {"expect": {"event": "text", "fields": {"value": ""}, "within": 5}},
                {"expect_absent": {"event": "action", "fields": {"name": "navigate"}}},
                # Escape closes the list; Enter with the list closed submits the raw typed query.
                {"key": "ctrl+f"},
                {"type": "zzzz"},
                {"expect": {"event": "search_suggestions", "fields": {"count": "0", "query": "zzzz", "empty_template": "1"}, "within": 5}},
                {"key": "Escape"},
                {"expect": {"event": "search", "fields": {"open": "0", "query": "zzzz"}, "within": 5}},
                {"key": "Enter"},
                {
                    "expect": {
                        "event": "action",
                        "fields": {"name": "search_submit", "query": "zzzz", "results": "0", "route": "search_result"},
                        "within": 5,
                    }
                },
                {
                    "expect": {
                        "event": "action",
                        "fields": {
                            "name": "navigate",
                            "route": "search_result",
                            "page": 'Search results for "zzzz"',
                            "selected": "none",
                            "back": "1",
                            "param": "zzzz",
                        },
                        "within": 5,
                    }
                },
                {
                    "expect": {
                        "event": "state",
                        "fields": {
                            "route": "search_result",
                            "title": 'Search results for "zzzz"',
                            "selected": "none",
                            "back": "1",
                        },
                        "within": 5,
                    }
                },
                {"expect": {"event": "text", "fields": {"value": ""}, "within": 5}},
                {"key": "alt+Left"},
                {"expect": {"event": "state", "fields": {"route": "home", "selected": "home"}, "within": 5}},
                # Whitespace-only submit does nothing.
                {"key": "ctrl+f"},
                {"type": "   "},
                {"expect": {"event": "text", "fields": {"value": "   "}, "within": 8}},
                {"key": "Enter"},
                {"expect": {"event": "action", "fields": {"name": "search_noop"}, "within": 5}},
                {"expect_absent": {"event": "action", "fields": {"name": "navigate"}}},
                {"quit": "close"},
            ],
            timeout=120,
        ),
        Case(
            name="window_modes",
            description=(
                "Player placeholder window modes: fullscreen F/F11, Escape exits mode, compact overlay Ctrl+M, "
                "fullscreen ignored while compact, Exit compact restores bounds, Escape collapses to minimal, "
                "I restores, navigation collapses the player."
            ),
            tags=["shell", "window"],
            steps=[
                {"launch": {"args": ["--test-mode", "--geometry", "800x600+0+0"], "env": {"SCREENBOX_E2E_MEDIA": "1"}}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {"expect": {"event": "player", "fields": {"visibility": "visible"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "Hidden", "player": "visible"}, "within": 5}},
                {"key": "f"},
                {"expect": {"event": "input", "fields": {"action": "ToggleFullscreen"}, "within": 5}},
                {"expect": {"event": "action", "fields": {"name": "fullscreen", "on": "1"}, "within": 5}},
                {"expect": {"event": "window_mode", "fields": {"mode": "FullScreen"}, "within": 5}},
                {"key": "f"},
                {"expect": {"event": "action", "fields": {"name": "fullscreen", "on": "0"}, "within": 5}},
                {"expect": {"event": "window_mode", "fields": {"mode": "Default"}, "within": 5}},
                {"key": "F11"},
                {"expect": {"event": "window_mode", "fields": {"mode": "FullScreen"}, "within": 5}},
                {"key": "Escape"},
                {"expect": {"event": "action", "fields": {"name": "escape_player", "stage": "window_mode"}, "within": 5}},
                {"expect": {"event": "window_mode", "fields": {"mode": "Default"}, "within": 5}},
                {"key": "ctrl+m"},
                {"expect": {"event": "action", "fields": {"name": "compact_overlay", "on": "1"}, "within": 5}},
                {"expect": {"event": "window_mode", "fields": {"mode": "Compact"}, "within": 5}},
                {"key": "f"},
                {"expect": {"event": "action", "fields": {"name": "fullscreen", "ignored": "1"}, "within": 5}},
                {"key": "ctrl+m"},
                {"expect": {"event": "action", "fields": {"name": "compact_overlay", "on": "0"}, "within": 5}},
                {"expect": {"event": "window_mode", "fields": {"mode": "Default"}, "within": 5}},
                # Escape in Default mode hides controls without collapsing the player.
                {"key": "Escape"},
                {"expect": {"event": "action", "fields": {"name": "escape_player", "stage": "controls"}, "within": 5}},
                {"expect_absent": {"event": "player", "fields": {"visibility": "minimal"}}},
                # Back (Alt+Left) collapses the visible player to the mini player.
                {"key": "alt+Left"},
                {"expect": {"event": "action", "fields": {"name": "back", "stage": "player"}, "within": 5}},
                {"expect": {"event": "player", "fields": {"visibility": "minimal"}, "within": 5}},
                {"key": "i"},
                {"expect": {"event": "input", "fields": {"action": "RestorePlayer"}, "within": 5}},
                {"expect": {"event": "action", "fields": {"name": "restore_player"}, "within": 5}},
                {"expect": {"event": "player", "fields": {"visibility": "visible"}, "within": 5}},
                {"key": "ctrl+u"},
                {"expect": {"event": "action", "fields": {"name": "player_collapse", "state": "minimal"}, "within": 5}},
                {"expect": {"event": "action", "fields": {"name": "navigate", "route": "music", "page": "Music"}, "within": 5}},
                {"expect": {"event": "player", "fields": {"visibility": "minimal"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"route": "music", "player": "minimal"}, "within": 5}},
                {"quit": "close"},
            ],
            timeout=120,
        ),
        Case(
            name="input_matrix",
            description=(
                "Injected-input matrix through the winit host and P6-B3 registry: player transport/seek/volume, "
                "mute/shuffle/repeat/subtitles, resize, numpad seek percent, Space hold debounce/preview, wheel and "
                "slide gestures, disabled selection conditions."
            ),
            tags=["input"],
            steps=[
                {"launch": {"args": ["--test-mode", "--geometry", "1280x720+0+0"], "env": {"SCREENBOX_E2E_MEDIA": "1"}}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {"expect": {"event": "player", "fields": {"visibility": "visible"}, "within": 5}},
                {"key": "p"},
                {"expect": {"event": "input", "fields": {"action": "PlayPause"}, "within": 5}},
                {"expect": {"event": "action", "fields": {"name": "deferred", "action": "PlayPause"}, "within": 5}},
                {"key": "k"},
                {"expect": {"event": "input", "fields": {"action": "PlayPause"}, "count": 1, "within": 5}},
                {"key": "Left"},
                {"expect": {"event": "input", "fields": {"action": "SeekBackward"}, "within": 5}},
                {"key": "ctrl+Left"},
                {"expect": {"event": "input", "fields": {"action": "SeekBackwardDouble"}, "within": 5}},
                {"key": "shift+Left"},
                {"expect": {"event": "input", "fields": {"action": "SeekBackwardSlow"}, "within": 5}},
                {"key": "Right"},
                {"expect": {"event": "input", "fields": {"action": "SeekForward"}, "within": 5}},
                {"key": "ctrl+Right"},
                {"expect": {"event": "input", "fields": {"action": "SeekForwardDouble"}, "within": 5}},
                {"key": "shift+Right"},
                {"expect": {"event": "input", "fields": {"action": "SeekForwardSlow"}, "within": 5}},
                {"key": "j"},
                {"expect": {"event": "input", "fields": {"action": "RewindStep"}, "within": 5}},
                {"key": "l"},
                {"expect": {"event": "input", "fields": {"action": "FastForwardStep"}, "within": 5}},
                {"key": "equal"},
                {"expect": {"event": "input", "fields": {"action": "VolumeUp"}, "within": 5}},
                {"key": "minus"},
                {"expect": {"event": "input", "fields": {"action": "VolumeDown"}, "within": 5}},
                {"key": "Up"},
                {"expect": {"event": "input", "fields": {"action": "VolumeUp"}, "within": 5}},
                {"key": "Down"},
                {"expect": {"event": "input", "fields": {"action": "VolumeDown"}, "within": 5}},
                {"key": "m"},
                {"expect": {"event": "input", "fields": {"action": "ToggleMute"}, "within": 5}},
                {"key": "ctrl+s"},
                {"expect": {"event": "input", "fields": {"action": "ToggleShuffle"}, "within": 5}},
                {"key": "ctrl+r"},
                {"expect": {"event": "input", "fields": {"action": "ToggleRepeat"}, "within": 5}},
                {"key": "c"},
                {"expect": {"event": "input", "fields": {"action": "ToggleSubtitle"}, "within": 5}},
                {"key": "ctrl+c"},
                {"expect": {"event": "input", "fields": {"action": "CycleSubtitleForward"}, "within": 5}},
                {"key": "ctrl+shift+c"},
                {"expect": {"event": "input", "fields": {"action": "CycleSubtitleBackward"}, "within": 5}},
                {"key": "KP_5"},
                {"expect": {"event": "input", "fields": {"action": "SeekPercent(50)"}, "within": 5}},
                {"expect": {"event": "action", "fields": {"name": "seek_percent", "percent": "50", "deferred": "1"}, "within": 5}},
                {"key": "ctrl+equal"},
                {"expect": {"event": "input", "fields": {"action": "ResizeGrow"}, "within": 5}},
                {"expect": {"event": "action", "fields": {"name": "resize", "kind": "grow"}, "within": 5}},
                {"key": "ctrl+minus"},
                {"expect": {"event": "input", "fields": {"action": "ResizeShrink"}, "within": 5}},
                {"key": "1"},
                {"expect": {"event": "input", "fields": {"action": "Resize50Percent"}, "within": 5}},
                {"key": "2"},
                {"expect": {"event": "input", "fields": {"action": "Resize100Percent"}, "within": 5}},
                {"key": "3"},
                {"expect": {"event": "input", "fields": {"action": "Resize150Percent"}, "within": 5}},
                {"key": "4"},
                {"expect": {"event": "input", "fields": {"action": "ResizeFit"}, "within": 5}},
                {"wait": 0.4},
                # Space tap toggles immediately on release (< 500 ms debounce).
                {"key": "space"},
                {"expect": {"event": "hold", "fields": {"phase": "release", "toggle": "1"}, "within": 5}},
                {"expect": {"event": "action", "fields": {"name": "play_pause", "source": "hold"}, "within": 5}},
                # Space hold > 500 ms enters rate preview and restores on release.
                {"keydown": "space"},
                {"wait": 0.8},
                {"expect": {"event": "input", "fields": {"action": "PlayPauseHold"}, "within": 5}},
                {"expect": {"event": "hold", "fields": {"phase": "tick", "rate": "2.0", "osd": "RateUp"}, "within": 5}},
                {"keyup": "space"},
                {"expect": {"event": "hold", "fields": {"phase": "release", "rate": "1.0", "osd": "RateDown"}, "within": 5}},
                # Wheel over the player (vertical -> volume).
                {"scroll": {"dir": "up", "count": 2, "x": 400, "y": 300}},
                {"expect": {"event": "wheel", "fields": {"surface": "player_vertical", "kind": "volume"}, "within": 5}},
                # Pointer slide over the player (drag right -> seek).
                {"drag": [300, 300, 520, 300]},
                {"expect": {"event": "gesture", "fields": {"kind": "slide"}, "within": 5}},
                {"expect": {"event": "gesture", "fields": {"kind": "slide_end"}, "within": 5}},
                # Selection keys are blocked when there is no list/selection (no action, no OSD).
                {"key": "ctrl+a"},
                {"key": "Delete"},
                {"wait": 0.4},
                {"expect_absent": {"event": "input", "fields": {"action": "SelectAll"}}},
                {"expect_absent": {"event": "input", "fields": {"action": "DeleteSelection"}}},
                {"expect_absent": {"event": "hold"}},
                {"expect_absent": {"event": "action", "fields": {"name": "deferred"}}},
                # Escape in Default mode hides controls; the player stays visible.
                {"key": "Escape"},
                {"expect": {"event": "input", "fields": {"action": "EscapePlayer"}, "within": 5}},
                {"expect": {"event": "action", "fields": {"name": "escape_player", "stage": "controls"}, "within": 5}},
                {"expect_absent": {"event": "player", "fields": {"visibility": "minimal"}}},
                {"key": "Escape"},
                {"wait": 0.3},
                {"expect_absent": {"event": "input", "fields": {"action": "ClearSelection"}}},
                {"quit": "close"},
            ],
            timeout=150,
        ),
        Case(
            name="critical_error",
            description=(
                "Critical error state: ErrorInfo shown, titlebar Standard/16 pt margin, navigation collapsed and "
                "navigation shortcuts disabled until resolved."
            ),
            tags=["shell"],
            steps=[
                {"launch": {"args": ["--test-mode"], "env": {"SCREENBOX_E2E_CRITICAL_ERROR": "1"}}},
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {"expect": {"event": "error", "fields": {"shown": "1"}, "within": 5}},
                {
                    "expect": {
                        "event": "state",
                        "fields": {"state": "CriticalErrorVisible", "width": "1280"},
                        "within": 5,
                    }
                },
                {"key": "ctrl+e"},
                {"key": "ctrl+u"},
                {"wait": 0.4},
                {"expect_absent": {"event": "input", "fields": {"action": "TogglePane"}}},
                {"expect_absent": {"event": "input", "fields": {"action": "NavigateMusic"}}},
                {"screenshot": "critical_error"},
                {"assert_screenshot_not_blank": "critical_error.png"},
                {"assert_screenshot_has_text": "critical_error.png"},
                {"quit": "close"},
            ],
            timeout=90,
        ),
        Case(
            name="dnd_drop",
            description=(
                "Documented DnD test hook: dropping a media file on the shell plays it (opens the player "
                "placeholder) and an unsupported file is rejected with no action."
            ),
            tags=["input"],
            steps=[
                {
                    "launch": {
                        "args": ["--test-mode"],
                        "env": {"SCREENBOX_E2E_DROP": "/tmp/sample.mkv,/tmp/note.unknownbin"},
                    }
                },
                {"wait_window": {"title": "Screenbox", "timeout": 30}},
                {"wait_marker": {"event": "first_frame", "timeout": 30}},
                {"focus": {"title": "Screenbox"}},
                {
                    "expect": {
                        "event": "dnd",
                        "fields": {"kind": "drop", "target": "Shell", "accepted": "1", "action": "PlayFiles"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "action", "fields": {"name": "drop_play", "target": "Shell"}, "within": 5}},
                {
                    "expect": {
                        "event": "dnd",
                        "fields": {"kind": "drop", "accepted": "0", "action": "Reject"},
                        "within": 5,
                    }
                },
                {"expect": {"event": "player", "fields": {"visibility": "minimal"}, "within": 5}},
                {"expect": {"event": "state", "fields": {"state": "Expanded", "player": "minimal"}, "within": 5}},
                {"quit": "close"},
            ],
            timeout=90,
        ),
        Case(
            name="bad-args",
            description="An unknown option exits 2 with a usage message instead of opening a window.",
            tags=["cli"],
            steps=[
                {"run": {"args": ["--nope"], "expect_exit": 2, "expect_stderr_contains": "unknown option"}},
            ],
            timeout=30,
        ),
        Case(
            name="print-dirs",
            description="--print-dirs resolves XDG overrides and exits 0.",
            tags=["cli"],
            steps=[
                {
                    "run": {
                        "args": [
                            "--print-dirs",
                            "--data-dir", "/tmp/sbx-e2e/data",
                            "--config-dir", "/tmp/sbx-e2e/config",
                            "--cache-dir", "/tmp/sbx-e2e/cache",
                        ],
                        "expect_exit": 0,
                        "expect_stdout_contains": "data=/tmp/sbx-e2e/data",
                    }
                },
            ],
            timeout=30,
        ),
        Case(
            name="print-manifest",
            description="--print-manifest lists the manifest's file-type associations and a MimeType line.",
            tags=["cli", "i18n"],
            steps=[
                {
                    "run": {
                        "args": ["--print-manifest"],
                        "expect_exit": 0,
                        # 47 associations / 59 extensions, and one association with its localized display name.
                        "expect_stdout_contains": "47 associations, 59 extensions",
                    }
                },
                {
                    "run": {
                        "args": ["--print-manifest"],
                        "expect_exit": 0,
                        "expect_stdout_contains": "MPEG-4 Video",
                    }
                },
                {
                    "run": {
                        "args": ["--print-manifest"],
                        "expect_exit": 0,
                        "expect_stdout_contains": "MimeType=application/mxf;",
                    }
                },
            ],
            timeout=30,
        ),
    ]
    return cases


def load_cases(path: Path | None) -> list[Case]:
    """Load built-in cases, optionally replacing them with a JSON file."""
    if path is None:
        return builtin_cases()
    raw = json.loads(path.read_text())
    cases = []
    for entry in raw:
        cases.append(
            Case(
                name=entry["name"],
                description=entry.get("description", ""),
                steps=entry["steps"],
                timeout=entry.get("timeout", 60.0),
                tags=entry.get("tags", []),
            )
        )
    return cases


# ---------------------------------------------------------------------------
# results
# ---------------------------------------------------------------------------

@dataclass
class StepResult:
    step: str
    ok: bool
    detail: str = ""
    duration: float = 0.0


@dataclass
class CaseResult:
    case: str
    ok: bool
    steps: list[StepResult] = field(default_factory=list)
    duration: float = 0.0
    error: str = ""


# ---------------------------------------------------------------------------
# app process
# ---------------------------------------------------------------------------

class AppProcess:
    """The Screenbox process under test, with marker capture."""

    def __init__(self, binary: Path, args: list[str], env: dict[str, str], log_path: Path) -> None:
        self.binary = binary
        self.args = args
        self.markers: list[Marker] = []
        self.log_path = log_path
        self.lines: list[str] = []
        self._log = log_path.open("w", encoding="utf-8")
        self.proc = subprocess.Popen(
            [str(binary), *args],
            stdout=self._log,
            stderr=subprocess.STDOUT,
            env=env,
            start_new_session=True,
        )
        self.started = time.monotonic()
        self._offset = 0
        self.step_cursor = 0

    def poll(self) -> None:
        """Read any new log lines and parse markers out of them."""
        try:
            with self.log_path.open("r", encoding="utf-8", errors="replace") as handle:
                handle.seek(self._offset)
                for line in handle:
                    self._offset += len(line.encode("utf-8", errors="replace"))
                    line = line.rstrip("\n")
                    if not line:
                        continue
                    self.lines.append(line)
                    parsed = parse_marker(line)
                    if parsed:
                        event, fields = parsed
                        # Prefer the app's own `at=` timestamp: the file is polled, so read time
                        # would smear every marker in a batch onto one instant.
                        try:
                            t = float(fields["at"]) / 1000.0
                        except (KeyError, ValueError):
                            t = time.monotonic() - self.started
                        self.markers.append(Marker(event, fields, t, line))
        except FileNotFoundError:
            pass

    def mark_step(self) -> None:
        """Record a marker cursor so the next action's expectations only see fresh markers."""
        self.poll()
        self.step_cursor = len(self.markers)

    def wait_marker(self, event: str, timeout: float, fields: dict[str, str] | None = None) -> Marker | None:
        """Block until a marker matching `event` (and `fields`) arrives after the step cursor."""
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            self.poll()
            for marker in self.markers[self.step_cursor:]:
                if marker.event != event:
                    continue
                if fields and any(marker.fields.get(k) != v for k, v in fields.items()):
                    continue
                return marker
            if self.proc.poll() is not None:
                self.poll()
                return None
            time.sleep(0.05)
        return None

    def find(self, event: str, fields: dict[str, str] | None = None, since: int | None = None) -> list[Marker]:
        self.poll()
        start = self.step_cursor if since is None else since
        return [
            m for m in self.markers[start:]
            if m.event == event and (not fields or all(m.fields.get(k) == v for k, v in fields.items()))
        ]

    def alive(self) -> bool:
        return self.proc.poll() is None

    def stop(self, timeout: float = 10.0) -> int | None:
        """Ask the process to exit, then kill it. Returns the exit code if it ended on its own."""
        code = self.proc.poll()
        if code is None:
            try:
                os.killpg(os.getpgid(self.proc.pid), signal.SIGTERM)
            except (ProcessLookupError, PermissionError):
                pass
            try:
                code = self.proc.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(os.getpgid(self.proc.pid), signal.SIGKILL)
                except (ProcessLookupError, PermissionError):
                    pass
                code = self.proc.wait(timeout=5)
        self._log.close()
        return code


# ---------------------------------------------------------------------------
# runner
# ---------------------------------------------------------------------------

class Runner:
    """Executes cases against a display."""

    def __init__(self, binary: Path, display: str | None, python: str, keep: bool) -> None:
        self.binary = binary
        self.display = display
        self.python = python
        self.keep = keep
        self.window_title = "Screenbox"
        # XTEST drops events sent to an unfocused window, so inject() focuses first.
        self.needs_focus = True

    # -- helpers ---------------------------------------------------------
    def _env(self, extra: dict[str, str] | None = None) -> dict[str, str]:
        env = dict(os.environ)
        if self.display:
            env["DISPLAY"] = self.display
            # Force the X11 backend so XTEST injection is deterministic.
            env["WINIT_UNIX_BACKEND"] = "x11"
            env.pop("WAYLAND_DISPLAY", None)
        env.setdefault("RUST_LOG", "warn")
        env.update(extra or {})
        return env

    def _inject_raw(self, *args: str) -> tuple[int, str]:
        """Runs the injector with the given args (no automatic focus)."""
        cmd = [self.python, str(SCRIPTS / "input_inject.py")]
        if self.display:
            cmd += ["--display", self.display]
        cmd += list(args)
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
        return proc.returncode, (proc.stdout + proc.stderr).strip()

    def inject(self, *args: str) -> tuple[int, str]:
        """Run the input injector, focusing the window first if that has not happened yet.

        XTEST events sent to an unfocused window are dropped **silently** — no error, no log
        line — so every case that injects must focus first. Doing it here means a case cannot
        forget; `focus` remains available as an explicit step when the window is re-created.
        """
        if self.needs_focus:
            code, out = self._focus(self.window_title)
            if code != 0:
                return code, f"auto-focus failed: {out}"
            self.needs_focus = False
        cmd = [self.python, str(SCRIPTS / "input_inject.py")]
        if self.display:
            cmd += ["--display", self.display]
        cmd += list(args)
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
        return proc.returncode, (proc.stdout + proc.stderr).strip()

    def _focus(self, title: str) -> tuple[int, str]:
        cmd = [self.python, str(SCRIPTS / "input_inject.py")]
        if self.display:
            cmd += ["--display", self.display]
        cmd += ["focus-window", title]
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
        return proc.returncode, (proc.stdout + proc.stderr).strip()

    def screenshot(self, path: Path) -> tuple[bool, str]:
        path.parent.mkdir(parents=True, exist_ok=True)
        cmd = [self.python, str(SCRIPTS / "screenshot_x11.py"), str(path)]
        if self.display:
            cmd += ["--display", self.display]
        cmd += ["--window-title", self.window_title]
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
        ok = proc.returncode == 0 and path.exists() and path.stat().st_size > 0
        return ok, (proc.stdout + proc.stderr).strip()

    def window_present(self) -> bool:
        cmd = [self.python, str(SCRIPTS / "screenshot_x11.py")]
        if self.display:
            cmd += ["--display", self.display]
        cmd += ["--list-windows"]
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=30)
        return self.window_title in proc.stdout

    def button_center(self, label: str) -> tuple[int, int] | None:
        """Unused: button positions come from the app's own `button` markers."""
        return None

    # -- one case --------------------------------------------------------
    def run_case(self, case: Case) -> CaseResult:
        result = CaseResult(case=case.name, ok=True)
        case_dir = OUT_DIR / case.name
        case_dir.mkdir(parents=True, exist_ok=True)
        started = time.monotonic()
        app: AppProcess | None = None

        try:
            for index, step in enumerate(case.steps, 1):
                kind, spec = next(iter(step.items()))
                step_started = time.monotonic()
                label = f"{index}:{kind}"
                if app is not None and kind in {
                    "key", "type", "click", "click_button", "click_control",
                    "keydown", "keyup", "drag", "scroll",
                }:
                    app.mark_step()
                try:
                    detail = self.execute(kind, spec, case, case_dir, app)
                except CaseFailure as exc:
                    result.steps.append(StepResult(label, False, str(exc), time.monotonic() - step_started))
                    result.ok = False
                    break
                except Exception as exc:  # noqa: BLE001 - harness must report, not crash
                    result.steps.append(
                        StepResult(label, False, f"{type(exc).__name__}: {exc}", time.monotonic() - step_started)
                    )
                    result.ok = False
                    break
                result.steps.append(StepResult(label, True, detail, time.monotonic() - step_started))
                # `launch` creates the process; keep the handle for later steps.
                if kind == "launch":
                    app = self.app
        finally:
            if app is not None:
                code = app.stop()
                app.poll()
                cleanup_ok = code is None or code == 0 or not result.ok
                result.steps.append(StepResult("cleanup", cleanup_ok, f"exit={code}", 0.0))
                if not cleanup_ok:
                    result.ok = False
            result.duration = time.monotonic() - started
            self._write_case_summary(result, case_dir, app)
        return result

    def execute(self, kind: str, spec, case: Case, case_dir: Path, app: AppProcess | None) -> str:
        """Run one step and return a human-readable detail. Raises CaseFailure on failure."""

        if kind == "launch":
            args = list(spec.get("args", []))
            args = self._with_test_dirs(args, case)
            env = self._env(spec.get("env"))
            self.app = AppProcess(self.binary, args, env, case_dir / "app.log")
            self.needs_focus = True
            return f"pid {self.app.proc.pid}"

        if kind == "run":
            # One-shot invocation: no window, assert on exit code and output.
            args = list(spec.get("args", []))
            proc = subprocess.run(
                [str(self.binary), *args], capture_output=True, text=True, timeout=case.timeout, env=self._env()
            )
            output = proc.stdout + proc.stderr
            (case_dir / f"run-{abs(hash(tuple(args))) % 10000}.log").write_text(output)
            expected = spec.get("expect_exit", 0)
            if proc.returncode != expected:
                raise CaseFailure(f"expected exit {expected}, got {proc.returncode}\n{output[-800:]}")
            needle = spec.get("expect_stdout_contains")
            if needle and needle not in proc.stdout:
                raise CaseFailure(f"stdout missing {needle!r}\n{proc.stdout[-800:]}")
            needle = spec.get("expect_stderr_contains")
            if needle and needle not in proc.stderr:
                raise CaseFailure(f"stderr missing {needle!r}\n{proc.stderr[-800:]}")
            return f"exit {proc.returncode}"

        if app is None:
            raise CaseFailure(f"step {kind!r} needs a running app; add a 'launch' step first")

        if kind == "wait_window":
            deadline = time.monotonic() + spec.get("timeout", 20)
            title = spec.get("title", self.window_title)
            while time.monotonic() < deadline:
                if self.window_present():
                    return f"window {title!r} mapped"
                if not app.alive():
                    raise CaseFailure(f"app exited (code {app.proc.poll()}) before the window appeared")
                time.sleep(0.1)
            raise CaseFailure(f"no window titled {title!r} after {spec.get('timeout', 20)}s")

        if kind == "wait_marker":
            event = spec["event"]
            timeout = spec.get("timeout", 20)
            marker = app.wait_marker(event, timeout, spec.get("fields"))
            if marker is None:
                raise CaseFailure(
                    f"marker {event!r} not seen within {timeout}s; markers so far: "
                    f"{[m.event for m in app.markers][-12:]}"
                )
            return f"{marker.line} @{marker.t:.2f}s"

        if kind == "focus":
            code, out = self._focus(spec.get("title", self.window_title))
            if code != 0:
                raise CaseFailure(f"focus-window failed: {out}")
            self.needs_focus = False
            return "focused"

        if kind == "key":
            if isinstance(spec, dict):
                combo = spec["combo"]
                repeat = spec.get("repeat", 1)
                args = ["key", str(combo)]
                if repeat > 1:
                    args += ["--repeat", str(repeat)]
                code, out = self.inject(*args)
                if code != 0:
                    raise CaseFailure(f"key {spec!r} failed: {out}")
                return f"sent {combo} x{repeat}"
            code, out = self.inject("key", spec)
            if code != 0:
                raise CaseFailure(f"key {spec!r} failed: {out}")
            return f"sent {spec}"

        if kind == "type":
            code, out = self.inject("type", spec)
            if code != 0:
                raise CaseFailure(f"type failed: {out}")
            return f"typed {spec!r}"

        if kind == "click":
            if isinstance(spec, dict):
                x, y = spec["x"], spec["y"]
                button = spec.get("button", 1)
                args = ["click", str(x), str(y), str(button)]
                code, out = self.inject(*args)
                if code != 0:
                    raise CaseFailure(f"click failed: {out}")
                return f"clicked {x},{y} button {button}"
            x, y = spec
            code, out = self.inject("click", str(x), str(y))
            if code != 0:
                raise CaseFailure(f"click failed: {out}")
            return f"clicked {x},{y}"

        if kind in ("click_control", "click_button"):
            rect = self._control_rect(app, spec)
            if rect is not None:
                code, out = self.inject("click", str(rect[0]), str(rect[1]))
                if code != 0:
                    raise CaseFailure(f"click failed: {out}")
                return f"clicked control {spec!r} at {rect}"
            raise CaseFailure(
                f"control {spec!r} not found in the app's reported `control` markers"
            )

        if kind in ("keydown", "keyup"):
            code, out = self.inject(kind, spec)
            if code != 0:
                raise CaseFailure(f"{kind} {spec!r} failed: {out}")
            return f"sent {kind} {spec}"

        if kind == "drag":
            x1, y1, x2, y2 = spec
            code, out = self.inject("drag", str(x1), str(y1), str(x2), str(y2))
            if code != 0:
                raise CaseFailure(f"drag failed: {out}")
            return f"dragged {x1},{y1} -> {x2},{y2}"

        if kind == "scroll":
            direction = spec.get("dir", "down")
            count = spec.get("count", 5)
            args = ["scroll", direction, str(count)]
            if "x" in spec and "y" in spec:
                args += ["--x", str(spec["x"]), "--y", str(spec["y"])]
            code, out = self.inject(*args)
            if code != 0:
                raise CaseFailure(f"scroll failed: {out}")
            return f"scrolled {direction} {count}"

        if kind == "wait":
            time.sleep(float(spec))
            return f"slept {spec}s"

        if kind == "screenshot":
            name = spec if spec.endswith(".png") else f"{spec}.png"
            path = case_dir / name
            ok, out = self.screenshot(path)
            if not ok:
                raise CaseFailure(f"screenshot failed: {out}")
            return f"{path.relative_to(ROOT)} ({path.stat().st_size} bytes)"

        if kind == "expect":
            return self._expect(app, spec, negate=False)

        if kind == "expect_absent":
            return self._expect(app, spec, negate=True)

        if kind == "bench":
            return self._bench(app, spec, case_dir)

        if kind == "assert_marker_below":
            event = spec["event"]
            field = spec["field"]
            limit = float(spec["limit"])
            markers = app.find(event, spec.get("fields"))
            if not markers:
                raise CaseFailure(f"no {event!r} marker to assert on")
            try:
                value = float(markers[0].fields[field])
            except (KeyError, ValueError):
                raise CaseFailure(f"{event}.{field} is not numeric: {markers[0].line}") from None
            if value > limit:
                raise CaseFailure(f"{event}.{field} = {value} exceeds {limit}")
            return f"{event}.{field} = {value} <= {limit}"

        if kind == "assert_screenshot_not_blank":
            path = case_dir / spec
            stats = image_stats(path)
            if stats["unique_colours"] < 8:
                raise CaseFailure(f"{spec} looks blank: only {stats['unique_colours']} distinct colours")
            return f"{stats['unique_colours']} distinct colours, {stats['non_bg_ratio']:.1%} non-background"

        if kind == "assert_screenshot_has_text":
            path = case_dir / spec
            stats = image_stats(path)
            # Text produces many mid-luminance transitions. A missing font atlas renders every
            # glyph as an empty box, which collapses the edge count far below this floor.
            if stats["edges"] < 2000:
                raise CaseFailure(
                    f"{spec} has only {stats['edges']} edges — text may be missing (font atlas not loaded?)"
                )
            return f"{stats['edges']} edges detected (text present)"

        if kind == "assert_rss_below_mb":
            rss = read_rss_mb(app.proc.pid)
            if rss is None:
                raise CaseFailure("cannot read RSS")
            if rss > float(spec):
                raise CaseFailure(f"RSS {rss:.1f} MB exceeds {spec} MB")
            return f"RSS {rss:.1f} MB <= {spec} MB"

        if kind == "quit":
            mode = spec
            if mode == "kill":
                app.stop()
                return "killed"
            if mode in ("close", "shortcut"):
                # WM_DELETE_WINDOW, the window-manager close path. There is no app-level quit
                # shortcut: Ctrl+Q is NavigateQueue in the upstream accelerator table.
                if self.needs_focus:
                    self._focus(self.window_title)
                    self.needs_focus = False
                code, out = self._inject_raw("close-window", self.window_title)
                if code != 0:
                    raise CaseFailure(f"close-window failed: {out}")
                deadline = time.monotonic() + 10
                while time.monotonic() < deadline and app.alive():
                    time.sleep(0.05)
                if app.alive():
                    raise CaseFailure("app ignored WM_DELETE_WINDOW")
                code = app.proc.returncode
                if code != 0:
                    raise CaseFailure(f"app exited with code {code} after WM_DELETE_WINDOW")
                # Wait briefly for the clean-shutdown marker emitted after the event loop exits.
                shutdown = app.wait_marker("shutdown", 2.0, {"reason": "clean"})
                if shutdown is None:
                    raise CaseFailure("missing shutdown reason=clean marker after close")
                return f"exited {code}"
            raise CaseFailure(f"unknown quit mode {mode!r}")

        raise CaseFailure(f"unknown step {kind!r}")

    # -- step implementations -------------------------------------------
    def _with_test_dirs(self, args: list[str], case: Case) -> list[str]:
        """Give each case a private data/config/cache tree so runs are independent."""
        base = OUT_DIR / case.name / "xdg"
        return [
            *args,
            "--data-dir", str(base / "data"),
            "--config-dir", str(base / "config"),
            "--cache-dir", str(base / "cache"),
        ]

    def _control_rect(self, app: AppProcess, label: str) -> tuple[int, int] | None:
        """Return the root-space centre of a labelled control from the app's `control` markers.

        The shell reports `sx`/`sy` (root coordinates) when the backend exposes the window
        origin; the newest matching marker wins because the layout changes with the pane mode.
        """
        latest: tuple[int, int] | None = None
        # Controls are emitted every frame; use the newest marker across the whole session.
        for marker in app.find("control", since=0):
            if marker.fields.get("label") != label:
                continue
            try:
                latest = int(float(marker.fields["sx"])), int(float(marker.fields["sy"]))
            except (KeyError, ValueError):
                return None
        return latest

    def _expect(self, app: AppProcess, spec: dict, negate: bool) -> str:
        event = spec["event"]
        fields = spec.get("fields")
        within = spec.get("within")
        count = spec.get("count")

        if within is not None:
            deadline = time.monotonic() + float(within)
            while time.monotonic() < deadline:
                found = app.find(event, fields)
                if negate and found:
                    raise CaseFailure(f"unexpected marker {event} {fields or ''}")
                if not negate and found and (count is None or len(found) >= count):
                    break
                time.sleep(0.05)

        found = app.find(event, fields)
        if negate:
            if found:
                raise CaseFailure(f"unexpected marker {event} {fields or ''}: {found[0].line}")
            return f"no {event} {fields or ''}"
        if not found:
            raise CaseFailure(
                f"marker {event} {fields or ''} not found; saw {[m.event for m in app.markers][-12:]}"
            )
        if count is not None and len(found) < count:
            raise CaseFailure(f"marker {event} {fields or ''} seen {len(found)} time(s), expected {count}")
        return f"{found[0].line} ({len(found)}x)"

    def _bench(self, app: AppProcess, spec: dict, case_dir: Path) -> str:
        duration = spec.get("duration", 3)
        label = spec.get("label", "run")
        checks = spec.get("check", [])
        out = case_dir / f"bench-{label}.json"
        cmd = [
            self.python, str(SCRIPTS / "bench.py"),
            "--pid", str(app.proc.pid),
            "--duration", str(duration),
            "--label", label,
            "--out", str(out),
        ]
        if checks:
            cmd += ["--check", *checks]
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=float(duration) + 60)
        detail = (proc.stdout + proc.stderr).strip()
        (case_dir / f"bench-{label}.txt").write_text(detail)
        if proc.returncode != 0:
            raise CaseFailure(f"budget check failed:\n{detail}")
        return detail.replace("\n", " | ")[:400]

    def _write_case_summary(self, result: CaseResult, case_dir: Path, app: AppProcess | None) -> None:
        lines = [f"case: {result.case}", f"ok: {result.ok}", f"duration: {result.duration:.2f}s", ""]
        for step in result.steps:
            status = "PASS" if step.ok else "FAIL"
            lines.append(f"[{status}] {step.step} ({step.duration:.2f}s) {step.detail}")
        if app is not None:
            lines.append("")
            lines.append(f"markers: {len(app.markers)}")
            for marker in app.markers:
                lines.append(f"  @{marker.t:7.2f}s {marker.line}")
        (case_dir / "result.txt").write_text("\n".join(lines) + "\n")


class CaseFailure(Exception):
    """A step's assertion failed."""


def read_rss_mb(pid: int) -> float | None:
    try:
        with open(f"/proc/{pid}/status", encoding="utf-8") as handle:
            for line in handle:
                if line.startswith("VmRSS:"):
                    return int(line.split()[1]) / 1024
    except (FileNotFoundError, ProcessLookupError):
        return None
    return None


def decode_png(path: Path) -> tuple[int, int, int, bytes]:
    """Decode an 8-bit non-interlaced PNG into (width, height, bytes_per_pixel, pixels).

    Stdlib only (`zlib` + `struct`), so the harness does not depend on Pillow being installed on
    a CI runner. Supports colour types 0/2/6 (grey, RGB, RGBA) and all five filter types, which
    covers everything `screenshot_x11.py` writes and anything `grim`/`import` produces.
    """
    import struct
    import zlib

    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path} is not a PNG")
    pos = 8
    idat = b""
    width = height = None
    colour_type = None
    while pos < len(data):
        length, tag = struct.unpack(">I4s", data[pos : pos + 8])
        pos += 8
        chunk = data[pos : pos + length]
        pos += length + 4
        if tag == b"IHDR":
            width, height, depth, colour_type, _, _, interlace = struct.unpack(">IIBBBBB", chunk)
            if depth != 8 or interlace != 0:
                raise ValueError(f"{path}: only 8-bit non-interlaced PNGs are supported")
        elif tag == b"IDAT":
            idat += chunk
        elif tag == b"IEND":
            break
    if width is None or height is None:
        raise ValueError(f"{path}: missing IHDR")
    bpp = {0: 1, 2: 3, 6: 4}[colour_type]
    raw = zlib.decompress(idat)
    stride = width * bpp
    pixels = bytearray(height * stride)
    previous = bytearray(stride)
    cursor = 0
    for row in range(height):
        filter_type = raw[cursor]
        cursor += 1
        line = bytearray(raw[cursor : cursor + stride])
        cursor += stride
        if filter_type == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 0xFF
        elif filter_type == 2:
            for i in range(stride):
                line[i] = (line[i] + previous[i]) & 0xFF
        elif filter_type == 3:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((left + previous[i]) >> 1)) & 0xFF
        elif filter_type == 4:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                up = previous[i]
                up_left = previous[i - bpp] if i >= bpp else 0
                pa, pb, pc = abs(up - up_left), abs(left - up_left), abs(left + up - 2 * up_left)
                predictor = left if (pa <= pb and pa <= pc) else (up if pb <= pc else up_left)
                line[i] = (line[i] + predictor) & 0xFF
        elif filter_type != 0:
            raise ValueError(f"{path}: unknown PNG filter {filter_type}")
        pixels[row * stride : (row + 1) * stride] = line
        previous = line
    return width, height, bpp, bytes(pixels)


def image_stats(path: Path) -> dict[str, float]:
    """Cheap structural statistics used to catch blank frames and missing fonts.

    Returns `unique_colours`, `edges` (horizontal luminance transitions above a threshold) and
    `non_bg_ratio` (fraction of pixels that are not the dominant background colour). Measured on
    a real probe screenshot: 54k colours, ~11k edges, 87 % background. An empty-box render (font
    atlas missing) collapses the edge count because every glyph becomes the same outline.
    """
    width, height, bpp, pixels = decode_png(path)
    if bpp < 3:
        raise ValueError("image_stats needs an RGB or RGBA screenshot")
    seen: set[tuple[int, int, int]] = set()
    counts: dict[tuple[int, int, int], int] = {}
    edges = 0
    for y in range(height):
        row = y * width * bpp
        previous_luma = None
        for x in range(width):
            i = row + x * bpp
            rgb = (pixels[i], pixels[i + 1], pixels[i + 2])
            counts[rgb] = counts.get(rgb, 0) + 1
            if len(seen) < 100_000:
                seen.add(rgb)
            luma = (rgb[0] * 299 + rgb[1] * 587 + rgb[2] * 114) // 1000
            if previous_luma is not None and abs(luma - previous_luma) > 40:
                edges += 1
            previous_luma = luma
    total = width * height
    background = max(counts.values()) if counts else 0
    return {
        "unique_colours": float(len(seen)),
        "edges": float(edges),
        "non_bg_ratio": 1.0 - background / total if total else 0.0,
    }


# ---------------------------------------------------------------------------
# environment
# ---------------------------------------------------------------------------

def ensure_display(requested: str | None, start_headless: bool) -> tuple[str | None, subprocess.Popen | None]:
    """Return (display, started_helper).

    If `requested` is given, use it. Otherwise start the private headless Weston+Xwayland
    pair via `scripts/headless_x.sh` and use the display it reports.
    """
    if requested:
        return requested, None

    if not start_headless:
        return None, None

    script = SCRIPTS / "headless_x.sh"
    proc = subprocess.run(
        ["bash", str(script), "start", "5", "1280x720"], capture_output=True, text=True, timeout=120
    )
    if proc.returncode != 0:
        raise RuntimeError(f"headless display failed: {proc.stdout}{proc.stderr}")
    print(proc.stdout.strip())
    return ":5", None


def check_prerequisites(binary: Path) -> list[str]:
    problems = []
    if not binary.exists():
        problems.append(f"binary not found: {binary} (run `cargo build --release`)")
    for script in ("input_inject.py", "screenshot_x11.py", "bench.py"):
        if not (SCRIPTS / script).exists():
            problems.append(f"missing helper: scripts/{script}")
    for tool in ("libX11.so.6", "libXtst.so.6"):
        found = subprocess.run(
            ["bash", "-c", f"ldconfig -p 2>/dev/null | grep -q {tool}"], capture_output=True
        )
        if found.returncode != 0:
            problems.append(f"missing X11 library: {tool} (XTEST injection needs it)")
    return problems


# ---------------------------------------------------------------------------
# reporting
# ---------------------------------------------------------------------------

def print_result(result: CaseResult, verbose: bool) -> None:
    status = "PASS" if result.ok else "FAIL"
    colour = "\033[32m" if result.ok else "\033[31m"
    print(f"{colour}{status}\033[0m {result.case} ({result.duration:.1f}s)  {result.case and ''}", end="")
    print()
    for step in result.steps:
        if step.ok and not verbose:
            continue
        mark = "\033[32m  ok\033[0m" if step.ok else "\033[31m  fail\033[0m"
        print(f"{mark} {step.step} ({step.duration:.2f}s) {step.detail}")
    if not result.ok:
        print(f"     artifacts: {(OUT_DIR / result.case).relative_to(ROOT)}/")


def write_junit(results: list[CaseResult], path: Path) -> None:
    suite = ET.Element(
        "testsuite",
        {
            "name": "screenbox-e2e",
            "tests": str(len(results)),
            "failures": str(sum(1 for r in results if not r.ok)),
            "time": f"{sum(r.duration for r in results):.3f}",
        },
    )
    for result in results:
        case = ET.SubElement(suite, "testcase", {"name": result.case, "time": f"{result.duration:.3f}"})
        if not result.ok:
            failure = ET.SubElement(case, "failure", {"message": "case failed"})
            failure.text = "\n".join(f"{s.step}: {s.detail}" for s in result.steps if not s.ok)
        for step in result.steps:
            ET.SubElement(
                case, "system-out", {"step": step.step, "ok": str(step.ok).lower()}
            ).text = step.detail
    path.parent.mkdir(parents=True, exist_ok=True)
    ET.ElementTree(suite).write(path, encoding="utf-8", xml_declaration=True)


# ---------------------------------------------------------------------------
# main
# ---------------------------------------------------------------------------

def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("list", help="list available cases")

    run = sub.add_parser("run", help="run cases")
    run.add_argument("--case", action="append", help="run only this case (repeatable)")
    run.add_argument("--tag", action="append", help="run only cases with this tag (repeatable)")
    run.add_argument("--cases-file", help="JSON file replacing the built-in cases")
    run.add_argument("--bin", default=None, help="path to the screenbox binary")
    run.add_argument("--display", default=None, help="existing X display, e.g. :0")
    run.add_argument("--no-headless", action="store_true", help="do not start a headless display")
    run.add_argument("--junit", help="write JUnit XML here")
    run.add_argument("--keep", action="store_true", help="keep artifacts (default: keep, flag reserved)")
    run.add_argument("--verbose", action="store_true", help="print every step, not just failures")
    run.add_argument("--dry-run", action="store_true", help="validate cases without launching anything")

    args = parser.parse_args()

    cases = load_cases(Path(args.cases_file) if getattr(args, "cases_file", None) else None)

    if args.command == "list":
        for case in cases:
            tags = f" [{', '.join(case.tags)}]" if case.tags else ""
            print(f"{case.name:16s} {case.description}{tags}")
        return 0

    if args.tag:
        wanted = set(args.tag)
        cases = [c for c in cases if wanted & set(c.tags)]
    if args.case:
        wanted = set(args.case)
        unknown = wanted - {c.name for c in cases}
        if unknown:
            print(f"runner: unknown case(s): {', '.join(sorted(unknown))}", file=sys.stderr)
            return 2
        cases = [c for c in cases if c.name in wanted]
    if not cases:
        print("runner: no cases selected", file=sys.stderr)
        return 2

    if args.dry_run:
        for case in cases:
            print(f"{case.name}: {len(case.steps)} steps")
            for step in case.steps:
                kind = next(iter(step))
                print(f"  - {kind}")
        return 0

    binary = Path(args.bin) if args.bin else ROOT / "target" / "release" / "screenbox"
    if not binary.is_absolute():
        binary = (ROOT / binary).resolve()

    problems = check_prerequisites(binary)
    if problems:
        for problem in problems:
            print(f"runner: {problem}", file=sys.stderr)
        return 2

    try:
        display, _helper = ensure_display(args.display, not args.no_headless)
    except RuntimeError as exc:
        print(f"runner: {exc}", file=sys.stderr)
        return 2

    print(f"binary:  {binary}")
    print(f"display: {display or '(inherit DISPLAY)'}")
    print(f"cases:   {', '.join(c.name for c in cases)}\n")

    runner = Runner(binary, display, sys.executable, args.keep)
    results: list[CaseResult] = []
    for case in cases:
        print(f"\033[1m==> {case.name}\033[0m — {case.description}")
        result = runner.run_case(case)
        results.append(result)
        print_result(result, args.verbose)
        print()

    passed = sum(1 for r in results if r.ok)
    print(f"{passed}/{len(results)} cases passed")

    if args.junit:
        write_junit(results, Path(args.junit))
        print(f"junit: {args.junit}")

    return 0 if passed == len(results) else 1


if __name__ == "__main__":
    sys.exit(main())
