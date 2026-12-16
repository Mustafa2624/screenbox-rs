#!/usr/bin/env python3
"""Dependency-free X11 screen capture for the Screenbox E2E harness.

Grabs the root window (or a sub-rectangle of it) with XGetImage and writes a
PNG using only the standard library (ctypes + zlib + struct). Works on Xorg and
on any Xwayland server, including private headless compositors (Weston
headless backend), where `import`/`scrot` often cannot capture.

Examples:
    python3 scripts/screenshot.py out.png
    python3 scripts/screenshot.py out.png --display :2
    python3 scripts/screenshot.py out.png --display :2 --rect 0,0,1280x720
    python3 scripts/screenshot.py out.png --window 0x00400002   # crop to window
    python3 scripts/screenshot.py out.png --list-windows

Exit codes: 0 ok, 1 usage/libraries, 2 capture/write failure.
"""

from __future__ import annotations

import argparse
import ctypes
import ctypes.util
import os
import struct
import sys
import zlib
from typing import List, Optional, Tuple


class CaptureError(RuntimeError):
    pass


# ---------------------------------------------------------------------------
# Xlib bindings
# ---------------------------------------------------------------------------

ZPIXMAP = 2
ALL_PLANES = 0xFFFFFFFF
IS_VIEWABLE = 2


class XImage(ctypes.Structure):
    _fields_ = [
        ("width", ctypes.c_int),
        ("height", ctypes.c_int),
        ("xoffset", ctypes.c_int),
        ("format", ctypes.c_int),
        ("data", ctypes.c_void_p),
        ("byte_order", ctypes.c_int),
        ("bitmap_unit", ctypes.c_int),
        ("bitmap_bit_order", ctypes.c_int),
        ("bitmap_pad", ctypes.c_int),
        ("depth", ctypes.c_int),
        ("bytes_per_line", ctypes.c_int),
        ("bits_per_pixel", ctypes.c_int),
        ("red_mask", ctypes.c_ulong),
        ("green_mask", ctypes.c_ulong),
        ("blue_mask", ctypes.c_ulong),
    ]


class _XWindowAttributes(ctypes.Structure):
    _fields_ = [
        ("x", ctypes.c_int),
        ("y", ctypes.c_int),
        ("width", ctypes.c_int),
        ("height", ctypes.c_int),
        ("border_width", ctypes.c_int),
        ("depth", ctypes.c_int),
        ("visual", ctypes.c_void_p),
        ("root", ctypes.c_ulong),
        ("class_", ctypes.c_int),
        ("bit_gravity", ctypes.c_int),
        ("win_gravity", ctypes.c_int),
        ("backing_store", ctypes.c_int),
        ("backing_planes", ctypes.c_ulong),
        ("backing_pixel", ctypes.c_ulong),
        ("save_under", ctypes.c_int),
        ("colormap", ctypes.c_ulong),
        ("map_installed", ctypes.c_int),
        ("map_state", ctypes.c_int),
        ("all_event_masks", ctypes.c_long),
        ("your_event_mask", ctypes.c_long),
        ("do_not_propagate_mask", ctypes.c_long),
        ("override_redirect", ctypes.c_int),
        ("screen", ctypes.c_void_p),
    ]


def _load_x11() -> ctypes.CDLL:
    for candidate in ("libX11.so.6", ctypes.util.find_library("X11")):
        if not candidate:
            continue
        try:
            return ctypes.CDLL(candidate)
        except OSError:
            continue
    raise CaptureError("libX11.so.6 not found")


def _bind(x: ctypes.CDLL) -> None:
    x.XOpenDisplay.argtypes = [ctypes.c_char_p]
    x.XOpenDisplay.restype = ctypes.c_void_p
    x.XCloseDisplay.argtypes = [ctypes.c_void_p]
    x.XCloseDisplay.restype = ctypes.c_int
    x.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    x.XDefaultRootWindow.restype = ctypes.c_ulong
    x.XGetImage.argtypes = [
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_uint,
        ctypes.c_uint,
        ctypes.c_ulong,
        ctypes.c_int,
    ]
    x.XGetImage.restype = ctypes.POINTER(XImage)
    x.XDestroyImage.argtypes = [ctypes.POINTER(XImage)]
    x.XDestroyImage.restype = ctypes.c_int
    x.XGetPixel.argtypes = [ctypes.POINTER(XImage), ctypes.c_int, ctypes.c_int]
    x.XGetPixel.restype = ctypes.c_ulong
    x.XGetWindowAttributes.argtypes = [
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.POINTER(_XWindowAttributes),
    ]
    x.XGetWindowAttributes.restype = ctypes.c_int
    x.XTranslateCoordinates.argtypes = [
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.c_ulong,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.POINTER(ctypes.c_int),
        ctypes.POINTER(ctypes.c_int),
        ctypes.POINTER(ctypes.c_ulong),
    ]
    x.XTranslateCoordinates.restype = ctypes.c_int
    x.XQueryTree.argtypes = [
        ctypes.c_void_p,
        ctypes.c_ulong,
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.c_ulong),
        ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
        ctypes.POINTER(ctypes.c_uint),
    ]
    x.XQueryTree.restype = ctypes.c_int
    x.XFetchName.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_char_p)]
    x.XFetchName.restype = ctypes.c_int
    x.XFree.argtypes = [ctypes.c_void_p]
    x.XFree.restype = ctypes.c_int
    x.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
    x.XSync.restype = ctypes.c_int


