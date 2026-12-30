#!/usr/bin/env sh
# Run a command against the Linea dev build, invisible and silent:
# - its own virtual display (Xvfb), so nothing appears on any screen;
# - its own D-Bus session, so desktop media widgets never see it, that starts nothing on demand
#   (session-bus.conf: no desktop portal, no accessibility bus);
# - no route to a sound server;
# - software rendering (Xvfb has no DRI3; GPU compositing renders black).
# The app is target/debug/linea built with the UI embedded and the control endpoint:
#   cargo build -p linea --features control,tauri/custom-protocol
#
#   sh scripts/headless/run-linux.sh "bun test tests/e2e"
#
# Env: LINEA_SHOT=<file.png> captures the virtual screen before exiting;
#      DISPLAY_NUM (default: the first free display, see xvfb.sh), LINEA_CONTROL_PORT (default 17900).
#      LINEA_E2E_RUNTIME_DIR=<dir> keeps the speech model and CrispASR there (its models/ and bin/
#      are linked into the fresh cache), so the sync e2e downloads them once, before the app starts
#      and timed apart (provision-sync-runtime.sh; needs the `transcribe` example built); everything
#      else, the words heard included, starts empty on every run.
#      LINEA_LRCLIB_URL, LINEA_NETEASE_URL reach the app (control builds read the lyric sources there),
#      and so do LINEA_INNERTUBE_URL (the YouTube Music search) and LINEA_YTMUSIC_URL (where the YouTube Music
#      page is: a local fake, tests/media/ytmusic-fake.ts; not given, a local address where nothing answers).
#      LINEA_ITUNES_URL (the covers) defaults to LINEA_LRCLIB_URL: the lyrics fake answers the cover searches
#      too (tests/media/lrclib-fake.ts).
#      LINEA_HEADLESS_WM=1 adds a window manager to the Xvfb (openbox, xvfb.sh).
#      LINEA_HEADLESS_WAYLAND=1 is a Wayland desktop in the place of the Xvfb (sway, sway.sh), which says of itself what
#      COSMIC does: the app and the command get its DISPLAY, WAYLAND_DISPLAY and SWAYSOCK. No LINEA_SHOT there, and not the
#      pair below.
#      LINEA_HEADLESS_ONLY=1 prepares the Xvfb, the D-Bus session and the environment and runs the command
#      without starting the app (scripts/macos/capture-modes.sh starts its own, after its fakes).
# The command gets LINEA_HEADLESS=1 and XVFB_DISPLAY (the same display as DISPLAY): only this script, once
# it has started its own Xvfb, sets the pair, and capture-modes.sh takes it as the proof of a virtual screen.
# The app runs with LINEA_SYNC_OFFLINE=1: the audio sync never reaches YouTube (see AGENTS.md). Only
# the real-YouTube e2e (tests/e2e/player-youtube.e2e.test.ts) passes LINEA_SYNC_OFFLINE=0, so the sync
# downloads the video's own audio with yt-dlp; any other value is refused.
# Audio goes nowhere: with no sound server, GST_PLUGIN_FEATURE_RANK drops every real sink (OpenAL and
# OSS4 too: they reach ALSA on their own), so the WebKitGTK `autoaudiosink` tries none and falls to
# `fakesink` (a real video plays, at the clock's pace, and nothing sounds).
# GST_DEBUG=autodetect:5,GST_ELEMENT_FACTORY:4 shows that choice in the app's log.
#      LINEA_HEADLESS_SOUND=1 gives the app a sound server of the run's own, whose one output leads nowhere, for the
#      suite that listens to it (sound.sh): still nothing sounds, and nothing of the computer's is reached.
#      LINEA_HEADLESS_SOUND=/sound/pulse is the same with a server that verify-linux-clean.sh has beside the container, at that
#      one address: no computer has its own there.
# The app's whole log goes to target/e2e-logs/ when the run fails, or is stopped, and with LINEA_KEEP_LOG=1 always.
# Its cache and its config (LINEA_CACHE_DIR, LINEA_CONFIG_DIR: settings, queue, API key) are fresh
# on every run and gone on exit, so nothing reaches the person's own.
# The command gets LINEA_APP_PID, the id of the process started (for an AppImage, its launcher; the
# app's own id is the state's `control.pid`).
# LINEA_APP_BIN runs another build of the app (a packaged one, with the control feature) instead of
# target/debug/linea. An .AppImage is run as the file it is, so that its runtime says to the app where it is
# (APPIMAGE), and unpacks itself instead of mounting (a container has no FUSE).
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
APP="${LINEA_APP_BIN:-$ROOT/target/debug/linea}"
[ "${LINEA_HEADLESS_ONLY:-}" = 1 ] || [ -x "$APP" ] || { echo "missing $APP (cargo build -p linea --features control,tauri/custom-protocol)" >&2; exit 2; }
case "$APP" in
  *.AppImage) export APPIMAGE_EXTRACT_AND_RUN=1 ;;
