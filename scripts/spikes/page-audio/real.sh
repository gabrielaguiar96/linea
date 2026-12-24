#!/usr/bin/env sh
# SPIKE: a run with the real YouTube Music, signed out, in a browser profile of its own, off the caller's terminal (ads take
# minutes and the machine is shared).  sh scripts/spikes/page-audio/real.sh PORT DIR NAME LIMIT_S STEP…   → DIR/NAME.log, .json
set -eu
export SPIKE_PORT="$1"
DIR="$2" NAME="$3" LIMIT="$4"
shift 4
export XDG_DATA_HOME="$DIR/profile-$SPIKE_PORT/data" XDG_CACHE_HOME="$DIR/profile-$SPIKE_PORT/cache"
mkdir -p "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
nohup setsid timeout "$LIMIT" sh "$(dirname "$0")/run.sh" real "$DIR/$NAME.json" "$@" > "$DIR/$NAME.log" 2>&1 < /dev/null 9>&- &
echo "started $!"
