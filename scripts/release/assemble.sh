#!/bin/sh
# Everything a release has, in one folder: takes the three systems' packages of IN (each with its `.sig`), and writes OUT
# with what a person downloads, what the app installs by itself, and the `latest.json` that says it is there.
# Usage: sh scripts/release/assemble.sh IN OUT VERSION NOTES
set -eu
[ $# -eq 4 ] || { echo "usage: sh scripts/release/assemble.sh IN OUT VERSION NOTES" >&2; exit 2; }
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$2"
one() {
  found="$(find "$1" -type f -name "$2")"
  [ -n "$found" ] && [ "$(printf '%s\n' "$found" | wc -l)" -eq 1 ] || { echo "assemble: not one $2: ${found:-none}" >&2; exit 1; }
  cp "$found" "$3/"
}
# (Not the .deb's signature, which the bundler makes too: the app never installs one.)
for name in '*.dmg' '*.app.tar.gz' '*.app.tar.gz.sig' '*.deb' '*.AppImage' '*.AppImage.sig' '*.AppImage.packages.txt' '*-setup.exe' '*-setup.exe.sig'; do
  one "$1" "$name" "$2"
done
bun "$HERE/latest-json.ts" --version "$3" --notes "$4" "$2"/*.app.tar.gz "$2"/*.AppImage "$2"/*-setup.exe > "$2/latest.json"
ls -l "$2"
