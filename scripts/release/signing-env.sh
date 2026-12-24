#!/usr/bin/env bash
# What `tauri build` signs the app's new versions with, for the next steps of a job (GITHUB_ENV): the repository's key, of
# the release (KEY and PASSWORD, its secrets), whose public half is in tauri.conf.json; or, in any other run, one made
# here, which only this run's packages trust.
# Usage: KEY=... PASSWORD=... bash scripts/release/signing-env.sh RELEASE(true|false) OUT
set -euo pipefail
[ $# -eq 2 ] || { echo "usage: bash scripts/release/signing-env.sh true|false OUT" >&2; exit 2; }
cd "$(dirname "$0")/../.."
if [ "$1" = true ]; then
  grep -q '"pubkey"' src-tauri/tauri.conf.json || { echo "signing-env: no owner's key in tauri.conf.json (plugins.updater)" >&2; exit 1; }
  [ -n "${KEY:-}" ] && [ -n "${PASSWORD:-}" ] || { echo "signing-env: a release needs the secrets TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD" >&2; exit 1; }
  mkdir -p "$2"
  out="$(cd "$2" && pwd)"
  if command -v cygpath >/dev/null; then out="$(cygpath -m "$out")"; fi
  (umask 077 && printf '%s' "$KEY" > "$out/key")
  config="$out/none.conf.json"
  echo '{}' > "$config"
  password="$PASSWORD"
else
  config="$(bash scripts/release/updater-key.sh "$2")"
  out="$(dirname "$config")"
  password=test
fi
{
  echo "UPDATER_CONFIG=$config"
  echo "TAURI_SIGNING_PRIVATE_KEY=$out/key"
  echo "TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$password"
} >> "$GITHUB_ENV"