esac
LINEA_SYNC_OFFLINE="${LINEA_SYNC_OFFLINE:-1}"
case "$LINEA_SYNC_OFFLINE" in
  0 | 1) ;;
  *) echo "LINEA_SYNC_OFFLINE must be 0 or 1 (got $LINEA_SYNC_OFFLINE)" >&2; exit 2 ;;
esac
export LINEA_CONTROL_PORT="${LINEA_CONTROL_PORT:-17900}"
# Linea opens on its Home, and the page that fills it is the real YouTube Music unless another is named. Only the
# real-YouTube e2e goes there: a run that names none gets an address where nothing answers.
if [ "$LINEA_SYNC_OFFLINE" = 1 ] && [ -z "${LINEA_YTMUSIC_URL:-}" ]; then
  export LINEA_YTMUSIC_URL=http://127.0.0.1:17999
fi
if [ -n "${LINEA_LRCLIB_URL:-}" ] && [ -z "${LINEA_ITUNES_URL:-}" ]; then
  export LINEA_ITUNES_URL="$LINEA_LRCLIB_URL"
fi
LINEA_CACHE_DIR="$(mktemp -d)"
LINEA_CONFIG_DIR="$(mktemp -d)"
# The first opening was seen (`src/onboarding/`): every suite but its own starts on the app's own screens.
echo '{"onboarded":true}' >"$LINEA_CONFIG_DIR/settings.json"
export LINEA_CACHE_DIR LINEA_CONFIG_DIR LINEA_SYNC_OFFLINE
# The Xvfb's own place (its log and its display number), apart from the app's cache.
XVFB_DIR="$(mktemp -d)"
XVFB=
XVFB_WM=
XVFB_DISPLAY=
SWAY=
SESSION=
. "$ROOT/scripts/headless/xvfb.sh"
. "$ROOT/scripts/headless/sway.sh"
# The Xvfb goes, and is waited for: the next run must not meet it on its way out. The fresh cache and
# config go on exit; on a failure, the end of the app's log (kept in it) and of the Xvfb's go to stderr
# first. Its models/ and bin/ are symlinks: `rm -r` unlinks a symlink and never descends into it,
# so LINEA_E2E_RUNTIME_DIR stays.
on_exit() {
  status=$?
  # First whatever the session still runs (stopped from outside, all of it): the app writes in the cache. It leads a
  # process group of its own, so its bus, the app and the command go with it.
  if [ -n "$SESSION" ]; then
    kill -TERM "-$SESSION" 2>/dev/null || true
    tries=0
    while kill -0 "-$SESSION" 2>/dev/null; do
      tries=$((tries + 1))
      [ $tries -le 50 ] || { kill -KILL "-$SESSION" 2>/dev/null || true; break; }
      sleep 0.1
    done
    wait "$SESSION" 2>/dev/null || true
  fi
  if [ -n "$XVFB_WM" ]; then
    kill "$XVFB_WM" 2>/dev/null || true
    wait "$XVFB_WM" 2>/dev/null || true
  fi
  if [ -n "$XVFB" ]; then
    kill "$XVFB" 2>/dev/null || true
    wait "$XVFB" 2>/dev/null || true
  fi
  if [ -n "$SWAY" ]; then
    kill "$SWAY" 2>/dev/null || true
    wait "$SWAY" 2>/dev/null || true
  fi
  if [ -s "$LINEA_CACHE_DIR/app.log" ] && { [ "$status" -ne 0 ] || [ "${LINEA_KEEP_LOG:-}" = "1" ]; }; then
    kept="$ROOT/target/e2e-logs/app-$LINEA_CONTROL_PORT-$$.log"
    mkdir -p "$ROOT/target/e2e-logs" && cp "$LINEA_CACHE_DIR/app.log" "$kept" && echo "run-linux.sh: the app's log is kept in $kept" >&2 || true
  fi
  if [ "$status" -ne 0 ] && [ -s "$LINEA_CACHE_DIR/app.log" ]; then
    echo "run-linux.sh: exit $status; app.log, last 40 lines:" >&2
    tail -40 "$LINEA_CACHE_DIR/app.log" >&2
  fi
  # (A start that failed has printed its log already.)
  if [ "$status" -ne 0 ] && [ -n "$XVFB_DISPLAY" ] && [ -s "$XVFB_DIR/xvfb.log" ]; then
    echo "run-linux.sh: exit $status; xvfb.log, last 20 lines:" >&2
    tail -20 "$XVFB_DIR/xvfb.log" >&2
  fi
  rm -rf "$LINEA_CACHE_DIR" "$LINEA_CONFIG_DIR" "$XVFB_DIR" || true
}
trap on_exit EXIT
# A signal goes through on_exit too: dash runs the EXIT trap only on an exit, and a signal with no
# trap of its own would end the shell without it (and leave the Xvfb behind).
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
if [ -n "${LINEA_E2E_RUNTIME_DIR:-}" ]; then
  sh "$ROOT/scripts/headless/provision-sync-runtime.sh" "$LINEA_E2E_RUNTIME_DIR"
  mkdir -p "$LINEA_E2E_RUNTIME_DIR/models" "$LINEA_E2E_RUNTIME_DIR/bin"
  ln -s "$LINEA_E2E_RUNTIME_DIR/models" "$LINEA_CACHE_DIR/models"
  ln -s "$LINEA_E2E_RUNTIME_DIR/bin" "$LINEA_CACHE_DIR/bin"
