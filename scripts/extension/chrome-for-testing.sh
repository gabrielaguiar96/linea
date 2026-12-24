#!/bin/sh
# The browser of the extension's tests: a pinned Chrome for Testing, downloaded once into <dir>. The branded Chrome takes
# no `--load-extension`. Prints the binary's path, the last line of its output.
#
#   CHROME="$(sh scripts/extension/chrome-for-testing.sh <dir> | tail -1)" bun test tests/extension
set -eu
VERSION=159.0.8154.112
INSTALLER=@puppeteer/browsers@3.3.3
[ -n "${1:-}" ] || { echo "usage: chrome-for-testing.sh <dir>" >&2; exit 2; }
mkdir -p "$1"
# It says "chrome@<version> <path>", and downloads nothing that is there already.
said="$(bun x --bun "$INSTALLER" install "chrome@$VERSION" --path "$1")"
path="$(printf '%s\n' "$said" | tr -d '\r' | sed -n "s/^chrome@$VERSION //p" | tail -1)"
[ -f "$path" ] || { echo "chrome-for-testing.sh: no browser where the installer said: $said" >&2; exit 1; }
printf '%s\n' "$path"
