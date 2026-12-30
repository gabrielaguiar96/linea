#!/bin/sh
# The Linux packages on a clean system (linux-clean.Dockerfile, no GStreamer there), with no network while the app runs:
# - the release AppImage, and the release the .deb installs with what it depends on, open, one at a time;
# - a control build of each plays (tests/e2e/packaged.e2e.test.ts): the AppImage with the GStreamer it brings, the same as the
#   release's (verify-appimage.sh), and the plain binary with the one the .deb asked for. What they sound is heard: a sound
#   server in a container of its own, whose one output leads nowhere, so that the clean system has nothing of it.
# Usage: sh scripts/release/verify-linux-clean.sh DEB APPIMAGE CONTROL_APPIMAGE CONTROL_BINARY  (needs docker and bun)
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
[ $# -eq 4 ] || { echo "usage: sh scripts/release/verify-linux-clean.sh DEB APPIMAGE CONTROL_APPIMAGE CONTROL_BINARY" >&2; exit 2; }
for file in "$@"; do [ -s "$file" ] || { echo "verify-linux-clean: no $file" >&2; exit 2; }; done
for tool in docker bun; do command -v "$tool" >/dev/null || { echo "verify-linux-clean: no $tool" >&2; exit 2; }; done
OUT="$(mktemp -d)"
SOUND=
on_exit() {
  [ -z "$SOUND" ] || docker rm -f "$SOUND" >/dev/null 2>&1 || true
  find "$OUT" -delete
}
trap on_exit EXIT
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
sh "$ROOT/scripts/release/verify-appimage.sh" "$OUT/release.AppImage"
sh "$ROOT/scripts/release/verify-appimage.sh" "$OUT/control.AppImage"

docker build -q -t linea-clean - < "$ROOT/scripts/release/linux-clean.Dockerfile" >/dev/null
docker build -q -t linea-deb -f - "$OUT" >/dev/null <<'EOF'
FROM linea-clean
COPY linea.deb /linea.deb
RUN apt-get update && apt-get install -y --no-install-recommends /linea.deb
RUN dpkg -s gstreamer1.0-libav >/dev/null
EOF

docker build -q -t linea-sound - >/dev/null <<'EOF'
FROM ubuntu:24.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends pulseaudio pulseaudio-utils
EOF
mkdir "$OUT/sound"
SOUND="$(docker run -d --init --network none -v "$OUT/sound:/sound" linea-sound sh -euc '
  pulseaudio -n --daemonize=no --exit-idle-time=-1 --disable-shm=yes -L "module-null-sink sink_name=nowhere" \
    -L "module-native-protocol-unix auth-anonymous=1 socket=/sound/pulse" &
  until pactl -s unix:/sound/pulse info >/dev/null 2>&1; do sleep 0.1; done
  exec parec -s unix:/sound/pulse -d nowhere.monitor --raw --format=s16le --rate=8000 --channels=1 --latency-msec=50 > /sound/heard')"
tries=0
until [ -s "$OUT/sound/heard" ]; do
  tries=$((tries + 1))
  [ $tries -le 100 ] || { echo "verify-linux-clean: no sound server in 10 s; its log follows" >&2; docker logs "$SOUND" >&2; exit 1; }
  sleep 0.1
done

# `inside IMAGE COMMAND`: the repo read-only, the packages in /pkg, the sound server in /sound.
inside() {
  docker run --rm --init --network none -v "$ROOT:/repo:ro" -v "$OUT:/pkg:ro" -v "$OUT/sound:/sound" -v "$(command -v bun):/usr/local/bin/bun:ro" \
    -e APPIMAGE_EXTRACT_AND_RUN=1 -w /repo "$1" sh -euc "$2"
}
opens() {
  echo "== $2 opens"
  inside "$1" "LINEA_HEADLESS_ONLY=1 sh scripts/headless/run-linux.sh 'sh /pkg/opens.sh $2'"
}
plays() {
  echo "== $2 plays"
  inside "$1" "LINEA_E2E=1 LINEA_E2E_PACKAGED=1 LINEA_HEADLESS_SOUND=/sound/pulse GST_DEBUG=GST_ELEMENT_FACTORY:4 GST_DEBUG_NO_COLOR=1 \
    LINEA_YTMUSIC_URL=http://127.0.0.1:17915 LINEA_LRCLIB_URL=http://127.0.0.1:17913 \
    LINEA_NETEASE_URL=http://127.0.0.1:17913 LINEA_INNERTUBE_URL=http://127.0.0.1:17914 LINEA_APP_BIN=$2 \
    sh scripts/headless/run-linux.sh 'bun test tests/e2e/packaged.e2e.test.ts'"
}
opens linea-clean /pkg/release.AppImage
opens linea-deb /usr/bin/linea
plays linea-clean /pkg/control.AppImage
plays linea-deb /pkg/control
echo "verify-linux-clean: ok"
