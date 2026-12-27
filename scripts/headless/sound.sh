# A sound server of the run's own, for the one suite that listens to what comes out (tests/e2e/sound.e2e.test.ts): PipeWire,
# WirePlumber and pipewire-pulse in a runtime directory of their own, with one output that leads nowhere. Nothing of the
# computer's is seen by it: WirePlumber's own rules for sound cards, cameras and Bluetooth are left out, and a server with
# any other output than that one fails the start. Sourced (POSIX sh) by run-linux.sh with LINEA_HEADLESS_SOUND=1, inside its
# session, whose end is theirs.
#
#   . scripts/headless/sound.sh
#   sound_start <dir> || exit 3
#
# It exports PULSE_SERVER (the app's way in), and for the test:
#   LINEA_SOUND_DIR      the runtime directory (`XDG_RUNTIME_DIR`, for pw-record)
#   LINEA_SOUND_OUTPUT   the output's name
#   LINEA_SOUND_PULSE    pipewire-pulse's pid: SIGUSR2 stops its main loop, and nothing else of it, for as many ms as the
#                        file LINEA_SOUND_STOP says (stop-main-loop.c)
#   LINEA_SOUND_PULSE_START  the script that starts another one, once that one ended
# The quantum is 256 (5.3 ms). The smaller it is, the shorter the stop that pipewire-pulse does not get over
# (src-tauri/src/ytmusic/output.rs): some 0.3 s with 64, as a synthesizer asks for, and 1.1 s with this one, which a busy
# machine keeps up with.
# Needs pipewire, wireplumber 0.4, pipewire-pulse, pactl and cc: as in Ubuntu 24.04. And, for the page to have any sound,
# gstreamer1.0-plugins-good and -bad.
sound_start() {
  _sound_dir="$1"
  LINEA_SOUND_DIR="$_sound_dir/run"
  LINEA_SOUND_STOP="$_sound_dir/stop-ms"
  LINEA_SOUND_OUTPUT=linea-nowhere
  mkdir -p "$LINEA_SOUND_DIR" "$_sound_dir/config/pipewire/pipewire.conf.d" "$_sound_dir/state" "$_sound_dir/wireplumber"
  chmod 700 "$LINEA_SOUND_DIR"
  cc -shared -fPIC -o "$_sound_dir/stop-main-loop.so" "$ROOT/scripts/headless/stop-main-loop.c" || return 1
  cat > "$_sound_dir/config/pipewire/pipewire.conf.d/linea.conf" <<C
context.properties = { default.clock.rate = 48000 default.clock.quantum = 256 default.clock.min-quantum = 256 default.clock.max-quantum = 256 }
context.objects = [
  { factory = adapter args = { factory.name = support.null-audio-sink node.name = $LINEA_SOUND_OUTPUT media.class = Audio/Sink object.linger = true audio.position = [ FL FR ] monitor.channel-volumes = true } }
]
C
  cp -r /usr/share/wireplumber/. "$_sound_dir/wireplumber/" || return 1
  find "$_sound_dir/wireplumber/main.lua.d" "$_sound_dir/wireplumber/bluetooth.lua.d" -type f \( -name '*alsa*' -o -name '*v4l2*' -o -name '*libcamera*' -o -name '*bluez*' \) -delete
  for _sound_of in alsa v4l2 libcamera; do
    echo "${_sound_of}_monitor = { enabled = false, enable = function() end }"
  done > "$_sound_dir/wireplumber/main.lua.d/60-nothing-of-the-computer.lua"
  # With none of its own rules left it would not start.
  find "$_sound_dir/wireplumber/bluetooth.lua.d" -type f -delete
  echo "-- nothing" > "$_sound_dir/wireplumber/bluetooth.lua.d/00-nothing.lua"
  _sound_run="env -u PIPEWIRE_REMOTE -u PULSE_SERVER XDG_RUNTIME_DIR=$LINEA_SOUND_DIR XDG_CONFIG_HOME=$_sound_dir/config XDG_STATE_HOME=$_sound_dir/state DBUS_SYSTEM_BUS_ADDRESS=unix:path=/nonexistent"
  $_sound_run pipewire > "$_sound_dir/pipewire.log" 2>&1 &
  _sound_until test -S "$LINEA_SOUND_DIR/pipewire-0" || return 1
  $_sound_run WIREPLUMBER_CONFIG_DIR="$_sound_dir/wireplumber" wireplumber > "$_sound_dir/wireplumber.log" 2>&1 &
  LINEA_SOUND_PULSE_START="$_sound_dir/pulse.sh"
  echo "exec $_sound_run LINEA_SOUND_STOP=$LINEA_SOUND_STOP LD_PRELOAD=$_sound_dir/stop-main-loop.so pipewire-pulse >> $_sound_dir/pulse.log 2>&1" > "$LINEA_SOUND_PULSE_START"
  sh "$LINEA_SOUND_PULSE_START" &
  LINEA_SOUND_PULSE=$!
  PULSE_SERVER="unix:$LINEA_SOUND_DIR/pulse/native"
  export PULSE_SERVER LINEA_SOUND_DIR LINEA_SOUND_STOP LINEA_SOUND_OUTPUT LINEA_SOUND_PULSE LINEA_SOUND_PULSE_START
  _sound_until _sound_is_ours || return 1
  unset _sound_dir _sound_of _sound_run _sound_tries
}
_sound_is_ours() {
  [ "$(pactl list short sinks 2> /dev/null | cut -f 2)" = "$LINEA_SOUND_OUTPUT" ] && [ "$(pactl get-default-sink 2> /dev/null)" = "$LINEA_SOUND_OUTPUT" ]
}
_sound_until() {
  _sound_tries=0
  until "$@"; do
    _sound_tries=$((_sound_tries + 1))
    if [ "$_sound_tries" -gt 100 ]; then
      echo "sound.sh: not in 10 s: $*; the logs follow" >&2
      tail -n 20 "$_sound_dir"/*.log >&2
      return 1
    fi
    sleep 0.1
  done
}
