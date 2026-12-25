#!/usr/bin/env bash
# Makes the two Opus-MT models Linea downloads: Helsinki-NLP's own weights, at a pinned revision, converted to CTranslate2
# in int8. The same input gives the same bytes: the sha256 printed here is the one crates/linea-translate pins.
#
#   bash scripts/translate/convert-opus.sh OUT_DIR
#
# Linux, with python3 (venv) and curl. Each model comes out as OUT_DIR/<name>.tar.gz, with one folder of the same name in
# it. What it works on (some 2 GB) stays in the system's temporary folder.
set -euo pipefail

OUT="$(mkdir -p "${1:?usage: convert-opus.sh OUT_DIR}" && cd "$1" && pwd)"
WORK="$(mktemp -d)"

python3 -m venv "$WORK/venv"
"$WORK/venv/bin/pip" install --quiet --index-url https://download.pytorch.org/whl/cpu torch==2.6.0
"$WORK/venv/bin/pip" install --quiet ctranslate2==4.9.2 transformers==4.57.6 sentencepiece==0.2.0 "numpy<3" safetensors

# name, revision, sha256 of its weights
convert() {
  local name="$1" revision="$2" weights="$3" from="$WORK/$1.from" to="$WORK/$1-ct2-int8" file
  mkdir "$from"
  for file in config.json generation_config.json model.safetensors source.spm target.spm special_tokens_map.json tokenizer_config.json vocab.json; do
    curl -fsSL --retry 3 -o "$from/$file" "https://huggingface.co/Helsinki-NLP/$name/resolve/$revision/$file"
  done
  echo "$weights  $from/model.safetensors" | sha256sum -c -
  "$WORK/venv/bin/ct2-transformers-converter" --model "$from" --output_dir "$to" --quantization int8 --copy_files source.spm target.spm
  cat > "$to/NOTICE" <<NOTICE
$name by Helsinki-NLP (University of Helsinki, OPUS-MT / Tatoeba Translation Challenge), licensed under CC BY 4.0
(https://creativecommons.org/licenses/by/4.0/). Source: https://huggingface.co/Helsinki-NLP/$name, revision $revision.
Changed by Linea: converted to the CTranslate2 format with int8 weights. Nothing else was changed.
NOTICE
  tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --mode=u=rwX,go=rX --format=ustar -C "$WORK" -cf - "$name-ct2-int8" | gzip -9n > "$OUT/$name-ct2-int8.tar.gz"
  ls -l "$to"
}
convert opus-mt-tc-big-en-pt 9f2863d807ecf91a374bdbecb8d01e402e90622e f1772ec97f6cb5b942bb6a5555a04272960a228a523f7ed47e24014236aa1716
convert opus-mt-tc-big-itc-itc a185ba7b3cac07bbd692dd517577b8c2dc7abb2c cba1cffd937f8e492097a15d07442edfe00b7cfadecd881c353dfe67d26debb5
(cd "$OUT" && sha256sum ./*.tar.gz && ls -l)
