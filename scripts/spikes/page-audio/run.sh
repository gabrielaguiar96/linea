#!/usr/bin/env sh
# SPIKE (docs/spikes/ytmusic/audio-da-pagina.md). Linux, under Xvfb and with no sound, as every other run of the app.
#   sh scripts/spikes/page-audio/run.sh rehearse|real OUT.json STEP…
# Build first: cargo build -p linea --features control,tauri/custom-protocol
#              cargo build --release -p linea-sync --example page_audio
# LINEA_SPIKE_YTDLP: the yt-dlp of the `ref` step. The ports: SPIKE_PORT and the one after it.
set -eu
cd "$(dirname "$0")/../../.."
KIND="$1"; shift
PORT="${SPIKE_PORT:-19310}"
FAKE="http://127.0.0.1:$((PORT + 1))"
bun scripts/spikes/page-audio/serve.ts "$((PORT + 1))" &
SERVER=$!
trap 'kill $SERVER 2>/dev/null || true' EXIT
trap 'exit 143' TERM INT HUP
until curl -s -o /dev/null "$FAKE/"; do kill -0 $SERVER; sleep 0.2; done
if [ "$KIND" = rehearse ]; then
  export LINEA_YTMUSIC_URL="$FAKE" LINEA_SPIKE_REHEARSAL=1
fi
export LINEA_CONTROL_PORT="$PORT" LINEA_LRCLIB_URL="$FAKE" LINEA_NETEASE_URL="$FAKE" LINEA_INNERTUBE_URL="$FAKE" LINEA_SYNC_OFFLINE=1
export LINEA_SPIKE_PAGE_SCRIPT="$PWD/scripts/spikes/page-audio/observe.js"
sh scripts/headless/run-linux.sh "bun scripts/spikes/page-audio/run.ts $*"
