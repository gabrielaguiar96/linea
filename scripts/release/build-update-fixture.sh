#!/usr/bin/env bash
# What the update e2e installs and is offered (tests/e2e/update.e2e.test.ts): this commit twice, as 0.0.1 and as 0.0.2,
# with the control CLI, both trusting a key made here and thrown away with OUT.
#   OUT/old   the package of 0.0.1, to install
#   OUT/good  0.0.2, with its latest.json
#   OUT/bad   the same, but the signature is 0.0.1's
# Usage: bash scripts/release/build-update-fixture.sh OUT [CONFIG]
#   CONFIG: one more `--config`, of what the system's package carries (stage-bundle.sh, stage-windows.ps1, stage-linux.sh)
# A debug build: only there does the plugin take an address that is not https, so no config has to allow it.
set -euo pipefail
[ $# -ge 1 ] || { echo "usage: bash scripts/release/build-update-fixture.sh OUT [CONFIG]" >&2; exit 2; }
cd "$(dirname "$0")/../.."
mkdir -p "$1"
OUT="$(cd "$1" && pwd)"
# (Git Bash names a folder in a way the CLI, a Windows program, does not take.)
if command -v cygpath >/dev/null; then OUT="$(cygpath -m "$OUT")"; fi
case "$(uname -s)" in
  Linux) bundles=appimage; suffix=.AppImage ;;
  Darwin) bundles=app; suffix=.app.tar.gz ;;
  *) bundles=nsis; suffix=-setup.exe ;;
esac

export TAURI_SIGNING_PRIVATE_KEY="$OUT/key" TAURI_SIGNING_PRIVATE_KEY_PASSWORD=test

build() {
  config="$(bash scripts/release/updater-key.sh "$OUT" "$1")"
  bun x tauri build --debug --features control --bundles "$bundles" --config "$config" ${3:+--config "$3"}
  mkdir -p "$OUT/$2"
  # The bundler says the version in every name but the Mac's, which each build writes over.
  # (tools/: the bundler's own AppImages.)
  package="$(find target/debug/bundle -name "*$suffix" -newer "$config" ! -path '*/tools/*')"
  [ "$(printf '%s\n' "$package" | grep -c .)" = 1 ] || { echo "not one package: $package" >&2; exit 1; }
  cp "$package" "$package.sig" "$OUT/$2/"
}
build 0.0.1 old "${2:-}"
build 0.0.2 good "${2:-}"

echo "The update e2e's notes." > "$OUT/notes.md"
latest() { bun scripts/release/latest-json.ts --partial --version 0.0.2 --notes "$OUT/notes.md" --base-url http://127.0.0.1:17920 "$1"/*"$suffix" > "$1/latest.json"; }
latest "$OUT/good"
mkdir -p "$OUT/bad"
cp "$OUT"/good/*"$suffix" "$OUT/bad/"
cp "$OUT"/old/*.sig "$(ls "$OUT"/bad/*"$suffix").sig"
latest "$OUT/bad"
ls -l "$OUT"/*/
