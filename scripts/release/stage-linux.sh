#!/bin/sh
# The notices the bundler leaves out of the AppImage: it copies whole folders of plugins (GStreamer's, GIO's, gdk-pixbuf's)
# with no word of their packages, where linuxdeploy brings the notice of each library it follows. Writes a config with
# them to OUT and prints its path, for `tauri build --config`. `appimage-packages.sh` then says whether any is missing.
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
  printf '\n} } } } }\n'
} > "$CONFIG"
echo "$CONFIG"
