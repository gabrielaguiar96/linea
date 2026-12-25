#!/bin/sh
# What the bundler leaves out of the AppImage. The libraries of the translator's server (llama.cpp's, downloaded on first
# use), which not every desktop has: apart from the others, since that server alone is given them
# (crates/linea-translate/src/llama.rs). And notices: it copies whole folders of plugins (GStreamer's, GIO's, gdk-pixbuf's)
# with no word of their packages, where linuxdeploy brings the notice of each library it follows. Writes a config with
# all that to OUT and prints its path, for `tauri build --config`. `appimage-packages.sh` then says whether any is missing.
# Usage: sh scripts/release/stage-linux.sh OUT  (Ubuntu or Debian, on the machine that builds the AppImage)
set -eu
[ $# -eq 1 ] || { echo "usage: sh scripts/release/stage-linux.sh OUT" >&2; exit 2; }
mkdir -p "$1"
CONFIG="$(cd "$1" && pwd)/tauri.bundle-linux.conf.json"
# The tray's library is opened by name, as the app runs: linuxdeploy does not see it.
awk '
  /\/(gstreamer-1\.0|gio\/modules|gdk-pixbuf-2\.0|gtk-3\.0)\/.*\.so$/ || /\/libayatana-appindicator3\.so\.1$/ {
    package = FILENAME; sub(/.*\//, "", package); sub(/(:[^:]*)?\.list$/, "", package); print package
  }' /var/lib/dpkg/info/*.list | sort -u > "$1/packages"
awk '/\/lib(gomp\.so\.1|ssl\.so\.3|crypto\.so\.3)$/ { package = FILENAME; sub(/.*\//, "", package); sub(/(:[^:]*)?\.list$/, "", package); print package, $0 }' \
  /var/lib/dpkg/info/*.list > "$1/translator"
[ "$(wc -l < "$1/translator")" -eq 3 ] || { echo "stage-linux: not one of each of the translator's libraries:" >&2; cat "$1/translator" >&2; exit 1; }
cut -d ' ' -f 1 "$1/translator" | sort -u - "$1/packages" -o "$1/packages"
[ -s "$1/packages" ] || { echo "stage-linux: no package found" >&2; exit 1; }
{
  printf '{ "bundle": { "linux": { "appimage": { "files": {'
  between=
  while IFS= read -r package; do
    notice="/usr/share/doc/$package/copyright"
    [ -s "$notice" ] || { echo "stage-linux: $package has no notice on this machine" >&2; exit 1; }
    printf '%s\n  "%s": "%s"' "$between" "$notice" "$notice"
    between=,
  done < "$1/packages"
  while read -r _ library; do
    printf ',\n  "/usr/lib/Linea/translator/%s": "%s"' "${library##*/}" "$library"
  done < "$1/translator"
  printf '\n} } } } }\n'
} > "$CONFIG"
echo "$CONFIG"
