#!/bin/sh
# The stores' screenshots of the extension, 1280 x 800, remade: Linea on a video of a local page with CC BY music, with no
# browser around it and nothing of YouTube's. Linux, in an Xvfb of its own with a compositor, or the strip's round corners
# would be black. The compositor is `xcompmgr`, or the one LINEA_XCOMPMGR names (a package only unpacked):
#   bun run build && cargo build -p linea --features control,tauri/custom-protocol
#   LINEA_HEADLESS_ONLY=1 LINEA_HEADLESS_WM=1 LINEA_XVFB_SCREEN=1600x1300 CHROME=<path> \
#     LINEA_LRCLIB_URL=http://127.0.0.1:17910 LINEA_NETEASE_URL=http://127.0.0.1:17910 LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
#     sh scripts/headless/run-linux.sh "sh scripts/extension/store-shots.sh <dir>"
set -eu
[ -n "${1:-}" ] || { echo "usage: store-shots.sh <dir>" >&2; exit 2; }
[ "${LINEA_HEADLESS:-}" = 1 ] && [ "${XVFB_DISPLAY:-}" = "$DISPLAY" ] || { echo "store-shots.sh: only under scripts/headless/run-linux.sh" >&2; exit 2; }
"${LINEA_XCOMPMGR:-xcompmgr}" -n &
COMPOSITOR=$!
APP=
trap '[ -z "$APP" ] || { kill "$APP" && wait "$APP"; } 2>/dev/null || true; kill "$COMPOSITOR" 2>/dev/null || true' EXIT
# The app asks for a window with transparency as it opens: the compositor is there by then.
tries=0
until xprop -root _NET_WM_CM_S0 >/dev/null 2>&1 && kill -0 "$COMPOSITOR"; do
  tries=$((tries + 1))
  [ "$tries" -le 50 ] || { echo "store-shots.sh: no compositor" >&2; exit 3; }
  sleep 0.1
done
sleep 0.5
kill -0 "$COMPOSITOR" || { echo "store-shots.sh: the compositor ended" >&2; exit 3; }
# Each on a screen of its own density: on the video, as on a dense one, the words are read in the store's small pictures too.
for shot in on-the-video:2 in-its-own-window:1; do
  GDK_SCALE="${shot#*:}" "${LINEA_APP_BIN:-./target/debug/linea}" > "$LINEA_CACHE_DIR/app.log" 2>&1 &
  APP=$!
  bun scripts/extension/store-shots.ts "$1" "${shot%:*}" "${shot#*:}"
  kill "$APP"
  wait "$APP" 2>/dev/null || true
  APP=
done
