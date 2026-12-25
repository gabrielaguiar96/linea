#!/bin/sh
# openbox for a Linux machine where nothing is to be installed: its Debian packages downloaded and only unpacked in <dir>,
# with no root. Prints the path of a launcher for LINEA_OPENBOX (scripts/headless/xvfb.sh), the last line of its output.
#
#   LINEA_OPENBOX="$(sh scripts/headless/openbox-unpacked.sh <dir> | tail -1)"
set -eu
[ -n "${1:-}" ] || { echo "usage: openbox-unpacked.sh <dir>" >&2; exit 2; }
mkdir -p "$1/debs" "$1/root"
dir="$(cd "$1" && pwd)"
launcher="$dir/openbox"
if [ ! -x "$launcher" ]; then
  # openbox, its own libraries and the ones of theirs a machine without a desktop lacks.
  for package in openbox libobrender32v5 libobt2v5 libimlib2t64 libid3tag0 libspectre1 libgs10 libstartup-notification0 libxcb-util1 x11-utils; do
    (cd "$dir/debs" && apt-get download "$package") >&2 || echo "openbox-unpacked.sh: no $package here" >&2
  done
  for deb in "$dir"/debs/*.deb; do dpkg -x "$deb" "$dir/root"; done
  libs="$(find "$dir/root" -name '*.so*' -exec dirname {} \; | sort -u | paste -sd: -)"
  cat > "$launcher" <<END
#!/bin/sh
LD_LIBRARY_PATH="$libs" XDG_DATA_DIRS="$dir/root/usr/share" XDG_CONFIG_DIRS="$dir/root/etc/xdg" exec "$dir/root/usr/bin/openbox" "\$@"
END
  chmod +x "$launcher"
fi
missing="$(LD_LIBRARY_PATH="$(find "$dir/root" -name '*.so*' -exec dirname {} \; | sort -u | paste -sd: -)" ldd "$dir/root/usr/bin/openbox" | grep 'not found' || true)"
[ -z "$missing" ] || { echo "openbox-unpacked.sh: still missing: $missing" >&2; exit 1; }
printf '%s\n' "$launcher"
