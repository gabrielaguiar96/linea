#!/bin/sh
# mac-signing.sh MODE: whether this machine may sign the Mac's release the way the repository says (its variable
# LINEA_MAC_SIGNING). Nothing is guessed from the secrets that happen to be there: a release never goes out signed in
# another way than the one chosen.
#   adhoc: no Apple secret at all.
#   developer-id: all six, and the key's file for the notarization (APPLE_API_KEY_PATH, for the next steps).
set -eu
SECRETS="APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_P8"
fail() { echo "mac-signing: $1" >&2; exit 1; }
given() { eval "test -n \"\${$1:-}\""; }

case "${1:-}" in
  adhoc)
    for name in $SECRETS; do ! given "$name" || fail "adhoc, and $name is set"; done
    ;;
  developer-id)
    for name in $SECRETS; do given "$name" || fail "developer-id needs $name"; done
    key="${RUNNER_TEMP:?}/AuthKey.p8"
    (umask 077 && printf '%s\n' "$APPLE_API_KEY_P8" > "$key")
    echo "APPLE_API_KEY_PATH=$key" >> "${GITHUB_ENV:?}"
    ;;
  *) fail "set the repository variable LINEA_MAC_SIGNING to adhoc or developer-id" ;;
esac
