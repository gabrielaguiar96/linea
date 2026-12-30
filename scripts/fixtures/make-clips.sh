#!/bin/sh
# What tests/e2e/packaged.e2e.test.ts plays besides the songs of the fake page, 3 s of a test pattern in each format
# YouTube Music gives a clip in, fragmented as a media source takes them: VP9 in WebM; AV1 in MP4; and H.264 in MP4 as
# YouTube encodes it, High profile with B-frames. And 3 s of a tone of 880 Hz in AAC-LC in MP4, as its format 140.
# Usage: sh scripts/fixtures/make-clips.sh [FILE...]  (all, or those named; needs ffmpeg with libvpx, SVT-AV1 and libx264)
set -eu
OUT="$(cd "$(dirname "$0")/../.." && pwd)/tests/media/fixtures"
FRAGMENTED=empty_moov+default_base_moof+frag_keyframe
pattern() { ffmpeg -y -loglevel error -f lavfi -i "testsrc=size=160x90:rate=10:duration=3" -g 10 -pix_fmt yuv420p "$@"; }
[ $# -gt 0 ] || set -- clip-vp9.webm clip-av1.mp4 clip-h264.mp4 tone-aac.mp4
for file in "$@"; do
  case "$file" in
    clip-vp9.webm) pattern -c:v libvpx-vp9 -b:v 30k -f webm -dash 1 "$OUT/$file" ;;
    clip-av1.mp4) pattern -c:v libsvtav1 -preset 8 -crf 50 -movflags $FRAGMENTED "$OUT/$file" ;;
    clip-h264.mp4) pattern -c:v libx264 -profile:v high -level 3.0 -preset slow -crf 30 -bf 3 -movflags $FRAGMENTED "$OUT/$file" ;;
    tone-aac.mp4)
      ffmpeg -y -loglevel error -f lavfi -i "sine=frequency=880:duration=3:sample_rate=44100" -ac 2 -c:a aac -b:a 64k \
        -movflags empty_moov+default_base_moof -frag_duration 1000000 "$OUT/$file" ;;
    *) echo "make-clips: no $file" >&2; exit 2 ;;
  esac
done
