#!/bin/sh
# Signs the .dmg with the Developer ID, has Apple look at it, and puts Apple's word in it: opened from a browser's download,
# macOS does not refuse it, even with no network. (The bundler does the same to the .app inside, before.)
# Usage: sh scripts/release/with-apple.sh sh scripts/release/notarize-dmg.sh DMG
set -eu
[ $# -eq 1 ] || { echo "usage: sh scripts/release/notarize-dmg.sh DMG" >&2; exit 2; }
: "${APPLE_CERTIFICATE:?}" "${APPLE_CERTIFICATE_PASSWORD:?}" "${APPLE_SIGNING_IDENTITY:?}" "${APPLE_API_ISSUER:?}" "${APPLE_API_KEY:?}" "${APPLE_API_KEY_PATH:?}"
DMG="$1"
WORK="$(cd "$(mktemp -d)" && pwd -P)"
KEYCHAIN="$WORK/linea.keychain-db"
fail() { echo "notarize-dmg: $*" >&2; exit 1; }
leave() { security delete-keychain "$KEYCHAIN" >/dev/null 2>&1 || true; find "$WORK" -delete; }
trap leave EXIT

# A keychain of its own, gone at the end (which takes it out of the list too).
password="$(openssl rand -hex 16)"
(umask 077 && printf '%s' "$APPLE_CERTIFICATE" | base64 -d > "$WORK/certificate.p12")
security create-keychain -p "$password" "$KEYCHAIN"
security set-keychain-settings -t 3600 -u "$KEYCHAIN"
security unlock-keychain -p "$password" "$KEYCHAIN"
security import "$WORK/certificate.p12" -f pkcs12 -t agg -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign -k "$KEYCHAIN" >/dev/null
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$KEYCHAIN" >/dev/null
# (codesign finds the certificate's chain only in the keychains of the list.)
security list-keychains -d user | sed -e 's/^ *"//' -e 's/"$//' > "$WORK/list"
set --
while IFS= read -r one; do set -- "$@" "$one"; done < "$WORK/list"
security list-keychains -d user -s "$@" "$KEYCHAIN"
codesign --force --timestamp --sign "$APPLE_SIGNING_IDENTITY" --keychain "$KEYCHAIN" "$DMG"

asked() { xcrun notarytool "$@" --key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER"; }
asked submit "$DMG" --wait --output-format json > "$WORK/answer.json" || { cat "$WORK/answer.json" >&2; fail "Apple did not take it"; }
status="$(plutil -extract status raw "$WORK/answer.json" 2>/dev/null)" || { cat "$WORK/answer.json" >&2; fail "Apple's answer is not one it gives (above)"; }
if [ "$status" != Accepted ]; then
  asked log "$(plutil -extract id raw "$WORK/answer.json")" >&2 || true
  fail "Apple says $status (its reasons above)"
fi
# Its word may take some seconds to be where the stapler looks for it.
left=6
until xcrun stapler staple "$DMG"; do
  left=$((left - 1))
  [ "$left" -gt 0 ] || fail "Apple accepted it, and its word did not come"
  sleep "${LINEA_STAPLE_WAIT:-10}"
done
