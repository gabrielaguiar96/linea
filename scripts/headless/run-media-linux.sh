#!/usr/bin/env sh
# Run a command next to a real browser, invisible and silent: its own virtual display (Xvfb), its own
# D-Bus session (desktop media widgets never see the browser), and no route to a sound server.
#
#   sh scripts/headless/run-media-linux.sh "LINEA_MEDIA_E2E=1 bun test tests/media"
#
# Env: DISPLAY_NUM (default 96).
set -eu
DISPLAY_NUM="${DISPLAY_NUM:-96}"
Xvfb ":$DISPLAY_NUM" -screen 0 1280x800x24 -nolisten tcp >/dev/null 2>&1 &
XVFB=$!
trap 'kill $XVFB 2>/dev/null || true' EXIT
sleep 1
export DISPLAY=":$DISPLAY_NUM" PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=/nonexistent
dbus-run-session -- sh -c "$1"
