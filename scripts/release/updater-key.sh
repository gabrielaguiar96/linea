#!/usr/bin/env bash
# A key for this run alone, which signs the new versions a test build trusts. The real one is the owner's: its public half
# goes in tauri.conf.json, the other is a secret of the repository that only release.yml reads.
# Makes OUT/key once, and prints the path of a config with it, for `tauri build --config`, which also needs
# TAURI_SIGNING_PRIVATE_KEY=OUT/key and TAURI_SIGNING_PRIVATE_KEY_PASSWORD=test.
# Usage: bash scripts/release/updater-key.sh OUT [VERSION]   (VERSION: the build's, instead of the Cargo.toml's)
set -euo pipefail
[ $# -ge 1 ] || { echo "usage: bash scripts/release/updater-key.sh OUT [VERSION]" >&2; exit 2; }
cd "$(dirname "$0")/../.."
mkdir -p "$1"
OUT="$(cd "$1" && pwd)"
# (Git Bash names a folder in a way the CLI, a Windows program, does not take.)
if command -v cygpath >/dev/null; then OUT="$(cygpath -m "$OUT")"; fi
[ -s "$OUT/key" ] || bun x tauri signer generate --ci -w "$OUT/key" -p test >/dev/null
config="$OUT/updater-${2:-own}.conf.json"
if [ -n "${2:-}" ]; then version="s|@VERSION@|$2|"; else version='/@VERSION@/d'; fi
sed -e "$version" -e "s|@PUBKEY@|$(tr -d '\r\n' < "$OUT/key.pub")|" src-tauri/tauri.updater-test.conf.json.in > "$config"
echo "$config"
