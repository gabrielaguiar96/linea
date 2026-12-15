#!/usr/bin/env bash
# The embed gate (plan 5, Task 1) on this machine: the gate app and the system's now-playing probe side
# by side, screenshots of the screen during the run, everything into <outDir>:
#   gate.jsonl  the gate's records (see src-tauri/src/player/frame/gate.js)
#   probe.jsonl what the system source sees, every 100 ms (crates/linea-media/examples/probe.rs)
#   summary.md  the verdict by the rule of plan 5, Task 1, Step 4, and a table per video
#   app.log, probe.err, shots/ (a JPEG of the screen every 10 s, listed in shots.jsonl)
# Both binaries must be built first (or LINEA_GATE_EXAMPLES names a directory holding them, such as the
# gate-bin artifact of a CI run, for a machine outside CI that does not build):
#   cargo build -p linea --example embed_gate --features embed-gate,tauri/custom-protocol
#   cargo build -p linea-media --example probe
# On Linux it makes its own place, as run-linux.sh does: a private Xvfb display, its own D-Bus session
# (the app and the probe share it, and no desktop widget sees them), no route to a sound server and
# every real GStreamer sink ranked out, so the WebKitGTK `autoaudiosink` falls to `fakesink`: nothing
# appears on a screen and nothing sounds (AGENTS.md, rule 4). DISPLAY_NUM (default 97) picks the display.
# On macOS and Windows it opens a window and plays YouTube, so it runs only in CI (CI=true) or when asked
# with LINEA_ALLOW_WINDOWS=1.
# Exits with the gate app's code (0 = every video measured; see examples/embed_gate.rs).
#
#   bash scripts/embed-gate/run.sh <outDir>
set -u
if [ "$(uname -s)" = "Linux" ] && [ "${LINEA_GATE_PLACE:-}" != "own" ]; then
  [ "$#" -eq 1 ] || { echo "usage: bash scripts/embed-gate/run.sh <outDir>" >&2; exit 2; }
  DISPLAY_NUM="${DISPLAY_NUM:-97}"
  Xvfb ":$DISPLAY_NUM" -screen 0 1280x800x24 -nolisten tcp >/dev/null 2>&1 &
  XVFB=$!
  sleep 1
  kill -0 "$XVFB" 2>/dev/null || { echo "run.sh: Xvfb :$DISPLAY_NUM did not start" >&2; exit 2; }
  export DISPLAY=":$DISPLAY_NUM" PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=/nonexistent
  export WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1
  # Every real sink, OpenAL and OSS4 too (they reach ALSA on their own): see run-linux.sh.
  export GST_PLUGIN_FEATURE_RANK=pulsesink:NONE,pipewiresink:NONE,alsasink:NONE,osssink:NONE,oss4sink:NONE,openalsink:NONE,jackaudiosink:NONE
  export GST_DEBUG="${GST_DEBUG:-autodetect:4}"
  LINEA_GATE_PLACE=own dbus-run-session -- bash "$0" "$1"
  STATUS=$?
  kill "$XVFB" 2>/dev/null
  wait "$XVFB" 2>/dev/null
  exit "$STATUS"
fi
# Linux is silent and invisible by the block above; elsewhere a window opens and YouTube plays.
if [ "$(uname -s)" != "Linux" ] && [ "${CI:-}" != "true" ] && [ "${LINEA_ALLOW_WINDOWS:-}" != "1" ]; then
  echo "run.sh: the embed gate opens a window and plays YouTube; it runs in CI (CI=true) or with LINEA_ALLOW_WINDOWS=1" >&2
  exit 2
fi
OUT="$1"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
EXAMPLES="${LINEA_GATE_EXAMPLES:-$ROOT/target/debug/examples}"
VIDEOS="$(jq length "$ROOT/scripts/fixtures/embed-gate-videos.json")"
mkdir -p "$OUT/shots"
OUT="$(cd "$OUT" && pwd)"
export LINEA_GATE_OUT="$OUT/gate.jsonl"
: > "$LINEA_GATE_OUT"
: > "$OUT/shots.jsonl"

shot() {
  case "$(uname -s)" in
    Linux) ffmpeg -y -loglevel error -f x11grab -video_size 1280x800 -i "$DISPLAY" -frames:v 1 -q:v 5 "$1" ;;
    Darwin) screencapture -x -t jpg "$1" ;;
    MINGW* | MSYS* | CYGWIN*)
      SHOT_PATH="$(cygpath -w "$1")" powershell -NoProfile -Command '
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
        [System.Drawing.Graphics]::FromImage($bmp).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
        $bmp.Save($env:SHOT_PATH, [System.Drawing.Imaging.ImageFormat]::Jpeg)' ;;
  esac
}

# The probe ends when its stdin closes, and a background job's stdin is /dev/null: it reads a pipe
# that stays open until the gate ends (the sleep is killed then).
( sleep 3000 2>/dev/null & echo $! > "$OUT/.probe-stdin.pid"; wait ) | "$EXAMPLES/probe" watch 600 > "$OUT/probe.jsonl" 2> "$OUT/probe.err" &
PROBE=$!

# A screenshot every 10 s, so every video's window (15 s or more) has one: a video that never played
# is matched to its screenshots in the summary (the robot check is visible only in pixels).
(
  n=0
  while [ "$n" -lt 300 ]; do
    n=$((n + 1))
    file="shot-$(printf '%03d' "$n").jpg"
    at=$(date +%s)
    if shot "$OUT/shots/$file"; then echo "{\"atMs\": ${at}000, \"file\": \"$file\"}" >> "$OUT/shots.jsonl"; else echo "shot $n failed"; fi
    sleep 10
  done
) > "$OUT/shots.log" 2>&1 &
SHOTS=$!