fi

# What the person's own desktop says of itself is not of this one (src-tauri/src/desktop.rs reads it).
unset WAYLAND_DISPLAY XDG_CURRENT_DESKTOP GDK_BACKEND
if [ "${LINEA_HEADLESS_WAYLAND:-}" = 1 ]; then
  sway_start "$XVFB_DIR" || exit 3
  export DISPLAY="$SWAY_DISPLAY" WAYLAND_DISPLAY="$SWAY_WAYLAND" SWAYSOCK="$SWAY_SOCK" XDG_RUNTIME_DIR="$XVFB_DIR/run"
  export XDG_CURRENT_DESKTOP=COSMIC GDK_BACKEND=wayland,x11
  # The dots per inch COSMIC gives X11's programs at a scale of 1.5.
  export XDG_CONFIG_HOME="$XVFB_DIR/gtk"
  mkdir -p "$XDG_CONFIG_HOME/gtk-3.0"
  printf '[Settings]\ngtk-xft-dpi=%s\n' $((144 * 1024)) > "$XDG_CONFIG_HOME/gtk-3.0/settings.ini"
  LINEA_SHOT=
else
  xvfb_start "$XVFB_DIR" "${DISPLAY_NUM:-}" || exit 3
  if [ "${LINEA_HEADLESS_WM:-}" = 1 ]; then
    xvfb_wm_start "$XVFB_DIR" || exit 3
  fi
  export DISPLAY="$XVFB_DISPLAY" LINEA_HEADLESS=1 XVFB_DISPLAY
fi

export PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=/nonexistent
export WEBKIT_DISABLE_DMABUF_RENDERER=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1
# No accessibility bridge: GTK never looks for the accessibility bus, which this session does not have.
export NO_AT_BRIDGE=1
export GST_PLUGIN_FEATURE_RANK=pulsesink:NONE,pipewiresink:NONE,alsasink:NONE,osssink:NONE,oss4sink:NONE,openalsink:NONE,jackaudiosink:NONE
case "${LINEA_HEADLESS_SOUND:-}" in
  '') ;;
  1) export GST_PLUGIN_FEATURE_RANK="${GST_PLUGIN_FEATURE_RANK#pulsesink:NONE,}" ;;
  /sound/pulse) export GST_PLUGIN_FEATURE_RANK="${GST_PLUGIN_FEATURE_RANK#pulsesink:NONE,}" PULSE_SERVER="unix:$LINEA_HEADLESS_SOUND" ;;
  *) echo "LINEA_HEADLESS_SOUND must be 1 or /sound/pulse (got $LINEA_HEADLESS_SOUND)" >&2; exit 2 ;;
