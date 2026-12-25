#!/bin/sh
# The two clips tests/e2e/packaged.e2e.test.ts plays, 3 s of a test pattern in the formats YouTube Music gives a clip in:
# VP9 in WebM and AV1 in MP4, fragmented as a media source takes them.
# Usage: sh scripts/fixtures/make-clips.sh (needs ffmpeg with libvpx and SVT-AV1)
set -eu
OUT="$(cd "$(dirname "$0")/../.." && pwd)/tests/media/fixtures"
pattern() { ffmpeg -y -loglevel error -f lavfi -i "testsrc=size=160x90:rate=10:duration=3" -g 10 -pix_fmt yuv420p "$@"; }
pattern -c:v libvpx-vp9 -b:v 30k -f webm -dash 1 "$OUT/clip-vp9.webm"
pattern -c:v libsvtav1 -preset 8 -crf 50 -movflags empty_moov+default_base_moof+frag_keyframe "$OUT/clip-av1.mp4"
