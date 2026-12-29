#!/bin/sh
# Capture the real floating window in each mode, on a Mac with a desktop (the CI machine): the app
# runs with the control endpoint, a fake track plays, the window is resized through the CLI, and
# the whole screen is captured, so the transparency and the shadow over the wallpaper show.
# On Linux it runs under the Xvfb that scripts/headless/run-linux.sh started (LINEA_HEADLESS_ONLY=1), and
# the screen is grabbed from that display: no compositor there, so no transparency, shadow or corners.
#
#   sh scripts/macos/capture-modes.sh <outDir>
#   LINEA_HEADLESS_ONLY=1 sh scripts/headless/run-linux.sh "sh scripts/macos/capture-modes.sh <outDir>"
# Needs: target/debug/linea built with `--features control,tauri/custom-protocol`.
set -eu
# It opens the app's window over the desktop and captures the screen: a CI machine (CI=true) runs it,
# a person only knowingly, with LINEA_ALLOW_WINDOWS=1 (AGENTS.md, rule 4). The third way in is the Linux
# runner's own Xvfb: LINEA_HEADLESS=1 with XVFB_DISPLAY equal to DISPLAY, a pair only run-linux.sh sets,
# once it started that server. A DISPLAY of a real desk is never enough, and a Mac never qualifies.
headless=
if [ "${LINEA_HEADLESS:-}" = "1" ] && [ "$(uname -s)" = "Linux" ] && [ -n "${XVFB_DISPLAY:-}" ] && [ "${XVFB_DISPLAY:-}" = "${DISPLAY:-}" ]; then
  headless=1
fi
if [ "${CI:-}" != "true" ] && [ "${LINEA_ALLOW_WINDOWS:-}" != "1" ] && [ -z "$headless" ]; then
  echo "capture-modes.sh opens the app's window and captures the screen: it runs in CI (CI=true) or with LINEA_ALLOW_WINDOWS=1" >&2
  exit 2
fi
OUT="${1:-shots}"
mkdir -p "$OUT"
# LINEA_SYNC_OFFLINE=1: the audio sync of the fake tracks never reaches YouTube (see AGENTS.md).
# Linea's player is the fake YouTube Music page (tests/media/ytmusic-fake.ts), signed out: nothing here reaches it.
# The search goes to a local YouTube Music (tests/media/youtube-fake.ts), so its captures need no
# network either; its pictures, in YouTube Music's shapes (a song's square art, a video's 16:9 frame),
# come from the fake too, through the app's own `data:` command.
# The lyrics come from a local LRCLIB and NetEase (tests/e2e/lyrics-fake.ts, `CAPTURE_TRACKS`) for the
# app's whole life, so the waits below measure the app, never the network (AGENTS.md).
export LINEA_CACHE_DIR="$(mktemp -d)" LINEA_CONFIG_DIR="$(mktemp -d)" LINEA_SYNC_OFFLINE=1
echo '{"onboarded":true}' >"$LINEA_CONFIG_DIR/settings.json" # not on the first opening (`src/onboarding/`)
export LINEA_YTMUSIC_URL=http://127.0.0.1:17916
export LINEA_INNERTUBE_URL=http://127.0.0.1:17914
export LINEA_LRCLIB_URL=http://127.0.0.1:17915 LINEA_NETEASE_URL=http://127.0.0.1:17915 LINEA_ITUNES_URL=http://127.0.0.1:17915
LAST=nothing
APP=
LOCALES=
SEARCH=
LYRICS=
PAGE=
TAB=
# The app goes first, then the fakes, then the app's fresh cache and config.
trap 'status=$?; [ "$status" = 0 ] || echo "capture-modes.sh: exit $status, after \"$LAST\" was captured" >&2; [ -z "$APP" ] || { kill "$APP" 2>/dev/null; wait "$APP" 2>/dev/null; } || true; [ -z "$SEARCH" ] || kill "$SEARCH" 2>/dev/null || true; [ -z "$LYRICS" ] || kill "$LYRICS" 2>/dev/null || true; [ -z "$PAGE" ] || kill "$PAGE" 2>/dev/null || true; [ -z "$TAB" ] || kill "$TAB" 2>/dev/null || true; rm -rf "$LINEA_CACHE_DIR" "$LINEA_CONFIG_DIR" "$LOCALES" || true' EXIT
# The Linux run shows the real window in Brazilian Portuguese: the app and its webview read the system language,
# which a machine without the pt_BR locale (a CI box) would not give. The locale is made for this run only,
# in a directory of its own (LOCPATH), so nothing is installed.
if [ -n "$headless" ]; then
  if ! locale -a 2>/dev/null | grep -qi '^pt_BR\.utf-\?8$'; then
    LOCALES="$(mktemp -d)"
    localedef -i pt_BR -f UTF-8 "$LOCALES/pt_BR.UTF-8" >/dev/null 2>&1 || true
    [ -d "$LOCALES/pt_BR.UTF-8" ] || { echo "could not make the pt_BR.UTF-8 locale (localedef)" >&2; exit 5; }
    export LOCPATH="$LOCALES"
  fi
  export LANG=pt_BR.UTF-8 LC_ALL=pt_BR.UTF-8 LANGUAGE=pt_BR:pt
