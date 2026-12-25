#!/bin/sh
# What a macOS release does once opened, with its own folders, as a person has it: it decides its first screen and finds its
# helpers inside the .app; a second copy of it, elsewhere on the disk (one in its .dmg, another in Applications), brings the
# first to the front and ends; and what one that was killed left behind stops nobody.
# It opens the app's window and changes what is in front: CI machines only.
# Usage: sh scripts/release/opens-macos.sh APP OUT   (OUT/release.txt: its log; OUT/release.png: the screen)
set -eu
[ $# -eq 2 ] || { echo "usage: sh scripts/release/opens-macos.sh APP OUT" >&2; exit 2; }
[ "${CI:-}" = true ] || { echo "opens-macos: it opens windows, so it runs only on a CI machine (CI=true)" >&2; exit 2; }
APP="$(cd "$1" && pwd)"
OUT="$(cd "$2" && pwd)"
ELSEWHERE="$(mktemp -d)"
unset LINEA_CONFIG_DIR LINEA_CACHE_DIR
pid=
fail() { echo "opens-macos: $*" >&2; screencapture -x "$OUT/release.png" || true; [ -z "$pid" ] || kill -KILL "$pid" 2>/dev/null || true; exit 1; }
front() { lsappinfo info -only pid "$(lsappinfo front)" | sed -n 's/.*pid"* *= *\([0-9]*\).*/\1/p' | head -n 1; }
running() { pgrep -x linea | wc -l | tr -d ' '; }
# `within SECONDS COMMAND...`: true as soon as it is.
within() { left=$(($1 * 4)); shift; until "$@"; do left=$((left - 1)); [ "$left" -gt 0 ] || return 1; sleep 0.25; done; }
first_in_front() { [ "$(front)" = "$pid" ]; }
first_behind() { [ -n "$(front)" ] && ! first_in_front; }
alone() { [ "$(running)" = 1 ]; }
told() { grep -c "a second start" "$OUT/release.txt" || true; }
told_again() { [ "$(told)" -gt "$before" ]; }
decided() { grep -q "first screen decided" "$OUT/release.txt"; }

[ "$(running)" = 0 ] || fail "a Linea runs here already"
ditto "$APP" "$ELSEWHERE/Linea.app"

"$APP/Contents/MacOS/linea" 2> "$OUT/release.txt" &
pid=$!
sleep 15
screencapture -x "$OUT/release.png"
kill -0 "$pid" || { cat "$OUT/release.txt"; fail "it ended by itself"; }
decided || fail "it never decided its first screen"

# By the system, as from the Finder, and run directly.
for how in open run; do
  open -a Finder
  within 10 first_behind || fail "the Finder did not come to the front"
  before="$(told)"
  if [ "$how" = open ]; then
    open -n "$ELSEWHERE/Linea.app"
  else
    # (An alarm of 15 s, which ends it if it stays.)
    perl -e 'alarm 15; exec @ARGV' "$ELSEWHERE/Linea.app/Contents/MacOS/linea" || fail "a second copy ($how) stays open, or fails ($?)"
  fi
  within 15 told_again || fail "the first was not told of a second copy ($how)"
  within 15 alone || fail "$(running) Lineas after a second copy ($how)"
  kill -0 "$pid" || fail "a second copy ($how) ended the first"
  within 10 first_in_front || fail "a second copy ($how) did not bring the first to the front: $(lsappinfo info -only name "$(lsappinfo front)")"
done

cat "$OUT/release.txt"
grep -F "mediaremote adapter: $APP/Contents/Frameworks/MediaRemoteAdapter.framework" "$OUT/release.txt" || fail "it does not use the adapter inside the .app"
! grep -E "no system source| ERROR |panicked" "$OUT/release.txt" || fail "its log has an error (above)"

# Killed, it leaves its place marked as taken: the next one opens all the same.
kill -KILL "$pid"
wait "$pid" 2>/dev/null || true
"$APP/Contents/MacOS/linea" 2> "$OUT/release.txt" &
pid=$!
within 30 decided || fail "after one that was killed, it does not open"
kill -TERM "$pid"
code=0
wait "$pid" || code=$?
pid=
[ "$code" = 143 ] || fail "asked to end, it ended with $code"
find "$ELSEWHERE" -delete
echo "opens-macos: ok"
