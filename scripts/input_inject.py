#!/usr/bin/env python3
"""Dependency-free X11/XTest input injector for the Screenbox Rust port E2E harness.

Uses ctypes against libX11 + libXtst (XTEST extension). No third-party Python packages.
Works against X11 windows and XWayland apps: for deterministic E2E, run the app with
WINIT_UNIX_BACKEND=x11 (or unset WAYLAND_DISPLAY) so injected events arrive as real
X11 input. Native Wayland clients do not receive XTEST events.

Examples:
    python3 scripts/input_inject.py --display :0 key ctrl+f
    python3 scripts/input_inject.py key F11
    python3 scripts/input_inject.py type "hello world"
    python3 scripts/input_inject.py click 640 360
    python3 scripts/input_inject.py drag 400 300 800 300
    python3 scripts/input_inject.py scroll down 5
    python3 scripts/input_inject.py focus-window "Screenbox"
    python3 scripts/input_inject.py sleep 500

Notes:
- key names use X11 keysym names ("ctrl+shift+s", "Left", "Right", "F11", "KP_5", "Page_Up",
  "Escape", "Return", "comma", "period", "minus", "equal", "plus", "bracketleft" etc.);
  single characters are accepted too ("ctrl+o", "p", ",", "."). Use names from
  /usr/include/X11/keysymdef.h (without the XK_ prefix) for anything non-trivial.
- `type` sends printable ASCII by keysym; non-ASCII characters are sent by temporarily
  remapping a spare keycode to the Unicode keysym (0x01000000 | codepoint). Some toolkits
  may not pick up the mapping change before key delivery; if non-ASCII typing is unreliable
  in a target widget, prefer clipboard paste in that scenario.
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.util
import os
import subprocess
import sys
import time
from typing import List, Optional, Tuple

# X11 constants
CURRENT_TIME = 0
TRUE = 1
FALSE = 0
KEY_PRESS = 2
KEY_RELEASE = 3
SHIFT_MASK = 1 << 0
LOCK_MASK = 1 << 1
CONTROL_MASK = 1 << 2
MOD1_MASK = 1 << 3
MOD4_MASK = 1 << 6

# keycodes for modifier keys are resolved via XStringToKeysym("Control_L") etc.


class X11Error(RuntimeError):
    pass


class Injector:
    def __init__(self, display_name: Optional[str] = None):
        self.x11 = self._load("X11", "libX11.so.6")
        self.xtst = self._load("Xtst", "libXtst.so.6")
        self._bind()

        name = display_name or os.environ.get("DISPLAY") or ":0"
        self.display_name = name
        dpy = self.x11.XOpenDisplay(name.encode())
        if not dpy:
            raise X11Error(
                f"cannot open X display {name!r}. Is X11/Xwayland running? (DISPLAY={os.environ.get('DISPLAY')!r})"
            )
        self.dpy = ctypes.c_void_p(dpy)
        self.screen = self.x11.XDefaultScreen(self.dpy)

    @staticmethod
    def _load(pkg: str, soname: str) -> ctypes.CDLL:
        for candidate in (soname, ctypes.util.find_library(pkg)):
            if not candidate:
                continue
            try:
                return ctypes.CDLL(candidate)
            except OSError:
                continue
        raise X11Error(f"could not load {soname} (install libX11/libXtst runtime libraries)")

    def _bind(self) -> None:
        x11 = self.x11
        xtst = self.xtst

        x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
        x11.XOpenDisplay.restype = ctypes.c_void_p
        x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
        x11.XCloseDisplay.restype = ctypes.c_int
        x11.XDefaultScreen.argtypes = [ctypes.c_void_p]
        x11.XDefaultScreen.restype = ctypes.c_int
        x11.XStringToKeysym.argtypes = [ctypes.c_char_p]
        x11.XStringToKeysym.restype = ctypes.c_ulong
        x11.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        x11.XKeysymToKeycode.restype = ctypes.c_ubyte
        x11.XKeycodeToKeysym.argtypes = [ctypes.c_void_p, ctypes.c_ubyte, ctypes.c_int]
        x11.XKeycodeToKeysym.restype = ctypes.c_ulong
        x11.XDisplayKeycodes.argtypes = [
            ctypes.c_void_p,
            ctypes.POINTER(ctypes.c_int),
            ctypes.POINTER(ctypes.c_int),
        ]
        x11.XGetKeyboardMapping.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ubyte,
            ctypes.c_int,
            ctypes.POINTER(ctypes.c_int),
        ]
        x11.XGetKeyboardMapping.restype = ctypes.POINTER(ctypes.c_ulong)
        x11.XChangeKeyboardMapping.argtypes = [
            ctypes.c_void_p,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.c_int,
        ]
        x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
        x11.XSync.restype = ctypes.c_int
        x11.XFlush.argtypes = [ctypes.c_void_p]
        x11.XFlush.restype = ctypes.c_int
        x11.XFree.argtypes = [ctypes.c_void_p]
        x11.XFree.restype = ctypes.c_int

        xtst.XTestFakeKeyEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        xtst.XTestFakeKeyEvent.restype = ctypes.c_int
        xtst.XTestFakeButtonEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_uint,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        xtst.XTestFakeButtonEvent.restype = ctypes.c_int
        xtst.XTestFakeMotionEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        xtst.XTestFakeMotionEvent.restype = ctypes.c_int

        # Focus/window helpers so injection works without a window manager
        # (private headless Xwayland has no WM to honour wmctrl activation).
        x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
        x11.XDefaultRootWindow.restype = ctypes.c_ulong
        x11.XSetInputFocus.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_int,
            ctypes.c_ulong,
        ]
        x11.XSetInputFocus.restype = ctypes.c_int
        x11.XRaiseWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        x11.XRaiseWindow.restype = ctypes.c_int
        x11.XQueryTree.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.c_ulong),
            ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
            ctypes.POINTER(ctypes.c_uint),
        ]
        x11.XQueryTree.restype = ctypes.c_int
        x11.XFetchName.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_char_p)]
        x11.XFetchName.restype = ctypes.c_int
        x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        x11.XInternAtom.restype = ctypes.c_ulong
        x11.XSendEvent.argtypes = [
            ctypes.c_void_p,
            ctypes.c_ulong,
            ctypes.c_int,
            ctypes.c_long,
            ctypes.c_void_p,
        ]
        x11.XSendEvent.restype = ctypes.c_int

    # ---- low level -------------------------------------------------------

    def sync(self) -> None:
        self.x11.XSync(self.dpy, FALSE)

    def close(self) -> None:
        if getattr(self, "dpy", None):
            self.x11.XCloseDisplay(self.dpy)
            self.dpy = None

    def keysym(self, name: str) -> int:
        # try exact name first (e.g. "Left", "F11", "KP_5"), then common single-char forms
        sym = self.x11.XStringToKeysym(name.encode())
        if sym == 0 and len(name) == 1:
            # XStringToKeysym wants keysym names; map single characters via Unicode keysym
            sym = 0x01000000 | ord(name)
        if sym == 0 and len(name) == 1:
            raise X11Error(f"unknown keysym name: {name!r}")
        return int(sym)

    def keycode_for(self, name: str) -> Tuple[int, int]:
        sym = self.keysym(name)
        code = int(self.x11.XKeysymToKeycode(self.dpy, sym))
        if code == 0:
            raise X11Error(f"keysym {name!r} has no keycode on this layout")
        return code, sym

    def _fake_key(self, keycode: int, press: bool) -> None:
        self.xtst.XTestFakeKeyEvent(self.dpy, keycode, TRUE if press else FALSE, CURRENT_TIME)

    def _fake_button(self, button: int, press: bool) -> None:
        self.xtst.XTestFakeButtonEvent(self.dpy, button, TRUE if press else FALSE, CURRENT_TIME)

    def _move(self, x: int, y: int) -> None:
        self.xtst.XTestFakeMotionEvent(self.dpy, self.screen, int(x), int(y), CURRENT_TIME)

    # ---- high level ------------------------------------------------------

    MODIFIER_NAMES = {
        "ctrl": "Control_L",
        "control": "Control_L",
        "shift": "Shift_L",
        "alt": "Alt_L",
        "mod1": "Alt_L",
        "super": "Super_L",
        "win": "Super_L",
        "meta": "Super_L",
        "logo": "Super_L",
        "mod4": "Super_L",
    }

    # Friendly aliases for names that are awkward as X11 keysym names.
    KEY_ALIASES = {
        "comma": "comma",
        "period": "period",
        "dot": "period",
        "minus": "minus",
        "equal": "equal",
        "plus": "plus",
        "slash": "slash",
        "backslash": "backslash",
        "space": "space",
        "enter": "Return",
        "esc": "Escape",
        "tab": "Tab",
        "backspace": "BackSpace",
        "delete": "Delete",
        "del": "Delete",
        "pageup": "Page_Up",
        "pagedown": "Page_Down",
        "pgup": "Prior",
        "pgdn": "Next",
        "up": "Up",
        "down": "Down",
        "left": "Left",
        "right": "Right",
        "home": "Home",
        "end": "End",
        "insert": "Insert",
        "ins": "Insert",
        "menu": "Menu",
        "capslock": "Caps_Lock",
    }

    def _combo_codes(self, combo: str) -> Tuple[List[int], int]:
        """Resolve a combo to (modifier keycodes, key keycode)."""
        parts = [p.strip() for p in combo.split("+") if p.strip() != ""]
        if not parts:
            raise X11Error("empty key combination")
        # Support literal '+' key when combo == '+' or ends with '++' (e.g. ctrl++).
        if combo.endswith("++"):
            parts = [p.strip() for p in combo[:-2].split("+") if p.strip()] + ["plus"]
        elif combo == "+":
            parts = ["plus"]
        *mods, key = parts
        mod_names: List[str] = []
        for m in mods:
            low = m.lower()
            if low not in self.MODIFIER_NAMES:
                raise X11Error(f"unknown modifier {m!r} in combo {combo!r}")
            mod_names.append(self.MODIFIER_NAMES[low])
        key_name = self.KEY_ALIASES.get(key.lower(), key) if len(key) > 1 else key
        keycode, _ = self.keycode_for(key_name)
        # A plain uppercase letter needs Shift automatically.
        if not mods and len(key) == 1 and key.isalpha() and key.isupper():
            lowcode, _ = self.keycode_for(key.lower())
            if lowcode == keycode:
                mod_names.append("Shift_L")
        mod_codes = [self.keycode_for(n)[0] for n in mod_names]
        return mod_codes, keycode

    def key_down(self, combo: str) -> None:
        """Press and hold a key combination (release with ``keyup``)."""
        mod_codes, keycode = self._combo_codes(combo)
        try:
            for code in mod_codes:
                self._fake_key(code, True)
                time.sleep(0.004)
            self._fake_key(keycode, True)
        finally:
            self.sync()

    def key_up(self, combo: str) -> None:
        """Release a key combination pressed with ``keydown``."""
        mod_codes, keycode = self._combo_codes(combo)
        try:
            self._fake_key(keycode, False)
            for code in reversed(mod_codes):
                time.sleep(0.004)
                self._fake_key(code, False)
        finally:
            self.sync()

    def press_combo(self, combo: str) -> None:
        """Press and release a key combination like 'ctrl+shift+s', 'F11', 'KP_5'."""
        mod_codes, keycode = self._combo_codes(combo)
        try:
            for code in mod_codes:
                self._fake_key(code, True)
                time.sleep(0.004)
            self._fake_key(keycode, True)
            time.sleep(0.01)
            self._fake_key(keycode, False)
            for code in reversed(mod_codes):
                time.sleep(0.004)
                self._fake_key(code, False)
        finally:
            self.sync()

    def _keycode_levels(self, keycode: int) -> List[int]:
        levels: List[int] = []
        for idx in range(4):
            sym = int(self.x11.XKeycodeToKeysym(self.dpy, keycode, idx))
            levels.append(sym)
        return levels

    def _find_level(self, keycode: int, sym: int) -> Optional[int]:
        for idx, level_sym in enumerate(self._keycode_levels(keycode)):
            if level_sym == sym:
                return idx
        return None

    def _spare_keycode(self) -> int:
        min_kc = ctypes.c_int()
        max_kc = ctypes.c_int()
        self.x11.XDisplayKeycodes(self.dpy, ctypes.byref(min_kc), ctypes.byref(max_kc))
        per = ctypes.c_int()
        count = max_kc.value - min_kc.value + 1
        mapping = self.x11.XGetKeyboardMapping(self.dpy, min_kc.value, count, ctypes.byref(per))
        try:
            n = per.value
            if n <= 0:
                raise X11Error("could not read keyboard mapping")
            for i in range(count):
                empty = True
                for j in range(n):
                    if mapping[i * n + j] != 0:
                        empty = False
                        break
                if empty:
                    return min_kc.value + i
        finally:
            self.x11.XFree(mapping)
        # fallback: reuse the last keycode
        return max_kc.value

    def _send_unicode_char(self, ch: str) -> None:
        cp = ord(ch)
        sym = 0x01000000 | cp
        spare = self._spare_keycode()
        # Save the old mapping for the spare keycode.
        per = ctypes.c_int()
        old_ptr = self.x11.XGetKeyboardMapping(self.dpy, spare, 1, ctypes.byref(per))
        n = per.value if per.value > 0 else 1
        old = [old_ptr[j] for j in range(n)]
        try:
            new_arr = (ctypes.c_ulong * 2)(sym, sym)
            self.x11.XChangeKeyboardMapping(self.dpy, spare, 2, new_arr, 1)
            self.sync()
            time.sleep(0.03)
            self._fake_key(spare, True)
            time.sleep(0.01)
            self._fake_key(spare, False)
            self.sync()
            time.sleep(0.02)
        finally:
            restore_arr = (ctypes.c_ulong * n)(*old)
            self.x11.XChangeKeyboardMapping(self.dpy, spare, n, restore_arr, 1)
            self.sync()
            if old_ptr:
                self.x11.XFree(old_ptr)

    def _send_char(self, ch: str) -> None:
        if ch == "\n":
            self.press_combo("Return")
            return
        if ch == "\t":
            self.press_combo("Tab")
            return
        if ch == " ":
            self.press_combo("space")
            return
        cp = ord(ch)
        if cp > 0x7E or cp < 0x20:
            self._send_unicode_char(ch)
            return
        # printable ASCII: find keysym and level
        sym = int(self.x11.XStringToKeysym(ch.encode()))
        if sym == 0:
            sym = cp  # Latin-1 keysym == codepoint for ASCII/0xa0-0xff range
        keycode = int(self.x11.XKeysymToKeycode(self.dpy, sym))
        if keycode == 0:
            # fall back to unicode remap
            self._send_unicode_char(ch)
            return
        level = self._find_level(keycode, sym)
        shift = False
        if level is None:
            # Search other keycodes for this keysym.
            min_kc = ctypes.c_int()
            max_kc = ctypes.c_int()
            self.x11.XDisplayKeycodes(self.dpy, ctypes.byref(min_kc), ctypes.byref(max_kc))
            found = False
            for kc in range(min_kc.value, max_kc.value + 1):
                lvl = self._find_level(kc, sym)
                if lvl is not None:
                    keycode, level, found = kc, lvl, True
                    break
            if not found:
                self._send_unicode_char(ch)
                return
        if level in (1, 3):  # level 1/3 = Shift (level 3 = AltGr+Shift; uncommon for ASCII punctuation)
            shift = True
        shift_code = self.keycode_for("Shift_L")[0]
        try:
            if shift:
                self._fake_key(shift_code, True)
            self._fake_key(keycode, True)
            self._fake_key(keycode, False)
            if shift:
                self._fake_key(shift_code, False)
        finally:
            self.sync()

    def type_text(self, text: str, interval: float = 0.006) -> None:
        for ch in text:
            self._send_char(ch)
            if interval:
                time.sleep(interval)

    def move(self, x: int, y: int) -> None:
        self._move(x, y)
        self.sync()
        time.sleep(0.02)

    def click(self, x: int, y: int, button: int = 1, count: int = 1, double: bool = False) -> None:
        self._move(x, y)
        self.sync()
        time.sleep(0.03)
        presses = count * (2 if double else 1)
        for _ in range(presses):
            self._fake_button(button, True)
            time.sleep(0.02)
            self._fake_button(button, False)
            time.sleep(0.05)
        self.sync()

    def drag(self, x1: int, y1: int, x2: int, y2: int, steps: int = 12, button: int = 1, duration_ms: int = 300) -> None:
        self._move(x1, y1)
        self.sync()
        time.sleep(0.05)
        self._fake_button(button, True)
        self.sync()
        delay = duration_ms / 1000.0 / max(steps, 1)
        for i in range(1, steps + 1):
            t = i / steps
            x = round(x1 + (x2 - x1) * t)
            y = round(y1 + (y2 - y1) * t)
            self._move(x, y)
            self.sync()
            time.sleep(delay)
        time.sleep(0.03)
        self._fake_button(button, False)
        self.sync()

    def scroll(self, direction: str, count: int = 1, x: Optional[int] = None, y: Optional[int] = None) -> None:
        d = direction.lower()
        if d in ("up", "u", "4"):
            button = 4
        elif d in ("down", "d", "5"):
            button = 5
        elif d in ("left", "l", "6"):
            button = 6
        elif d in ("right", "r", "7"):
            button = 7
        else:
            raise X11Error(f"unknown scroll direction {direction!r} (use up/down/left/right)")
        if x is not None and y is not None:
            self._move(x, y)
            self.sync()
            time.sleep(0.02)
        for _ in range(count):
            self._fake_button(button, True)
            self._fake_button(button, False)
            time.sleep(0.02)
        self.sync()

    def focus_window(self, title_substring: str) -> None:
        """Activate the first window whose title contains the substring.

        Prefers wmctrl (works under a real WM); falls back to XQueryTree +
        XSetInputFocus so it also works on a bare headless Xwayland with no
        window manager.
        """
        try:
            out = subprocess.check_output(["wmctrl", "-l"], text=True, stderr=subprocess.DEVNULL)
        except (OSError, subprocess.CalledProcessError):
            out = ""
        needle = title_substring.lower()
        for line in out.splitlines():
            parts = line.split(None, 3)
            if len(parts) < 4:
                continue
            wid, _desktop, _host, title = parts
            if needle in title.lower():
                try:
                    subprocess.check_call(
                        ["wmctrl", "-ia", wid],
                        stdout=subprocess.DEVNULL,
                        stderr=subprocess.DEVNULL,
                    )
                    time.sleep(0.15)
                    return
                except (OSError, subprocess.CalledProcessError):
                    break

        win = self.find_window(title_substring)
        if win is None:
            raise X11Error(f"no window title containing {title_substring!r}")
        self.x11.XRaiseWindow(self.dpy, win)
        # RevertToParent = 2; CurrentTime = 0
        self.x11.XSetInputFocus(self.dpy, win, 2, 0)
        self.sync()
        time.sleep(0.15)

    def window_name(self, win: int) -> str:
        name = ctypes.c_char_p()
        if self.x11.XFetchName(self.dpy, win, ctypes.byref(name)) and name.value:
            text = name.value.decode("utf-8", "replace")
            self.x11.XFree(name)
            return text
        return ""

    def find_window(self, title_substring: str) -> Optional[int]:
        """Find a mapped top-level window whose WM_NAME contains the substring."""
        needle = title_substring.lower()
        root = self.x11.XDefaultRootWindow(self.dpy)
        root_ret = ctypes.c_ulong()
        parent_ret = ctypes.c_ulong()
        children = ctypes.POINTER(ctypes.c_ulong)()
        nchildren = ctypes.c_uint()
        if not self.x11.XQueryTree(
            self.dpy,
            root,
            ctypes.byref(root_ret),
            ctypes.byref(parent_ret),
            ctypes.byref(children),
            ctypes.byref(nchildren),
        ):
            return None
        try:
            for i in range(nchildren.value):
                win = int(children[i])
                if needle in self.window_name(win).lower():
                    return win
        finally:
            if children:
                self.x11.XFree(children)
        return None

    def focus_window_id(self, win: int) -> None:
        """Focus an explicit X window id (no title lookup)."""
        self.x11.XRaiseWindow(self.dpy, win)
        self.x11.XSetInputFocus(self.dpy, win, 2, 0)
        self.sync()
        time.sleep(0.1)

    def close_window(self, title_substring: str) -> None:
        """Ask a window to close by sending WM_PROTOCOLS/WM_DELETE_WINDOW.

        This is the window-manager close path (same as clicking the close button), so it works
        without a WM and does not need an app-level quit shortcut. Ctrl+Q is NavigateQueue
        upstream, not Quit.
        """
        win = self.find_window(title_substring)
        if win is None:
            raise X11Error(f"no window title containing {title_substring!r}")
        wm_protocols = int(self.x11.XInternAtom(self.dpy, b"WM_PROTOCOLS", FALSE))
        wm_delete = int(self.x11.XInternAtom(self.dpy, b"WM_DELETE_WINDOW", FALSE))

        class ClientMessageData(ctypes.Union):
            _fields_ = [
                ("b", ctypes.c_char * 20),
                ("s", ctypes.c_short * 10),
                ("l", ctypes.c_long * 5),
            ]

        class ClientMessageEvent(ctypes.Structure):
            _fields_ = [
                ("type", ctypes.c_int),
                ("serial", ctypes.c_ulong),
                ("send_event", ctypes.c_int),
                ("display", ctypes.c_void_p),
                ("window", ctypes.c_ulong),
                ("message_type", ctypes.c_ulong),
                ("format", ctypes.c_int),
                ("data", ClientMessageData),
            ]

        class XEvent(ctypes.Union):
            _fields_ = [
                ("type", ctypes.c_int),
                ("xclient", ClientMessageEvent),
                ("pad", ctypes.c_long * 24),
            ]

        event = XEvent()
        event.xclient.type = 33  # ClientMessage
        event.xclient.send_event = TRUE
        event.xclient.display = self.dpy
        event.xclient.window = win
        event.xclient.message_type = wm_protocols
        event.xclient.format = 32
        event.xclient.data.l[0] = wm_delete
        event.xclient.data.l[1] = CURRENT_TIME
        # NoEventMask: deliver to the client that owns the window itself.
        self.x11.XSendEvent(self.dpy, win, FALSE, 0, ctypes.byref(event))
        self.sync()
        time.sleep(0.1)


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        description="Dependency-free X11/XTest input injector (ctypes; libX11 + libXtst).",
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog=__doc__.split("Examples:", 1)[1] if "Examples:" in __doc__ else None,
    )
    p.add_argument("--display", default=None, help="X display (default: $DISPLAY or :0)")
    p.add_argument("--delay-ms", type=int, default=120, help="delay after action (default 120 ms)")
    sub = p.add_subparsers(dest="cmd", required=True)

    k = sub.add_parser("key", help="press and release a key combo, e.g. ctrl+shift+s, F11, KP_5")
    k.add_argument("combo")
    k.add_argument("--repeat", type=int, default=1, help="repeat count")
    k.add_argument("--interval-ms", type=int, default=60)

    kd = sub.add_parser("keydown", help="press and hold a key combo (for hold gestures)")
    kd.add_argument("combo")

    ku = sub.add_parser("keyup", help="release a key combo pressed with keydown")
    ku.add_argument("combo")

    t = sub.add_parser("type", help="type text via key events")
    t.add_argument("text")
    t.add_argument("--interval-ms", type=int, default=6, help="delay between characters")

    c = sub.add_parser("click", help="move and click at absolute screen coordinates")
    c.add_argument("x", type=int)
    c.add_argument("y", type=int)
    c.add_argument("button", nargs="?", type=int, default=1, help="1=left 2=middle 3=right")
    c.add_argument("--double", action="store_true", help="double click")
    c.add_argument("--count", type=int, default=1, help="number of click cycles")

    m = sub.add_parser("move", help="move the pointer")
    m.add_argument("x", type=int)
    m.add_argument("y", type=int)

    d = sub.add_parser("drag", help="press, move, release with left button")
    d.add_argument("x1", type=int)
    d.add_argument("y1", type=int)
    d.add_argument("x2", type=int)
    d.add_argument("y2", type=int)
    d.add_argument("--steps", type=int, default=12)
    d.add_argument("--duration-ms", type=int, default=300)

    s = sub.add_parser("scroll", help="wheel scroll at current pointer (or x y)")
    s.add_argument("direction", choices=["up", "down", "left", "right"])
    s.add_argument("count", nargs="?", type=int, default=1)
    s.add_argument("--x", type=int, default=None)
    s.add_argument("--y", type=int, default=None)

    sl = sub.add_parser("sleep", help="sleep milliseconds")
    sl.add_argument("ms", type=int)

    f = sub.add_parser("focus-window", help="focus a window by title substring (requires wmctrl)")
    f.add_argument("title")

    cw = sub.add_parser("close-window", help="send WM_DELETE_WINDOW to the first window matching a title")
    cw.add_argument("title")
    return p


def main(argv: Optional[List[str]] = None) -> int:
    args = build_parser().parse_args(argv)

    if args.cmd == "sleep":
        time.sleep(args.ms / 1000.0)
        return 0

    inj: Optional[Injector] = None
    try:
        inj = Injector(args.display)
        if args.cmd == "key":
            for i in range(args.repeat):
                inj.press_combo(args.combo)
                if i + 1 < args.repeat:
                    time.sleep(args.interval_ms / 1000.0)
        elif args.cmd == "keydown":
            inj.key_down(args.combo)
        elif args.cmd == "keyup":
            inj.key_up(args.combo)
        elif args.cmd == "type":
            inj.type_text(args.text, interval=args.interval_ms / 1000.0 if args.interval_ms > 0 else 0)
        elif args.cmd == "click":
            inj.click(args.x, args.y, button=args.button, count=args.count, double=args.double)
        elif args.cmd == "move":
            inj.move(args.x, args.y)
        elif args.cmd == "drag":
            inj.drag(args.x1, args.y1, args.x2, args.y2, steps=args.steps, duration_ms=args.duration_ms)
        elif args.cmd == "scroll":
            inj.scroll(args.direction, args.count, x=args.x, y=args.y)
        elif args.cmd == "focus-window":
            inj.focus_window(args.title)
        elif args.cmd == "close-window":
            inj.close_window(args.title)
        else:
            raise X11Error(f"unknown command {args.cmd}")
        if args.delay_ms > 0:
            time.sleep(args.delay_ms / 1000.0)
        return 0
    except X11Error as exc:
        print(f"input_inject: error: {exc}", file=sys.stderr)
        return 1
    finally:
        if inj is not None:
            inj.close()


if __name__ == "__main__":
    sys.exit(main())
