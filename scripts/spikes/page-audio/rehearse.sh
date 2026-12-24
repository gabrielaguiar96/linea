#!/usr/bin/env sh
# SPIKE: all the rehearsals at once, each in its own app and ports.  sh scripts/spikes/page-audio/rehearse.sh OUT_DIR
set -eu
OUT="$1"
mkdir -p "$OUT"
one() { SPIKE_PORT="$1" timeout 90 sh "$(dirname "$0")/run.sh" rehearse "$OUT/r$2.json" "choose:rehearsal-$2:60" "until:$3:25" sleep:2 > "$OUT/r$2.log" 2>&1 || echo "rehearsal $2 failed" >> "$OUT/r$2.log"; }
one 19310 1 5 & one 19312 2 5 & one 19314 3 5 & wait
one 19316 4 5 & one 19318 5 5 & wait
one 19340 6 5 & one 19342 7 5 & one 19350 8 5 & wait
