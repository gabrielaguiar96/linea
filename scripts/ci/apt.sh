#!/usr/bin/env bash
# Installs packages on a CI machine of Ubuntu, with what they recommend: the one place where the workflows do it
# (scripts/ci/apt.test.ts).
#
#   bash scripts/ci/apt.sh PACKAGE...
#
# GitHub's machines take the packages from Azure's mirror first, by a list of their own. From one region it answers all the
# time and at 0.1 to 0.6 MB/s: three jobs of three there ran out of their 15 minutes on 2026-12-25, and in all others it gave
# 9 MB/s or more. apt's own timeout is for a connection that stops, so that mirror is measured, once, before anything comes
# from it, and leaves the list when it is that slow: Ubuntu's own is the next one there.
set -euo pipefail

LIST="${LINEA_APT_MIRRORS:-/etc/apt/apt-mirrors.txt}"
AZURE=azure.archive.ubuntu.com
LEAST_BYTES_S=2000000
MEASURED_S=5

# What `$1` gives, in bytes a second: some 50 MB, or as much of them as comes in that time.
speed() {
  local given
  given="$(curl -sL --max-time "$MEASURED_S" -o /dev/null -w '%{speed_download}' "http://$1/ubuntu/dists/noble/Contents-amd64.gz" || true)"
  given="${given%%.*}"
  echo "${given:-0}"
}

if [ ! -f "$LIST" ] || ! grep -q "$AZURE" "$LIST"; then
  echo "apt.sh: no $AZURE in $LIST: the mirrors stay as they are"
elif ! grep -v "$AZURE" "$LIST" | grep -q '://'; then
  echo "apt.sh: $AZURE is the only mirror in $LIST: it stays"
else
  azure="$(speed "$AZURE")"
  if [ "$azure" -ge "$LEAST_BYTES_S" ]; then
    echo "apt.sh: $AZURE gives $azure bytes/s: it stays"
  else
    echo "apt.sh: $AZURE gives $azure bytes/s, less than $LEAST_BYTES_S: without it (archive.ubuntu.com gives $(speed archive.ubuntu.com))"
    sudo sed -i "/$AZURE/d" "$LIST"
  fi
fi

apt=(sudo apt-get -o Acquire::http::Timeout=30 -o Acquire::https::Timeout=30 -o Acquire::Retries=3)
"${apt[@]}" update
"${apt[@]}" install -y "$@"
