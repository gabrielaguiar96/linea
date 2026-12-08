#!/usr/bin/env bash
# The embed gate (plan 5, Task 1) on this machine: the gate app and the system's now-playing probe side
# by side, screenshots of the screen during the run, everything into <outDir>:
#   gate.jsonl  the gate's records (see src-tauri/src/player/frame/gate.js)
#   probe.jsonl what the system source sees, every 100 ms (crates/linea-media/examples/probe.rs)
#   app.log, probe.err, shot-*.png
# Both binaries must be built first:
#   cargo build -p linea --example embed_gate --features embed-gate,tauri/custom-protocol
#   cargo build -p linea-media --example probe
# On Linux, run it inside the display and the D-Bus session both should share (see embed-gate.yml).
# Exits with the gate app's code (0 = every video measured; see examples/embed_gate.rs).
#
#   bash scripts/embed-gate/run.sh <outDir>
set -u
OUT="$1"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
EXAMPLES="$ROOT/target/debug/examples"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
export LINEA_GATE_OUT="$OUT/gate.jsonl"
: > "$LINEA_GATE_OUT"

shot() {
  case "$(uname -s)" in
    Linux) ffmpeg -y -loglevel error -f x11grab -video_size 1280x800 -i "$DISPLAY" -frames:v 1 "$1" ;;
    Darwin) screencapture -x "$1" ;;
    MINGW* | MSYS* | CYGWIN*)
      SHOT_PATH="$(cygpath -w "$1")" powershell -NoProfile -Command '
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
        [System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
        $bmp.Save($env:SHOT_PATH)' ;;
  esac
}

# The probe ends when its stdin closes, and a background job's stdin is /dev/null: it reads a pipe
# that stays open until the gate ends (the sleep is killed then).
( sleep 1500 2>/dev/null & echo $! > "$OUT/.probe-stdin.pid"; wait ) | "$EXAMPLES/probe" watch 600 > "$OUT/probe.jsonl" 2> "$OUT/probe.err" &
PROBE=$!

# Screenshots at about the 1st, 6th, 11th and 21st video (15 s each, after a few seconds of start).
(
  for at in 20 90 170 320; do
    sleep $((at - ${last:-0}))
    last=$at
    shot "$OUT/shot-${at}s.png" || echo "shot at ${at}s failed"
  done
) > "$OUT/shots.log" 2>&1 &
SHOTS=$!

"$EXAMPLES/embed_gate" > "$OUT/app.log" 2>&1
STATUS=$?

kill "$(cat "$OUT/.probe-stdin.pid")" 2>/dev/null
wait "$PROBE" 2>/dev/null
kill "$SHOTS" 2>/dev/null
rm -f "$OUT/.probe-stdin.pid"

{
  echo "## Embed gate: $(uname -s), exit $STATUS"
  echo
  echo '```'
  jq -c 'select(.kind == "app" or .kind == "boot" or .kind == "fatal" or .kind == "no-boot" or .kind == "deadline" or .kind == "csp" or .kind == "load-error" or .kind == "done")' "$LINEA_GATE_OUT"
  echo '```'
  echo
  echo "| # | video | played | content s in 15 s (total in sampled ms) | first state 1 ms | unmuted | errors | clock median/worst ms | durations | ids | anti-bot? |"
  echo "|---|---|---|---|---|---|---|---|---|---|---|"
  jq -r 'select(.kind == "video") | "| \(.index) | \(.id) \(.label) | \(.played) | \(.playedSec) (\(.playedSecTotal) in \(.sampledMs)) | \(.firstPlayingMs) | \(.unmutedPlaying) | \(.errors | map(tostring) | join(",")) | \(.clock.medianAbsMs)/\(.clock.worstAbsMs) | \(.durations | map(tostring) | join(",")) | \(.videoIds | join(",")) | \(.antiBotSuspect) |"' "$LINEA_GATE_OUT"
  echo
  echo "System source (probe), distinct source and title:"
  echo
  echo '```'
  jq -r 'select(.nowPlaying != null) | "\(.nowPlaying.source) | \(.nowPlaying.title) | \(.nowPlaying.artist)"' "$OUT/probe.jsonl" | sort | uniq -c
  echo '```'
} > "$OUT/summary.md" 2>&1
cat "$OUT/summary.md"
[ -z "${GITHUB_STEP_SUMMARY:-}" ] || cat "$OUT/summary.md" >> "$GITHUB_STEP_SUMMARY"
if [ "$STATUS" -ne 0 ]; then
  echo "embed_gate exited $STATUS; app.log, last 60 lines:" >&2
  tail -60 "$OUT/app.log" >&2
fi
exit "$STATUS"
