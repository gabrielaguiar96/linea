#!/usr/bin/env sh
# SPIKE: one rehearsal.   sh scripts/spikes/page-audio/rehearse-one.sh OUT_DIR PORT N
SPIKE_PORT="$2" timeout 90 sh "$(dirname "$0")/run.sh" rehearse "$1/r$3.json" "choose:rehearsal-$3:60" until:5:25 sleep:2 > "$1/r$3.log" 2>&1 || echo "rehearsal $3 failed" >> "$1/r$3.log"
