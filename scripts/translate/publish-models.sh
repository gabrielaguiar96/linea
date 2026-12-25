#!/usr/bin/env bash
# Publishes the two Opus-MT archives where the app looks for them (crates/linea-translate/src/provision.rs). The owner runs it,
# once, from the main checkout, with the id of a run of translate-gate.yml:
#
#   bash scripts/translate/publish-models.sh RUN_ID
#
# `--latest=false`: the app looks for its own updates at `releases/latest`, which must stay the app's.
set -euo pipefail
cd "$(dirname "$0")/../.."
OUT="$(mktemp -d)"
gh run download "${1:?usage: publish-models.sh RUN_ID}" -n opus-models -D "$OUT"
for archive in opus-mt-tc-big-en-pt-ct2-int8.tar.gz opus-mt-tc-big-itc-itc-ct2-int8.tar.gz; do
  hash="$(shasum -a 256 "$OUT/$archive" | cut -d' ' -f1)"
  grep -F "$archive" crates/linea-translate/src/provision.rs | grep -qF "$hash" || { echo "$archive is not the one the app has pinned: $hash" >&2; exit 1; }
done
gh release create translate-models-1 "$OUT"/*.tar.gz --latest=false --title "Translation models 1" --notes-file scripts/translate/release-notes.md
