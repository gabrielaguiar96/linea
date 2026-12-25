#!/bin/sh
# Build CrispASR (MIT, see THIRD_PARTY.md) for the Mac at the pinned commit: Metal, one static binary that links only
# system libraries (no Homebrew lame, opus or others). Prints the binary's path, to use as LINEA_CRISPASR_BIN.
# Usage: sh scripts/macos/build-crispasr.sh [outDir]
set -eu
COMMIT=328e046a018610c4ac0354b1cc0d6fe2a9694f8e
OUT="${1:-$PWD/target/crispasr}"
SRC="$OUT/src"
mkdir -p "$OUT"
if [ ! -d "$SRC/.git" ]; then
  git init -q "$SRC"
  git -C "$SRC" remote add origin https://github.com/CrispStrobe/CrispASR
fi
git -C "$SRC" fetch -q --depth 1 origin "$COMMIT"
git -C "$SRC" checkout -q -f "$COMMIT"
git -C "$SRC" submodule update -q --init --recursive
# Optional codecs are found by plain find_library/pkg-config lookups: hide Homebrew's prefixes and pkg-config.
# GGML_NATIVE=OFF: ggml would otherwise build for the CPU it is built on (-mcpu=native); a binary from an M2 or later
# then dies with SIGILL on an M1 (i8mm). Without it the compiler's arm64 default (apple-m1) runs on every Apple Silicon.
cmake -S "$SRC" -B "$SRC/build" \
  -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_OSX_DEPLOYMENT_TARGET=15.0 \
  -DGGML_NATIVE=OFF \
  -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
  -DBUILD_SHARED_LIBS=OFF \
  -DCRISPASR_OPUS=OFF \
  -DCMAKE_IGNORE_PREFIX_PATH="/opt/homebrew;/usr/local" \
  -DCMAKE_DISABLE_FIND_PACKAGE_PkgConfig=ON >/dev/null
cmake --build "$SRC/build" -j4 --target crispasr-cli >/dev/null
# A green run on one Mac does not prove the binary runs on another: check the flags it was compiled with.
if [ ! -s "$SRC/build/compile_commands.json" ]; then
  echo "build-crispasr: no compile_commands.json, the CPU flags cannot be checked" >&2
  exit 1
fi
if grep -n -E -e '-m(cpu|arch)=native' -e '\+i8mm' "$SRC/build/compile_commands.json" | head -n 3 | grep . >&2; then
  echo "build-crispasr: compiled for this Mac's CPU only (above); it would crash on older Apple Silicon" >&2
  exit 1
fi
cp "$SRC/build/bin/crispasr" "$OUT/crispasr"
# Self-contained or nothing: every linked library must come with macOS.
if otool -L "$OUT/crispasr" | tail -n +2 | grep -v -E '^[[:space:]]+(/usr/lib/|/System/Library/)'; then
  echo "build-crispasr: the binary links a library that macOS does not ship (above)" >&2
  exit 1
fi
echo "$OUT/crispasr"
