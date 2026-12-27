# A private Wayland desktop with an X server of its own (XWayland), on no screen: sway with wlroots' headless backend.
# Sourced by run-linux.sh, with LINEA_HEADLESS_WAYLAND=1, in the place of xvfb.sh.
#
#   . scripts/headless/sway.sh
#   sway_start <dir> || exit 3
#
# LINEA_XVFB_SCREEN=<width>x<height> is its screen's size too (1280x800 by default).
# Sets SWAY (its pid), SWAY_DISPLAY (":N", its X server), SWAY_WAYLAND (its Wayland socket's name, in <dir>/run) and SWAY_SOCK
# (what `swaymsg` talks to). A new window floats there, as on any desktop that does not tile, and has no border of sway's.
# Ready is sway's own word: it runs what its config says once its sockets are there. Its log is <dir>/sway.log. One that ends
# or is not ready in 15 s fails the start, with that log on stderr, and is gone by then. Once started, the caller stops it by
# pid: `kill "$SWAY"; wait "$SWAY"`.
sway_start() {
  mkdir -m 700 "$1/run"
  cat > "$1/sway.conf" <<CONF
xwayland force
output * mode --custom ${LINEA_XVFB_SCREEN:-1280x800}
default_floating_border none
for_window [class=".*"] floating enable
for_window [app_id=".*"] floating enable
exec echo "\$DISPLAY \$WAYLAND_DISPLAY \$SWAYSOCK" > "$1/ready"
CONF
  env -u DISPLAY -u WAYLAND_DISPLAY XDG_RUNTIME_DIR="$1/run" WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
    sway -c "$1/sway.conf" > "$1/sway.log" 2>&1 &
  SWAY=$!
  _sway_tries=0
  until [ -s "$1/ready" ]; do
    _sway_tries=$((_sway_tries + 1))
    if ! kill -0 "$SWAY" 2> /dev/null || [ "$_sway_tries" -gt 150 ]; then
      kill "$SWAY" 2> /dev/null
      wait "$SWAY" 2> /dev/null
      SWAY=
      echo "sway.sh: sway did not start; its log follows" >&2
      cat "$1/sway.log" >&2
      unset _sway_tries
      return 1
    fi
    sleep 0.1
  done
  read -r SWAY_DISPLAY SWAY_WAYLAND SWAY_SOCK < "$1/ready"
  unset _sway_tries
}
