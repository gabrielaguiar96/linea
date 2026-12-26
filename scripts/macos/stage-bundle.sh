#!/bin/sh
# Everything the macOS bundle carries besides the app: the mediaremote-adapter and CrispASR, built at their pinned
# commits, and the config that puts them inside. Prints that config's path:
#   bunx tauri build --target aarch64-apple-darwin --bundles app,dmg --config "$(sh scripts/macos/stage-bundle.sh OUT)" \
#     --config '{"bundle":{"createUpdaterArtifacts":false}}'
# (that last one, or by scripts/release/signed.sh: a package to install by itself is signed with a key.)
# (with CI=true, or the .dmg is laid out by the Finder, on the screen).
# Usage: sh scripts/macos/stage-bundle.sh OUT [--crispasr PATH]
#   --crispasr PATH: a binary scripts/macos/build-crispasr.sh already built (the CI's cache), instead of building it.
# Env: LINEA_MAC_SIGNING: adhoc (the default) or developer-id, which signs as APPLE_SIGNING_IDENTITY.
set -eu
usage() { echo "usage: sh scripts/macos/stage-bundle.sh OUT [--crispasr PATH]" >&2; exit 2; }
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
[ $# -ge 1 ] || usage
mkdir -p "$1"
OUT="$(cd "$1" && pwd)"
shift
CRISPASR=
case $# in
  0) ;;
  2) [ "$1" = --crispasr ] || usage; CRISPASR="$2" ;;
  *) usage ;;
esac
case "${LINEA_MAC_SIGNING:-adhoc}" in
  adhoc) IDENTITY=- ;;
  developer-id) IDENTITY="${APPLE_SIGNING_IDENTITY:?LINEA_MAC_SIGNING=developer-id needs APPLE_SIGNING_IDENTITY}" ;;
  *) echo "stage-bundle: LINEA_MAC_SIGNING must be adhoc or developer-id" >&2; exit 2 ;;
esac
ADAPTER="$(sh "$HERE/build-mediaremote-adapter.sh" "$OUT/adapter")"
[ -n "$CRISPASR" ] || CRISPASR="$(sh "$HERE/build-crispasr.sh" "$OUT/crispasr")"
[ -s "$CRISPASR" ] || { echo "stage-bundle: no CrispASR at $CRISPASR" >&2; exit 1; }
# The name `externalBin` asks for; in the bundle it is Contents/MacOS/crispasr.
mkdir -p "$ROOT/src-tauri/binaries"
install -m 755 "$CRISPASR" "$ROOT/src-tauri/binaries/crispasr-aarch64-apple-darwin"
CONFIG="$OUT/tauri.bundle-macos.conf.json"
sed -e "s|@ADAPTER@|$ADAPTER|g" -e "s|@IDENTITY@|$IDENTITY|g" "$ROOT/src-tauri/tauri.bundle-macos.conf.json.in" > "$CONFIG"
echo "$CONFIG"