fi
bun -e 'const { startYouTubeFake } = await import("./tests/media/youtube-fake.ts"); startYouTubeFake(17914); setInterval(() => {}, 1 << 30);' &
SEARCH=$!
bun -e 'const { startLrclibFake } = await import("./tests/media/lrclib-fake.ts"); const { CAPTURE_TRACKS } = await import("./tests/e2e/lyrics-fake.ts"); startLrclibFake(17915, CAPTURE_TRACKS); setInterval(() => {}, 1 << 30);' &
LYRICS=$!
bun -e 'const { startYtmusicFake } = await import("./tests/media/ytmusic-fake.ts"); startYtmusicFake(17916, {}, process.env.LINEA_INNERTUBE_URL); setInterval(() => {}, 1 << 30);' &
PAGE=$!
# The lyrics fake and the page answer before the app starts.
tries=0
until curl -sf -o /dev/null http://127.0.0.1:17916/; do
  tries=$((tries + 1)); [ $tries -gt 60 ] && { echo "the fake page did not start"; exit 3; }
  sleep 0.5
done
tries=0
until curl -sf -o /dev/null "http://127.0.0.1:17915/api/get?track_name=the%20cure&artist_name=Olivia%20Rodrigo"; do
  tries=$((tries + 1)); [ $tries -gt 60 ] && { echo "the lyrics fake did not start"; exit 3; }
  sleep 0.5
done
"${LINEA_APP_BIN:-./target/debug/linea}" > "$OUT/app.log" 2>&1 &
APP=$!
# A command that fails says so, with its answer: most calls below throw their output away, and `set -e` ends the
# script without a word. The loops that ask until it works silence it themselves (`2>/dev/null`).
ctl() {
  code=0
  answer=$(bun tools/linea-ctl.ts "$@") || code=$?
  [ -z "$answer" ] || printf '%s\n' "$answer"
  [ "$code" = 0 ] || echo "linea-ctl $*: exit $code: $answer" >&2
  return "$code"
}
tries=0
until ctl state >/dev/null 2>&1; do
  tries=$((tries + 1)); [ $tries -gt 120 ] && { echo "app did not start"; tail -30 "$OUT/app.log"; exit 3; }
  sleep 0.5
done

