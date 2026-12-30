#!/bin/sh
# What an AppImage carries to play with, looked at without running the app: the plugins of gstreamer-plugins.txt, each one and
# no other (but Tauri's own). And, with MOST_BYTES, that it is no bigger than that. That it plays with them is
# verify-linux-clean.sh's.
# Usage: sh scripts/release/verify-appimage.sh APPIMAGE [MOST_BYTES]
set -eu
HERE="$(cd "$(dirname "$0")" && pwd)"
[ $# -ge 1 ] && [ $# -le 2 ] && [ -s "$1" ] || { echo "usage: sh scripts/release/verify-appimage.sh APPIMAGE [MOST_BYTES]" >&2; exit 2; }
fail() { echo "verify-appimage: $*" >&2; exit 1; }
APPIMAGE="$(readlink -f "$1")"
OUT="$(mktemp -d)"
trap 'find "$OUT" -delete' EXIT
(cd "$OUT" && "$APPIMAGE" --appimage-extract >/dev/null) || fail "it does not unpack"
IN="$OUT/squashfs-root/usr/lib"

{ sed -n 's/^\([a-z0-9]\{1,\}\) .*/\1/p' "$HERE/gstreamer-plugins.txt"; echo tauriasset; } | sort > "$OUT/wanted"
[ "$(wc -l < "$OUT/wanted")" -gt 1 ] || fail "no plugin in gstreamer-plugins.txt"
find "$IN/gstreamer-1.0" -name '*.so' | sed 's|.*/libgst\(.*\)\.so$|\1|' | sort > "$OUT/has"
lacks="$(comm -23 "$OUT/wanted" "$OUT/has" | tr '\n' ' ')"
more="$(comm -13 "$OUT/wanted" "$OUT/has" | tr '\n' ' ')"
[ -z "$lacks" ] || fail "it lacks the GStreamer plugins: $lacks"
[ -z "$more" ] || fail "it has GStreamer plugins that are not in gstreamer-plugins.txt: $more"

bytes="$(stat -c %s "$APPIMAGE")"
if [ "$bytes" -gt "${2:-$bytes}" ]; then
  echo "the biggest files inside:" >&2
  find "$OUT/squashfs-root" -type f -size +1M -exec ls -l {} + | sort -k5,5nr | head -n 30 | awk '{ sub(/.*squashfs-root\//, "", $NF); print $5, $NF }' >&2
  fail "it has $bytes bytes, more than $2"
fi
echo "verify-appimage: ok, $bytes bytes, $(wc -l < "$OUT/has") GStreamer plugins"
