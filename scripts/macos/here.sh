#!/bin/bash
# What the Mac jobs of the workflows prove, on the Mac of whoever develops: out of sight, silent, one thing at a time and
# behind the rest of the Mac's work. For when GitHub has no Mac to give (its queue drops a job after half an hour).
#
#   LINEA_CRISPASR_BIN=<crispasr> LINEA_SPEECH_MODEL=<the .gguf> scripts/macos/here.sh [part...]
#
# The parts, all of them unless some are named: `lint`, `unit`, `speech` (the two paths above; without them it says it did not
# run, and the whole does not pass), `player`, `ytmusic-1`, `ytmusic-2`, `home`. Each one's log is in target/mac-here/.
# Not here, for they take the screen or want a Mac that never had Linea: the opening, the window's captures, the extension and
# its gate, the packages and the update.
set -uo pipefail
cd "$(dirname "$0")/../.." || exit 2
LOGS=target/mac-here
mkdir -p "$LOGS"
PARTS=("$@")
[ ${#PARTS[@]} -gt 0 ] || PARTS=(lint unit speech player ytmusic-1 ytmusic-2 home)

behind() { nice -n 10 "$@"; }
build() { bun run build && behind cargo build -j 4 -p linea --features control,tauri/custom-protocol; }

# The app under test is never seen nor in front (run-app.ts kills it if it is), and talks to the suite's own fakes alone.
suite() {
  local file=$1
  shift
  env LINEA_BACKGROUND=1 LINEA_E2E=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 LINEA_LRCLIB_URL=http://127.0.0.1:17913 \
    LINEA_NETEASE_URL=http://127.0.0.1:17913 LINEA_INNERTUBE_URL=http://127.0.0.1:17914 "$@" \
    bun scripts/run-app.ts bun test "./tests/e2e/$file.e2e.test.ts"
}

speech() {
  if [ ! -x "${LINEA_CRISPASR_BIN:-}" ] || [ ! -f "${LINEA_SPEECH_MODEL:-}" ]; then
    echo "not run: LINEA_CRISPASR_BIN and LINEA_SPEECH_MODEL are needed"
    return 1
  fi
  local work=$PWD/$LOGS/speech words
  # A clone: it takes no room, and the person's own model is only read.
  mkdir -p "$work/models" && cp -c "$LINEA_SPEECH_MODEL" "$work/models/" || return 1
  # `say` writes to a file: nothing is heard.
  say -o "$work/speech.aiff" "The quick brown fox jumps over the lazy dog while the band keeps playing." || return 1
  afconvert -f WAVE -d LEI16@16000 -c 1 "$work/speech.aiff" "$work/speech.wav" || return 1
  words=$(LINEA_CACHE_DIR=$work behind cargo run -j 4 -q -p linea-sync --example transcribe -- "$work/speech.wav" en 2>"$work/server.txt") || { cat "$work/server.txt"; return 1; }
  echo "$words"
  # The server's own line names the device it loaded the model on ("backend CPU" without a GPU).
  [ "$(sed -n 's/^words: //p' <<<"$words")" -ge 5 ] && grep -E '^cohere_v2: encoder .* backend ' "$work/server.txt" | grep -v -E 'backend CPU$'
}

part() {
  case $1 in
    lint) behind cargo clippy -j 4 -p linea --all-targets --features control -- -D warnings && behind cargo clippy -j 4 -p linea-media -p linea-proc -p linea-sync -p linea-translate --all-targets -- -D warnings ;;
    unit) behind cargo test -j 4 -p linea-core -p linea-media -p linea-proc -p linea-sync -p linea-translate && behind cargo test -j 4 -p linea --features control && bun test scripts/macos ;;
    speech) speech ;;
    player) build && suite player LINEA_E2E_PLAYER=1 ;;
    ytmusic-1) build && suite ytmusic LINEA_E2E_YTMUSIC=1 LINEA_E2E_PART=1/2 ;;
    ytmusic-2) build && suite ytmusic LINEA_E2E_YTMUSIC=1 LINEA_E2E_PART=2/2 ;;
    home) build && suite home LINEA_E2E_HOME=1 ;;
    *)
      echo "no part is called $1"
      return 2
      ;;
  esac
}

failed=0
for name in "${PARTS[@]}"; do
  from=$SECONDS
  if part "$name" >"$LOGS/$name.log" 2>&1; then
    said=passed
  else
    said="FAILED ($LOGS/$name.log)"
    failed=1
  fi
  printf '%-10s %4d s  %s\n' "$name" $((SECONDS - from)) "$said"
done
exit $failed
