#!/usr/bin/env sh
# SPIKE: what pulling costs, by the size of the block, with a rehearsal playing.   sh scripts/spikes/page-audio/bulk.sh OUT_DIR
SPIKE_PORT=19340 timeout 100 sh "$(dirname "$0")/run.sh" rehearse "$1/bulk.json" choose:rehearsal-1:60 until:5:25 bulk:4:65536 bulk:4:262144 bulk:4:1048576 bulk:4:4194304 bulk:4:262144 sleep:1 > "$1/bulk.log" 2>&1
grep -E "bulk|failed|rror" "$1/bulk.log" | cut -c1-400