"$EXAMPLES/embed_gate" > "$OUT/app.log" 2>&1
STATUS=$?

kill "$(cat "$OUT/.probe-stdin.pid")" 2>/dev/null
wait "$PROBE" 2>/dev/null
kill "$SHOTS" 2>/dev/null
find "$OUT" -maxdepth 1 -name .probe-stdin.pid -delete

# Step 4: the frame passes only if every video played, with sound and no gesture, with no 153 and no
# sign of the robot check; anything else stops the plan and goes to the owner.
# Never empty: a list or a records file that cannot be read is a PARA with its reason.
case "$VIDEOS" in
  '' | *[!0-9]* | 0) VERDICT="**Veredito (Step 4): PARA**: lista de vídeos ilegível ou vazia (jq length de scripts/fixtures/embed-gate-videos.json deu '$VIDEOS'; saída $STATUS)." ;;
  *)
    VERDICT="$(jq -r -s --argjson total "$VIDEOS" --arg status "$STATUS" '
      (map(select(.kind == "done")) | first) as $done
      # Played by the same rule without requiring getVideoData().video_id: a limit of the script, not a
      # video that did not play.
      | (map(select(.kind == "video" and (.played | not) and (.playedSecAnyId // 0) >= 10)) | length) as $anyId
      | (if $anyId == 1 then " (atenção: 1 vídeo tocou sem o id bater; ver \"Onde o id do player diverge\")"
         elif $anyId > 1 then " (atenção: \($anyId) vídeos tocaram sem o id bater; ver \"Onde o id do player diverge\")"
         else "" end) as $note
      | if $done == null then "**Veredito (Step 4): PARA**: o portão não terminou (saída \($status)).\($note)"
        else
          (if $done.videos == $total and $done.played == $total and $done.unmutedPlaying == $total
              and $done.error153 == 0 and $done.antiBotSuspect == 0 then "PASSA" else "PARA" end) as $v
          | "**Veredito (Step 4): \($v)**: tocou \($done.played)/\($total), som sem gesto \($done.unmutedPlaying)/\($total), 153 = \($done.error153), anti-bot = \($done.antiBotSuspect) (bloqueados sem tocar: \($done.blockedNoPlay), medidos: \($done.videos)/\($total), saída \($status)).\(if $v == "PARA" then $note else "" end)"
        end' "$LINEA_GATE_OUT" 2>/dev/null)" ||
      VERDICT="**Veredito (Step 4): PARA**: resumo ilegível (gate.jsonl tem uma linha que não é JSON; saída $STATUS)."
    ;;
esac
[ -n "$VERDICT" ] || VERDICT="**Veredito (Step 4): PARA**: resumo ilegível (o veredito saiu vazio; saída $STATUS)."

{
  echo "## Portão do quadro: $(uname -s)"
  echo
  echo "$VERDICT"
  echo
  echo '```'
  jq -c 'select(.kind == "app" or .kind == "boot" or .kind == "fatal" or .kind == "no-boot" or .kind == "deadline" or .kind == "csp" or .kind == "load-error" or .kind == "done")' "$LINEA_GATE_OUT"
  echo '```'
  echo
  echo "| # | vídeo | tocou | conteúdo em 15 s (total em ms lidos) | 1º estado 1 (ms) | som sem gesto | erros | relógio mediana/pior (ms) | durações | ids | transição | anti-bot? |"
  echo "|---|---|---|---|---|---|---|---|---|---|---|---|"
  jq -r 'select(.kind == "video") | "| \(.index) | \(.id) \(.label) | \(.played) | \(.playedSec) (\(.playedSecTotal) em \(.sampledMs)) | \(.firstPlayingMs) | \(.unmutedPlaying) | \(.errors | map(tostring) | join(",")) | \(.clock.medianAbsMs)/\(.clock.worstAbsMs) | \(.durations | map(tostring) | join(",")) | \(.videoIds | join(",")) | \(.transitionSamples) | \(.antiBotSuspect) |"' "$LINEA_GATE_OUT"
  echo
  echo "Bloqueados sem tocar (nunca chegaram ao estado 1), com o erro e as capturas da janela do vídeo:"
  echo
  echo "| # | vídeo | erros | estado final | anti-bot? | videoData | capturas |"
  echo "|---|---|---|---|---|---|---|"
  jq -r --slurpfile shots "$OUT/shots.jsonl" 'select(.kind == "video" and .blockedNoPlay)
    | . as $v
    | ($shots | map(select(.atMs >= $v.startedAtMs - 1000 and .atMs <= $v.startedAtMs + ($v.sampledMs // 15000) + 1000) | .file) | join(" ")) as $files
    | "| \(.index) | \(.id) \(.label) | \(.errors | map(tostring) | join(",")) | \(.finalState) | \(.antiBotSuspect) | \(.videoData | tojson) | \($files) |"' "$LINEA_GATE_OUT"
  echo
  echo "Onde o id do player diverge (conteúdo em 15 s contado sem exigir getVideoData().video_id):"
  echo
  jq -r 'select(.kind == "video" and ((.playedSecAnyId - .playedSec) | if . < 0 then -. else . end) > 0.5) | "- \(.index) \(.id): com o id \(.playedSec) s, sem o id \(.playedSecAnyId) s; ids vistos: \(.videoIds | join(","))"' "$LINEA_GATE_OUT"
  echo
  echo "Fonte do sistema (probe), source e título distintos:"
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
