#!/bin/sh
# Generates the Opus-in-WebM tone fixtures (440 Hz), shaped like YouTube format 251 (48 kHz Opus in WebM): of 2 s for
# the linea-sync audio tests, and of 60 s for the song of the page's fake that is heard (tests/media). ffmpeg with libopus is needed only here; the app
# never ships or calls it.
#   tone-440.webm       48 kHz stereo
#   tone-440-mono.webm  48 kHz mono
#   tone-60.webm        48 kHz stereo, 60 s
set -eu
root="$(dirname "$0")/../.."
tone() { # tone <channels> <seconds> <bitrate> <out>
  mkdir -p "$(dirname "$root/$4")"
  ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=440:duration=$2:sample_rate=48000" \
    -ac "$1" -c:a libopus -b:a "$3" -f webm "$root/$4"
}
tone 2 2 96k crates/linea-sync/tests/fixtures/tone-440.webm
tone 1 2 96k crates/linea-sync/tests/fixtures/tone-440-mono.webm
tone 2 60 16k tests/media/fixtures/tone-60.webm
