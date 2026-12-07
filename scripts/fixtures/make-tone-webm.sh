#!/bin/sh
# Generates the Opus-in-WebM tone fixtures (2 s, 440 Hz) used by the linea-sync audio tests, shaped
# like YouTube format 251 (48 kHz Opus in WebM). ffmpeg with libopus is needed only here; the app
# never ships or calls it.
#   tone-440.webm       48 kHz stereo
#   tone-440-mono.webm  48 kHz mono
set -eu
dir="$(dirname "$0")/../../crates/linea-sync/tests/fixtures"
mkdir -p "$dir"
tone() { # tone <channels> <out>
  ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=440:duration=2:sample_rate=48000" \
    -ac "$1" -c:a libopus -b:a 96k -f webm "$dir/$2"
}
tone 2 tone-440.webm
tone 1 tone-440-mono.webm
