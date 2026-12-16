# Context — Testing, Manual Input Injection & Environment

## 1. Reference machine environment (verified 2026-12-16)

| Item | Status |
|---|---|
| Session | Linux, Wayland session (`XDG_SESSION_TYPE=wayland`, `WAYLAND_DISPLAY=wayland-1`, Hyprland) + Xwayland on `DISPLAY=:0` |
| Rust | `rustc` / `cargo` **1.100.1** |
| Native build | `gcc`, `cmake`, `pkg-config`, `node`/`npm` |
| Media | `ffmpeg` (fixtures), `mpv` present, **no system libvlc dev/pkg-config**; Cone Player bundled VLC 4.0.0-dev libs at `~/.local/share/cone-player/usr/lib/` (`libvlc.so.12`, `libvlccore.so.9`); `~/.local/bin/vlc` → Cone Player |
| DB | `sqlite3` 3.55.0 |
| Display tools | `wmctrl`, `grim`, ImageMagick (`import`, `convert`/`magick`); **missing:** `xdotool`, `ydotool`, `wtype`, `Xvfb`/`xvfb-run` |
| Python | python3 present; **missing** `Xlib`, `pyautogui` (use ctypes XTEST script instead) |
| X11 input libs | `libX11.so.6`, **`libXtst.so.6` present** (XTEST extension) |
| GUI libs | GTK4 4.24, SDL2 2.32, Qt6, ALSA, libpulse dev/libs present (Wayland/X11 dev libs available) |
| Other | `~/.local/lib` has `ytm-rs`, `python3.14`; `gh` works; websearch tool returned HTTP 402 earlier |

## 2. Manual input injection harness (seed scripts already in workspace)

### `scripts/input_inject.py` (dependency-free ctypes X11/XTest)

- Verified: `python3 scripts/input_inject.py --help` works without third-party packages; opens `DISPLAY=:0`.
- Subcommands:
  - `key <combo>` (e.g. `ctrl+o`, `ctrl+shift+s`, `F11`, `KP_5`, `Left`, `Escape`, aliases `comma` `period`
    `space` `enter` `esc` `pageup`/`pagedown`; `--repeat N --interval-ms`) — XTestFakeKeyEvent press/release with
    modifiers held; single-char keysyms supported; auto-Shift for plain uppercase letter.
  - `type <text>` — printable ASCII via keysym + level (auto shift); non-ASCII via temporary spare-keycode remap to
    Unicode keysym `0x01000000|codepoint` (best effort; if a widget misses remapped Unicode, prefer clipboard paste or
    test hook). Newline/tab/space supported.
  - `click x y [button] [--double] [--count N]` absolute screen coordinates (button 1 left, 2 middle, 3 right).
  - `move x y`; `drag x1 y1 x2 y2 [--steps 12 --duration-ms 300]` (left-button drag with intermediate motion);
  - `scroll up|down|left|right [count] [--x X --y Y]` (buttons 4/5/6/7);
  - `sleep <ms>`; `focus-window <title-substring>` (via `wmctrl -l`/`-ia`; requires wmctrl).
