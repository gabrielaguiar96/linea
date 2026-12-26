#!/bin/sh
# The Linux packages on a clean system (linux-clean.Dockerfile, no GStreamer there), with no network while the app runs:
# - the release AppImage, and the release the .deb installs with what it depends on, open, one at a time;
# - a control build of each plays (tests/e2e/packaged.e2e.test.ts): the AppImage with the GStreamer it brings, and the
#   plain binary with the one the .deb asked for.
# Usage: sh scripts/release/verify-linux-clean.sh DEB APPIMAGE CONTROL_APPIMAGE CONTROL_BINARY  (needs docker and bun)
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
[ $# -eq 4 ] || { echo "usage: sh scripts/release/verify-linux-clean.sh DEB APPIMAGE CONTROL_APPIMAGE CONTROL_BINARY" >&2; exit 2; }
for file in "$@"; do [ -s "$file" ] || { echo "verify-linux-clean: no $file" >&2; exit 2; }; done
for tool in docker bun; do command -v "$tool" >/dev/null || { echo "verify-linux-clean: no $tool" >&2; exit 2; }; done
OUT="$(mktemp -d)"
trap 'find "$OUT" -delete' EXIT
cp "$1" "$OUT/linea.deb"
cp "$2" "$OUT/release.AppImage"
cp "$3" "$OUT/control.AppImage"
cp "$4" "$OUT/control"
cat > "$OUT/opens.sh" <<'EOF'
# A release has no control CLI to be asked by: its log says that it decided its first screen, and has no error. With its
# own folders, as a person has it: an app given others may be opened beside another.
unset LINEA_CONFIG_DIR LINEA_CACHE_DIR
"$1" 2> /tmp/release.txt &
pid=$!
sleep 20
cat /tmp/release.txt
kill -0 $pid || { echo "it ended by itself" >&2; exit 1; }
timeout 15 "$1" || { echo "a second start did not leave it to the first ($?)" >&2; exit 1; }
kill -0 $pid || { echo "a second start ended the first" >&2; exit 1; }
grep -q "a second start" /tmp/release.txt || { echo "the first was not told of the second start" >&2; exit 1; }
grep -q "first screen decided" /tmp/release.txt || { echo "it never decided its first screen" >&2; exit 1; }
! grep -E " ERROR |panicked|GStreamer element .* not found" /tmp/release.txt
EOF
chmod 755 "$OUT" "$OUT"/*

docker build -q -t linea-clean - < "$ROOT/scripts/release/linux-clean.Dockerfile" >/dev/null
docker build -q -t linea-deb -f - "$OUT" >/dev/null <<'EOF'
FROM linea-clean
COPY linea.deb /linea.deb
RUN apt-get update && apt-get install -y --no-install-recommends /linea.deb
RUN dpkg -s gstreamer1.0-libav >/dev/null
EOF

# `inside IMAGE COMMAND`: the repo read-only, the packages in /pkg.
inside() {
  docker run --rm --init --network none -v "$ROOT:/repo:ro" -v "$OUT:/pkg:ro" -v "$(command -v bun):/usr/local/bin/bun:ro" \
    -e APPIMAGE_EXTRACT_AND_RUN=1 -w /repo "$1" sh -euc "$2"
}
opens() {
  echo "== $2 opens"
  inside "$1" "LINEA_HEADLESS_ONLY=1 sh scripts/headless/run-linux.sh 'sh /pkg/opens.sh $2'"
}
plays() {
  echo "== $2 plays"
  inside "$1" "LINEA_E2E=1 LINEA_E2E_PACKAGED=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 LINEA_LRCLIB_URL=http://127.0.0.1:17913 \
    LINEA_NETEASE_URL=http://127.0.0.1:17913 LINEA_INNERTUBE_URL=http://127.0.0.1:17914 LINEA_APP_BIN=$2 \
    sh scripts/headless/run-linux.sh 'bun test tests/e2e/packaged.e2e.test.ts'"
}
opens linea-clean /pkg/release.AppImage
opens linea-deb /usr/bin/linea
plays linea-clean /pkg/control.AppImage
plays linea-deb /pkg/control
echo "verify-linux-clean: ok"
