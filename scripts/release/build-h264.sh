#!/bin/sh
# FFmpeg with its H.264 decoder and nothing else, in OUT/lib: what the AppImage's `libav` plugin decodes with. Ubuntu's own
# build of it brings another 57 MB of libraries, each for formats that Linea never plays. It is made of the source of the very
# package this machine has (its version is what appimage-packages.sh writes down, for who wants that source), so it has the same
# names and the same security fixes, and the plugin of gstreamer1.0-libav takes it as it is.
# Nothing here is of the GPL: with no --enable-gpl, FFmpeg is under the LGPL, version 2.1 or later.
# Usage: sh scripts/release/build-h264.sh OUT  (Ubuntu, with libavcodec60, nasm, patchelf, dpkg-dev and a C compiler)
set -eu
[ $# -eq 1 ] || { echo "usage: sh scripts/release/build-h264.sh OUT" >&2; exit 2; }
# (With no nasm, FFmpeg would be made without what it has in assembly, several times slower.)
for tool in nasm patchelf dpkg-source make cc; do command -v "$tool" >/dev/null || { echo "build-h264: no $tool" >&2; exit 2; }; done
mkdir -p "$1/apt/lists/partial" "$1/apt/cache/archives/partial"
OUT="$(cd "$1" && pwd)"
version="$(dpkg-query -W -f '${source:Version}' libavcodec60)"
suite="$(. /etc/os-release && echo "$VERSION_CODENAME")"

# The archive's sources, checked by its key, in a list of this script's own: the machine's stays as it is.
cat > "$OUT/apt/ubuntu.sources" <<SOURCES
Types: deb-src
URIs: http://archive.ubuntu.com/ubuntu
Suites: $suite $suite-updates $suite-security
Components: universe
Signed-By: /usr/share/keyrings/ubuntu-archive-keyring.gpg
SOURCES
apt() {
  apt-get -qq -o Acquire::Retries=3 -o Dir::Etc::sourcelist="$OUT/apt/ubuntu.sources" -o Dir::Etc::sourceparts=/dev/null \
    -o Dir::State::lists="$OUT/apt/lists" -o Dir::Cache="$OUT/apt/cache" "$@"
}
apt update
(cd "$OUT" && apt source --download-only "ffmpeg=$version" && dpkg-source --no-check -x ffmpeg_*.dsc source)

cd "$OUT/source"
./configure --prefix="$OUT" --toolchain=hardened --enable-shared --disable-static --disable-autodetect --disable-everything \
  --disable-programs --disable-doc --disable-network --disable-avdevice --disable-swscale --disable-swresample --disable-postproc \
  --enable-decoder=h264
make -j"$(nproc)"
make install
grep -q '^#define HAVE_X86ASM 1' config.h || [ "$(uname -m)" != x86_64 ] || { echo "build-h264: made without its assembly" >&2; exit 1; }
for library in "$OUT"/lib/*.so; do patchelf --force-rpath --set-rpath '$ORIGIN' "$(readlink -f "$library")"; done
