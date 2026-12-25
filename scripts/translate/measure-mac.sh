#!/usr/bin/env bash
# The translation's times on a real Mac (plan 6, Task 1, Step 5), by the binaries that the translate-gate workflow builds: no
# window, no sound, nothing installed. All it writes goes in this folder; it downloads Qwen (2.5 GB) and the speech model
# (504 MB) there once. Some 5 minutes after the downloads. The owner chooses when.
#
#   gh run download <run id> -n translate-mac && tar xzf translate-mac.tar.gz && bash translate-mac/measure-mac.sh
set -euo pipefail
cd "$(dirname "$0")"
export LINEA_CACHE_DIR="$PWD/cache" LINEA_CRISPASR_BIN="$PWD/crispasr"
sysctl -n machdep.cpu.brand_string hw.memsize
# Without the machine's name.
uname -r
./translate_gate lyrics/en.txt lyrics/es.txt
# The first batch of a song, and the whole of it.
./translate_gate lyrics/ko.txt lyrics/ja.txt
bash contention.sh . speech.wav lyrics/ko.txt
