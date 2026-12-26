#!/bin/sh
# Runs COMMAND with what signs it as LINEA_MAC_SIGNING says, and leaves nothing of it behind. `developer-id`: Apple's secrets,
# the notarization's key in a file (APPLE_API_KEY_PATH), as the bundler and notarytool want it. Any other: none of them, not
# even empty, which is how GitHub gives one that does not exist and the bundler takes for a certificate.
# Usage: sh scripts/release/with-apple.sh COMMAND...
set -eu
[ $# -ge 1 ] || { echo "usage: sh scripts/release/with-apple.sh COMMAND..." >&2; exit 2; }
if [ "${LINEA_MAC_SIGNING:-adhoc}" != developer-id ]; then
  exec env -u APPLE_CERTIFICATE -u APPLE_CERTIFICATE_PASSWORD -u APPLE_SIGNING_IDENTITY -u APPLE_API_ISSUER -u APPLE_API_KEY -u APPLE_API_KEY_P8 "$@"
fi
KEYS="$(mktemp -d)"
trap 'find "$KEYS" -delete' EXIT
(umask 077 && printf '%s\n' "$APPLE_API_KEY_P8" > "$KEYS/key.p8")
env -u APPLE_API_KEY_P8 APPLE_API_KEY_PATH="$KEYS/key.p8" "$@"