# macOS grabs the whole screen (the shadow and the desktop show). Linux grabs the Xvfb's display (1280 × 800,
# from run-linux.sh) and keeps the window's own rectangle: its size is the one the app reports (`ctl window`),
# its place is the one the X server reports (window-geometry.sh). No size or no place is a failure, never a
# whole-screen grab in its stead.
shoot() {
  sleep "${2:-2.5}"
  if [ "$(uname -s)" = "Linux" ]; then
    win=$(ctl window 2>/dev/null | tr -d ' \n')
    w=$(echo "$win" | sed -n 's/.*"width":\([0-9]*\).*/\1/p'); h=$(echo "$win" | sed -n 's/.*"height":\([0-9]*\).*/\1/p')
    [ -n "$w" ] && [ -n "$h" ] || { echo "capture $1: the app did not report its window size" >&2; exit 5; }
    at=$(sh scripts/headless/window-geometry.sh "$APP" "$w" "$h") || { echo "capture $1: the X server shows no ${w}x${h} window of the app" >&2; exit 5; }
    ffmpeg -y -loglevel error -draw_mouse 0 -f x11grab -video_size 1280x800 -i "$DISPLAY" -frames:v 1 -vf "crop=$w:$h:${at% *}:${at#* }" "$OUT/$1.png"
  else
    screencapture -x "$OUT/$1.png"
    # The window's size beside the page's at each shot (sizes.txt, in the artifact): a corner that looks
    # wrong is then told apart from a page laid out at another size than its window.
    { printf '%s window=' "$1"; ctl window 2>/dev/null | tr -d ' \n'; printf ' page='; ctl eval "innerWidth + 'x' + innerHeight + '@' + devicePixelRatio" 2>/dev/null | tr -d ' \n'; echo; } >> "$OUT/sizes.txt" || true
  fi
  LAST=$1
  echo "captured $1"
}
# The control server answers before the page has mounted (on a loaded CI Mac, seconds before): wait
# for the element the capture needs, so a click never lands on a page that is not there yet.
waitFor() {
  tries=0
  until ctl eval "String(!!document.querySelector('$1'))" 2>/dev/null | grep -q '"value": "true"'; do
    tries=$((tries + 1)); [ $tries -gt 120 ] && { echo "the page never showed $1"; tail -30 "$OUT/app.log"; exit 3; }
    sleep 0.5
  done
}

# The window at W × H (`ctl window`): the mini-player's size is the app's, never asked.
waitSize() {
  tries=0
  until out=$(ctl window 2>/dev/null) && echo "$out" | grep -Eq "\"width\": $1([^0-9.]|\$)" && echo "$out" | grep -Eq "\"height\": $2([^0-9.]|\$)"; do
    tries=$((tries + 1)); [ $tries -gt 120 ] && { echo "the window never got to $1x$2"; tail -30 "$OUT/app.log"; exit 3; }
    sleep 0.5
  done
}

waitFor "[data-action=homePlay] img"
tries=0
until ctl window 2>/dev/null | grep -q '"visible": true'; do
  tries=$((tries + 1)); [ $tries -gt 120 ] && { echo "the window never showed"; tail -30 "$OUT/app.log"; exit 3; }
  sleep 0.5
done
# Linea opens at its Home, whatever plays elsewhere.
waitSize 712 470
shoot home
# Another player's track takes the window from Home, and gone, it leaves "nothing playing": the mini-player at its
# smallest (320 × 252, `COMPACT_SIZES`).
ctl fake --title "the cure" --artist "Olivia Rodrigo" --duration 214000 --position 60000 >/dev/null
ctl wait --state found --timeout 10000 >/dev/null
waitSize 600 600
ctl fake --clear >/dev/null
waitSize 320 252
shoot idle 1
# The search over the idle screen: it takes the idle text's place (never drawn under it).
typeSearch() {
  ctl eval "(() => { const input = document.querySelector('[data-search-input]'); input.value = 'linea'; input.dispatchEvent(new Event('input', { bubbles: true })); return 'typed'; })()" >/dev/null
  ctl click "[data-action=search]" >/dev/null
  # The pictures come through the app's `data:` command: shoot once the first card has its picture.
  waitFor "[data-result-index] [data-thumb] img"
}
# The panel needs room: the window grows to 320 × 528 while it is open.
ctl click "[data-player-tab=search]" >/dev/null
waitSize 320 528
typeSearch
shoot idle-search
ctl click "[data-player-tab=search]" >/dev/null
waitSize 320 252
# A dark cover, then a light one: the lyrics must stay legible on both.
for track in "the cure|Olivia Rodrigo|dark" "Shake It Off|Taylor Swift|light"; do
  title="${track%%|*}"; rest="${track#*|}"; artist="${rest%%|*}"; tone="${rest#*|}"
  ctl fake --title "$title" --artist "$artist" --duration 214000 --position 60000 >/dev/null
  ctl wait --state found --timeout 10000 >/dev/null
  # From nothing playing (the first track), the mini-player gives the window back (600 × 600) before
  # it takes any other size: asked while still the mini-player, a size would be lost.
  waitSize 600 600
  ctl window --size 380x600 >/dev/null; shoot "column-$tone"
  ctl window --size 820x560 >/dev/null; shoot "wide-$tone"
  ctl window --size 420x70 >/dev/null; shoot "bar-$tone"
  ctl window --size 600x600 >/dev/null
