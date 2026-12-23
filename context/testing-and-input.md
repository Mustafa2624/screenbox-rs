> **Authority note (2026-12-23):** this file is durable reference knowledge. Active test requirements are in
> `ui_plan/TEST-STRATEGY.md` and the contract of the component being tested. Status or process claims below are
> historical, not instructions. Where this file conflicts with `ui_plan/`, `ui_plan/` wins.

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

### P0-B4 harness (created and verified 2026-12-16)

The planned items above now exist and have been exercised for real:

#### `scripts/make_fixtures.py` — deterministic media fixtures

`python3 scripts/make_fixtures.py [--big] [--only GROUP] [--force]` → `tests/fixtures/`. Everything is generated from
`ffmpeg` lavfi sources, so there are no binary blobs in git and output is reproducible. 25 files, ~9.4 MB for the
default set.

| Group | Files | Purpose |
|---|---|---|
| `video` | `clip-h264-aac.mp4` (12 s, burned-in timecode), `clip-multitrack.mkv` (2 audio + 2 subtitle tracks + 3 chapters), `clip-silent.mp4`, `clip-portrait.mp4` (240x426) | playback, track/chapter selection, aspect ratio, "no audio track" state |
| `audio` | `track.mp3` / `.flac` / `.ogg` / `.m4a`, all tagged (title/artist/album/album_artist/genre/date/track/disc/composer) | metadata, codec coverage, grouping |
| `subs` | `sub-en.srt`, `sub-fr.srt`, `sub-styled.ass` | subtitle discovery, ASS styling |
| `playlists` | `playlist.m3u`, `playlist.m3u8`, `playlist-with-missing.m3u` | playlist parsing; the missing-file one asserts a skip, not a failure |
| `library` | 7 files across `music/Artist/Album/…` and `videos/{Films,Home}/…` | scan, grouping, nesting |
| `broken` | `truncated.mp4`, `not-media.mp4`, `empty.mkv` | error handling |

Verified with `ffprobe`: the MKV really has `eng`/`fra` audio and subtitle tracks plus 3 chapters, and the MP3 carries
all nine tags. Note for future edits: ffmpeg metadata uses `-metadata key=value`, **not** `--title`-style flags.

#### `scripts/serve_fixtures.py` — HTTP range server

`python3 scripts/serve_fixtures.py [--port 8765] [--dir tests/fixtures/media] [--print-url]`. Stdlib only. Serves
`tests/fixtures/media` by default with `/__health` and `/__files` endpoints.

Verified responses: full `GET` → 200 with correct length; `Range: bytes=0-99` → 206 + 100 bytes; suffix
`bytes=-50` → 206 + 50; open-ended `bytes=100-` → 206; unsatisfiable → 416 with `Content-Range: bytes */<size>`;
missing file → 404; `../../Cargo.toml` → 404 (path traversal refused).

#### `scripts/bench.py` — memory/CPU sampler and budget gate

`python3 scripts/bench.py --pid N | --spawn "cmd" [--duration 10] [--interval 0.25] [--out timeline.json] [--check KEY...]`.
Reads `/proc/<pid>/status` (VmRSS/VmHWM/Threads), `/proc/<pid>/smaps_rollup` (PSS) and `/proc/<pid>/stat` (CPU seconds),
so no extra packages are needed. `--list-budgets` prints every key it can enforce.

Verified both ways: a 100 MB process against the 70 MB budget printed `BREACH` and exited 1; a spinning process against
the 1 % CPU budget printed `BREACH` and exited 1; a 40 MB process under a generous budget passed with exit 0; a bad PID
exited 2. Budgets live in `tests/baselines/budgets.json`.

#### `tests/e2e/runner.py` — the E2E driver

