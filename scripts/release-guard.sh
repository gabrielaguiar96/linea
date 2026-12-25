#!/usr/bin/env sh
# The test seams and the control endpoint exist only in a control build (AGENTS.md, rule 5).
#
#   sh scripts/release-guard.sh absent <release binary>    none of them is in it
#   sh scripts/release-guard.sh present <control binary>   every one is: a name that changed is caught here,
#                                                          and not taken for one the release does not have
# The list is one for the three systems; MACOS_ONLY are compiled on the Mac alone.
set -eu
COMMON="__linea_control LINEA_LRCLIB_URL LINEA_NETEASE_URL LINEA_ITUNES_URL LINEA_SYNC_OFFLINE LINEA_INNERTUBE_URL
  LINEA_YTMUSIC_URL openedUrls resizeHeld LINEA_CONTROL_PORT LINEA_FAKE_TRACK seenSizes"
MACOS_ONLY="LINEA_YTMUSIC_STORED LINEA_BACKGROUND"
want="${1:-}"
binary="${2:-}"
[ -f "$binary" ] || { echo "release-guard.sh: no binary at '$binary'" >&2; exit 2; }
# What every build has: a file this does not find is not one it can read.
grep -a -q "LINEA_CONFIG_DIR" "$binary" || { echo "release-guard.sh: '$binary' is not Linea" >&2; exit 2; }
wrong=
case "$want" in
  absent)
    for seam in $COMMON $MACOS_ONLY; do
      if grep -a -q "$seam" "$binary"; then wrong="$wrong $seam"; fi
    done
    ;;
  present)
    [ "$(uname)" = Darwin ] || MACOS_ONLY=
    for seam in $COMMON $MACOS_ONLY; do
      if ! grep -a -q "$seam" "$binary"; then wrong="$wrong $seam"; fi
    done
    ;;
  *) echo "usage: release-guard.sh absent|present <binary>" >&2; exit 2 ;;
esac
[ -z "$wrong" ] || { echo "release-guard.sh: should be $want in $binary:$wrong" >&2; exit 1; }
