#!/bin/sh
# Every icon of src-tauri/icons, from its two drawings there: app-icon.svg (the app's) and menu-bar.svg (the shape macOS
# paints in the menu bar). Run it after changing one, and commit what it writes.
# Usage: sh scripts/release/make-icons.sh
set -eu
cd "$(dirname "$0")/../.."
OUT="$(mktemp -d)"
trap 'find "$OUT" -delete' EXIT
bun x tauri icon src-tauri/icons/app-icon.svg -o "$OUT/app"
bun x tauri icon src-tauri/icons/menu-bar.svg -o "$OUT/bar" --png 36
# (The phones' stay out: there is no app for them.)
for icon in src-tauri/icons/*.png src-tauri/icons/icon.icns src-tauri/icons/icon.ico; do
  name="$(basename "$icon")"
  if [ "$name" != menu-bar.png ]; then cp "$OUT/app/$name" "$icon"; fi
done
cp "$OUT/bar/36x36.png" src-tauri/icons/menu-bar.png
