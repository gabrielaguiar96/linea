#!/bin/sh
# The .dmg a person opens: the app, the Applications folder, and the drawing that says what to do with them. Not the
# bundler's own, which asks the Finder to lay the window out, and so on a CI machine leaves it bare.
# Usage: sh scripts/release/make-dmg.sh APP OUT.dmg
set -eu
[ $# -eq 2 ] || { echo "usage: sh scripts/release/make-dmg.sh APP OUT.dmg" >&2; exit 2; }
HERE="$(cd "$(dirname "$0")" && pwd)"
APP="$(cd "$1" && pwd)"
mkdir -p "$(dirname "$2")"
OUT="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
python3 -c 'import sys; sys.exit(sys.version_info < (3, 11))' || { echo "make-dmg: dmgbuild needs Python 3.11 or later, and python3 is $(python3 --version)" >&2; exit 1; }
TOOLS="$(mktemp -d)"
trap 'find "$TOOLS" -delete' EXIT
python3 -m venv "$TOOLS/venv"
"$TOOLS/venv/bin/pip" install --quiet --disable-pip-version-check --require-hashes --only-binary :all: -r "$HERE/dmg/requirements.txt"
"$TOOLS/venv/bin/dmgbuild" -s "$HERE/dmg/settings.py" -D app="$APP" -D icon="$HERE/../../src-tauri/icons/icon.icns" \
  -D background="$HERE/dmg/background.png" "Linea" "$OUT"
