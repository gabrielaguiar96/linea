# A private Xvfb that is ready before anything draws on it. Sourced (POSIX sh and bash) by the
# runners that need a virtual display: run-linux.sh, run-media-linux.sh.
#
#   . scripts/headless/xvfb.sh
#   xvfb_start <dir> [<display number>] || exit 2
#
# LINEA_XVFB_SCREEN=<width>x<height> is its size (1280x800 by default).
# Sets XVFB (the server's pid) and XVFB_DISPLAY (":N"); every other name it uses starts with _xvfb_
# and is unset before it returns. With a number the server takes that display (and a display
# already in use fails the start); without one it takes the first free display, so a run never meets
# a server another run left behind. The display number is the first argument either way
# (`Xvfb :N ...`), so the server can be found by its command line.
# Ready is the server's own word: with -displayfd it writes the display number to fd 3 only once it
# accepts connections (a fixed sleep let a client reach a display that was not there yet, or the
# previous run's server on its way out: "Failed to initialize GTK"). The server's output goes to
# <dir>/xvfb.log; a server that exits or is not ready in 15 s fails the start, with that log on
# stderr, and is gone by then (XVFB is empty again). Once started, the caller stops it by pid and
# waits for it: `kill "$XVFB"; wait "$XVFB"`.
# Linux only (Xvfb, /proc), where `sleep` takes fractions (GNU coreutils and BusyBox both do), so the
# poll sleeps 0.1 s, as run-linux.sh already sleeps 0.5 s.
xvfb_start() {
  _xvfb_dir="$1"
  _xvfb_fd="$_xvfb_dir/xvfb.display"
  : > "$_xvfb_fd"
  if [ -n "${2:-}" ]; then
    Xvfb ":$2" -displayfd 3 -screen 0 "${LINEA_XVFB_SCREEN:-1280x800}x24" -nolisten tcp 3> "$_xvfb_fd" > "$_xvfb_dir/xvfb.log" 2>&1 &
  else
    Xvfb -displayfd 3 -screen 0 "${LINEA_XVFB_SCREEN:-1280x800}x24" -nolisten tcp 3> "$_xvfb_fd" > "$_xvfb_dir/xvfb.log" 2>&1 &
  fi
  XVFB=$!
  _xvfb_tries=0
  _xvfb_failed=
  # The number ends with a newline: a line in the file is the whole number.
  until [ "$(wc -l < "$_xvfb_fd")" -ge 1 ]; do
    _xvfb_tries=$((_xvfb_tries + 1))
    # A server that exited is gone, or a zombie until its parent waits (signal 0 still reaches a zombie).
    if ! kill -0 "$XVFB" 2> /dev/null || grep -q '^State:[[:space:]]*Z' "/proc/$XVFB/status" 2> /dev/null; then
      _xvfb_failed="Xvfb exited before it was ready"
      break
    fi
    if [ "$_xvfb_tries" -gt 150 ]; then
      _xvfb_failed="Xvfb not ready after 15 s"
      break
    fi
    sleep 0.1
  done
  if [ -n "$_xvfb_failed" ]; then
    # Stopped and waited for here, not left to the caller: a server that never got ready (or a
    # zombie) is this function's to end, and an empty XVFB tells the caller there is nothing to stop.
    kill "$XVFB" 2> /dev/null
    wait "$XVFB" 2> /dev/null
    XVFB=
    echo "xvfb.sh: $_xvfb_failed; its log follows" >&2
    cat "$_xvfb_dir/xvfb.log" >&2
    unset _xvfb_dir _xvfb_fd _xvfb_tries _xvfb_failed
    return 1
  fi
  XVFB_DISPLAY=":$(head -n 1 "$_xvfb_fd")"
  unset _xvfb_dir _xvfb_fd _xvfb_tries _xvfb_failed
}
# A window manager on that display, for what needs one (a window always on top, full screen, which window is in front):
# openbox, with its own defaults and nothing of the person's. The runners start it with LINEA_HEADLESS_WM=1, once
# xvfb_start is done, and stop it by pid, as the server: `kill "$XVFB_WM"; wait "$XVFB_WM"`.
#
#   xvfb_wm_start <dir> || exit 3
#
# LINEA_OPENBOX is the binary, when it is not on the PATH (a package only unpacked). It is
# ready when it says so itself, on the root window (_NET_SUPPORTING_WM_CHECK, read with xprop).
xvfb_wm_start() {
  _xvfb_wm_log="$1/openbox.log"
  mkdir -p "$1/openbox-home"
  DISPLAY="$XVFB_DISPLAY" HOME="$1/openbox-home" XDG_CONFIG_HOME="$1/openbox-home" "${LINEA_OPENBOX:-openbox}" --sm-disable > "$_xvfb_wm_log" 2>&1 &
  XVFB_WM=$!
  _xvfb_wm_tries=0
  until DISPLAY="$XVFB_DISPLAY" xprop -root _NET_SUPPORTING_WM_CHECK 2> /dev/null | grep -q 'window id'; do
    _xvfb_wm_tries=$((_xvfb_wm_tries + 1))
    if ! kill -0 "$XVFB_WM" 2> /dev/null || [ "$_xvfb_wm_tries" -gt 100 ]; then
      kill "$XVFB_WM" 2> /dev/null
      wait "$XVFB_WM" 2> /dev/null
      XVFB_WM=
      echo "xvfb.sh: openbox did not start; its log follows" >&2
      cat "$_xvfb_wm_log" >&2
      unset _xvfb_wm_log _xvfb_wm_tries
      return 1
    fi
    sleep 0.1
  done
  unset _xvfb_wm_log _xvfb_wm_tries
}
