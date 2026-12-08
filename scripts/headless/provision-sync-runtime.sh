#!/usr/bin/env sh
# Puts the speech runtime of the sync e2e in DIR before the app starts, as the app would on first
# use: the model and the CrispASR builds are downloaded and verified when missing, and the
# capability rule writes models/backend.json. It does this by transcribing the fixture's first
# sentence with the `transcribe` example, and prints how long that took, a number apart from the
# e2e's own time limit (which covers only found -> corrected).
#
#   cargo build -p linea-sync --example transcribe
#   sh scripts/headless/provision-sync-runtime.sh DIR
#
# Linux only (scripts/headless/run-linux.sh calls it when LINEA_E2E_RUNTIME_DIR is set). Needs ffmpeg.
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DIR="${1:?usage: provision-sync-runtime.sh DIR}"
BIN="$ROOT/target/debug/examples/transcribe"
[ -x "$BIN" ] || { echo "missing $BIN (cargo build -p linea-sync --example transcribe)" >&2; exit 2; }
mkdir -p "$DIR"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
ffmpeg -y -loglevel error -t 6 -i "$ROOT/tests/media/fixtures/sync-fixture.m4a" -ac 1 -ar 16000 "$WORK/first.wav"
started="$(date +%s%3N)"
if ! LINEA_CACHE_DIR="$DIR" "$BIN" "$WORK/first.wav" en > "$WORK/words.txt" 2> "$WORK/log.txt"; then
  echo "the speech runtime could not be provisioned; log:" >&2
  tail -30 "$WORK/log.txt" >&2
  exit 3
fi
ended="$(date +%s%3N)"
echo "sync runtime ready in $((ended - started)) ms ($(sed -n 's/^words: //p' "$WORK/words.txt") words heard, $(cat "$DIR/models/backend.json"))"
