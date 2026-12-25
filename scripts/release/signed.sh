#!/usr/bin/env bash
# Runs COMMAND, a `tauri build`, with what signs the app's new versions, and leaves nothing of it behind: the steps after it
# run the app, its tests and what they download, none of which is to find the key. It is the repository's key, of the
# release (KEY and PASSWORD, its secrets), whose public half is in tauri.conf.json; or, in any other run, one made here,
# which only this run's packages trust, with the config that says so (one more `--config` at the end of COMMAND).
# Usage: KEY=... PASSWORD=... bash scripts/release/signed.sh RELEASE(true|false) OUT COMMAND...
set -euo pipefail
[ $# -ge 3 ] || { echo "usage: bash scripts/release/signed.sh true|false OUT COMMAND..." >&2; exit 2; }
release="$1"
mkdir -p "$2"
out="$(cd "$2" && pwd)"
shift 2
if command -v cygpath >/dev/null; then out="$(cygpath -m "$out")"; fi
trap 'rm -f "$out/key"' EXIT
if [ "$release" = true ]; then
  [ -n "${KEY:-}" ] && [ -n "${PASSWORD:-}" ] || { echo "signed: a release needs the secrets TAURI_SIGNING_PRIVATE_KEY and TAURI_SIGNING_PRIVATE_KEY_PASSWORD" >&2; exit 1; }
  (umask 077 && printf '%s' "$KEY" > "$out/key")
  password="$PASSWORD"
else
  set -- "$@" --config "$(bash "$(dirname "$0")/updater-key.sh" "$out")"
  password=test
fi
env -u KEY -u PASSWORD TAURI_SIGNING_PRIVATE_KEY="$out/key" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$password" "$@"