`python3 tests/e2e/runner.py list | run [--case X] [--tag T] [--display :N] [--bin PATH] [--junit FILE] [--dry-run]`.
Cases are declarative step lists (`launch`, `wait_window`, `wait_marker`, `focus`, `key`, `type`, `click`,
`click_button`, `scroll`, `screenshot`, `expect`, `expect_absent`, `assert_marker_below`, `bench`, `quit`, `run`).
Each case gets its own XDG data/config/cache tree under `tests/e2e/out/<case>/xdg/`, plus `app.log`, `result.txt`,
screenshots and bench JSON. `--junit` writes JUnit XML for CI.

Seven built-in cases: `startup`, `input`, `click`, `scroll`, `idle-memory`, `bad-args`, `print-dirs`.

**Verified live on `:5` (headless Weston + Xwayland) against `target/release/screenbox`** — real injected input, real
markers, real screenshots. Two genuine harness bugs were found and fixed by doing this rather than trusting the design:

1. **`quit` silently failed in the `startup` case** because that case never focused the window, and XTEST to an
   unfocused window is dropped with no error. The runner now auto-focuses inside `inject()` before the first injected
   event, so a case cannot forget; `focus` remains available as an explicit step.
2. **Every `frame` marker shared one timestamp**, because the runner stamped markers when it *read* the log file. The app
   now emits `at=<ms since start>` on every marker and the runner prefers it. Without this, any latency assertion would
   have been meaningless.

Also found: `idle RSS` measured 127–131 MB under Xwayland, against a 70 MB shipping budget. This is the same gap the
P0-B2 spikes recorded (132 MB X11 / 81 MB native Wayland) — the probe holds a live 320x180 texture plus a 10k-row list,
and Xwayland lacks DRI3 so presentation copies. It is **not** treated as a regression to ignore: `budgets.json` now has a
separate `harness_budgets` group (prefix `harness.`) that guards against *regressions* in the probe (150 MB / 800 ms),
while the shipping budgets stay untouched and owned by P6-B1/P6-B2/P9-B3. Do not weaken the shipping numbers to make a
probe pass.

#### App-side test hooks (in `screenbox-app`, temporary until P7-B1)

`--test-mode` enables `SBX_E2E` markers on stdout, `--test-fast-animations` implies it, `--geometry WxH+X+Y`,
`--data-dir`/`--config-dir`/`--cache-dir`, `--print-dirs`, `--exit-after MS`. Marker format:
`SBX_E2E <event> at=<ms> k=v …` with values percent-encoded for space/`=`/`%`/newline. Events: `startup`, `window`,
`first_frame`, `texture`, `button` (with `sx`/`sy` root coordinates for clicking), `frame`, `key`, `action`, `text`,
`quit`, `shutdown`. The window title is `Screenbox` and `with_app_id("screenbox")` is set.

#### `tests/e2e/test_runner.py` — harness unit tests

17 tests over marker parsing (encoding, rejection of malformed lines), case-definition invariants (unique names, one key
per step, GUI cases launch before using the app and always quit, CLI cases never launch) and budget-file validity. These
run with no display and no binary, so `scripts/ci.sh` executes them on a headless runner.


### egui MCP inspection (egui_mcp + egui_inspection)

Functional UI inspection is MCP-first (policy: `handoff/PROTOCOL.md` § "UI inspection policy (MCP-first)"). The
`egui` MCP server exposes these tools (verified in the OpenCode catalog 2026-12-22): `ui_attach`, `ui_status`,
`ui_widget_tree`, `ui_get_widget`, `ui_click`, `ui_hover`, `ui_drag`, `ui_scroll`, `ui_press_key`, `ui_type_text`,
`ui_resize`, `ui_wait_for`, `ui_screenshot`, `ui_batch`, `ui_disconnect`.

Prerequisite: the egui app must be built with eframe's `inspection` feature and launched with `EGUI_INSPECTION`
set. eframe 0.38.1 supports it (`inspection = ["dep:egui_inspection", "accesskit"]`); the workspace eframe features
(`wgpu`, `x11`, `wayland`, `accesskit`, `default_fonts`) do not enable it, so pass the dependency feature on the
command line:

```
EGUI_INSPECTION=1 DISPLAY=:7 WINIT_UNIX_BACKEND=x11 \
  cargo run -p screenbox-ui --example widgets_gallery --features eframe/inspection -- --page buttons
```

`EGUI_INSPECTION` values: unset/empty/`0`/`false` disable; `1`/`true` bind `127.0.0.1:5719`; anything else is a
`host:port` bind address. Then `ui_attach()` (defaults to 127.0.0.1:5719), reuse the running instance, and
`ui_disconnect()` when done. `ui_batch([...])` combines act + observe in one round trip. `ui_widget_tree` is
abridged (no bounds, long text cut); `ui_get_widget(id)` returns the full text, bounds and parent. Locators (`id`,
`role`, `label_contains`, `content_contains`, `value_contains`, `pos`) are preferred over raw coordinates.

Screenshots: `ui_screenshot` is for quick visual inspection; formal goldens stay on the deterministic headless
Xwayland capture path (`scripts/headless_x.sh` + `scripts/screenshot_x11.py`). Screenshots are visual evidence, not
proof that a control responded.

Fallback: if `ui_attach` cannot connect, check that the app was built with `inspection`, that `EGUI_INSPECTION` is
set, and that something listens on 5719 (`ss -ltn | grep 5719`). Record the exact blocker, then use automated tests
plus a limited screenshot fallback. Never claim MCP verification without a real session.

**Delegation (mandatory for the main agent).** When the user asks to test/inspect/verify UI components or the
Widgets Gallery, the main agent delegates the interactive work to the `p6b2-problem-auditor` subagent (SubQ
Savant 1.4) instead of doing it itself. The auditor uses this MCP workflow, probes mouse/keyboard/focus/scroll/
menus/popups/state changes, reasons about implicit UX requirements, reports confirmed/suspected/untested findings
separately, and must not modify code or fix defects. For P6-B2 it writes `Current batch/P6-B2_Problems.md` append-only (earlier
findings preserved). The main agent keeps running builds/unit/integration/CI checks, avoids editing components
under inspection, reviews the findings before declaring testing complete, and asks the same subagent to re-test
after a fix. Full rule: `handoff/PROTOCOL.md` § "UI testing delegation (mandatory)".
Status (2026-12-22): MCP tools registered in OpenCode; a live session against the gallery was demonstrated
(attach, widget tree, click, hover, scroll, key press, text typing, resize, wait, screenshot, batch, disconnect).
The default workspace build does not enable `inspection`, so future runs must pass
`--features eframe/inspection` and set `EGUI_INSPECTION=1`.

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
`cast_ui` (P8-B4); plus P9-B2 keyboard-only/mouse-only journeys, DPI/compact-width/empty/error states. English only
(no RTL locale screenshots) per the localization scope decision.

## 5. Tooling & commands

- egui MCP: `EGUI_INSPECTION=1 cargo run -p screenbox-ui --example widgets_gallery --features eframe/inspection -- --page buttons`, then `ui_attach()` (see §2 "egui MCP inspection")
- `python3 scripts/input_inject.py --display :0 key ctrl+h`
- `python3 scripts/input_inject.py focus-window "Screenbox"` (wmctrl title)
- `scripts/screenshot.sh out.png [title]`
- For visual checks use images via read tool (view PNG); `scripts/compare_widget_goldens.py` is the
  tolerance-based P6-B2 golden gate (`--candidate DIR` or `--capture`, `DISP_LOW`/`DISP_HIGH` for capture).
- Environment isolation for tests: set `XDG_DATA_HOME`, `XDG_CONFIG_HOME`, `XDG_CACHE_HOME` to temp dirs; set
  `WINIT_UNIX_BACKEND=x11`, `SCREENBOX_TEST=1`; `SCREENBOX_LIBVLC_DIR=$HOME/.local/share/cone-player/usr/lib`.
- Full docs with final exact commands go into this file after P0-B4/P9.

## 6. Open items

- [ ] P0-B2: UI spikes receive injected key/mouse via `scripts/input_inject.py` (record exact window-focus steps).