esac
export ROOT LINEA_HEADLESS_SOUND="${LINEA_HEADLESS_SOUND:-}"
export APP CMD="$1" LINEA_SHOT="${LINEA_SHOT:-}" LINEA_HEADLESS_ONLY="${LINEA_HEADLESS_ONLY:-}"

# In the background, so a signal to this script is met at once and not when the command ends; `<&0` keeps its input.
setsid dbus-run-session --config-file="$ROOT/scripts/headless/session-bus.conf" -- sh -c '
  PID=
  # The app that answers on the port, if it is this run’s: what was started, or a descendant of it (an AppImage’s
  # launcher starts the app). The port may be of another run on the same machine, which is not to be tested nor ended here.
  own() {
    answers="$(curl -sf -m 5 "http://127.0.0.1:$LINEA_CONTROL_PORT/__linea_control/state" | sed -n "s/.*\"pid\":\([0-9][0-9]*\).*/\1/p")"
    of="$answers"
    while [ "${of:-0}" -gt 1 ]; do
      [ "$of" != "$PID" ] || { echo "$answers"; return 0; }
      of="$(sed "s/.*) [A-Za-z] \([0-9]*\).*/\1/" "/proc/$of/stat" 2>/dev/null)"
    done
    return 1
  }
  if [ "$LINEA_HEADLESS_SOUND" = 1 ]; then
    . "$ROOT/scripts/headless/sound.sh"
    sound_start "$LINEA_CACHE_DIR/sound" || exit 3
  fi
  if [ "$LINEA_HEADLESS_ONLY" != "1" ]; then
    "$APP" > "$LINEA_CACHE_DIR/app.log" 2>&1 &
    PID=$!
    export LINEA_APP_PID=$PID # tests that need the app process (its page process is a descendant)
    tries=0
    until curl -sf "http://127.0.0.1:$LINEA_CONTROL_PORT/__linea_control/state" >/dev/null; do
      tries=$((tries + 1))
      if ! kill -0 $PID 2>/dev/null || [ $tries -gt 60 ]; then
        echo "app did not start (its log follows)" >&2
        kill $PID 2>/dev/null; wait $PID 2>/dev/null; exit 3
      fi
      sleep 0.5
    done
    if ! own >/dev/null; then
      echo "run-linux.sh: another app answers on port $LINEA_CONTROL_PORT, not the one of this run" >&2
      kill $PID 2>/dev/null; wait $PID 2>/dev/null; exit 3
    fi
    # On screen, with its first screen decided (src-tauri/src/opening.rs): the command meets an open window.
    tries=0
    until curl -sf "http://127.0.0.1:$LINEA_CONTROL_PORT/__linea_control/window" | grep -q "\"visible\":true"; do
      tries=$((tries + 1))
      if ! kill -0 $PID 2>/dev/null || [ $tries -gt 300 ]; then
        echo "the app never showed its window (its log follows)" >&2
        kill $PID 2>/dev/null; wait $PID 2>/dev/null; exit 3
      fi
      sleep 0.1
    done
  fi
  set +e
  sh -c "$CMD"
  STATUS=$?
  if [ -n "$LINEA_SHOT" ]; then
    ffmpeg -y -loglevel error -f x11grab -video_size "${LINEA_XVFB_SCREEN:-1280x800}" -i "$DISPLAY" -frames:v 1 "$LINEA_SHOT"
  fi
  if [ -n "$PID" ]; then
    # The app itself is told to end, and what started it (an AppImage launcher, which deletes what it unpacked) ends with it.
    # Gone already, or not answering: there is only what was started.
    kill $(own || echo $PID) 2>/dev/null
    wait $PID 2>/dev/null # gone before its cache is deleted
  fi
  exit $STATUS
' <&0 &
SESSION=$!
wait "$SESSION"
