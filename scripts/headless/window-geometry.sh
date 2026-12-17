#!/bin/sh
# Where a process's window really is on the X display: prints "X Y" (the absolute upper-left corner) of the
# visible window of <pid> that is <width> x <height>, as the X server says it (xdotool and xwininfo), not as
# the app reports. Fails (exit 1, nothing on stdout) when no such window exists.
#
#   sh scripts/headless/window-geometry.sh <pid> <width> <height>
set -eu
pid="$1" w="$2" h="$3"
for id in $(xdotool search --onlyvisible --pid "$pid" 2> /dev/null); do
  info=$(xwininfo -id "$id" 2> /dev/null) || continue
  gw=$(echo "$info" | sed -n 's/^ *Width: *//p')
  gh=$(echo "$info" | sed -n 's/^ *Height: *//p')
  if [ "$gw" = "$w" ] && [ "$gh" = "$h" ]; then
    x=$(echo "$info" | sed -n 's/^ *Absolute upper-left X: *//p')
    y=$(echo "$info" | sed -n 's/^ *Absolute upper-left Y: *//p')
    echo "$x $y"
    exit 0
  fi
done
echo "window-geometry.sh: no visible window of $pid is ${w}x${h}" >&2
exit 1
