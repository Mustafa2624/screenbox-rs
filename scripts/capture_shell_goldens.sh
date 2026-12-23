#!/usr/bin/env bash
# Capture the P6-B4 shell goldens on private headless Xwayland displays.
#
# Two displays:
#   DISP_LOW   (default :7, 1280x720)   WINIT_X11_SCALE_FACTOR=1 -> *-100.png
#   DISP_HIGH  (default :8, 2560x1440)  WINIT_X11_SCALE_FACTOR=2 -> *-200.png
#
# States captured at 100 %: expanded (1280x720), compact (800x600), minimal (600x360),
# and the critical-error state, each in light and dark. The 200 % display captures the default
# expanded shell in light and dark.
#
# Usage: scripts/capture_shell_goldens.sh
#   Displays default to :7/:8; set DISP_LOW / DISP_HIGH to avoid clashing with a running E2E
#   display. The script uses --test-mode hooks for deterministic theme and critical error and
#   --test-fast-animations so transitions are instant.
set -uo pipefail
cd "$(dirname "$0")/.."

BIN="${BIN:-target/release/screenbox}"
OUT="${OUT:-tests/golden/p6-b4}"
TITLE="Screenbox"
[ -x "$BIN" ] || { echo "missing binary $BIN (build with: cargo build --offline -p screenbox-app --release)" >&2; exit 1; }
mkdir -p "$OUT"

capture() {
  local disp="$1" scale_factor="$2" name="$3" theme="$4" park_w="$5" park_h="$6"; shift 6
  local log; log="$(mktemp)"
  local base; base="tests/e2e/out/goldens-$name-$theme"
  rm -rf "$base"
  env -u WAYLAND_DISPLAY DISPLAY=":$disp" WINIT_UNIX_BACKEND=x11 \
    WINIT_X11_SCALE_FACTOR="$scale_factor" \
    SCREENBOX_E2E_THEME="$theme" \
    "$BIN" --test-mode --test-fast-animations \
      --data-dir "$base/data" --config-dir "$base/config" --cache-dir "$base/cache" "$@" >"$log" 2>&1 &
  local app=$!
  local found=0
  for _ in $(seq 1 200); do
    if ./scripts/screenshot_x11.py --display ":$disp" --list-windows 2>/dev/null | grep -qF "$TITLE"; then
      found=1; break
    fi
    sleep 0.1
  done
  if [ "$found" -eq 0 ]; then
    echo "window did not appear for $name/$theme on :$disp" >&2
    kill "$app" 2>/dev/null
    cat "$log" >&2
    rm -f "$log"
    return 1
  fi
  sleep 1.2
  python3 scripts/input_inject.py --display ":$disp" focus-window "$TITLE" >/dev/null 2>&1 || true
  # Park the pointer away from the navigation items so no control is hovered.
  python3 scripts/input_inject.py --display ":$disp" move $((park_w - 8)) $((park_h - 8)) >/dev/null 2>&1 || true
  sleep 0.5
  local shot="$OUT/${name}-${theme}-$([ "$scale_factor" = "2" ] && echo 200 || echo 100).png"
  ./scripts/screenshot_x11.py "$shot" --display ":$disp" --window-title "$TITLE" >/dev/null 2>&1 \
    || { echo "capture failed for $name/$theme" >&2; kill "$app" 2>/dev/null; rm -f "$log"; return 1; }
  grep -E 'SBX_E2E state' "$log" | tail -n 1 | sed "s|^|$shot  |"
  kill "$app" 2>/dev/null
  wait "$app" 2>/dev/null
  rm -f "$log"
  sleep 0.3
}

DISP_LOW="${DISP_LOW:-7}"
DISP_HIGH="${DISP_HIGH:-8}"
status=0
./scripts/headless_x.sh start "$DISP_LOW" 1280x720 >/dev/null || exit 1
for theme in light dark; do
  capture "$DISP_LOW" 1 shell-expanded "$theme" 1280 720 >/dev/null || status=1
  capture "$DISP_LOW" 1 shell-compact "$theme" 1280 720 --geometry 800x600+0+0 >/dev/null || status=1
  capture "$DISP_LOW" 1 shell-minimal "$theme" 1280 720 --geometry 600x360+0+0 >/dev/null || status=1
done
# Critical-error goldens need the test-mode hook; capture them with the env set.
for theme in light dark; do
  base="tests/e2e/out/goldens-shell-critical-$theme"
  rm -rf "$base"
  log="$(mktemp)"
  env -u WAYLAND_DISPLAY DISPLAY=":$DISP_LOW" WINIT_UNIX_BACKEND=x11 \
    WINIT_X11_SCALE_FACTOR=1 SCREENBOX_E2E_THEME="$theme" SCREENBOX_E2E_CRITICAL_ERROR=1 \
    "$BIN" --test-mode --test-fast-animations --geometry 1280x720+0+0 \
      --data-dir "$base/data" --config-dir "$base/config" --cache-dir "$base/cache" >"$log" 2>&1 &
  app=$!
  found=0
  for _ in $(seq 1 200); do
    if ./scripts/screenshot_x11.py --display ":$DISP_LOW" --list-windows 2>/dev/null | grep -qF "$TITLE"; then found=1; break; fi
    sleep 0.1
  done
  if [ "$found" -eq 1 ]; then
    sleep 1.2
    python3 scripts/input_inject.py --display ":$DISP_LOW" focus-window "$TITLE" >/dev/null 2>&1 || true
    python3 scripts/input_inject.py --display ":$DISP_LOW" move 1272 712 >/dev/null 2>&1 || true
    sleep 0.5
    shot="$OUT/shell-critical-$theme-100.png"
    ./scripts/screenshot_x11.py "$shot" --display ":$DISP_LOW" --window-title "$TITLE" >/dev/null 2>&1 \
      || { echo "capture failed for critical/$theme" >&2; status=1; }
    grep -E 'SBX_E2E (state|error)' "$log" | tail -n 2 | sed "s|^|$shot  |"
  else
    echo "window did not appear for critical/$theme" >&2
    cat "$log" >&2
    status=1
  fi
  kill "$app" 2>/dev/null
  wait "$app" 2>/dev/null
  rm -f "$log"
  sleep 0.3
done
./scripts/headless_x.sh stop "$DISP_LOW" >/dev/null 2>&1 || true

./scripts/headless_x.sh start "$DISP_HIGH" 2560x1440 >/dev/null || exit 1
for theme in light dark; do
  capture "$DISP_HIGH" 2 shell-expanded "$theme" 2560 1440 --geometry 1280x720+0+0 >/dev/null || status=1
done
./scripts/headless_x.sh stop "$DISP_HIGH" >/dev/null 2>&1 || true

if [ "$status" -ne 0 ]; then
  echo "shell golden capture failed" >&2
  exit 1
fi
echo "shell goldens written to $OUT"
ls -1 "$OUT" | grep '^shell-'
