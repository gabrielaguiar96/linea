#!/bin/sh
# Build mediaremote-adapter (BSD-3, see THIRD_PARTY.md) at the pinned commit with Linea's patch, and print the directory
# to use as LINEA_MEDIAREMOTE_DIR: it holds MediaRemoteAdapter.framework and mediaremote-adapter.pl.
# Usage: sh scripts/macos/build-mediaremote-adapter.sh [outDir]
set -eu
COMMIT=9e9dcbe4f05e322a35e818c256b3e960c3a74f28
OUT="${1:-$PWD/target/mediaremote-adapter}"
SRC="$OUT/src"
mkdir -p "$OUT"
if [ ! -d "$SRC/.git" ]; then
  git clone -q https://github.com/ungive/mediaremote-adapter "$SRC"
fi
git -C "$SRC" fetch -q origin "$COMMIT"
git -C "$SRC" checkout -q -f "$COMMIT"
# Linea's one change: also emit the player's playback date (see THIRD_PARTY.md).
git -C "$SRC" apply "$(cd "$(dirname "$0")" && pwd)/mediaremote-adapter-playback-date.patch"
cmake -S "$SRC" -B "$SRC/build" -DCMAKE_BUILD_TYPE=Release -DCMAKE_OSX_DEPLOYMENT_TARGET=15.0 >/dev/null
cmake --build "$SRC/build" >/dev/null
ditto "$SRC/build/MediaRemoteAdapter.framework" "$OUT/MediaRemoteAdapter.framework"
cp "$SRC/bin/mediaremote-adapter.pl" "$OUT/mediaremote-adapter.pl"
echo "$OUT"
