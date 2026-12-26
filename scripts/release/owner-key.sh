#!/usr/bin/env bash
# The owner runs it once, on their own machine and in their own terminal: makes the pair of keys that signs Linea's new
# versions, proves that the password opens it, and gives the private half and the password to the repository's secrets, which
# only release.yml reads. The private half and the password are never printed. What is left to do is said at the end.
#   bash scripts/release/owner-key.sh [FOLDER]   (FOLDER: where the pair is kept; ~/linea-updater-key)
set -euo pipefail
REPO="${GH_REPO:-gabrielaguiar96/linea}"
dir="${1:-$HOME/linea-updater-key}"
key="$dir/linea-updater.key"
cd "$(dirname "$0")/../.."
fail() { echo "owner-key: $1" >&2; exit 1; }
# A second pair would leave every installed Linea trusting the first, with no way to a new version.
[ ! -e "$key" ] || fail "there is a key in $dir already; nothing was changed"
secrets="$(gh secret list -R "$REPO")" || fail "gh has no access to the secrets of $REPO; nothing was changed"
case "$secrets" in *TAURI_SIGNING_PRIVATE_KEY*) fail "$REPO has a key already; nothing was changed" ;; esac

IFS= read -r -s -p "A password for the key (12 characters or more): " password; echo
[ "${#password}" -ge 12 ] || fail "too short; nothing was changed"
IFS= read -r -s -p "Again: " again; echo
[ "$password" = "$again" ] || fail "they are not the same; nothing was changed"

umask 077
mkdir -p "$dir"
bunx tauri signer generate --ci -p "$password" -w "$key" >/dev/null 2>&1 || fail "the key was not made"
[ -s "$key" ] && [ -s "$key.pub" ] || fail "the key was not made"
probe="$(mktemp)"
echo linea > "$probe"
opens() { TAURI_SIGNING_PRIVATE_KEY_PASSWORD="$1" bunx tauri signer sign -f "$key" "$probe" >/dev/null 2>&1; }
opens "$password" || fail "the password does not open the key in $dir; put that folder away and run this again"
if opens "not-$password"; then fail "the key in $dir opens with any password; put that folder away and run this again"; fi

gh secret set TAURI_SIGNING_PRIVATE_KEY -R "$REPO" < "$key"
printf '%s' "$password" | gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD -R "$REPO"
gh variable set LINEA_MAC_SIGNING -R "$REPO" --body adhoc

cat <<END

Done. The secrets are in $REPO, and its Mac releases are signed ad hoc.
1. Keep a copy of $dir, and the password, somewhere that is not this computer: without them no installed Linea can ever
   be given a new version.
2. This is the public half, which goes in tauri.conf.json. It is no secret:

$(cat "$key.pub")
END
