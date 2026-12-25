#!/bin/sh
# Fails when a release binary holds a text of the control build or of a test seam (AGENTS.md, rule 5). The texts are in
# forbidden-strings.txt, one per line, the only list: ci.yml and ui.yml run this on the plain release build, and each
# verify-* script on the binary inside its package.
# With --present it fails when a control build does not hold one of them: a name that changed is caught there, and not
# taken for one the release does not have.
# Usage: sh scripts/release/guard.sh [--present] FILE...
set -eu
LIST="$(cd "$(dirname "$0")" && pwd)/forbidden-strings.txt"
present=
if [ "${1:-}" = --present ]; then
  present=1
  shift
fi
[ $# -gt 0 ] || { echo "usage: sh scripts/release/guard.sh [--present] FILE..." >&2; exit 2; }
status=0
for file in "$@"; do
  [ -s "$file" ] || { echo "guard: no file $file" >&2; exit 2; }
done
# (tr: a Windows checkout may give the list CRLF.)
texts="$(tr -d '\r' < "$LIST" | grep .)"
if [ -n "$present" ]; then
  # Not in every control build: the gate's (a feature of its own), and those compiled on the Mac alone.
  texts="$(echo "$texts" | grep -v -x -F attach-gate-record)"
  [ "$(uname)" = Darwin ] || texts="$(echo "$texts" | grep -v -x -E 'LINEA_(BACKGROUND|YTMUSIC_STORED|MEDIAREMOTE_DIR|CRISPASR_BIN)')"
fi
while IFS= read -r text; do
  for file in "$@"; do
    if LC_ALL=C grep -a -q -F -e "$text" "$file"; then found=1; else found=; fi
    [ "$found" != "$present" ] || continue
    echo "guard: $text ${present:+not }in $file" >&2
    status=1
  done
done <<TEXTS
$texts
TEXTS
exit $status