- Global options: `--display :0` (default `$DISPLAY` or `:0`), `--delay-ms 120`.
- **Backend constraint:** XTEST injects only into X11/Xwayland clients. For deterministic E2E, launch the ported app
  with `WINIT_UNIX_BACKEND=x11` (and/or `WAYLAND_DISPLAY=` unset) so winit creates an X11 window on `DISPLAY=:0`.
  Native Wayland windows do not receive XTEST events. Wayland-native input would need `wtype`/`ydotool`/compositor IPC
  (not installed as of 2026-12-16; optional external alternatives — document, don't require).
- Known limitation: keyboard layout mapping assumes X11 keymap for ASCII punctuation levels; test special keys against
  the spike/app before relying on them; P0-B4 should harden if needed.

### `scripts/screenshot.sh`

- Usage: `scripts/screenshot.sh <out.png> [window-title-substring]`.
- **Wayland only now.** It uses `grim` when `WAYLAND_DISPLAY` is set. Its X11 fallback used ImageMagick `import -window
  root`, which **does not work on this machine** (`import: missing an image filename`, exit 1304) on both the Hyprland
  Xwayland `:0` and a private Xwayland `:2`. Use `scripts/screenshot_x11.py` for any X11/Xwayland capture.
- Optional crop geometry from `wmctrl -lG` title match; warns and captures the full screen if not found.

### `scripts/screenshot_x11.py` (verified)

Dependency-free X11 capture: ctypes `libX11` `XGetImage` + stdlib `zlib` for PNG. No ImageMagick, no PIL required.

- `python3 scripts/screenshot_x11.py out.png [--display :N] [--full | --rect x,y,w,h | --window 0xID | --window-title SUBSTR]`
- `python3 scripts/screenshot_x11.py --display :N --list-windows` → `0xID  x,y WxH  Title` for every mapped top-level window.
- Verified working on `:0` (Hyprland Xwayland, 1920×1080) and on the private headless `:7` (1280×720); window capture by
  title worked on `:7` (`screenshot(x11 :7): spikes/egui/shot.png 1000x640 rect=60,60`).
- **Fails on a rootless Xwayland root window** with `BadMatch` on `X_GetImage` when the root is not fully composited (the
  `:2` draft container). The Xwayland-on-Weston-headless setup (`scripts/headless_x.sh`) does *not* have this problem and
  is the supported E2E path. `:0` (Hyprland's rootless Xwayland) works for full-root capture but new windows are parked
  off-screen at x≈1922 by Hyprland and cannot be moved (`wmctrl -e` is ignored on Wayland), so E2E must not use `:0`.

### `scripts/headless_x.sh` (verified) — the deterministic E2E display

`weston -c weston.ini --backend=headless-backend.so --socket=screenbox-hl-wl` plus a private `Xwayland :N -geometry
1280x720` gives a fixed, capturable, injectable X11 root with no window manager. Why it exists: on the developer's
Hyprland session, new Xwayland windows are placed at x≈1922 (off-screen), `wmctrl -e` is ignored, and `import` cannot
capture the root — so nothing E2E-ish is reliable there.

- `scripts/headless_x.sh start [DISPLAY_NUM] [WxH]` (defaults `7`, `1280x720`) · `stop` · `status [DISPLAY_NUM]` · `env [DISPLAY_NUM]`
- State (`weston.pid`, `xwayland-N.pid`, logs, generated `weston.ini`) lives in `$XDG_RUNTIME_DIR/screenbox-hl/`.
- The `-c` flag is **required**: `WESTON_CONFIG_FILE` alone is ignored, and the headless backend refuses to start without
  an `[output]` mode.
- `weston-screenshooter` hangs on this build; `grim` works against `WAYLAND_DISPLAY=screenbox-hl-wl` if a Wayland-native
  capture is ever needed, but X11 capture via `screenshot_x11.py` is the primary path because XTEST injection needs an X11
  client anyway.
- Because there is **no window manager**, focus must be set explicitly: `input_inject.py focus-window <title>` was extended
  to fall back from `wmctrl` to `XRaiseWindow` + `XSetInputFocus` (RevertToParent) so injection works here.

### `scripts/spike_run.sh` (verified) — the end-to-end loop template

`scripts/spike_run.sh <egui|slint> <out-dir> [display-num] [seconds]`. Starts the headless display, launches the spike with
`DISPLAY=:N WINIT_UNIX_BACKEND=x11` and `SPIKE_AUTO_EXIT_MS`, samples `/proc/<pid>/status` at ~2 s and ~5 s, captures a
window screenshot before and after input, injects `Ctrl+H`, `Ctrl+F`, typed text, clicks and a scroll, then writes
`metrics.txt` / `frames.txt` / `shot*.png`. This is the shape the real E2E runner (P0-B4) should take:
**headless display → launch with fixed geometry → assert window exists → inject → assert log markers → capture**.

Proven markers from the egui spike (all three appeared in one run):
```
SPIKE_FIRST_FRAME_MS=115.2
SPIKE_KEY=Ctrl+H injected_input_received
SPIKE_KEY=Ctrl+F injected_input_received
SPIKE_CLICK=button clicks=1
```
XTEST events reached the app only after `focus-window` succeeded; without it, keys are delivered to the root window and
silently dropped (no error, no log marker) — a trap worth remembering when a future E2E step "does nothing".

### Planned in P0-B4 (not yet created)

- `scripts/make_fixtures.py` (ffmpeg-based deterministic fixtures: MP4 H.264/AAC 320×240 60 s w/ burned timecode; MKV
  2 audio + 2 subtitles (srt/ass) + chapters; tagged MP3/FLAC/OGG/M4A; silent/portrait/4K-on-demand; m3u/m3u8; nested
  library tree; corrupt file; local HTTP range server).
- `scripts/serve_fixtures.py` (local HTTP range streaming fixture).
- `scripts/bench.py` (perf/memory sampling: `/proc/<pid>/status` VmRSS/VmHWM, `smaps_rollup` PSS, CPU%, threads; JSON
  timeline; budget checks from `tests/baselines/budgets.json`).
- `tests/e2e/runner.py` (isolated XDG dirs, `SCREENBOX_TEST=1`, `WINIT_UNIX_BACKEND=x11`, fixed geometry, wait for
  `SBX_E2E ready` log marker, steps `key/type/click/wait_for_log/assert_log/screenshot`, artifacts under
  `tests/e2e/out/<run>/`).
- App test hooks contract (P7-B1): log lines `SBX_E2E <event> <json>` on stdout; flags `--geometry WxH+X+Y`,
  `--test-fast-animations`, deterministic data dir; startup marker for bench.

## 3. Upstream test suite inventory (verified)

- `Screenbox.Core.Tests`: **40 classes, 47 files, 8,542 lines, 273 `[Test]` methods** (TUnit framework); README
  documents unpackaged execution thanks to Core avoiding direct WinRT dependencies.
- Fakes/utilities: `TestMediaPlayer`, `TestPlayerService`, `TestMetadataService`, `MemorySettingsStorage` (under
  `Screenbox.Core.Tests/Helpers`), plus more in class folders.
- Test areas: `Contexts/`, `Coordinators/`, `Database/` (incl. `DatabaseServiceTests`, `LegacyMigrationTests`),
  `Factories/`, `Helpers/` (BulkObservableCollection, DispatcherQueue, ChapterHelper, CollectionExtensions,
  GenreHelpers, MediaInfoExtensions, TouchpadHelper, VlcArgumentHelper, Serialization), `MediaSources/`, `Models/`
  (`QueueSessionTests`), `Playback/` (`PlayQueueBufferManagerTests`, `VlcDialogHandlerTests`), `Services/`
  (PlaylistService, FilesService, QueueService, PlaybackControlService, ServiceHelpers, StorageMetadataService,
  VlcMetadataService, PlaylistThumbnailService, SubtitleService…), `ViewModels/` (MediaViewModel, options,
  MediaCollection, Playlist, HomePage, AlbumsPage, SongsPage, Selection, Property, ContainerPlaybackState,
  MediaViewModelFactory).
- Target: all 273 behaviors ported (matrix `tests/PORTING_MATRIX.md` in P9-B1; ported incrementally in P1–P8);
  unit tests must not require libvlc/audio/display. libvlc/ffmpeg integration tests gated on runtime availability with
  explicit skip message (must run on this machine via Cone bundle).
- TUnit patterns to mirror: `[Test]` methods with assertions, async tests where appropriate; fakes instead of UI.

## 4. E2E scenario catalog

Per-page scenarios are specified in each P7 batch plan and consolidated in P9-B2. Naming convention:
`tests/e2e/scenarios/<batch>_<slug>.*`. Every UI feature row in `PLAN.md` must map to ≥1 scenario or documented
automated coverage. Scenarios use real injected keyboard/mouse events and assert app state via `SBX_E2E` log markers
plus screenshot goldens; avoid fixed long sleeps.

Planned/required scenarios (created batch-by-batch): `shell_startup` (P7-B1), `home_recent` (P7-B2), `videos_library`
(P7-B3), `music_library` (P7-B4), `playlists_crud` (P7-B5), `search_flow` (P7-B6), `network_stream` (P7-B7),
`play_queue` (P7-B8), `settings_page` (P7-B9), `player_core` (P7-B10), `player_controls` (P7-B11), `player_actions`
(P7-B12), `visualizer` (P7-B13), `mpris_control` (P8-B1), `file_activation` (P8-B2), `network_page` (P8-B3),
`cast_ui` (P8-B4); plus P9-B2 keyboard-only/mouse-only journeys, RTL/DPI/compact-width/empty/error states.

## 5. Tooling & commands

- `python3 scripts/input_inject.py --display :0 key ctrl+h`
- `python3 scripts/input_inject.py focus-window "Screenbox"` (wmctrl title)
- `scripts/screenshot.sh out.png [title]`
- For visual checks use images via read tool (view PNG) — golden compare script comes in P9-B2.
- Environment isolation for tests: set `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` to temp dirs; set
  `WINIT_UNIX_BACKEND=x11`, `SCREENBOX_TEST=1`; `SCREENBOX_LIBVLC_DIR=$HOME/.local/share/cone-player/usr/lib`.
- Full docs with final exact commands go into this file after P0-B4/P9.

## 6. Open items

- [ ] P0-B2: UI spikes receive injected key/mouse via `scripts/input_inject.py` (record exact window-focus steps).
- [ ] P0-B4: create remaining harness scripts + app hooks contract; prove end-to-end probe; document fixture inventory.
- [ ] P2-B2: `files` pickers under XDG portal/rfd test notes.
- [ ] P8: MPRIS test tool (`gdbus`/`busctl`/`playerctl` availability to verify), D-Bus private bus harness.
- [ ] P9-B2: golden compare tooling/tolerances; backend (Wayland/X11) quirks; `dbus-run-session` tests.
- [ ] P9-B4: fuzz/soak commands and results.
