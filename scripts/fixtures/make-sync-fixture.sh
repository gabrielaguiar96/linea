#!/bin/sh
# Generates the audio and the lyrics of the sync e2e (tests/e2e/sync.e2e.test.ts): espeak-ng reads 8
# synthetic English sentences, each starting at a known time, and the LRC puts every line 3000 ms
# later than it is heard. espeak-ng and ffmpeg are needed only here; the outputs are committed.
#   sync-fixture.m4a  AAC-LC, 22.05 kHz mono, sentence i heard from (3 + 5 i) s, 44 s long
#   sync-fixture.lrc  the same sentences at (6 + 5 i) s
set -eu
dir="$(dirname "$0")/../../tests/media/fixtures"
mkdir -p "$dir"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

FIRST_MS=3000
STEP_MS=5000
LRC_SHIFT_MS=3000
# A sentence must end before the next one starts, with a gap of at least 1.5 s.
MAX_CLIP_MS=3500
LENGTH_S=44

set -- \
  "Morning trains leave the station before seven" \
  "My sister painted the garden fence green" \
  "Hungry children waited by the bakery door" \
  "The teacher wrote a question on the board" \
  "Please close the window before the storm" \
  "An old photograph fell out of the book" \
  "Our neighbor walks his dog every evening" \
  "Bright stars filled the sky above the lake"

inputs=""
filters=""
mix=""
lrc=""
i=0
for sentence in "$@"; do
  # -w writes a file: espeak-ng never plays anything.
  espeak-ng -v en-us -s 140 -w "$work/raw-$i.wav" "$sentence"
  # Leading silence trimmed, so the sentence is heard exactly where it is placed.
  ffmpeg -y -loglevel error -i "$work/raw-$i.wav" -af "silenceremove=start_periods=1:start_threshold=-50dB" -ac 1 -ar 22050 "$work/clip-$i.wav"
  clip_ms="$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$work/clip-$i.wav" | awk '{ printf "%d", $1 * 1000 }')"
  if [ "$clip_ms" -gt "$MAX_CLIP_MS" ]; then
    echo "sentence $i lasts $clip_ms ms (max $MAX_CLIP_MS): $sentence" >&2
    exit 1
  fi
  at_ms=$((FIRST_MS + STEP_MS * i))
  lrc_ms=$((at_ms + LRC_SHIFT_MS))
  inputs="$inputs -i $work/clip-$i.wav"
  filters="$filters[$i]adelay=$at_ms[a$i];"
  mix="$mix[a$i]"
  lrc="$lrc$(printf '[%02d:%02d.%02d]%s' $((lrc_ms / 60000)) $((lrc_ms / 1000 % 60)) $((lrc_ms % 1000 / 10)) "$sentence")
"
  i=$((i + 1))
done

# shellcheck disable=SC2086 # $inputs is a list of arguments.
ffmpeg -y -loglevel error $inputs \
  -filter_complex "${filters}${mix}amix=inputs=$i:normalize=0,apad=whole_dur=$LENGTH_S" \
  -t "$LENGTH_S" -ac 1 -ar 22050 -c:a aac -b:a 64k "$dir/sync-fixture.m4a"
printf '%s' "$lrc" > "$dir/sync-fixture.lrc"
