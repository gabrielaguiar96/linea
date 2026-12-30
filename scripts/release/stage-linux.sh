#!/bin/sh
# What the AppImage is made with. In OUT:
#   gstreamer-1.0/   the plugins of gstreamer-plugins.txt, from this machine. Tauri's bundler takes the folder that
#                    GSTREAMER_PLUGINS_DIR names, with the libraries of each; not told, it takes every plugin there is.
#   h264/            the FFmpeg of the plugin `libav` (build-h264.sh), where that copy of the plugin looks for it.
#   a config, for `tauri build --config`, whose path is printed: the notices the bundler leaves out. It copies whole folders of
#   plugins (GStreamer's, GIO's, gdk-pixbuf's) with no word of their packages, where linuxdeploy brings the notice of each
#   library it follows. `appimage-packages.sh` then says whether any is missing.
# Usage: config="$(sh scripts/release/stage-linux.sh OUT)"
#        GSTREAMER_PLUGINS_DIR=OUT/gstreamer-1.0 bunx tauri build --bundles appimage --config "$config"
# (Ubuntu, on the machine that builds the AppImage, with what build-h264.sh asks for)
set -eu
[ $# -eq 1 ] || { echo "usage: sh scripts/release/stage-linux.sh OUT" >&2; exit 2; }
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$1/gstreamer-1.0"
OUT="$(cd "$1" && pwd)"
CONFIG="$OUT/tauri.bundle-linux.conf.json"
sed -n 's/^\([a-z0-9]\{1,\}\) .*/\1/p' "$HERE/gstreamer-plugins.txt" > "$OUT/plugins"
[ -s "$OUT/plugins" ] || { echo "stage-linux: no plugin in gstreamer-plugins.txt" >&2; exit 1; }
# The tray's library is opened by name, as the app runs: linuxdeploy does not see it. FFmpeg's are not where their packages are.
awk '
  FILENAME ~ /\/plugins$/ { wanted["libgst" $0 ".so"] = 1; next }
  /\/(gio\/modules|gdk-pixbuf-2\.0|gtk-3\.0)\/.*\.so$/ || /\/lib(ayatana-appindicator3|avcodec|avfilter|avformat|avutil)\.so\.[0-9]+$/ { found = 1 }
  /\/gstreamer-1\.0\/[^\/]*\.so$/ { file = $0; sub(/.*\//, "", file); if (file in wanted) { found = 1; print $0 > plugins } }
  found { package = FILENAME; sub(/.*\//, "", package); sub(/(:[^:]*)?\.list$/, "", package); print package; found = 0 }
' plugins="$OUT/files" "$OUT/plugins" /var/lib/dpkg/info/*.list | sort -u > "$OUT/packages"
while IFS= read -r plugin; do
  file="$(grep "/libgst$plugin\.so\$" "$OUT/files")" || { echo "stage-linux: this machine has no GStreamer plugin $plugin" >&2; exit 1; }
  cp "$file" "$OUT/gstreamer-1.0/"
done < "$OUT/plugins"
sh "$HERE/build-h264.sh" "$OUT/h264" > "$OUT/h264.log" 2>&1 || { tail -n 40 "$OUT/h264.log" >&2; echo "stage-linux: no FFmpeg for H.264" >&2; exit 1; }
patchelf --force-rpath --set-rpath "$OUT/h264/lib" "$OUT/gstreamer-1.0/libgstlibav.so"
# (Of the plugin's own FFmpeg, all; and all that it asks of it is there.)
ldd -r "$OUT/gstreamer-1.0/libgstlibav.so" > "$OUT/h264.ldd" 2>&1
! grep -E 'undefined symbol|not found' "$OUT/h264.ldd" >&2 && [ "$(grep -c "=> $OUT/h264/lib/" "$OUT/h264.ldd")" = 4 ] ||
  { cat "$OUT/h264.ldd" >&2; echo "stage-linux: the plugin libav does not go with the FFmpeg made for it" >&2; exit 1; }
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
