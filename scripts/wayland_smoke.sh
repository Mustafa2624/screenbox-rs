#!/usr/bin/env bash
# Native Wayland marker smoke for the Screenbox shell (no XTEST/capture path on native Wayland).
# Starts the headless Weston socket if it is not already running, runs the binary with
# WINIT_UNIX_BACKEND=wayland, then asserts the startup/shutdown markers and exit code 0.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
BIN="${1:-target/debug/screenbox}"
SOCKET="${SCREENBOX_WAYLAND_SOCKET:-screenbox-hl-wl}"
if ! [ -S "${XDG_RUNTIME_DIR}/$SOCKET" ]; then
  scripts/headless_x.sh start 9 1280x720 >/dev/null 2>&1 || true
fi
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
LOG="$TMP/smoke.log"
set +e
env -u DISPLAY WAYLAND_DISPLAY="$SOCKET" WINIT_UNIX_BACKEND=wayland "$BIN" \
  --test-mode --exit-after 1500 \
  --data-dir "$TMP/data" --config-dir "$TMP/config" --cache-dir "$TMP/cache" >"$LOG" 2>&1
rc=$?
set -e
if [ "$rc" -ne 0 ]; then
  echo "wayland smoke failed: exit $rc" >&2
  tail -40 "$LOG" >&2
  exit 1
fi
for marker in "window .*created=1" "first_frame" "state .*state=" "quit .*reason=" "shutdown .*reason=clean"; do
  if ! grep -q "SBX_E2E $marker" "$LOG"; then
    echo "wayland smoke missing marker: $marker" >&2
    tail -40 "$LOG" >&2
    exit 1
  fi
done
if grep -iq "segmentation fault\|panic\|SIGSEGV" "$LOG"; then
  echo "wayland smoke saw a crash marker" >&2
  tail -40 "$LOG" >&2
  exit 1
fi
echo "wayland smoke ok (exit 0, markers present)"
