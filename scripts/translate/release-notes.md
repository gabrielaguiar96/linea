The two models Linea translates English and Spanish into Portuguese with. The app downloads them by itself, the first time it needs
them; nobody has to install anything from here.

They are [opus-mt-tc-big-en-pt](https://huggingface.co/Helsinki-NLP/opus-mt-tc-big-en-pt) and
[opus-mt-tc-big-itc-itc](https://huggingface.co/Helsinki-NLP/opus-mt-tc-big-itc-itc) by Helsinki-NLP (University of Helsinki), under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Linea changed their format and nothing else: they are converted to
CTranslate2 with 8-bit weights by `scripts/translate/convert-opus.sh`, which gives the same bytes every time.

| File | sha256 |
|---|---|
| `opus-mt-tc-big-en-pt-ct2-int8.tar.gz` | `1bc392fe9be1911731fc5145a128be6aa89a3d8bc28a86a282a7f2948fbf325d` |
| `opus-mt-tc-big-itc-itc-ct2-int8.tar.gz` | `b31a8ec50de241d47b36b943c0c18b117b5b1f7987fa174bba6c37b6c1ffcff8` |
