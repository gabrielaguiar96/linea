#!/bin/sh
# mac-signing.sh MODE: whether this machine may sign the Mac's release the way the repository says (its variable
# LINEA_MAC_SIGNING). Nothing is guessed from the secrets that happen to be there: a release never goes out signed in
# another way than the one chosen.
#   adhoc: no Apple secret at all.
#   developer-id: not yet. The .dmg's notarization comes with the owner's Apple account (docs/plans/2026-12-14-fase1-empacotamento.md,
#     Task 8), and without it a release would go out signed by halves.
set -eu
SECRETS="APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_SIGNING_IDENTITY APPLE_API_ISSUER APPLE_API_KEY APPLE_API_KEY_P8"
fail() { echo "mac-signing: $1" >&2; exit 1; }
given() { eval "test -n \"\${$1:-}\""; }

case "${1:-}" in
  adhoc)
    for name in $SECRETS; do ! given "$name" || fail "adhoc, and $name is set"; done
    ;;
  developer-id) fail "developer-id waits for the notarization (Task 8 of the packaging plan)" ;;
  *) fail "set the repository variable LINEA_MAC_SIGNING to adhoc or developer-id" ;;
esac