done
# How the lines read, under them: Japanese, Chinese and Korean, in one column and in two. The screen needs fonts for them
# (Ubuntu: fonts-noto-cjk).
for track in "夜の海|リネア|ja" "城市的雨|林内亚|zh" "밤바람|리네아|ko"; do
  title="${track%%|*}"; rest="${track#*|}"; artist="${rest%%|*}"; lang="${rest#*|}"
  ctl fake --title "$title" --artist "$artist" --duration 214000 --position 33100 >/dev/null
  ctl wait --state found --timeout 10000 >/dev/null
  ctl action pause >/dev/null
  waitFor "[data-lyrics-scroller] [data-aux]"
  ctl window --size 380x600 >/dev/null; shoot "column-$lang"
  ctl window --size 820x560 >/dev/null; shoot "wide-$lang"
  ctl window --size 600x600 >/dev/null
done
# The regular window's bar (✕, —, the dock; 🔍): its search, as a person types it, in the lyrics'
# place, in one column and in two (where it owns the glass column and the cover darkens).
ctl fake --title "the cure" --artist "Olivia Rodrigo" --duration 214000 --position 60000 >/dev/null
ctl wait --state found --timeout 10000 >/dev/null
ctl window --size 380x600 >/dev/null
ctl click "[data-player-tab=search]" >/dev/null
typeSearch
shoot column-search
ctl window --size 810x520 >/dev/null; shoot wide-search
ctl click "[data-player-tab=search]" >/dev/null
# Lyrics without timing while the audio sync runs (the fixture's audio, given to the offline sync):
# the pill's label says "Syncing to the audio", with the step. The model is not on this machine, so the step
# is most likely "preparing the model"; whatever the pill says when it first shows the sync is shot.
# No pill is a failure of the capture, never a capture without it.
ctl fake --title "Linea sync fixture" --artist "Linea E2E" --duration 44000 --position 0 --paused --audio tests/media/fixtures/sync-fixture.m4a >/dev/null
ctl wait --state found --timeout 10000 >/dev/null
ctl window --size 380x600 >/dev/null
tries=0
until ctl eval "document.querySelector('[data-sync-status]')?.ariaLabel ?? ''" | grep -q -e "Sincronizando" -e "Syncing"; do
  tries=$((tries + 1)); [ $tries -gt 80 ] && { echo "no syncing pill"; tail -30 "$OUT/app.log"; exit 4; }
  sleep 0.25
done
shoot column-syncing 0.5
ctl window --size 810x520 >/dev/null; shoot wide-syncing 1
ctl window --size 600x600 >/dev/null
ctl fake --title "zzqx linea sem letra" --artist "Ninguém" --duration 180000 --position 0 >/dev/null
ctl wait --state not-found --timeout 10000 >/dev/null
waitSize 320 488
shoot nolyrics 3

