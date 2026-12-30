#!/bin/sh
# What the Linux packages must be, looked at without running the app: the .deb asks for the player's codecs, the
# AppImage carries them, both hold a release (nothing of the control build) that the least system can load.
# Usage: sh scripts/release/verify-linux.sh DEB APPIMAGE
set -eu
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
[ $# -eq 2 ] || { echo "usage: sh scripts/release/verify-linux.sh DEB APPIMAGE" >&2; exit 2; }
fail() { echo "verify-linux: $*" >&2; exit 1; }
[ -s "$1" ] || fail "no .deb at $1"
[ -s "$2" ] || fail "no AppImage at $2"
DEB="$(readlink -f "$1")"
APPIMAGE="$(readlink -f "$2")"
OUT="$(mktemp -d)"
trap 'find "$OUT" -delete' EXIT

look() {
  sh "$HERE/guard.sh" "$1/usr/bin/linea"
  # The C library of the least system (Ubuntu 24.04, Debian 13 has a newer one).
  newest="$(objdump -T "$1/usr/bin/linea" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -n 1)"
  [ "$(printf '%s\nGLIBC_2.39\n' "$newest" | sort -V | tail -n 1)" = GLIBC_2.39 ] || fail "linea needs $newest, past 2.39"
  for notice in LICENSE THIRD_PARTY.md; do
    cmp -s "$ROOT/$notice" "$1/usr/lib/Linea/$notice" || fail "no $notice of this tree in $2"
  done
}

mkdir "$OUT/deb"
dpkg-deb -x "$DEB" "$OUT/deb"
look "$OUT/deb" "the .deb"
depends="$(dpkg-deb -f "$DEB" Depends | tr ',' '\n' | sed 's/^ *//')"
sed -n '/"depends"/,/]/p' "$ROOT/src-tauri/tauri.linux.conf.json" | sed -n 's/^ *"\([^"]*\)",\{0,1\}$/\1/p' > "$OUT/wanted"
[ -s "$OUT/wanted" ] || fail "no dependency read from tauri.linux.conf.json"
while IFS= read -r wanted; do
  printf '%s\n' "$depends" | grep -qxF -e "$wanted" || fail "the .deb does not depend on $wanted"
done < "$OUT/wanted"
recommends="$(dpkg-deb -f "$DEB" Recommends)"
[ "$recommends" = "fonts-noto-cjk" ] || fail "the .deb recommends '$recommends', and not the font of the Asian scripts"
echo "the .deb recommends: $recommends"

(cd "$OUT" && "$APPIMAGE" --appimage-extract >/dev/null) || fail "the AppImage does not unpack"
look "$OUT/squashfs-root" "the AppImage"
# Opus and the clip's VP9 or AV1, in WebM or MP4, and what the WebKitGTK plays them with.
for plugin in app audioconvert audioresample autodetect coreelements isomp4 libav matroska opus playback typefindfunctions videoparsersbad vpx aom; do
  [ -s "$OUT/squashfs-root/usr/lib/gstreamer-1.0/libgst$plugin.so" ] || fail "the AppImage has no GStreamer plugin $plugin"
done
ls -l "$DEB" "$APPIMAGE" | awk '{ print $5, $NF }'
echo "verify-linux: ok"
