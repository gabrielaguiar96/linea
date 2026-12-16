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
# The env that keeps the gate silent and invisible on Linux (AGENTS.md, rule 4). The outer run sets it
# and the inner run (LINEA_GATE_PLACE=own) checks it is still there before anything starts.
SILENT_RANK=pulsesink:NONE,pipewiresink:NONE,alsasink:NONE,osssink:NONE,oss4sink:NONE,openalsink:NONE,jackaudiosink:NONE
# The inner run's place, checked rather than trusted: LINEA_GATE_PLACE=own alone never skips a guard.
# Its own Xvfb (by pid, a live Xvfb on the display it was started for), its own D-Bus session (not the
# outer one) and no route to any sound.
own_place() {
  [ -n "${LINEA_GATE_XVFB:-}" ] && kill -0 "$LINEA_GATE_XVFB" 2>/dev/null || { echo "no Xvfb of run.sh's own (LINEA_GATE_XVFB)"; return 1; }
  [ "$(cat "/proc/$LINEA_GATE_XVFB/comm" 2>/dev/null)" = Xvfb ] || { echo "process $LINEA_GATE_XVFB is not an Xvfb"; return 1; }
  tr '\0' ' ' < "/proc/$LINEA_GATE_XVFB/cmdline" | grep -q -e " ${DISPLAY:-none} " || { echo "DISPLAY ${DISPLAY:-unset} is not that Xvfb's"; return 1; }
  [ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ] && [ "$DBUS_SESSION_BUS_ADDRESS" != "${LINEA_GATE_OUTER_BUS:-}" ] || { echo "not on a D-Bus session of its own"; return 1; }
  [ "${PULSE_SERVER:-}" = unix:/nonexistent ] && [ "${PIPEWIRE_REMOTE:-}" = /nonexistent ] || { echo "a sound server is reachable"; return 1; }
  [ "${GST_PLUGIN_FEATURE_RANK:-}" = "$SILENT_RANK" ] || { echo "a real audio sink is not ranked out"; return 1; }
}
if [ "$(uname -s)" = "Linux" ] && [ "${LINEA_GATE_PLACE:-}" = "own" ]; then
  WHY="$(own_place)" || { echo "run.sh: LINEA_GATE_PLACE=own outside run.sh's own place ($WHY); run it without LINEA_GATE_PLACE" >&2; exit 2; }
elif [ "$(uname -s)" = "Linux" ]; then
  [ "$#" -eq 1 ] || { echo "usage: bash scripts/embed-gate/run.sh <outDir>" >&2; exit 2; }
  DISPLAY_NUM="${DISPLAY_NUM:-97}"
  XVFB=
  GATE=
  # Its own Xvfb goes, by pid, however this run ends: the gate's end, an error, a signal. A signal also
  # ends the inner run, its whole process group (the gate app, the probe, the screenshots).
  stop_place() {
    [ -z "$XVFB" ] && return
    kill "$XVFB" 2>/dev/null
    wait "$XVFB" 2>/dev/null
  }
  trap stop_place EXIT
  on_signal() {
    [ -z "$GATE" ] || kill -TERM -- "-$GATE" 2>/dev/null
    exit "$1"
  }
  trap 'on_signal 129' HUP
  trap 'on_signal 130' INT
  trap 'on_signal 143' TERM
  # Ready before anything draws on it (scripts/headless/xvfb.sh: the server's own word, not a sleep),
  # with its log in <outDir>/xvfb.log. The display stays the first argument: own_place finds it there.
  mkdir -p "$1"
  . "$(cd "$(dirname "$0")/../.." && pwd)/scripts/headless/xvfb.sh"
  xvfb_start "$1" "$DISPLAY_NUM" || { echo "run.sh: Xvfb :$DISPLAY_NUM did not start" >&2; exit 2; }
  export LINEA_GATE_XVFB="$XVFB" LINEA_GATE_OUTER_BUS="${DBUS_SESSION_BUS_ADDRESS:-}"
  export DISPLAY="$XVFB_DISPLAY" PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=/nonexistent
  export WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1
  # No accessibility bridge, and (below) a session that starts nothing on demand: no portal and no
  # accessibility bus, as run-linux.sh (scripts/headless/session-bus.conf).
  export NO_AT_BRIDGE=1
  # Every real sink, OpenAL and OSS4 too (they reach ALSA on their own): see run-linux.sh.
  export GST_PLUGIN_FEATURE_RANK="$SILENT_RANK"
  export GST_DEBUG="${GST_DEBUG:-autodetect:4}"
  # In the background and waited for: a signal reaches the traps above at once, not after the gate. In
  # a process group of its own (setsid), whose id is its pid, so a signal ends all of it.
  LINEA_GATE_PLACE=own setsid dbus-run-session --config-file="$(cd "$(dirname "$0")/../.." && pwd)/scripts/headless/session-bus.conf" -- bash "$0" "$1" &
  GATE=$!
  wait "$GATE"
  exit $?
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
  echo "O getVideoData() no instante do onError (o errorCode já está lá? o video_id é o do vídeo carregado?), e 250 ms depois:"
  echo
  echo '```'
  jq -r 'select(.kind == "error") | "no onError: \(.code) errorCode=\(.atError.errorCode) video_id=\(if .atError.videoId == .id then "o carregado" else (.atError.videoId // "vazio") end)"' "$LINEA_GATE_OUT" | sort | uniq -c
  jq -r 'select(.kind == "error-later" and .afterMs == 250) | "250 ms depois: \(.code) errorCode=\(.read.errorCode) video_id=\(if .read.videoId == .id then "o carregado" else (.read.videoId // "vazio") end)"' "$LINEA_GATE_OUT" | sort | uniq -c
  echo '```'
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