# Linea's own player in its forms, reached by the window's buttons: the song's cover and the clip in one column, the clip in
# two (the search and the queue under it or beside it), and the bar. The runner's screen is 1024 × 768 with the window's left edge at
# 212 and its top at 46, under the Dock from about 712: no shot is wider than 812 (the clip's own first size would put
# the right of the panel off the screen) nor taller than 660. 760 × 423 is the narrowest with the clip beside, where the
# video is at its 480 × 270 minimum. The items carry the fake's pictures (its `i.ytimg.com`-shaped frames).
ctl fake --clear >/dev/null
waitSize 320 252
ctl player add --id lineaplong1 --title "Linea player long" --channel "Linea E2E" --duration 120000 --thumbnail "$LINEA_INNERTUBE_URL/vi/lineaplay01/hq720.jpg" --pair lineasong01 --pair-duration 20000 --pair-thumbnail "$LINEA_INNERTUBE_URL/yt3/lineasong01=w544-h544-l90-rj" >/dev/null
ctl player add --id lineaplay02 --title "Linea player two" --channel "Linea E2E" --duration 20000 --thumbnail "$LINEA_INNERTUBE_URL/vi/lineaplay02/hq720.jpg" >/dev/null
# The first item is a song with its clip, which starts with the song (the first choice) and goes on in the clip once asked
# for. The clip lasts 2 min, so each group of shots starts it again: every shot shows it playing, never its end.
playFirst() {
  ctl player play 0 >/dev/null
  ctl wait --player playing --timeout 30000 >/dev/null
  ctl wait --state found --timeout 10000 >/dev/null
}
# The screen named $1, with nothing on its way any more.
waitSurface() {
  tries=0
  until ctl eval "String(document.getElementById('linea').dataset.surface === '$1' && !document.querySelector('[data-form-moving]'))" 2>/dev/null | grep -q '"value": "true"'; do
    tries=$((tries + 1)); [ $tries -gt 120 ] && { echo "the window never showed $1"; tail -30 "$OUT/app.log"; exit 3; }
    sleep 0.5
  done
}
# The volume at rest and open, as under the pointer, at the sizes of its drawing (direction A, 2026-12-27).
shootVolume() {
  shoot "$1" 1.5
  ctl eval "(document.querySelector('[data-volume]').dispatchEvent(new PointerEvent('pointerenter')), '')" >/dev/null
  shoot "$1-open" 1
  ctl eval "(document.querySelector('[data-volume]').dispatchEvent(new PointerEvent('pointerleave')), '')" >/dev/null
}
playFirst
ctl volume 62 >/dev/null # of what plays: with nothing playing there is no volume to change
ctl click "[data-action=oneColumn]" >/dev/null
waitSize 600 600 # out of the mini-player, as above, and with nothing on its way
waitSurface column
ctl window --size 380x600 >/dev/null; shoot player-column
ctl window --size 348x360 >/dev/null; shootVolume player-volume-column
ctl click "[data-view=video]" >/dev/null
waitSurface immersive # at the size the app gives it there: 800 x 450, or what the screen holds
shoot player-video-immersive 3
shootVolume player-volume-video-immersive
ctl click "[data-player-tab=queue]" >/dev/null; shoot player-video-immersive-queue
ctl click "[data-player-tab=search]" >/dev/null
typeSearch
shoot player-video-immersive-search
ctl click "[data-player-tab=search]" >/dev/null
ctl window --size 640x360 >/dev/null; shoot player-video-immersive-640 1
ctl click "[data-action=lyricsOnVideo]" >/dev/null
waitSurface clipColumn # 600 x 716, or what the screen holds
shoot player-video-column 3
shootVolume player-volume-video-column
ctl click "[data-player-tab=queue]" >/dev/null; shoot player-video-column-queue
ctl click "[data-player-tab=search]" >/dev/null
typeSearch
shoot player-video-column-search
ctl click "[data-player-tab=search]" >/dev/null
ctl window --size 480x648 >/dev/null; shoot player-video-column-480 1
ctl click "[data-action=twoColumns]" >/dev/null
waitSurface youtube
playFirst
ctl window --size 760x423 >/dev/null; shoot player-video-760 3
ctl window --size 810x423 >/dev/null; shoot player-video
shootVolume player-volume-video
ctl click "[data-player-tab=queue]" >/dev/null; shoot player-video-queue
playFirst
ctl click "[data-player-tab=search]" >/dev/null
typeSearch
shoot player-video-search
ctl click "[data-player-tab=search]" >/dev/null
ctl click "[data-view=music]" >/dev/null
waitSurface wide
ctl window --size 810x520 >/dev/null; shoot player-music
ctl window --size 712x520 >/dev/null; shootVolume player-volume-wide
ctl click "[data-action=dock]" >/dev/null
waitSurface bar
shoot player-bar
ctl window --size 712x70 >/dev/null; shootVolume player-volume-bar
ctl player clear >/dev/null

# The strip, on the video of a tab that reports as the browser's extension does, with no browser there: a report is old in
# 1.5 s, so one goes every 500 ms for as long as the shot takes.
ctl fake --title "the cure" --artist "Olivia Rodrigo" --duration 214000 --position 30000 >/dev/null
ctl wait --state found --timeout 10000 >/dev/null
bun scripts/macos/report-tab.ts "the cure" "Olivia Rodrigo" 30000 &
TAB=$!
ctl wait --attached true --timeout 10000 >/dev/null
waitSize 320 72
waitSurface attached
shoot strip 1
kill "$TAB"; wait "$TAB" 2>/dev/null || true
TAB=
ctl wait --attached false --timeout 10000 >/dev/null
