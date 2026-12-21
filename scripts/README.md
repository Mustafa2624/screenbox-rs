# Scripts

Harness helpers for the Screenbox Linux/Rust port. All scripts are dependency-light and documented in
`../context/testing-and-input.md`.

| Script | Status | Purpose |
|---|---|---|
| `input_inject.py` | verified (P0-B2) | Dependency-free X11/XTest injector (ctypes `libX11` + `libXtst`): `key`, `type`, `click`, `move`, `drag`, `scroll`, `sleep`, `focus-window`. `focus-window` works without a window manager (`XRaiseWindow` + `XSetInputFocus` fallback) |
| `screenshot_x11.py` | verified (P0-B2) | Dependency-free X11 capture (ctypes `XGetImage` + stdlib `zlib` PNG): `--full`, `--rect x,y,w,h`, `--window 0xID`, `--window-title SUBSTR`, `--list-windows` |
| `screenshot.sh` | Wayland only | Screenshot via `grim`. **Its X11 `import` path does not work on this machine** — use `screenshot_x11.py` instead |
| `headless_x.sh` | verified (P0-B2) | Private Weston headless compositor + own Xwayland (`:7`, 1280×720, no WM) for deterministic E2E: `start`/`stop`/`status`/`env` |
| `spike_run.sh` | verified (P0-B2) | Runs a UI spike inside the headless display and records RSS / frame times / screenshots / input markers |
| `make_fixtures.py` | planned P0-B4 | Generate deterministic ffmpeg fixtures under `tests/fixtures/media/` + library tree |
| `serve_fixtures.py` | planned P0-B4 | Local HTTP range server for streaming tests |
| `bench.py` | planned P0-B4 | Sample RSS/PSS/CPU/threads from `/proc`, JSON timeline, budget checks |
| `ci.sh`, `check-deps.sh` | planned P0-B3 | Workspace quality gate + forbidden dependency-edge check |
| `mpris_drive.sh` | planned P8-B1 | Drive/query MPRIS via `gdbus`/`busctl`/`playerctl` fallback |
| `capture_widget_goldens.sh` | P6-B2 | Capture the 7 component-gallery pages x light/dark x 100 %/200 % (= 28 PNGs) into `tests/golden/p6-b2/` on headless Xwayland `:7`/`:8`, logging the `P6B2_GALLERY` markers |
| `widgets_bench.py` | P6-B2 | Run the widget bench per page: best-of-3 fps (no probe), per-page allocation attribution against the `empty` baseline under `alloc_probe.so`, and the 100-vs-10,000-row scaling gate. Use `--no-build` after a release build |
| `alloc_probe.c` | P6-B2 | LD_PRELOAD counting probe (clock check every 64 allocs + 250 ms sampler); built to `scripts/alloc_probe.so` by `widgets_bench.py`. Kept outside the crates so `#![forbid(unsafe_code)]` and `check-deps.sh` stay clean |

## Quick use

### Deterministic E2E loop (recommended)

The developer session is Hyprland/Wayland: new Xwayland windows are parked off-screen at x≈1922, `wmctrl -e` is ignored,
and ImageMagick `import` cannot capture the root. So never run E2E against `:0`. Use the private headless display:

```bash
scripts/headless_x.sh start 7 1280x720          # weston headless + Xwayland :7, no WM
export XDG_RUNTIME_DIR=/run/user/$(id -u) WAYLAND_DISPLAY=screenbox-hl-wl DISPLAY=:7
export WINIT_UNIX_BACKEND=x11                   # X11 client so XTEST lands

./target/release/screenbox &                    # app under test
python3 scripts/screenshot_x11.py --display :7 --list-windows
python3 scripts/input_inject.py --display :7 focus-window "Screenbox"   # REQUIRED: no WM ⇒ no focus
python3 scripts/input_inject.py --display :7 key ctrl+o
python3 scripts/screenshot_x11.py shot.png --display :7 --window-title "Screenbox"

scripts/headless_x.sh stop 7
```

Or run the whole loop in one command (this is the template for the P0-B4 E2E runner):

```bash
scripts/spike_run.sh egui spikes/egui 7 10      # <egui|slint> <out-dir> [display] [seconds]
```

### Interactive session (Hyprland)

```bash
export WINIT_UNIX_BACKEND=x11
python3 scripts/input_inject.py --display :0 key ctrl+h
python3 scripts/input_inject.py --display :0 focus-window "Screenbox"
python3 scripts/input_inject.py --display :0 type "hello"
python3 scripts/input_inject.py --display :0 click 640 360
scripts/screenshot.sh out.png "Screenbox"       # Wayland/grim only
```

**Gotcha:** XTEST events sent to the root window are dropped silently — no error, no log marker. If an injected step
"does nothing", the window was not focused. Always `focus-window` first on the headless display.

See `input_inject.py --help` for all subcommands and key naming rules.
