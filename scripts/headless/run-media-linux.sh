#!/usr/bin/env sh
# Run a command next to a real browser, invisible and silent: its own virtual display (Xvfb), its own
# D-Bus session (desktop media widgets never see the browser), and no route to a sound server.
#
#   sh scripts/headless/run-media-linux.sh "LINEA_MEDIA_E2E=1 bun test tests/media"
#
# Env: DISPLAY_NUM (default: the first free display, see xvfb.sh); LINEA_HEADLESS_WM=1 adds a window manager
#      (openbox, xvfb.sh). The command gets LINEA_HEADLESS=1 and XVFB_DISPLAY, as run-linux.sh gives them.
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
XVFB_DIR="$(mktemp -d)"
XVFB=
XVFB_WM=
XVFB_DISPLAY=
. "$ROOT/scripts/headless/xvfb.sh"
# The Xvfb goes, and is waited for: the next run must not meet it on its way out. On a failure, the end
# of its log goes to stderr first (a start that failed has printed it already).
on_exit() {
  status=$?
  if [ -n "$XVFB_WM" ]; then
    kill "$XVFB_WM" 2>/dev/null || true
    wait "$XVFB_WM" 2>/dev/null || true
  fi
  if [ -n "$XVFB" ]; then
    kill "$XVFB" 2>/dev/null || true
    wait "$XVFB" 2>/dev/null || true
  fi
  if [ "$status" -ne 0 ] && [ -n "$XVFB_DISPLAY" ] && [ -s "$XVFB_DIR/xvfb.log" ]; then
    echo "run-media-linux.sh: exit $status; xvfb.log, last 20 lines:" >&2
    tail -20 "$XVFB_DIR/xvfb.log" >&2
  fi
  rm -rf "$XVFB_DIR" || true
}
trap on_exit EXIT
# A signal goes through on_exit too: dash runs the EXIT trap only on an exit, and a signal with no
# trap of its own would end the shell without it (and leave the Xvfb behind).
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
xvfb_start "$XVFB_DIR" "${DISPLAY_NUM:-}" || exit 3
if [ "${LINEA_HEADLESS_WM:-}" = 1 ]; then
  xvfb_wm_start "$XVFB_DIR" || exit 3
fi
export DISPLAY="$XVFB_DISPLAY" LINEA_HEADLESS=1 XVFB_DISPLAY PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=/nonexistent
dbus-run-session -- sh -c "$1"