class Display:
    def __init__(self, name: Optional[str] = None):
        self.x = _load_x11()
        _bind(self.x)
        name = name or os.environ.get("DISPLAY") or ":0"
        self.name = name
        dpy = self.x.XOpenDisplay(name.encode())
        if not dpy:
            raise CaptureError(f"cannot open X display {name!r}")
        self.dpy = ctypes.c_void_p(dpy)
        self.root = ctypes.c_ulong(self.x.XDefaultRootWindow(self.dpy)).value

    def close(self) -> None:
        if getattr(self, "dpy", None):
            self.x.XCloseDisplay(self.dpy)
            self.dpy = None

    # -- geometry ---------------------------------------------------------

    def root_size(self) -> Tuple[int, int]:
        attrs = _XWindowAttributes()
        if not self.x.XGetWindowAttributes(self.dpy, self.root, ctypes.byref(attrs)):
            raise CaptureError("XGetWindowAttributes(root) failed")
        return attrs.width, attrs.height

    def window_geometry(self, win: int) -> Tuple[int, int, int, int]:
        attrs = _XWindowAttributes()
        if not self.x.XGetWindowAttributes(self.dpy, win, ctypes.byref(attrs)):
            raise CaptureError(f"XGetWindowAttributes(0x{win:x}) failed")
        if attrs.map_state != IS_VIEWABLE:
            raise CaptureError(f"window 0x{win:x} is not viewable (map_state={attrs.map_state})")
        ax = ctypes.c_int()
        ay = ctypes.c_int()
        child = ctypes.c_ulong()
        self.x.XTranslateCoordinates(
            self.dpy, win, self.root, 0, 0, ctypes.byref(ax), ctypes.byref(ay), ctypes.byref(child)
        )
        return ax.value, ay.value, attrs.width, attrs.height

    def window_name(self, win: int) -> str:
        name = ctypes.c_char_p()
        if self.x.XFetchName(self.dpy, win, ctypes.byref(name)) and name.value:
            s = name.value.decode("utf-8", "replace")
            self.x.XFree(name)
            return s
        return ""

    def top_level_windows(self) -> List[int]:
        root_ret = ctypes.c_ulong()
        parent_ret = ctypes.c_ulong()
        children = ctypes.POINTER(ctypes.c_ulong)()
        nchildren = ctypes.c_uint()
        if not self.x.XQueryTree(
            self.dpy,
            self.root,
            ctypes.byref(root_ret),
            ctypes.byref(parent_ret),
            ctypes.byref(children),
            ctypes.byref(nchildren),
        ):
            raise CaptureError("XQueryTree failed")
        out: List[int] = []
        try:
            for i in range(nchildren.value):
                out.append(int(children[i]))
        finally:
            if children:
                self.x.XFree(children)
        return out

    def find_windows(self, title_substring: str) -> List[int]:
        needle = title_substring.lower()
        found = []
        for win in self.top_level_windows():
            title = self.window_name(win)
            if title and needle in title.lower():
                found.append(win)
        return found

    # -- capture ----------------------------------------------------------

    def capture(self, x: int, y: int, w: int, h: int) -> Tuple[int, int, bytes]:
        """Return (width, height, rgb bytes) for the given root-relative rect."""
        if w <= 0 or h <= 0:
            raise CaptureError(f"invalid capture size {w}x{h}")
        img_ptr = self.x.XGetImage(self.dpy, self.root, x, y, w, h, ALL_PLANES, ZPIXMAP)
        if not img_ptr:
            raise CaptureError("XGetImage returned NULL")
        img = img_ptr.contents
        try:
            if img.bits_per_pixel not in (24, 32):
                raise CaptureError(
                    f"unsupported bits_per_pixel={img.bits_per_pixel} (need 24 or 32). "
                    "Xwayland/Xorg truecolor 24-bit is expected."
                )
            width, height = img.width, img.height
            rgb = bytearray(width * height * 3)
            # XGetPixel handles masks/byte-order portably; slower than raw band
            # reading but correct across visuals and cheap enough for E2E shots.
            get_pixel = self.x.XGetPixel
            idx = 0
            for row in range(height):
                for col in range(width):
                    pixel = get_pixel(img_ptr, col, row)
                    r = (pixel >> 16) & 0xFF
                    g = (pixel >> 8) & 0xFF
                    b = pixel & 0xFF
                    rgb[idx] = r
                    rgb[idx + 1] = g
                    rgb[idx + 2] = b
                    idx += 3
            return width, height, bytes(rgb)
        finally:
            self.x.XDestroyImage(img_ptr)


