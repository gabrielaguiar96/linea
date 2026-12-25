#!/usr/bin/env bash
# How long a chunk of the audio sync waits beside the translator, both servers resident on the same GPU or CPU: 20 requests to
# the speech server alone, then 20 while Qwen translates without a pause. Two programs, so without the app's lock
# (linea_runtime::Accelerator), which has a chunk wait for one batch at most.
#
#   LINEA_CACHE_DIR=<dir> [LINEA_CRISPASR_BIN=<bin>] scripts/translate/contention.sh <folder of translate_gate and transcribe> <16 kHz mono wav> <lyrics>
set -euo pipefail
BIN="$1" WAV="$2" LYRICS="$3"
WORK="$(mktemp -d)"
said() { sed -n 's/^transcribed in \([0-9.]*\) s.*/\1/p' "$1" | sort -n | awk '{ t[NR] = $1 } END { printf "%d requests: median %.2f s, worst %.2f s\n", NR, t[int((NR + 1) / 2)], t[NR] }'; }

"$BIN/transcribe" "$WAV" en --repeat 20 > /dev/null 2> "$WORK/alone.txt"
echo "the speech server alone, $(said "$WORK/alone.txt")"

"$BIN/translate_gate" --for 600 --quiet "$LYRICS" > "$WORK/translated.txt" 2> "$WORK/batches.txt" &
translator=$!
trap 'kill $translator 2> /dev/null || true' EXIT
until grep -q ' batch of ' "$WORK/batches.txt"; do
  kill -0 $translator || { cat "$WORK/batches.txt"; exit 1; }
  sleep 1
done
"$BIN/transcribe" "$WAV" en --repeat 20 > /dev/null 2> "$WORK/beside.txt" &
speech=$!
# Both resident, and at work.
until grep -q '^transcribed in' "$WORK/beside.txt"; do kill -0 $speech || { cat "$WORK/beside.txt"; exit 1; }; sleep 1; done
for p in $(pgrep 'llama-server|crispasr'); do
  echo "$(basename "$(ps -o comm= -p "$p")"): resident $(($(ps -o rss= -p "$p") / 1024)) MiB"
  if [ "$(uname)" = Darwin ]; then /usr/bin/footprint "$p" | grep -i 'phys_footprint' || true; fi
done
wait $speech
echo "beside the translator, $(said "$WORK/beside.txt")"
sed -n 's/^  batch of \([0-9]*\) in \([0-9]*\) ms/\1 \2/p' "$WORK/batches.txt" | sort -k2 -n | awk '{ n = $1; t[NR] = $2 } END { printf "%d batches of %d lines meanwhile: median %.1f s, worst %.1f s\n", NR, n, t[int((NR + 1) / 2)] / 1000, t[NR] / 1000 }'
