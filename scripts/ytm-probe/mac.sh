#!/usr/bin/env bash
# The YouTube Music spike's measures on a Mac someone is using, out of sight and next to silent: the probe is
# never the active app, takes no click, is not in the Dock, plays at volume 1 of 100, and a watch
# (watch-app.m) kills it if its window is ever seen or in front. Its answers go to out/mac-gate/<name>/.
#   LINEA_PROBE_FRESH=1 LINEA_PROBE_ACCOUNT=0 bash scripts/ytm-probe/mac.sh <name> clear|under <parts>
# clear: a window at alpha 0. under: an opaque one below the wallpaper; with LINEA_PROBE_DRAW=1 it is drawn
# and recorded all the same. LINEA_PROBE_ACCOUNT=1 (the sign-in an earlier run left) or 0 is required: a run
# that finds the other ends at once. MEDIAREMOTE: the directory of scripts/macos/build-mediaremote-adapter.sh.
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
APP="$ROOT/target/debug/examples/ytm_probe"
TOOLS="$ROOT/out/mac-gate/.tools"
OUT="$ROOT/out/mac-gate/$1"
[ "$(uname -s)" = Darwin ] && [ -x "$APP" ] || { echo "mac.sh: macOS only, with the probe built"; exit 2; }
case "${LINEA_PROBE_ACCOUNT:-}" in 0 | 1) ;; *) echo "mac.sh: LINEA_PROBE_ACCOUNT is 0 or 1"; exit 2 ;; esac
[ ! -e "$OUT" ] || { echo "mac.sh: $OUT is there already"; exit 2; }
mkdir -p "$TOOLS" "$OUT"
[ "$TOOLS/rec" -nt "$ROOT/scripts/ytm-probe/rec.swift" ] || swiftc -suppress-warnings -O -o "$TOOLS/rec" "$ROOT/scripts/ytm-probe/rec.swift"
[ "$TOOLS/watch" -nt "$ROOT/scripts/ytm-probe/watch-app.m" ] || xcrun clang -fobjc-arc -framework AppKit "$ROOT/scripts/ytm-probe/watch-app.m" -o "$TOOLS/watch"
"$TOOLS/rec" check
: "${MEDIAREMOTE:?the directory of mediaremote-adapter}"
now() { /usr/bin/perl "$MEDIAREMOTE/mediaremote-adapter.pl" "$MEDIAREMOTE/MediaRemoteAdapter.framework" "$@"; }
if now get 2>/dev/null | grep -q '"playing" *: *true'; then echo "mac.sh: something is playing on this Mac"; exit 5; fi
WATCH= NOW=
end() {
  : > "$OUT/.over"
  [ -z "$WATCH" ] || wait "$WATCH" || echo "mac.sh: THE WATCH SAW IT"
  [ -z "$NOW" ] || kill "$NOW" 2>/dev/null || true
  pkill -f "$MEDIAREMOTE/MediaRemoteAdapter.framework stream" || true
  tail -n 2 "$OUT/watch.jsonl"
  cat "$OUT/now-playing.jsonl" 2>/dev/null || true
}
trap end EXIT
trap 'exit 130' INT TERM HUP
# Its stdin closes when this script says so, or dies: then the watch ends the probe too.
"$TOOLS/watch" "$APP" ${WATCH_ARGS:-} < <(while kill -0 $$ 2>/dev/null && [ ! -e "$OUT/.over" ]; do sleep 0.3; done) > "$OUT/watch.jsonl" & WATCH=$!
for _ in $(seq 100); do grep -q ready "$OUT/watch.jsonl" && break; sleep 0.1; done
grep -q ready "$OUT/watch.jsonl"
python3 "$ROOT/scripts/ytm-probe/now-playing.py" "$OUT/.pid" "$OUT/now-playing.jsonl" < <(exec /usr/bin/perl "$MEDIAREMOTE/mediaremote-adapter.pl" "$MEDIAREMOTE/MediaRemoteAdapter.framework" stream --no-diff 2>/dev/null) & NOW=$!
export LINEA_BACKGROUND=1 LINEA_PROBE_STAGE="$2" LINEA_PROBE_RUN="$3" LINEA_PROBE_OUT="$OUT/probe.jsonl" LINEA_PROBE_CMDS="$OUT/cmds" LINEA_PROBE_REC="$TOOLS/rec"
"$APP" > "$OUT/app.log" 2>&1 & PROBE=$!
echo "$PROBE" > "$OUT/.pid"
caffeinate -i -w "$PROBE" &
STATUS=0; wait "$PROBE" || STATUS=$?
echo "probe: exit $STATUS"
exit "$STATUS"