# ---------------------------------------------------------------------------
# PNG writer (stdlib only)
# ---------------------------------------------------------------------------


def write_png(path: str, width: int, height: int, rgb: bytes) -> None:
    stride = width * 3
    if len(rgb) != stride * height:
        raise CaptureError("pixel buffer size mismatch")

    raw = bytearray()
    prev = bytes(stride)
    for row in range(height):
        line = rgb[row * stride : (row + 1) * stride]
        # PNG "Sub" filter: differences along the scanline compress well for UI
        # screenshots and keeps the implementation trivial.
        filtered = bytearray(stride)
        for i in range(stride):
            left = line[i - 3] if i >= 3 else 0
            filtered[i] = (line[i] - left) & 0xFF
        raw.append(1)  # filter type: Sub
        raw += filtered
        prev = line
    _ = prev

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", ihdr)
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 6))
    png += chunk(b"IEND", b"")
    tmp = f"{path}.tmp"
    with open(tmp, "wb") as fh:
        fh.write(png)
    os.replace(tmp, path)


def parse_rect(text: str) -> Tuple[int, int, int, int]:
    # "X,Y,WxH"
    try:
        pos, size = text.split()
    except ValueError:
        pos, size = text.split(",")[0:2], "x".join(text.split(",")[2:])
    x_str, y_str = pos.split(",")
    w_str, h_str = size.lower().split("x")
    return int(x_str), int(y_str), int(w_str), int(h_str)


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="Dependency-free X11 screenshot -> PNG")
    p.add_argument("output", nargs="?", help="output PNG path")
    p.add_argument("--display", default=None, help="X display (default $DISPLAY or :0)")
    p.add_argument("--rect", default=None, help="capture rect X,Y,WxH in root coordinates")
    p.add_argument("--window", default=None, help="window id (0x...) to crop to")
    p.add_argument("--window-title", default=None, help="crop to first window whose title contains this")
    p.add_argument("--list-windows", action="store_true", help="list top-level windows and exit")
    p.add_argument("--full", action="store_true", help="force full-root capture (overrides crop flags)")
    p.add_argument("--quiet", action="store_true")
    return p


def main(argv: Optional[List[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    disp: Optional[Display] = None
    try:
        disp = Display(args.display)
        if args.list_windows:
            for win in disp.top_level_windows():
                title = disp.window_name(win)
                try:
                    x, y, w, h = disp.window_geometry(win)
                    geom = f"{x},{y} {w}x{h}"
                except CaptureError:
                    geom = "(not viewable)"
                print(f"0x{win:08x}  {geom:22s}  {title}")
            return 0

        if not args.output:
            raise CaptureError("output path required (or use --list-windows)")

        rect: Optional[Tuple[int, int, int, int]] = None
        if not args.full:
            if args.rect:
                rect = parse_rect(args.rect)
            elif args.window:
                rect = disp.window_geometry(int(args.window, 0))
            elif args.window_title:
                wins = disp.find_windows(args.window_title)
                if not wins:
                    raise CaptureError(f"no window title containing {args.window_title!r}")
                rect = disp.window_geometry(wins[0])
        if rect is None:
            rw, rh = disp.root_size()
            rect = (0, 0, rw, rh)

        x, y, w, h = rect
        rw, rh = disp.root_size()
        # Clamp to the root so grabs never fail at the edges.
        x = max(0, min(x, rw - 1))
        y = max(0, min(y, rh - 1))
        w = max(1, min(w, rw - x))
        h = max(1, min(h, rh - y))

        width, height, rgb = disp.capture(x, y, w, h)
        write_png(args.output, width, height, rgb)
        if not args.quiet:
            print(f"screenshot(x11 {disp.name}): {args.output} {width}x{height} rect={x},{y}")
        return 0
    except CaptureError as exc:
        print(f"screenshot: error: {exc}", file=sys.stderr)
        return 2
    finally:
        if disp is not None:
            disp.close()


if __name__ == "__main__":
    sys.exit(main())
