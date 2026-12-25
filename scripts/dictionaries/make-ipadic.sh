#!/usr/bin/env sh
# Makes the Japanese dictionary of the romanization, crates/linea-core/src/lang/romanize/ipadic.bin.gz: Lindera's build of
# IPADIC (the version Cargo.toml pins), with only what is read of each word. The file is kept in the repo, so no build
# downloads it; this runs again only for another version of Lindera, whose archive has another sha256.
#
#   sh scripts/dictionaries/make-ipadic.sh
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
VERSION=7.4.3
SHA256=645f711b3e5f17deae814ffe64acbdb333b730122e5c1782d61d9c20eeccbc30
WORK="$ROOT/target/dictionaries"
mkdir -p "$WORK"
curl -fsSL -o "$WORK/ipadic.zip" "https://github.com/lindera/lindera/releases/download/v$VERSION/lindera-ipadic-$VERSION.zip"
if command -v sha256sum >/dev/null; then sum="$(sha256sum "$WORK/ipadic.zip")"; else sum="$(shasum -a 256 "$WORK/ipadic.zip")"; fi
[ "${sum%% *}" = "$SHA256" ] || { echo "make-ipadic.sh: the archive is not the one expected: ${sum%% *}" >&2; exit 1; }
unzip -qo "$WORK/ipadic.zip" -d "$WORK"
cd "$ROOT"
cargo run --release -p linea-core --example pack_ipadic -- "$WORK/lindera-ipadic" crates/linea-core/src/lang/romanize/ipadic.bin.gz
