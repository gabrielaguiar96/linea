#!/usr/bin/env bash
# Every measure of the YouTube Music spike that only a person's Mac can give, in one go, into
# out/mac-gate/. It opens one window and plays music out loud, so the person runs it, knowingly.
#   bash scripts/ytm-probe/mac.sh
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="$ROOT/out/mac-gate"
APP="$ROOT/target/debug/examples/ytm_probe"
[ "$(uname -s)" = Darwin ] || { echo "mac.sh: this one is only for macOS"; exit 2; }
[ -x "$APP" ] || { echo "mac.sh: the probe is not built"; exit 2; }
mkdir -p "$OUT"
swiftc -suppress-warnings -O -o "$OUT/.rec" "$ROOT/scripts/ytm-probe/rec.swift"
"$OUT/.rec" check || { echo "mac.sh: allow screen recording for this terminal and run it again"; exit 2; }
echo "Cerca de 30 minutos, com música. Quando o topo da janela pedir, arraste-a por ali e puxe a borda direita (20 s)."
echo "Depois não mexa nela: ela se minimiza sozinha por 10 minutos e volta. O Mac pode ser usado. Para parar: Ctrl+C."
# `caffeinate` for the life of this run: a sleeping Mac measures nothing.
export LINEA_ALLOW_WINDOWS=1
export LINEA_PROBE_RUN="${LINEA_PROBE_RUN:-corners,hand,drag,home,swap,resize,atv,bad,lists,sheet,times,minimized,covered}"
exec caffeinate -i bash "$ROOT/scripts/ytm-probe/run.sh" "$OUT"
