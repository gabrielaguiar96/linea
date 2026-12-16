# A private Xvfb that is ready before anything draws on it. Sourced (POSIX sh and bash) by the
# runners that need a virtual display: run-linux.sh, run-media-linux.sh, scripts/embed-gate/run.sh.
#
#   . scripts/headless/xvfb.sh
#   xvfb_start <dir> [<display number>] || exit 2
#
# Sets XVFB (the server's pid) and XVFB_DISPLAY (":N"). With a number the server takes that display
# (and a display already in use fails the start); without one it takes the first free display, so a
# run never meets a server another run left behind. The display number is the first argument either
# way (`Xvfb :N ...`), so the server can be found by its command line.
# Ready is the server's own word: with -displayfd it writes the display number to fd 3 only once it
# accepts connections (a fixed sleep let a client reach a display that was not there yet, or the
# previous run's server on its way out: "Failed to initialize GTK"). The server's output goes to
# <dir>/xvfb.log; a server that exits or is not ready in 15 s fails the start, with that log on stderr.
# The caller stops it by pid, and waits for it: `kill "$XVFB"; wait "$XVFB"`.
xvfb_start() {
  xvfb_dir="$1"
  xvfb_fd="$xvfb_dir/xvfb.display"
  : > "$xvfb_fd"
  if [ -n "${2:-}" ]; then
    Xvfb ":$2" -displayfd 3 -screen 0 1280x800x24 -nolisten tcp 3> "$xvfb_fd" > "$xvfb_dir/xvfb.log" 2>&1 &
  else
    Xvfb -displayfd 3 -screen 0 1280x800x24 -nolisten tcp 3> "$xvfb_fd" > "$xvfb_dir/xvfb.log" 2>&1 &
  fi
  XVFB=$!
  xvfb_tries=0
  # The number ends with a newline: a line in the file is the whole number.
  until [ "$(wc -l < "$xvfb_fd")" -ge 1 ]; do
    xvfb_tries=$((xvfb_tries + 1))
    # A server that exited is gone, or a zombie until its parent waits (signal 0 still reaches a zombie).
    if ! kill -0 "$XVFB" 2> /dev/null || grep -q '^State:[[:space:]]*Z' "/proc/$XVFB/status" 2> /dev/null; then
      echo "xvfb.sh: Xvfb exited before it was ready; its log follows" >&2
      cat "$xvfb_dir/xvfb.log" >&2
      return 1
    fi
    if [ "$xvfb_tries" -gt 150 ]; then
      echo "xvfb.sh: Xvfb not ready after 15 s; its log follows" >&2
      cat "$xvfb_dir/xvfb.log" >&2
      return 1
    fi
    sleep 0.1
  done
  XVFB_DISPLAY=":$(head -n 1 "$xvfb_fd")"
}
