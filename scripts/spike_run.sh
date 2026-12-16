#!/usr/bin/env bash
# Run the Screenbox UI spikes inside the private headless display and record
# frame-time / RSS numbers. Used by P0-B2 (ADR-R1 UI stack decision).
#
# Usage: scripts/spike_run.sh <egui|slint> <out-dir> [display-num] [seconds]
set -uo pipefail
cd "$(dirname "$0")/.."

STACK="${1:?stack required (egui|slint)}"
OUT="${2:?out dir required}"
DISP="${3:-7}"
SECS="${4:-12}"
SPIKES="${SPIKES_DIR:-/home/zain/Projects/.spikes}"

case "$STACK" in
  egui)  BIN="$SPIKES/spike-egui/target/release/spike-egui"; TITLE="Screenbox Spike";;
  slint) BIN="$SPIKES/spike-slint/target/release/spike-slint"; TITLE="Screenbox Slint Spike";;
  *) echo "unknown stack $STACK" >&2; exit 1;;
esac
[ -x "$BIN" ] || { echo "missing binary $BIN" >&2; exit 1; }

mkdir -p "$OUT"
LOG="$OUT/app.log"; MET="$OUT/metrics.txt"; SHOT="$OUT/shot.png"; SHOT2="$OUT/shot-after.png"
: >"$MET"

./scripts/headless_x.sh start "$DISP" 1280x720 >/dev/null || { echo "headless start failed" >&2; exit 1; }
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export WAYLAND_DISPLAY=screenbox-hl-wl
export DISPLAY=":$DISP"
export WINIT_UNIX_BACKEND=x11

env -u WAYLAND_DISPLAY DISPLAY=":$DISP" WINIT_UNIX_BACKEND=x11 \
  SPIKE_AUTO_EXIT_MS=$(( (SECS + 3) * 1000 )) SPIKE_X=60 SPIKE_Y=60 \
  "$BIN" >"$LOG" 2>&1 &
APP=$!
echo "pid=$APP stack=$STACK display=:$DISP" >>"$MET"

for _ in $(seq 1 100); do
  if ./scripts/screenshot_x11.py --display ":$DISP" --list-windows 2>/dev/null | grep -q "$TITLE"; then
    break
  fi
  sleep 0.1
done
sleep 2
echo "--- RSS@2s" >>"$MET"
awk '/VmRSS|VmHWM|Threads/ {print}' "/proc/$APP/status" >>"$MET" 2>/dev/null
./scripts/screenshot_x11.py "$SHOT" --display ":$DISP" --window-title "$TITLE" >>"$MET" 2>&1 || true

# Focus the window inside the headless X server, then inject real input.
python3 scripts/input_inject.py --display ":$DISP" focus-window "$TITLE" >>"$MET" 2>&1 || echo "focus failed" >>"$MET"
sleep 0.3
python3 scripts/input_inject.py --display ":$DISP" key ctrl+h >>"$MET" 2>&1 || true
sleep 0.2
python3 scripts/input_inject.py --display ":$DISP" key ctrl+f >>"$MET" 2>&1 || true
sleep 0.2
python3 scripts/input_inject.py --display ":$DISP" type "beethoven" >>"$MET" 2>&1 || true
sleep 0.4
# Button sits under the 180px preview; egui and Slint lay it out at different
# offsets, so click both (the stray click lands on empty surface).
python3 scripts/input_inject.py --display ":$DISP" click 150 368 >>"$MET" 2>&1 || true
sleep 0.3
python3 scripts/input_inject.py --display ":$DISP" click 280 495 >>"$MET" 2>&1 || true
sleep 0.3
python3 scripts/input_inject.py --display ":$DISP" click 150 368 >>"$MET" 2>&1 || true
sleep 0.6
# Scroll the virtualized list.
python3 scripts/input_inject.py --display ":$DISP" scroll down 12 --x 850 --y 300 >>"$MET" 2>&1 || true
sleep 1.2
echo "--- RSS@~5s" >>"$MET"
awk '/VmRSS|VmHWM|Threads/ {print}' "/proc/$APP/status" >>"$MET" 2>/dev/null
./scripts/screenshot_x11.py "$SHOT2" --display ":$DISP" --window-title "$TITLE" >>"$MET" 2>&1 || true

wait "$APP" 2>/dev/null
echo "--- exit=$?" >>"$MET"
grep -E 'SPIKE_(FIRST|FPS|KEY|CLICK|AUTO|CLOSE)' "$LOG" >"$OUT/frames.txt" 2>/dev/null || true
# Binary size.
stat -c '%n %s bytes' "$BIN" >>"$MET" 2>/dev/null || true
echo "spike_run: wrote $OUT"
