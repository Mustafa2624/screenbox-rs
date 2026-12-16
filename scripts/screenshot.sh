#!/usr/bin/env bash
# Capture a screenshot of the whole screen or a window (by title substring).
#
# Usage:
#   scripts/screenshot.sh <output-file> [window-title-substring]
#
# Backend selection:
#   - If WAYLAND_DISPLAY is set: uses `grim` (Wayland native; Hyprland/wlroots).
#   - Else if DISPLAY is set: uses ImageMagick `import -window root`.
#   - Optional window cropping uses `wmctrl -lG` to find geometry; on Wayland/Xwayland
#     coordinates from wmctrl are screen coordinates which grim accepts with -g.
#   - If the title is given but not found, captures the full screen and warns.
#
# Exit codes: 0 success, 1 missing tools/args, 2 capture failed.
set -euo pipefail

OUT="${1:-}"
TITLE="${2:-}"

if [[ -z "$OUT" ]]; then
  echo "usage: $0 <output-file> [window-title-substring]" >&2
  exit 1
fi
mkdir -p "$(dirname "$OUT")"

GEOM=""
if [[ -n "$TITLE" ]]; then
  if command -v wmctrl >/dev/null 2>&1; then
    # columns: id desktop x y w h host title...
    line="$(wmctrl -lG 2>/dev/null | grep -iF -- "$TITLE" | head -n 1 || true)"
    if [[ -n "$line" ]]; then
      read -r _id _desk x y w h _host _rest <<<"$line"
      GEOM="${x},${y} ${w}x${h}"
    else
      echo "screenshot: warning: no window title containing '$TITLE' (via wmctrl); capturing full screen" >&2
    fi
  else
    echo "screenshot: warning: wmctrl not found; cannot locate window '$TITLE', capturing full screen" >&2
  fi
fi

if [[ -n "${WAYLAND_DISPLAY:-}" ]] && command -v grim >/dev/null 2>&1; then
  if [[ -n "$GEOM" ]]; then
    grim -g "$GEOM" "$OUT" || { echo "screenshot: grim failed" >&2; exit 2; }
  else
    grim "$OUT" || { echo "screenshot: grim failed" >&2; exit 2; }
  fi
  echo "screenshot(w wayland/grim): $OUT"
  exit 0
fi

if [[ -n "${DISPLAY:-}" ]]; then
  if command -v import >/dev/null 2>&1; then
    if [[ -n "$GEOM" ]]; then
      tmp="$(mktemp "${TMPDIR:-/tmp}/sbx-shot-XXXXXX.png")"
      import -window root "$tmp" || { echo "screenshot: import failed" >&2; exit 2; }
      # GEOM is "x,y wxh"
      coords="${GEOM%% *}"; size="${GEOM##* }"
      if command -v magick >/dev/null 2>&1; then
        magick "$tmp" -crop "${size}+${coords/,/+}" +repage "$OUT"
      elif command -v convert >/dev/null 2>&1; then
        convert "$tmp" -crop "${size}+${coords/,/+}" +repage "$OUT"
      else
        mv "$tmp" "$OUT"
      fi
      rm -f "$tmp"
    else
      import -window root "$OUT" || { echo "screenshot: import failed" >&2; exit 2; }
    fi
    echo "screenshot(x11/import): $OUT"
    exit 0
  fi
fi

echo "screenshot: no usable capture backend (need WAYLAND_DISPLAY+grim or DISPLAY+ImageMagick import)" >&2
exit 1
