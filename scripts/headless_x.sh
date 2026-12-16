#!/usr/bin/env bash
# Private headless Wayland compositor + Xwayland for deterministic E2E.
#
# Why: the developer session is Hyprland (Wayland) with a rootless Xwayland that
# (a) parks new windows off-screen, (b) has no WM to honour wmctrl activation,
# and (c) cannot be screen-captured with ImageMagick `import`. A private Weston
# headless compositor plus its own Xwayland gives us a fixed 1280x720 root that
# supports XTEST injection and XGetImage capture.
#
# Usage:
#   scripts/headless_x.sh start [DISPLAY_NUM] [WxH]   # default :5 1280x720
#   scripts/headless_x.sh stop  [DISPLAY_NUM]
#   scripts/headless_x.sh status
#   scripts/headless_x.sh env   [DISPLAY_NUM]         # print export lines
#
# State files live under $XDG_RUNTIME_DIR/screenbox-hl/ (pid + socket + log).
set -uo pipefail

RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
STATE_DIR="$RUNTIME_DIR/screenbox-hl"
SOCKET_NAME="screenbox-hl-wl"
mkdir -p "$STATE_DIR"

cmd="${1:-status}"
DISPLAY_NUM="${2:-5}"
SIZE="${3:-1280x720}"
XDPY=":$DISPLAY_NUM"
STATUS_NUM="${DISPLAY_NUM}"

weston_pid_file="$STATE_DIR/weston.pid"
xwayland_pid_file="$STATE_DIR/xwayland-$DISPLAY_NUM.pid"
weston_log="$STATE_DIR/weston.log"
xwayland_log="$STATE_DIR/xwayland-$DISPLAY_NUM.log"

is_alive() { [ -f "$1" ] && kill -0 "$(cat "$1")" 2>/dev/null; }

start_weston() {
  if is_alive "$weston_pid_file"; then
    return 0
  fi
  local ini="$STATE_DIR/weston.ini"
  local w="${SIZE%x*}" h="${SIZE#*x}"
  cat >"$ini" <<EOF
[core]
xwayland=false
idle-time=0
[shell]
panel-position=none
locking=false
[output]
name=headless
mode=${w}x${h}
EOF
  rm -f "$RUNTIME_DIR/$SOCKET_NAME" "$RUNTIME_DIR/$SOCKET_NAME.lock"
  setsid nohup weston -c "$ini" --backend=headless-backend.so \
    --socket="$SOCKET_NAME" --idle-time=0 >"$weston_log" 2>&1 </dev/null &
  echo $! >"$weston_pid_file"
  for _ in $(seq 1 60); do
    [ -S "$RUNTIME_DIR/$SOCKET_NAME" ] && return 0
    sleep 0.1
  done
  echo "headless_x: weston failed to start; see $weston_log" >&2
  return 1
}

start_xwayland() {
  if is_alive "$xwayland_pid_file"; then
    return 0
  fi
  rm -f "/tmp/.X11-unix/X$DISPLAY_NUM" "/tmp/.X${DISPLAY_NUM}-lock" 2>/dev/null
  setsid nohup env WAYLAND_DISPLAY="$SOCKET_NAME" XDG_RUNTIME_DIR="$RUNTIME_DIR" \
    Xwayland "$XDPY" -geometry "$SIZE" -ac -noreset \
    >"$xwayland_log" 2>&1 </dev/null &
  echo $! >"$xwayland_pid_file"
  for _ in $(seq 1 80); do
    if DISPLAY="$XDPY" xrandr >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.1
  done
  echo "headless_x: Xwayland failed to start; see $xwayland_log" >&2
  return 1
}

case "$cmd" in
  start)
    start_weston || exit 1
    start_xwayland || exit 1
    echo "headless_x: ready WAYLAND_DISPLAY=$SOCKET_NAME DISPLAY=$XDPY size=$SIZE"
    ;;
  stop)
    if is_alive "$xwayland_pid_file"; then kill "$(cat "$xwayland_pid_file")" 2>/dev/null; fi
    rm -f "$xwayland_pid_file"
    if is_alive "$weston_pid_file"; then kill "$(cat "$weston_pid_file")" 2>/dev/null; fi
    rm -f "$weston_pid_file"
    sleep 0.3
    echo "headless_x: stopped"
    ;;
  status)
    DISPLAY_NUM="${2:-5}"
    XDPY=":$DISPLAY_NUM"
    xwayland_pid_file="$STATE_DIR/xwayland-$DISPLAY_NUM.pid"
    if is_alive "$weston_pid_file"; then
      echo "weston: running (pid $(cat "$weston_pid_file")) socket=$SOCKET_NAME"
    else
      echo "weston: not running"
    fi
    if is_alive "$xwayland_pid_file"; then
      echo "xwayland: running (pid $(cat "$xwayland_pid_file")) display=$XDPY"
      DISPLAY="$XDPY" xrandr 2>/dev/null | head -2
    else
      echo "xwayland: not running (display $XDPY)"
    fi
    ;;
  env)
    echo "export XDG_RUNTIME_DIR=$RUNTIME_DIR"
    echo "export WAYLAND_DISPLAY=$SOCKET_NAME"
    echo "export DISPLAY=$XDPY"
    echo "export WINIT_UNIX_BACKEND=x11"
    ;;
  *)
    echo "usage: $0 {start|stop|status|env} [display-num] [WxH]" >&2
    exit 1
    ;;
esac
