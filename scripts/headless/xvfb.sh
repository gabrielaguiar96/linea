# A private Xvfb that is ready before anything draws on it. Sourced (POSIX sh and bash) by the
# runners that need a virtual display: run-linux.sh, run-media-linux.sh, scripts/embed-gate/run.sh.
#
#   . scripts/headless/xvfb.sh
#   xvfb_start <dir> [<display number>] || exit 2
#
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
    Xvfb ":$2" -displayfd 3 -screen 0 1280x800x24 -nolisten tcp 3> "$_xvfb_fd" > "$_xvfb_dir/xvfb.log" 2>&1 &
  else
    Xvfb -displayfd 3 -screen 0 1280x800x24 -nolisten tcp 3> "$_xvfb_fd" > "$_xvfb_dir/xvfb.log" 2>&1 &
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
