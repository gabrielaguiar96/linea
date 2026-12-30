#!/bin/sh
# What the Linux packages must be, looked at without running the app: the .deb asks for the player's codecs, the
# AppImage carries them and little else, both hold a release (nothing of the control build) that the least system can load.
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
# Everyone who has it downloads it whole at every update. It was 176 MB with every plugin of Ubuntu, and is some 103 MB with
# those of gstreamer-plugins.txt: what goes past this brought something that is to be looked at. (Its compression is the
# bundler's, zstd in blocks of 128 KB. In blocks of 1 MB it is 8 MB less and takes 0.2 s more to open, every time; the
# AppImage's runtime opens no xz.)
sh "$HERE/verify-appimage.sh" "$APPIMAGE" 110000000
ls -l "$DEB" "$APPIMAGE" | awk '{ print $5, $NF }'
echo "verify-linux: ok"
