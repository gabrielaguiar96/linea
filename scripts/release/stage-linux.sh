#!/bin/sh
# What the AppImage is made with. In OUT:
#   gstreamer-1.0/   the plugins of gstreamer-plugins.txt, from this machine. Tauri's bundler takes the folder that
#                    GSTREAMER_PLUGINS_DIR names, with the libraries of each; not told, it takes every plugin there is.
#   a config, for `tauri build --config`, whose path is printed: the notices the bundler leaves out. It copies whole folders of
#   plugins (GStreamer's, GIO's, gdk-pixbuf's) with no word of their packages, where linuxdeploy brings the notice of each
#   library it follows. `appimage-packages.sh` then says whether any is missing.
# Usage: config="$(sh scripts/release/stage-linux.sh OUT)"
#        GSTREAMER_PLUGINS_DIR=OUT/gstreamer-1.0 bunx tauri build --bundles appimage --config "$config"
# (Ubuntu or Debian, on the machine that builds the AppImage)
set -eu
[ $# -eq 1 ] || { echo "usage: sh scripts/release/stage-linux.sh OUT" >&2; exit 2; }
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$1/gstreamer-1.0"
OUT="$(cd "$1" && pwd)"
CONFIG="$OUT/tauri.bundle-linux.conf.json"
sed -n 's/^\([a-z0-9]\{1,\}\) .*/\1/p' "$HERE/gstreamer-plugins.txt" > "$OUT/plugins"
[ -s "$OUT/plugins" ] || { echo "stage-linux: no plugin in gstreamer-plugins.txt" >&2; exit 1; }
# The tray's library is opened by name, as the app runs: linuxdeploy does not see it.
awk '
  FILENAME ~ /\/plugins$/ { wanted["libgst" $0 ".so"] = 1; next }
  /\/(gio\/modules|gdk-pixbuf-2\.0|gtk-3\.0)\/.*\.so$/ || /\/libayatana-appindicator3\.so\.1$/ { found = 1 }
  /\/gstreamer-1\.0\/[^\/]*\.so$/ { file = $0; sub(/.*\//, "", file); if (file in wanted) { found = 1; print $0 > plugins } }
  found { package = FILENAME; sub(/.*\//, "", package); sub(/(:[^:]*)?\.list$/, "", package); print package; found = 0 }
' plugins="$OUT/files" "$OUT/plugins" /var/lib/dpkg/info/*.list | sort -u > "$OUT/packages"
while IFS= read -r plugin; do
  file="$(grep "/libgst$plugin\.so\$" "$OUT/files")" || { echo "stage-linux: this machine has no GStreamer plugin $plugin" >&2; exit 1; }
  cp "$file" "$OUT/gstreamer-1.0/"
done < "$OUT/plugins"
{
  printf '{ "bundle": { "linux": { "appimage": { "files": {'
  between=
  while IFS= read -r package; do
    notice="/usr/share/doc/$package/copyright"
    [ -s "$notice" ] || { echo "stage-linux: $package has no notice on this machine" >&2; exit 1; }
    printf '%s\n  "%s": "%s"' "$between" "$notice" "$notice"
    between=,
  done < "$OUT/packages"
  printf '\n} } } } }\n'
} > "$CONFIG"
echo "$CONFIG"
