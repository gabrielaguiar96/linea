#!/usr/bin/env bash
# The YouTube Music page spike (src-tauri/examples/ytm_probe.rs) on this machine, into <outDir>:
# probe.jsonl, app.log and a screenshot for each `shot` record. On Linux it runs invisible and silent,
# as scripts/headless/run-linux.sh does. Elsewhere it opens a window and plays music, so it needs CI=true
# or LINEA_ALLOW_WINDOWS=1.
#   bash scripts/ytm-probe/run.sh <outDir>
set -u
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
mkdir -p "$1" && OUT="$(cd "$1" && pwd)"
APP="${LINEA_PROBE_BIN:-$ROOT/target/debug/examples/ytm_probe}"
export LINEA_PROBE_OUT="$OUT/probe.jsonl"
: > "$LINEA_PROBE_OUT"
XVFB=
SHOTS=
stop() { for pid in "$SHOTS" "$XVFB"; do [ -z "$pid" ] || kill "$pid" 2>/dev/null; done; }
trap stop EXIT
trap 'exit 130' INT TERM HUP
RUN=()
if [ "$(uname -s)" = Darwin ]; then
  swiftc -suppress-warnings -o "$OUT/.window-id" "$ROOT/scripts/ytm-probe/window-id.swift"
  swiftc -suppress-warnings -O -o "$OUT/.rec" "$ROOT/scripts/ytm-probe/rec.swift" && export LINEA_PROBE_REC="$OUT/.rec"
fi
if [ "$(uname -s)" = Linux ]; then
  . "$ROOT/scripts/headless/xvfb.sh"
  xvfb_start "$OUT" "${DISPLAY_NUM:-}" || exit 2
  export DISPLAY="$XVFB_DISPLAY" PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=/nonexistent NO_AT_BRIDGE=1
  export WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1
  export GST_PLUGIN_FEATURE_RANK=pulsesink:NONE,pipewiresink:NONE,alsasink:NONE,osssink:NONE,oss4sink:NONE,openalsink:NONE,jackaudiosink:NONE
  RUN=(dbus-run-session --config-file="$ROOT/scripts/headless/session-bus.conf" --)
fi
shot() {
  case "$(uname -s)" in
    Linux) ffmpeg -nostdin -y -loglevel error -f x11grab -i "$DISPLAY" -frames:v 1 "$1" ;;
    # Only the probe's own window: a person's Mac has other things on its screen.
    Darwin)
      [ -n "${WINDOW:-}" ] || WINDOW="$("$OUT/.window-id" "$(pgrep -nx ytm_probe)")"
      [ -z "$WINDOW" ] || screencapture -x -o -l "$WINDOW" "$1" ;;
    *) SHOT_PATH="$(cygpath -w "$1")" powershell -NoProfile -Command 'Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $m = New-Object System.Drawing.Bitmap $b.Width, $b.Height; [System.Drawing.Graphics]::FromImage($m).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size); $m.Save($env:SHOT_PATH)' ;;
  esac
}
(
  taken=0
  while :; do
    names="$(sed -n 's/.*"kind":"shot","name":"\([a-z-]*\)".*/\1/p' "$LINEA_PROBE_OUT")"
    n=0
    for name in $names; do
      n=$((n + 1))
      [ "$n" -le "$taken" ] && continue
      sleep 1
      shot "$OUT/$name.png"
      taken=$n
    done
    sleep 0.5
  done
) > "$OUT/shots.log" 2>&1 &
SHOTS=$!
"${RUN[@]+"${RUN[@]}"}" "$APP" > "$OUT/app.log" 2>&1
STATUS=$?
grep -v '"kind":"shot"' "$LINEA_PROBE_OUT"
exit "$STATUS"
