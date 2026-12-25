#!/bin/sh
# Writes, next to the AppImage, the Ubuntu packages its libraries came from, one a line: package, version, source package,
# source version (THIRD_PARTY.md says where their source is). Fails if a library is inside without its package's notice.
# On the machine that built it: the versions are its own.
# Usage: sh scripts/release/appimage-packages.sh APPIMAGE
set -eu
[ $# -eq 1 ] && [ -s "$1" ] || { echo "usage: sh scripts/release/appimage-packages.sh APPIMAGE" >&2; exit 2; }
APPIMAGE="$(readlink -f "$1")"
OUT="$(mktemp -d)"
trap 'find "$OUT" -delete' EXIT
(cd "$OUT" && "$APPIMAGE" --appimage-extract >/dev/null)
# (Tauri's own plugin is no package's: THIRD_PARTY.md has it.)
find "$OUT/squashfs-root/usr/lib" -name '*.so*' ! -name libgsttauriasset.so ! -type d | sed 's|.*/||' | sort -u > "$OUT/libraries"
(cd "$OUT/squashfs-root/usr/share/doc" && ls) | while IFS= read -r package; do
  if [ -e "$OUT/squashfs-root/usr/share/doc/$package/copyright" ]; then echo "$package"; fi
done > "$OUT/noticed"
# `libx.so` is a copy of what the link of a -dev package points at, `libx.so.1`: any package with either name will do, as
# long as the AppImage has its notice.
awk '
  FILENAME ~ /\/noticed$/ { noticed[$0] = 1; next }
  FILENAME ~ /\/libraries$/ { inside[$0] = 1; next }
  /\.so(\.|$)/ {
    file = $0; sub(/.*\//, "", file)
    link = file; sub(/\.so\..*$/, ".so", link)
    package = FILENAME; sub(/.*\//, "", package); sub(/(:[^:]*)?\.list$/, "", package)
    for (i = 1; i <= 2; i++) {
      name = i == 1 ? file : link
      if (!(name in inside)) continue
      if (package in noticed) { found[name] = 1; used[package] = 1 } else others[name] = others[name] " " package
    }
  }
  END {
    for (name in inside) if (!(name in found)) { print "appimage-packages: " name " has no notice inside (from:" (others[name] ? others[name] : " no package") ")" > "/dev/stderr"; bad = 1 }
    if (bad) exit 1
    for (package in used) print package
  }' "$OUT/noticed" "$OUT/libraries" /var/lib/dpkg/info/*.list > "$OUT/used"
xargs dpkg-query -W -f '${Package} ${Version} ${source:Package} ${source:Version}\n' < "$OUT/used" | sort -u > "$APPIMAGE.packages.txt"
echo "appimage-packages: $(wc -l < "$APPIMAGE.packages.txt") packages, $(wc -l < "$OUT/libraries") libraries"
