#!/usr/bin/env bash
# The owner's, on their own Mac, once they have an Apple Developer account: what signs the Mac's releases, given to the
# repository's secrets. Nothing secret is printed.
#   bash scripts/release/owner-apple.sh request
#       makes a private key, and the request to upload at https://developer.apple.com/account/resources/certificates/add
#       ("Developer ID Application"), which gives a .cer back.
#   bash scripts/release/owner-apple.sh keep CER P8 KEY_ID ISSUER_ID
#       CER: that certificate. P8, KEY_ID and ISSUER_ID: a team key made at https://appstoreconnect.apple.com/access/integrations/api
#       with the "Developer" access, whose .p8 can be downloaded only once.
# Env: LINEA_APPLE_DIR: where the key is kept (~/linea-apple).
set -euo pipefail
REPO="${GH_REPO:-gabrielaguiar96/linea}"
dir="${LINEA_APPLE_DIR:-$HOME/linea-apple}"
key="$dir/developer-id.key"
request="$dir/developer-id.certSigningRequest"
fail() { echo "owner-apple: $1" >&2; exit 1; }
usage() { echo "usage: bash scripts/release/owner-apple.sh request | keep CER P8 KEY_ID ISSUER_ID" >&2; exit 2; }
umask 077

case "${1:-}" in
  request)
    [ $# -eq 1 ] || usage
    # The certificate is of this key only: another one here would leave it with none.
    [ ! -e "$key" ] || fail "there is a key in $dir already; nothing was changed"
    mkdir -p "$dir"
    openssl genrsa -out "$key" 2048 2>/dev/null
    openssl req -new -key "$key" -subj "/CN=Linea" -out "$request"
    echo "$request"
    ;;
  keep)
    [ $# -eq 5 ] || usage
    cer="$2" p8="$3" id="$4" issuer="$5"
    [ -s "$key" ] || fail "no key in $dir: request first"
    grep -q "BEGIN PRIVATE KEY" "$p8" || fail "$p8 is not the key App Store Connect gives (.p8)"
    [[ "$id" =~ ^[A-Z0-9]{10}$ ]] || fail "$id is not a key's id"
    [[ "$issuer" =~ ^[0-9a-f-]{36}$ ]] || fail "$issuer is not an issuer's id"
    work="$(mktemp -d)"
    trap 'find "$work" -delete' EXIT
    openssl x509 -inform DER -in "$cer" -out "$work/certificate.pem" 2>/dev/null || fail "$cer is not a certificate"
    [ "$(openssl x509 -in "$work/certificate.pem" -noout -pubkey)" = "$(openssl rsa -in "$key" -pubout 2>/dev/null)" ] || fail "$cer is not of the key in $dir"
    identity="$(openssl x509 -in "$work/certificate.pem" -noout -subject -nameopt multiline,utf8,-esc_msb | sed -n 's/^ *commonName *= //p')"
    case "$identity" in "Developer ID Application: "*) ;; *) fail "it is a certificate for \"$identity\", not a Developer ID Application" ;; esac
    # With the one it hangs from, which a CI machine may not have.
    curl -fsSL https://www.apple.com/certificateauthority/DeveloperIDG2CA.cer -o "$work/apple.cer" || fail "Apple's own certificate did not come"
    openssl x509 -inform DER -in "$work/apple.cer" -out "$work/apple.pem"
    openssl rand -hex 24 | tr -d '\n' > "$work/password"
    # (The system's: a newer OpenSSL's file is one `security` cannot read.)
    /usr/bin/openssl pkcs12 -export -inkey "$key" -in "$work/certificate.pem" -certfile "$work/apple.pem" -out "$work/certificate.p12" -passout "file:$work/password"

    base64 -i "$work/certificate.p12" | gh secret set APPLE_CERTIFICATE -R "$REPO"
    gh secret set APPLE_CERTIFICATE_PASSWORD -R "$REPO" < "$work/password"
    printf '%s' "$identity" | gh secret set APPLE_SIGNING_IDENTITY -R "$REPO"
    printf '%s' "$issuer" | gh secret set APPLE_API_ISSUER -R "$REPO"
    printf '%s' "$id" | gh secret set APPLE_API_KEY -R "$REPO"
    gh secret set APPLE_API_KEY_P8 -R "$REPO" < "$p8"
    gh variable set LINEA_MAC_SIGNING -R "$REPO" --body developer-id
    echo "The Mac's releases of $REPO are signed with the Developer ID from now on. Keep a copy of $dir and of $p8 off this computer."
    ;;
  *) usage ;;
esac