### P6-B1 verification notes (2026-12-20)

- **Xwayland focus without a WM:** on the headless displays `wmctrl -l` fails (no `_NET_CLIENT_LIST`), so
  `input_inject.py focus-window "<title>"` falls back to `XRaiseWindow` + `XSetInputFocus`; that fallback works.
  Keys injected without a prior click reach the focused window; on-screen buttons need a `click x y`.
- **Park the pointer** with `input_inject.py move <root_w-6> <root_h-6>` before `screenshot_x11.py`, otherwise a
  hover tooltip from the last click ends up in the golden.
- **200 % scale** is obtained natively with `WINIT_X11_SCALE_FACTOR=2` on a 2560x1440 headless display
  (`scripts/headless_x.sh start 8 2560x1440`); the app logs `P6B1_GALLERY_SCALE … dpi=192.0` and the window is
  2560x1440 physical for the same 1280x720 logical layout.
- **Native Wayland (P6-B2 gate re-run 2026-12-23):** `env -u DISPLAY WAYLAND_DISPLAY=screenbox-hl-wl WINIT_UNIX_BACKEND=wayland target/release/examples/widgets_gallery --page <page> --theme dark --motion disabled` starts and logs the `P6B2_GALLERY` marker on all 7 pages (`buttons inputs selection navigation overlays collections feedback`, 7/7) against the headless Weston socket (`scripts/headless_x.sh start 9 1280x720`). Pixel goldens and injected input remain Xwayland-only; headless Weston has no screen-capture protocol. (Earlier note:) `WAYLAND_DISPLAY=screenbox-hl-wl WINIT_UNIX_BACKEND=wayland` starts and renders, but headless
  Weston has no `wlr-screencopy`/XDG capture protocol (`grim` refuses) and there is no `wtype`/`ydotool`, so
  pixel goldens and injected input stay Xwayland-only. Wayland runs are verified from stdout markers.
- [ ] P0-B4: create remaining harness scripts + app hooks contract; prove end-to-end probe; document fixture inventory.
- [ ] P2-B2: `files` pickers under XDG portal/rfd test notes.
- [ ] P8: MPRIS test tool (`gdbus`/`busctl`/`playerctl` availability to verify), D-Bus private bus harness.
- [ ] P9-B2: golden compare tooling/tolerances; backend (Wayland/X11) quirks; `dbus-run-session` tests.
- [ ] P9-B4: fuzz/soak commands and results.

### P6-B3 input/E2E notes (2026-12-23)

- `input_inject.py close-window <title>` sends `WM_PROTOCOLS`/`WM_DELETE_WINDOW` (the window-manager close path, no WM
  needed, works on Xwayland `:9`). There is **no app quit shortcut** — upstream `Ctrl+Q` is `NavigateQueue`; the E2E
  runner's `{"quit": "close"}` mode uses this message (`"kill"` still SIGTERMs for hard failures).
- `tests/e2e/runner.py --case input` now exercises the P6-B3 registry through `screenbox-app::probe` on headless
  Xwayland `:9`: `ctrl+e` toggles pane (visible 0→1), `ctrl+f` focuses search, typing `beethoven` emits `text` with no
  bare-key `navigate`, `ctrl+h` → Home, `ctrl+u` → Music, `alt+Left` → Back; closes via `WM_DELETE_WINDOW`, exit 0.
- Native Wayland smoke (markers only; XTEST cannot target native Wayland, no `wtype`/`ydotool`):
  `env -u DISPLAY WAYLAND_DISPLAY=screenbox-hl-wl WINIT_UNIX_BACKEND=wayland target/release/screenbox --test-mode
  --exit-after 1500 ...` → `first_frame ms=94.6`, `texture`, `frame n=57`, `quit`, `shutdown reason=clean`, exit 0.
- Winit event-loop hookup (`raw_input_hook`/`output_hook`, physical evdev keys, pointer/wheel/DnD/gamepad) and the
  full injected-input matrix are promoted to P6-B4 T6.4.6 (plan `phase-06-ui-foundation.md`).


