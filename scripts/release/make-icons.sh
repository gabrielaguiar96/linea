#!/bin/sh
# Every icon of src-tauri/icons and of the extension, from the three drawings of the mark there: app-icon.svg (the Mac's),
# tile.svg (with no margins: the other systems', and the browsers' small ones) and menu-bar.svg (the shape macOS paints in the
# menu bar). Run it after changing one, and commit what it writes.
# Usage: sh scripts/release/make-icons.sh
set -eu
cd "$(dirname "$0")/../.."
OUT="$(mktemp -d)"
trap 'find "$OUT" -delete' EXIT
bun x tauri icon src-tauri/icons/app-icon.svg -o "$OUT/mac"
bun x tauri icon src-tauri/icons/app-icon.svg -o "$OUT/store" --png 128
bun x tauri icon src-tauri/icons/tile.svg -o "$OUT/tile"
bun x tauri icon src-tauri/icons/tile.svg -o "$OUT/small" --png 16,32,48
bun x tauri icon src-tauri/icons/menu-bar.svg -o "$OUT/bar" --png 36
# (The phones' stay out: there is no app for them.)
for icon in src-tauri/icons/*.png src-tauri/icons/icon.ico; do
  name="$(basename "$icon")"
  if [ "$name" != menu-bar.png ]; then cp "$OUT/tile/$name" "$icon"; fi
done
cp "$OUT/mac/icon.icns" "$OUT/mac/icon.png" src-tauri/icons/
cp "$OUT/bar/36x36.png" src-tauri/icons/menu-bar.png
for size in 16 32 48; do cp "$OUT/small/${size}x$size.png" "extension/icons/icon-$size.png"; done
# The store asks for margins around its own.
cp "$OUT/store/128x128.png" extension/icons/icon-128.png
