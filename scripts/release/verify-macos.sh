#!/bin/sh
# What a macOS package must be, looked at without opening the app: signed, whole, with its helpers inside and able to run,
# for macOS 15 on any Apple Silicon, and with nothing of the control build. With LINEA_MAC_SIGNING=developer-id, also that
# macOS opens it with no complaint: signed by the owner, and looked at by Apple.
# Usage: sh scripts/release/verify-macos.sh APP [DMG]
set -eu
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
[ $# -ge 1 ] && [ $# -le 2 ] || { echo "usage: sh scripts/release/verify-macos.sh APP [DMG]" >&2; exit 2; }
MOUNT=
fail() { echo "verify-macos: $*" >&2; exit 1; }
# The hash its signature gives the whole app: the executable, and every other file through it.
sealed() { codesign -dvvv "$1" 2>&1 | grep '^CDHash=' || fail "no hash in the signature of $1"; }
# `opens KIND THING [CONTEXT...]`: Apple's word on it is in it, and the Gatekeeper takes it.
opens() {
  kind="$1" thing="$2"
  shift 2
  xcrun stapler validate "$thing" >&2 || fail "Apple's word is not in $thing"
  said="$(spctl -a -vv -t "$kind" "$@" "$thing" 2>&1)" || fail "the Gatekeeper does not take $thing: $said"
  echo "$said" | grep -qx 'source=Notarized Developer ID' || fail "the Gatekeeper takes $thing, but not by Apple's word: $said"
}
leave() { [ -z "$MOUNT" ] || hdiutil detach -quiet "$MOUNT" || true; }
trap leave EXIT
[ -d "$1" ] || fail "no app at $1"
# Whole paths: the system's perl loads no framework from a relative one.
APP="$(cd "$1" && pwd)"
DMG="${2:-}"

look() {
  app="$1"
  contents="$app/Contents"
  linea="$contents/MacOS/linea"
  crispasr="$contents/MacOS/crispasr"
  framework="$contents/Frameworks/MediaRemoteAdapter.framework"
  script="$contents/Resources/mediaremote-adapter.pl"

  codesign --verify --deep --strict --verbose=2 "$app" || fail "the signature does not hold"
  for signed in "$linea" "$crispasr" "$framework"; do
    codesign -d "$signed" 2>/dev/null || fail "not signed: $signed"
  done

  if [ "${LINEA_MAC_SIGNING:-adhoc}" = developer-id ]; then
    for signed in "$linea" "$crispasr" "$framework"; do
      codesign -dvv "$signed" 2>&1 | grep -q '^Authority=Developer ID Application: ' || fail "not signed with the Developer ID: $signed"
    done
    for binary in "$linea" "$crispasr"; do
      codesign -dvv "$binary" 2>&1 | grep -q 'flags=.*runtime' || fail "not of the hardened runtime: $binary"
    done
    opens exec "$app"
  fi

  "$crispasr" --help >/dev/null 2>&1 || fail "crispasr does not run"
  # What it says is what plays on this machine (null with nothing): never shown.
  /usr/bin/perl "$script" "$framework" get --no-artwork >/dev/null || fail "the mediaremote-adapter does not run"
  # A library of the machine that built it (Homebrew's) would be missing on the person's.
  for binary in "$linea" "$crispasr"; do
    if otool -L "$binary" | tail -n +2 | grep -v -E '^[[:space:]]+(/usr/lib/|/System/Library/)' >&2; then
      fail "$binary links a library that macOS does not ship (above)"
    fi
  done

  # Asking for Spotify's volume: the hardened runtime needs the entitlement, and macOS a text, in the person's language.
  codesign -d --entitlements - --xml "$linea" 2>/dev/null | plutil -extract 'com\.apple\.security\.automation\.apple-events' raw - | grep -qx true ||
    fail "the app may not ask to control another"
  for language in en pt-BR; do
    [ -n "$(plutil -extract NSAppleEventsUsageDescription raw "$contents/Resources/$language.lproj/InfoPlist.strings")" ] ||
      fail "macOS has nothing to say in $language as it asks"
  done
  [ -n "$(plutil -extract NSAppleEventsUsageDescription raw "$contents/Info.plist")" ] || fail "macOS has nothing to say as it asks"

  sh "$HERE/guard.sh" "$linea"

  for binary in "$linea" "$crispasr" "$framework/MediaRemoteAdapter"; do
    [ "$(lipo -archs "$binary" | tr ' ' '\n' | grep -c '^arm64$')" = 1 ] || fail "no arm64 in $binary"
    minos="$(otool -arch arm64 -l "$binary" | awk '$1 == "minos" { print $2; exit }')"
    case "$minos" in
      11.*|12.*|13.*|14.*|15.0) ;;
      *) fail "$binary needs macOS ${minos:-unknown}, past 15.0" ;;
    esac
  done

  for notice in LICENSE THIRD_PARTY.md; do
    cmp -s "$ROOT/$notice" "$contents/Resources/$notice" || fail "no $notice of this tree in Resources"
  done

  version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ROOT/src-tauri/Cargo.toml" | head -n 1)"
  for pair in CFBundleIdentifier=app.linea.desktop LSMinimumSystemVersion=15.0 "CFBundleShortVersionString=$version"; do
    is="$(plutil -extract "${pair%%=*}" raw "$contents/Info.plist")"
    [ "$is" = "${pair#*=}" ] || fail "${pair%%=*} is $is, not ${pair#*=}"
  done
}

look "$APP"
if [ -n "$DMG" ]; then
  [ "${LINEA_MAC_SIGNING:-adhoc}" != developer-id ] || opens open "$DMG" --context context:primary-signature
  MOUNT="$(mktemp -d)"
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$MOUNT" "$DMG" || { MOUNT=; fail "the .dmg does not mount"; }
  look "$MOUNT/$(basename "$APP")"
  [ "$(sealed "$APP")" = "$(sealed "$MOUNT/$(basename "$APP")")" ] || fail "the .dmg holds another app"
  [ "$(readlink "$MOUNT/Applications")" = /Applications ] || fail "no Applications to drag it to, in the .dmg"
  # The window it opens in: laid out, over the drawing in both its sizes.
  [ -s "$MOUNT/.DS_Store" ] || fail "the .dmg's window is laid out by nobody"
  [ "$(tiffutil -info "$MOUNT/.background.tiff" 2>/dev/null | grep -c 'Image Width')" = 2 ] || fail "no drawing under the .dmg's icons, or not in two sizes"
fi
# What the installed app takes to replace itself (made when the build is given a key).
if [ -f "$APP.tar.gz" ]; then
  UNPACKED="$(mktemp -d)"
  tar -xzf "$APP.tar.gz" -C "$UNPACKED"
  look "$UNPACKED/$(basename "$APP")"
  [ "$(sealed "$APP")" = "$(sealed "$UNPACKED/$(basename "$APP")")" ] || fail "the .app.tar.gz holds another app"
  find "$UNPACKED" -delete
fi
du -sh "$APP" "$APP/Contents/MacOS/linea" "$APP/Contents/MacOS/crispasr" ${DMG:+"$DMG"}
echo "verify-macos: ok"