## P6-B4 shell E2E, input matrix, goldens & Wayland smoke (2026-12-23)

- **Host:** `crates/screenbox-app/src/winit_host.rs` (custom winit 0.30 + egui-winit 0.38 + egui-wgpu 0.38
  `Painter`, AccessKit via `egui_winit::State::init_accesskit`, `WgpuSetup::from_display_handle`), replacing
  eframe and the retired `probe.rs`. `egui-winit`'s `clipboard` feature is disabled (smithay-clipboard worker crashed
  during Wayland teardown — see `Current batch/P6-B4_Problems.md` #3); the fallback in-app clipboard remains.
- **Harness additions:** `scripts/input_inject.py` gained `keydown`/`keyup` (held combos); `tests/e2e/runner.py`
  gained `click_control` (newest `control` marker label, root `sx/sy`), `keydown`, `keyup`, `drag`, and 17 builtin
  cases: `startup`, `input`, `click`, `scroll`, `idle-memory`, `shell_navigation`, `shell_compact`,
  `shell_minimal`, `shell_search`, `shell_search_details`, `window_modes`, `input_matrix`, `critical_error`,
  `dnd_drop`, `bad-args`, `print-dirs`, `print-manifest`.
- **Shell markers:** `SBX_E2E window created=1`, `first_frame ms=`, `frame n= fps= p50= p95= max=`, `quit reason=`,
  `state state= mode= width= pane= route= title= selected= back= player= view_mode=`, `window_mode`, `player`,
  `error`, `control label= x= y= w= h= sx= sy=`, `action name=...`, `input action= scope= id= repeat=`, `text`,
  `search`, `search_suggestions`, `suggestion`, `search_highlight`, `wheel`, `gesture`, `hold`, `dnd`, `shutdown`.
  Marker table and test hooks live in `context/ui-design.md` §9.7.
- **Test-mode hooks:** `SCREENBOX_E2E_THEME`, `SCREENBOX_E2E_CRITICAL_ERROR`, `SCREENBOX_E2E_MEDIA`,
  `SCREENBOX_E2E_SEARCH_FIXTURE`, `SCREENBOX_E2E_GAMEPAD`, `SCREENBOX_E2E_DROP` (all gated by `--test-mode`).
- **E2E run (X11, headless `:9`):** `scripts/headless_x.sh start 9 1280x720`; then
  `python3 tests/e2e/runner.py run --display :9 --bin target/release/screenbox` — all cases pass (evidence with
  timings in `context/batch-log.md`).
- **Native Wayland smoke (markers only):** `env -u DISPLAY WAYLAND_DISPLAY=screenbox-hl-wl
  WINIT_UNIX_BACKEND=wayland target/release/screenbox --test-mode --exit-after 1500 --data-dir ...` must exit 0
  with `window created=1`, `first_frame`, `state ...`, `quit`, `shutdown reason=clean`. XTEST/capture stay X11-only.
- **Goldens:** `scripts/capture_shell_goldens.sh` (defaults `:7`/`:8`, `DISP_LOW`/`DISP_HIGH` override) writes
  `tests/golden/p6-b4/shell-{expanded,compact,minimal,critical}-{light,dark}-100.png` and
  `shell-expanded-{light,dark}-200.png`.
- **Limitations:** XTEST cannot inject touch swipe/pinch, gamepad or OS drag-and-drop; those use unit/gesture tests plus
  the documented `SCREENBOX_E2E_GAMEPAD`/`SCREENBOX_E2E_DROP` hooks. Winit auto-repeat and horizontal wheel surfaces
  are unit-covered; XTEST wheel is vertical only. Native Wayland has no injection/capture path.


## UI rules

Active UI rules: `ui_plan/PROTOCOL.md` + `ui_plan/contracts/` (see `AGENTS.md`). The legacy P6 summary was removed from the tree on 2026-12-23.
