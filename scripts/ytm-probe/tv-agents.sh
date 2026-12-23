#!/usr/bin/env bash
# Which user agents get a sign-in code from YouTube's TV page in this webview (all at once).
export LINEA_PROBE_SURFACE=tv LINEA_PROBE_CHECK=tv-code
run() { LINEA_PROBE_AGENT="$2" timeout 80 bash scripts/ytm-probe/run.sh "out/tv-$1" | grep '"check"' | sed "s/^/$1 /" | cut -c1-1500; }
run ps4 "Mozilla/5.0 (PlayStation; PlayStation 4/12.00) AppleWebKit/605.1.15 (KHTML, like Gecko)" &
run tizen "Mozilla/5.0 (SMART-TV; Linux; Tizen 5.0) AppleWebKit/537.36 (KHTML, like Gecko) Version/5.0 TV Safari/537.36" &
run webos "Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/108.0.5359.211 Safari/537.36 WebAppManager" &
run cobalt "Mozilla/5.0 (Linux; Android 12) Cobalt/25.lts.30.1034943-gold (unlike Gecko) v8/8.8.278.8-jit gles Starboard/16, Google_ATV_boreal_2022/12 (Google, Chromecast) com.google.android.youtube.tv/5.30" &
wait
