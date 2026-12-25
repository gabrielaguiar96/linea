#!/bin/sh
# Fails when a release binary holds a text of the control build or of a test seam (AGENTS.md, rule 5). The texts are in
# forbidden-strings.txt, one per line, the only list: ci.yml runs this on the plain release build, and each verify-*
# script on the binary inside its package.
# Usage: sh scripts/release/guard.sh FILE...
set -eu
LIST="$(cd "$(dirname "$0")" && pwd)/forbidden-strings.txt"
[ $# -gt 0 ] || { echo "usage: sh scripts/release/guard.sh FILE..." >&2; exit 2; }
status=0
for file in "$@"; do
  [ -s "$file" ] || { echo "guard: no file $file" >&2; exit 2; }
done
# (tr: a Windows checkout may give the list CRLF.)
texts="$(tr -d '\r' < "$LIST" | grep .)"
while IFS= read -r text; do
  for file in "$@"; do
    if LC_ALL=C grep -a -q -F -e "$text" "$file"; then
      echo "guard: $text in $file" >&2
      status=1
    fi
  done
done <<TEXTS
$texts
TEXTS
exit $status
