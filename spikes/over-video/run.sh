#!/usr/bin/env bash
# The four arrangements, one after another on the same machine, twice: run.sh <outDir>. CI (Linux, Windows) or macOS, out of sight.
#   OV_CLIP, OV_SIZE, OV_SECONDS   as src/main.rs
#   OV_DRAW=soft|accel             Linux: as scripts/headless/run-linux.sh draws (no acceleration), or as WebKitGTK does by itself
#   OV_MODES, OV_ROUNDS
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
mkdir -p "$1" && OUT="$(cd "$1" && pwd)"
BIN="${OV_BIN:-$HERE/target/debug/over-video}"
RUN=()
XVFB= XVFB_WM= PICOM=
stop() { for pid in $PICOM $XVFB_WM $XVFB; do kill "$pid" 2>/dev/null; done; }
trap stop EXIT
if [ "$(uname -s)" = Linux ]; then
  . "$ROOT/scripts/headless/xvfb.sh"
  xvfb_start "$OUT" "" || exit 2
  export DISPLAY="$XVFB_DISPLAY"
  xvfb_wm_start "$OUT" || exit 2
  hsetroot -solid '#ff00ff'
  picom --backend xrender --config /dev/null > "$OUT/picom.log" 2>&1 & PICOM=$!
  sleep 1
  export PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=/nonexistent NO_AT_BRIDGE=1 LIBGL_ALWAYS_SOFTWARE=1 GIO_USE_NETWORK_MONITOR=netlink
  export GST_PLUGIN_FEATURE_RANK=pulsesink:NONE,pipewiresink:NONE,alsasink:NONE,osssink:NONE,oss4sink:NONE,openalsink:NONE,jackaudiosink:NONE
  [ "${OV_DRAW:-soft}" = accel ] || export WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1
  RUN=(dbus-run-session --config-file="$ROOT/scripts/headless/session-bus.conf" --)
fi
for round in $(seq "${OV_ROUNDS:-2}"); do
  for mode in ${OV_MODES:-hoje cheio a b}; do
    # One thing at a time on a person's Mac: the app's own tests come first.
    while [ "$(uname -s)" = Darwin ] && pgrep -f linea-watch > /dev/null; do sleep 2; done
    to="$OUT/$mode-$round"
    parts="${OV_PARTS:-points,fps,cost,resize,form,ad,busy}"
    [ "$round" = 1 ] || parts=cost
    OV_MODE="$mode" OV_PARTS="$parts" OV_OUT="$to" timeout 170 ${RUN[@]+"${RUN[@]}"} "$BIN" > "$OUT/$mode-$round.log" 2>&1 || echo "$mode-$round: exit $?"
    grep -hE '"what":"(THE CLIP.*|plays|cost|points.*|skip button|keyboard|page busy.*|to the ad|after resize)"' "$to/probe.jsonl"
  done
done
