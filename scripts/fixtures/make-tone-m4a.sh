#!/bin/sh
# Generates the 2 s, 440 Hz AAC-LC tone (M4A, 44.1 kHz stereo) used by the linea-sync audio tests.
# ffmpeg is needed only here; the app never ships or calls it.
set -eu
out="$(dirname "$0")/../../crates/linea-sync/tests/fixtures/tone-440.m4a"
ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=440:duration=2:sample_rate=44100" \
  -ac 2 -ar 44100 -c:a aac -b:a 96k "$out"
