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
    # (An elliptic curve's: the certificate's own key, in the same folder, is not.)
    openssl pkey -in "$p8" -noout -text 2>/dev/null | grep -q "ASN1 OID: prime256v1" || fail "$p8 is not the key App Store Connect gives (.p8)"
    [[ "$id" =~ ^[A-Z0-9]{10}$ ]] || fail "$id is not a key's id"
    [[ "$issuer" =~ ^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$ ]] || fail "$issuer is not an issuer's id"
    work="$(mktemp -d)"
    trap 'find "$work" -delete' EXIT
    openssl x509 -inform DER -in "$cer" -out "$work/certificate.pem" 2>/dev/null || fail "$cer is not a certificate"
    [ "$(openssl x509 -in "$work/certificate.pem" -noout -pubkey)" = "$(openssl rsa -in "$key" -pubout 2>/dev/null)" ] || fail "$cer is not of the key in $dir"
    identity="$(openssl x509 -in "$work/certificate.pem" -noout -subject -nameopt multiline,utf8,-esc_msb | sed -n 's/^ *commonName *= //p')"
    case "$identity" in "Developer ID Application: "*) ;; *) fail "it is a certificate for \"$identity\", not a Developer ID Application" ;; esac
    # With the one it hangs from, which a CI machine may not have.
    curl -fsSL https://www.apple.com/certificateauthority/DeveloperIDG2CA.cer -o "$work/apple.cer" || fail "Apple's own certificate did not come"
    openssl x509 -inform DER -in "$work/apple.cer" -out "$work/apple.pem"
    openssl verify -partial_chain -CAfile "$work/apple.pem" "$work/certificate.pem" >/dev/null 2>&1 || fail "$cer is not given by Apple's Developer ID authority (G2)"
    # Asked now, and not at the first release: Apple takes the key, and the repository takes the secrets.
    xcrun notarytool history --key "$p8" --key-id "$id" --issuer "$issuer" >/dev/null || fail "Apple does not take that key (above): is it a team's key, and are its two ids right?"
    gh secret list -R "$REPO" >/dev/null || fail "gh has no access to the secrets of $REPO; nothing was changed"
    openssl rand -hex 24 | tr -d '\n' > "$work/password"
    # (The system's: a newer OpenSSL's file is one `security` cannot read.)
    /usr/bin/openssl pkcs12 -export -inkey "$key" -in "$work/certificate.pem" -certfile "$work/apple.pem" -out "$work/certificate.p12" -passout "file:$work/password"

    halfway() { echo "owner-apple: stopped halfway, and $REPO makes no release of the Mac's until this is run again" >&2; }
    trap halfway ERR
    /usr/bin/base64 < "$work/certificate.p12" | gh secret set APPLE_CERTIFICATE -R "$REPO"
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
