#!/bin/sh
# mac-signing.sh MODE: whether this machine may sign the Mac's release the way the repository says (its variable
# LINEA_MAC_SIGNING). Nothing is guessed from the secrets that happen to be there: a release never goes out signed in
# another way than the one chosen. The steps after it have the mode in LINEA_MAC_SIGNING.
#   adhoc: no Apple secret at all.
#   developer-id: all of them: the certificate that signs, and the key that has Apple look at it (the notarization).
set -eu
SECRETS="APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_P8"
fail() { echo "mac-signing: $1" >&2; exit 1; }
given() { eval "test -n \"\${$1:-}\""; }

case "${1:-}" in
  adhoc)
    for name in $SECRETS; do ! given "$name" || fail "adhoc, and $name is set"; done
    ;;
  developer-id)
    for name in $SECRETS; do given "$name" || fail "developer-id, and $name is not set"; done
    ;;
  *) fail "set the repository variable LINEA_MAC_SIGNING to adhoc or developer-id" ;;
esac
echo "LINEA_MAC_SIGNING=$1" >> "$GITHUB_ENV"
