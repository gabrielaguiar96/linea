#!/usr/bin/env sh
# Makes public/fonts/inter-variable-pinyin.woff2: the 18 letters of pinyin with their tones that inter-variable-latin.woff2
# does not have, from the same version of Inter, 4.001 (git-66647c0bb), as Google Fonts serves it (v21, "latin-ext"). The
# file is kept in the repo, so no build downloads it; this runs again only for another version, whose file has another
# sha256. Needs uv, which brings the pinned fonttools.
#
#   sh scripts/fonts/make-inter-pinyin.sh [out]
set -eu
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="${1:-$ROOT/public/fonts/inter-variable-pinyin.woff2}"
URL=https://fonts.gstatic.com/s/inter/v21/UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa25L7W0Q5n-wU.woff2
SHA256=67278d9f80ca49fbd23c1be15a0e541eb8fd4480ef4b48a4594ee48cf181039b
MADE=71bd26b094b5f734f87f505fd2d6cccf41291861ebb4d7ac4cdf6856709d6afc
# ā ē ě ī ń ň ō ū ǎ ǐ ǒ ǔ ǖ ǘ ǚ ǜ ǹ ḿ, as `unicode-range` has them in src/tokens.css.
LETTERS=U+101,U+113,U+11B,U+12B,U+144,U+148,U+14D,U+16B,U+1CE,U+1D0,U+1D2,U+1D4,U+1D6,U+1D8,U+1DA,U+1DC,U+1F9,U+1E3F
WORK="$ROOT/target/fonts"
sum() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1; }
mkdir -p "$WORK"
curl -fsSL -o "$WORK/latin-ext.woff2" "$URL"
[ "$(sum "$WORK/latin-ext.woff2")" = "$SHA256" ] || { echo "make-inter-pinyin.sh: the font is not the one expected: $(sum "$WORK/latin-ext.woff2")" >&2; exit 1; }
uvx --python 3.13 --with brotli==1.2.1 --from fonttools==4.69.1 pyftsubset "$WORK/latin-ext.woff2" --unicodes="$LETTERS" --flavor=woff2 --layout-features='*' --output-file="$OUT"
[ "$(sum "$OUT")" = "$MADE" ] || { echo "make-inter-pinyin.sh: another file came out: $(sum "$OUT")" >&2; exit 1; }
