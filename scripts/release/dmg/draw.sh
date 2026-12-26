#!/bin/sh
# background.png and background@2x.png, from background.html, with Google Chrome (CHROME: another one).
# Usage: sh scripts/release/dmg/draw.sh
set -eu
cd "$(dirname "$0")"
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
for scale in 1 2; do
  out=background.png
  [ "$scale" = 1 ] || out="background@${scale}x.png"
  "$CHROME" --headless --hide-scrollbars --allow-file-access-from-files --window-size=660,420 --force-device-scale-factor="$scale" \
    --virtual-time-budget=2000 --screenshot="$PWD/$out" "file://$PWD/background.html"
done
