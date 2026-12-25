#!/usr/bin/env sh
# run-linux.sh in a network of its own (Linux, no root: a user namespace), for tests/e2e/network.e2e.test.ts: the loopback, and
# one route out that leads nowhere, which the test takes away and gives back. Nothing of the machine's own network changes.
#   LINEA_E2E=1 LINEA_E2E_NETWORK=1 ... sh scripts/headless/own-network.sh "bun test tests/e2e/network.e2e.test.ts"
set -eu
HERE="$(cd "$(dirname "$0")" && pwd)"
export HERE CMD="$1"
exec unshare --user --map-root-user --net sh -eu -c '
  ip link set lo up
  ip link add linea0 type dummy
  ip addr add 192.0.2.2/24 dev linea0
  ip link set linea0 up
  ip route add default dev linea0
  exec sh "$HERE/run-linux.sh" "$CMD"
'
