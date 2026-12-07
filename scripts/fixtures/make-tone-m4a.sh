#!/bin/sh
# Generates the AAC-LC tone fixtures (2 s, 440 Hz, M4A) used by the linea-sync audio tests.
# ffmpeg is needed only here; the app never ships or calls it.
#   tone-440.m4a         44.1 kHz stereo, with the default edit list
#   tone-440-noelst.m4a  same, without an edit list (like real YouTube format 140)
#   tone-440-48k.m4a     48 kHz stereo
#   tone-440-mono.m4a    44.1 kHz mono
set -eu
dir="$(dirname "$0")/../../crates/linea-sync/tests/fixtures"
mkdir -p "$dir"
tone() { # tone <rate> <channels> <out> [extra ffmpeg args]
  rate="$1"; channels="$2"; out="$3"; shift 3
  ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=440:duration=2:sample_rate=$rate" \
    -ac "$channels" -ar "$rate" -c:a aac -b:a 96k "$@" "$dir/$out"
}
tone 44100 2 tone-440.m4a
tone 44100 2 tone-440-noelst.m4a -use_editlist 0
tone 48000 2 tone-440-48k.m4a
tone 44100 1 tone-440-mono.m4a
