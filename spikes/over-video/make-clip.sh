#!/bin/sh
# The clip: 1080p, 30 frames a second, no sound at all. Each frame says its number (12 squares in the middle, the least
# bit on the left, white is 1) and which way is up (red at the top, blue at the bottom).
set -eu
OUT="$1"
BITS=
k=0
while [ $k -lt 12 ]; do
  BITS="$BITS,drawbox=x=$((600 + k * 60)):y=500:w=60:h=80:color=black:t=fill,drawbox=x=$((600 + k * 60)):y=500:w=60:h=80:color=white:t=fill:enable='mod(floor(n/$((1 << k))),2)'"
  k=$((k + 1))
done
ffmpeg -nostdin -y -loglevel error -f lavfi -i "testsrc2=s=1920x1080:r=30:d=${CLIP_S:-100}" \
  -vf "eq=saturation=0.6:brightness=-0.15,drawbox=x=0:y=0:w=1920:h=60:color=0xe02020:t=fill,drawbox=x=0:y=1020:w=1920:h=60:color=0x2040e0:t=fill$BITS" \
  -c:v libx264 -preset veryfast -b:v 6M -maxrate 8M -bufsize 12M -g 60 -pix_fmt yuv420p -an -movflags +faststart "$OUT"
