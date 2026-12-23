#!/usr/bin/env bash
# Capture the P6-B2 component-gallery goldens on private headless Xwayland displays.
#
# Two displays, mirroring the P6-B1 token goldens:
#   :7  1280x720   WINIT_X11_SCALE_FACTOR=1  -> *-100.png
#   :8  2560x1440  WINIT_X11_SCALE_FACTOR=2  -> *-200.png
#
# Usage: scripts/capture_widget_goldens.sh [pages...]
#   Default pages: buttons inputs selection navigation overlays collections feedback
#   Themes captured per page: light and dark.
#   Also captures a high-contrast pass (light-high-100 / dark-high-100) at 100 % so the
#   high-contrast snapshots the P6-B2 gate asks for exist for every family. All passes run with
#   --motion disabled: transitions are instant (as in reduced motion) and the indeterminate
#   progress surfaces stay frozen at their documented still frame, so the PNGs are deterministic;
#   the reduced-motion progress animation is covered by the motion-mode unit test.
#   Displays default to :7 (100 %) and :8 (200 %); set DISP_LOW / DISP_HIGH to avoid clashing
#   with a running gallery under MCP inspection.
#
# The pointer is parked in the bottom-right corner before each capture so no control is
# hovered, which keeps the screenshots deterministic (hover fills and focus rings are
# state, and the gallery holds its state across frames).
set -uo pipefail
cd "$(dirname "$0")/.."

BIN="${BIN:-target/release/examples/widgets_gallery}"
OUT="${OUT:-tests/golden/p6-b2}"
TITLE="Screenbox Components - P6-B2"
PAGES=("$@")
if [ ${#PAGES[@]} -eq 0 ]; then
  PAGES=(buttons inputs selection navigation overlays collections feedback)
fi
[ -x "$BIN" ] || { echo "missing binary $BIN (build with: cargo build --offline -p screenbox-ui --example widgets_gallery --release)" >&2; exit 1; }
mkdir -p "$OUT"

capture_display() {
  local disp="$1" size="$2" scale_factor="$3" suffix="$4"
  ./scripts/headless_x.sh start "$disp" "$size" >/dev/null || { echo "headless start :$disp failed" >&2; return 1; }
  export DISPLAY=":$disp"
  local root_w="${size%x*}" root_h="${size#*x}"
  local park_x=$(( root_w - 6 )) park_y=$(( root_h - 6 ))

  for page in "${PAGES[@]}"; do
    local passes=("light normal" "dark normal")
    if [ "$suffix" = "100" ]; then
      passes+=("light high" "dark high")
    fi
    for pass in "${passes[@]}"; do
      local theme="${pass%% *}" contrast="${pass##* }"
      local label="$theme"
      [ "$contrast" = "high" ] && label="${theme}-high"
      local log; log="$(mktemp)"
      env -u WAYLAND_DISPLAY DISPLAY=":$disp" WINIT_UNIX_BACKEND=x11 \
        WINIT_X11_SCALE_FACTOR="$scale_factor" \
        "$BIN" --page "$page" --theme "$theme" --contrast "$contrast" --motion disabled >"$log" 2>&1 &
      local app=$!
      local found=0
      for _ in $(seq 1 150); do
        if ./scripts/screenshot_x11.py --display ":$disp" --list-windows 2>/dev/null | grep -qF "$TITLE"; then
          found=1; break
        fi
        sleep 0.1
      done
      if [ "$found" -eq 0 ]; then
        echo "window did not appear for $page/$theme on :$disp" >&2
        kill "$app" 2>/dev/null
        cat "$log" >&2
        rm -f "$log"
        ./scripts/headless_x.sh stop "$disp" >/dev/null 2>&1 || true
        return 1
      fi
      sleep 1.2
      python3 scripts/input_inject.py --display ":$disp" focus-window "$TITLE" >/dev/null 2>&1 || true
      python3 scripts/input_inject.py --display ":$disp" click "$park_x" "$park_y" >/dev/null 2>&1 || true
      sleep 0.5
      local shot="$OUT/${page}-${label}-${suffix}.png"
      ./scripts/screenshot_x11.py "$shot" --display ":$disp" --window-title "$TITLE" >/dev/null 2>&1 \
        || { echo "capture failed for $page/$theme" >&2; kill "$app" 2>/dev/null; rm -f "$log"; ./scripts/headless_x.sh stop "$disp" >/dev/null 2>&1 || true; return 1; }
      grep -E 'P6B2_GALLERY' "$log" | tail -n 1 | sed "s|^|$shot  |"
      kill "$app" 2>/dev/null
      wait "$app" 2>/dev/null
      rm -f "$log"
      sleep 0.3
    done
  done
  ./scripts/headless_x.sh stop "$disp" >/dev/null 2>&1 || true
}

DISP_LOW="${DISP_LOW:-7}"
DISP_HIGH="${DISP_HIGH:-8}"
status=0
capture_display "$DISP_LOW" 1280x720 1 100 || status=1
capture_display "$DISP_HIGH" 2560x1440 2 200 || status=1
if [ "$status" -ne 0 ]; then
  echo "golden capture failed" >&2
  exit 1
fi

echo "goldens written to $OUT"