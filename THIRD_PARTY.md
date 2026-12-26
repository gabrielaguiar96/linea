# Third-party software

## mediaremote-adapter

On macOS, Linea reads and controls the system now-playing session through
[mediaremote-adapter](https://github.com/ungive/mediaremote-adapter), built from commit
`9e9dcbe4f05e322a35e818c256b3e960c3a74f28` by `scripts/macos/build-mediaremote-adapter.sh`.
Linea modifies it with one patch, `scripts/macos/mediaremote-adapter-playback-date.patch`: the adapter
also emits the player's playback date (`playbackDateEpochMicros`).

```
BSD 3-Clause License

Copyright (c) 2025, Jonas van den Berg and contributors

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Inter

The interface font, `public/fonts/inter-variable-latin.woff2`, is [Inter](https://rsms.me/inter/) by Rasmus Andersson,
under the SIL Open Font License 1.1 (https://openfontlicense.org). `inter-variable-pinyin.woff2` has 18 more letters of it,
the ones of pinyin with their tones: a subset of the "latin-ext" file of Inter 4.001 (git-66647c0bb) as Google Fonts serves
it. `scripts/fonts/make-inter-pinyin.sh` makes it, and has the address and the sha256 of both files.

## OpenCC

`crates/linea-core/src/text/TSCharacters.txt` is the Traditional-to-Simplified character table of
[OpenCC](https://github.com/BYVoid/OpenCC) (`data/dictionary/TSCharacters.txt`), under the Apache License 2.0
(https://www.apache.org/licenses/LICENSE-2.0). Linea embeds it unmodified and uses it to fold Traditional Chinese
characters to Simplified before matching lyrics against transcribed words.

## symphonia, rubato, hound

Linea decodes the downloaded AAC audio with [symphonia](https://github.com/pdeljanov/Symphonia) 0.5.5 (MPL-2.0),
resamples it to 16 kHz with [rubato](https://github.com/HEnquist/rubato) 0.16.2 (MIT) and writes in-memory WAV files
with [hound](https://github.com/ruuda/hound) 3.5.1 (Apache-2.0). Crate versions here are the ones `Cargo.lock` pins.

## libopus, opus, opusic-sys

Linea decodes Opus audio (YouTube format 251) with [libopus](https://opus-codec.org) 1.6.1, built from source with CMake
and linked statically by [opusic-sys](https://github.com/DoumanAsh/opusic-sys) 0.7.9 (BSD-3-Clause), and used through
the [opus](https://github.com/SpaceManiac/opus-rs) crate 0.4.0 (MIT or Apache-2.0), the versions `Cargo.lock` pins.
libopus is under the BSD 3-Clause license:

```
Copyright 2001-2023 Xiph.Org, Skype Limited, Octasic,
                    Jean-Marc Valin, Timothy B. Terriberry,
                    CSIRO, Gregory Maxwell, Mark Borgerding,
                    Erik de Castro Lopo, Mozilla, Amazon

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

- Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.

- Redistributions in binary form must reproduce the above copyright
notice, this list of conditions and the following disclaimer in the
documentation and/or other materials provided with the distribution.

- Neither the name of Internet Society, IETF or IETF Trust, nor the
names of specific contributors, may be used to endorse or promote
products derived from this software without specific prior written
permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
``AS IS'' AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER
OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF
LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

Opus is subject to the royalty-free patent licenses which are
specified at:

Xiph.Org Foundation:
https://datatracker.ietf.org/ipr/1524/

Microsoft Corporation:
https://datatracker.ietf.org/ipr/1914/

Broadcom Corporation:
https://datatracker.ietf.org/ipr/1526/
```

## tauri-plugin-opener

Links that leave the YouTube Music page (an ad's, a help page's) open in the system browser through
[tauri-plugin-opener](https://github.com/tauri-apps/plugins-workspace/tree/v2/plugins/opener) 2.7.3 (MIT or
Apache-2.0), the version `Cargo.lock` pins. It ships in the release.

## tauri-plugin-updater, minisign-verify

Linea finds, checks and installs its new versions with
[tauri-plugin-updater](https://github.com/tauri-apps/plugins-workspace/tree/v2/plugins/updater) 2.14.1 (MIT or
Apache-2.0), which verifies each package's signature with
[minisign-verify](https://github.com/jedisct1/rust-minisign-verify) (MIT), the versions `Cargo.lock` pins.

## tauri-plugin-single-instance

On Linux and Windows, a second start of Linea brings back the window of the first through
[tauri-plugin-single-instance](https://github.com/tauri-apps/plugins-workspace/tree/v2/plugins/single-instance) 2.5.5
(MIT or Apache-2.0), the version `Cargo.lock` pins.

## Inside the Linux AppImage: WebKitGTK, GStreamer, FFmpeg and the other libraries of Ubuntu 24.04

The AppImage (never the `.deb`, which uses the system's) carries the libraries Linea needs and does not find in every
Linux: WebKitGTK, GTK, GStreamer with its plugins, FFmpeg, and what those need. They are the packages of Ubuntu 24.04,
unmodified. Each one's copyright notice and license are inside the AppImage, in `usr/share/doc/<package>/copyright`
(`./Linea_*.AppImage --appimage-extract` unpacks it). `libgsttauriasset.so` alone is not Ubuntu's: it is
[tauri-gstreamer-plugin](https://github.com/tauri-apps/tauri-gstreamer-plugin) (Apache-2.0), put there by Tauri's bundler.

Most are under the GNU LGPL. FFmpeg, as Ubuntu builds it, is under the GNU GPL, version 2 or later
(https://www.gnu.org/licenses/old-licenses/gpl-2.0.html), as are x264, x265, Xvid, Rubber Band, vid.stab and others it is
built with. They are separate libraries, loaded by GStreamer; Linea's own code stays under the MIT license, and nobody
is kept from replacing any of them in the unpacked AppImage.

**Source code:** every release has, next to the AppImage, a file that ends in `.packages.txt` with the name and the exact
version of each Ubuntu package it was built from. The complete source of each is at
`https://launchpad.net/ubuntu/+source/<source package>/<version>`, where Ubuntu keeps every version it published.

## Inside the Windows installer: Microsoft Visual C++ Redistributable

The installer carries Microsoft's Visual C++ Redistributable (x64), unmodified, and runs it only where that runtime is
missing, with no window of its own once the administrator allows it. It is Microsoft's software, distributed under the
Microsoft Software License Terms for Visual Studio, which allow it with an application; its own terms are at
https://visualstudio.microsoft.com/license-terms/vs2022-cruntime/.

## whatlang

Linea guesses the language of lyrics in Latin and other non-CJK scripts with
[whatlang](https://github.com/greyblake/whatlang-rs) 0.16.4 (MIT), to tell the speech model which language it hears.

## Lindera and IPADIC

Linea reads Japanese lyrics, to write them in Latin letters under the line, with
[Lindera](https://github.com/lindera/lindera) 7.4.3 (`lindera-segmenter` and `lindera-dictionary`, MIT), the version
`Cargo.lock` pins, and the dictionary mecab-ipadic 2.7.0. `crates/linea-core/src/lang/romanize/ipadic.bin.gz`, which is
inside the app, is Lindera's build of it, modified by `scripts/dictionaries/make-ipadic.sh`: of each word only the class and
the reading are kept. The dictionary's notice:

```
Nara Institute of Science and Technology (NAIST),
the copyright holders, disclaims all warranties with regard to this
software, including all implied warranties of merchantability and
fitness, in no event shall NAIST be liable for
any special, indirect or consequential damages or any damages
whatsoever resulting from loss of use, data or profits, whether in an
action of contract, negligence or other tortuous action, arising out
of or in connection with the use or performance of this software.

A large portion of the dictionary entries
originate from ICOT Free Software.  The following conditions for ICOT
Free Software applies to the current dictionary as well.

Each User may also freely distribute the Program, whether in its
original form or modified, to any third party or parties, PROVIDED
that the provisions of Section 3 ("NO WARRANTY") will ALWAYS appear
on, or be attached to, the Program, which is distributed substantially
in the same form as set out herein and that such intended
distribution, if actually made, will neither violate or otherwise
contravene any of the laws and regulations of the countries having
jurisdiction over the User or the intended distribution itself.

NO WARRANTY

The program was produced on an experimental basis in the course of the
research and development conducted during the project and is provided
to users as so produced on an experimental basis.  Accordingly, the
program is provided without any warranty whatsoever, whether express,
implied, statutory or otherwise.  The term "warranty" used herein
includes, but is not limited to, any warranty of the quality,
performance, merchantability and fitness for a particular purpose of
the program and the nonexistence of any infringement or violation of
any right of any third party.

Each user of the program will agree and understand, and be deemed to
have agreed and understood, that there is no warranty whatsoever for
the program and, accordingly, the entire risk arising from or
otherwise connected with the program is assumed by the user.

Therefore, neither ICOT, the copyright holder, or any other
organization that participated in or was otherwise related to the
development of the program and their respective officials, directors,
officers and other employees shall be held liable for any and all
damages, including, without limitation, general, special, incidental
and consequential damages, arising out of or otherwise in connection
with the use or inability to use the program or any product, material
or result produced or otherwise obtained by using the program,
regardless of whether they have been advised of, or otherwise had
knowledge of, the possibility of such damages at any time during the
project or thereafter.  Each user will be deemed to have agreed to the
foregoing by his or her commencement of use of the program.  The term
"use" as used herein includes, but is not limited to, the use,
modification, copying and distribution of the program and the
production of secondary products from the program.

In the case where the program, whether in its original form or
modified, was distributed or delivered to or received by a user from
any person, organization or entity other than ICOT, unless it makes or
grants independently of ICOT any specific warranty to the user in
writing, such person, organization or entity, will also be exempted
from and not be held liable to the user for any such damages as noted
above as far as the program is concerned.
```

## pinyin, pinyin-data and phrase-pinyin-data

Linea reads Chinese lyrics in pinyin with the [pinyin](https://github.com/mozillazg/rust-pinyin) crate 0.11.0 and the
[pinyin-data](https://github.com/mozillazg/pinyin-data) 0.15.0 table inside it, and with the phrases of
[phrase-pinyin-data](https://github.com/mozillazg/phrase-pinyin-data) 0.20.1, of which
`crates/linea-core/src/lang/romanize/phrases.txt` keeps the ones that read otherwise than their characters do alone
(`scripts/dictionaries/make-pinyin.ts`). Of that project only `pinyin.txt` is used, never `large_pinyin.txt`, which has
CC-CEDICT and zdic.net in it. All three are MIT, Copyright (c) 2016 and 2017 mozillazg:

```
MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## CrispASR and ggml

Linea transcribes audio (only to time lyrics it already has) with [CrispASR](https://github.com/CrispStrobe/CrispASR)
v0.8.57 (commit `328e046a018610c4ac0354b1cc0d6fe2a9694f8e`), built on [ggml](https://github.com/ggml-org/ggml); both
MIT. On Linux and Windows, Linea downloads the official release build on first use (sha256 pinned in
`crates/linea-sync/src/asr/provision.rs`) and keeps its folder as is, with the `LICENSE` and
`THIRD_PARTY_NOTICES.txt` that cover the libraries shipped next to the binary (OpenBLAS and others). On the Mac,
`scripts/macos/build-crispasr.sh` builds it from source, statically, with Metal.

```
MIT License

Copyright (c) 2023-2026 The ggml authors
Copyright (c) 2020-present Silero Team (Silero timestamp postprocessing in src/core/index_echo_windows.h)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Cohere Transcribe 2 Nano

The speech model is Cohere Transcribe 2 Nano, under the Apache License 2.0
(https://www.apache.org/licenses/LICENSE-2.0), in the GGUF conversion `cohere-transcribe-2-nano-q8_0.gguf` of
[cstr/cohere-transcribe-2.0-nano-GGUF](https://huggingface.co/cstr/cohere-transcribe-2.0-nano-GGUF) (revision
`9a191d6b52e9f34aeb69411cb801c0ec4931f857`). Linea downloads it on first use and checks its sha256; it is never part
of the installer.

## CTranslate2, ct2rs, ruy, oneDNN and SentencePiece

Linea translates lyrics from English and Spanish into Portuguese with [CTranslate2](https://github.com/OpenNMT/CTranslate2),
built from source by [ct2rs](https://github.com/jkawamoto/ctranslate2-rs) 0.12.0 and linked into the app. Both are under
the MIT license, as are, of what they carry, [spdlog](https://github.com/gabime/spdlog), esaxx,
[BS::thread_pool](https://github.com/bshoshany/thread-pool) and `avx_mathfun.h` from
[Marian](https://github.com/marian-nmt/marian-dev).

```
Copyright (c) 2018-     SYSTRAN.
Copyright (c) 2019-     The OpenNMT Authors.
Copyright (c) 2023-2026 Junpei Kawamoto
Copyright (c) 2016 Gabi Melman.
Copyright (c) 2010 Daisuke Okanohara
Copyright (c) 2021-2026 Barak Shoshany
Copyright (c) 2016 Marcin Junczys-Dowmunt, the University of Edinburgh, Adam Mickiewicz University

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Under the Apache License 2.0 (https://www.apache.org/licenses/LICENSE-2.0), unmodified:
[ruy](https://github.com/google/ruy) and [cpu_features](https://github.com/google/cpu_features) (Google),
[oneDNN](https://github.com/uxlfoundation/oneDNN) (Intel; in the Windows app alone, built by
[onednn-src](https://github.com/jkawamoto/onednn-src), MIT, Junpei Kawamoto),
[SentencePiece](https://github.com/google/sentencepiece) with the parts of Abseil it carries (Google), and its Rust bindings
[sentencepiece](https://github.com/danieldk/sentencepiece) 0.14.

The exponentials and logarithms of CTranslate2 (`neon_mathfun.h`, `avx_mathfun.h`, and `avx512_mathfun.h`, which is
[SIMD_Utils](https://github.com/JishinMaster/simd_utils)'s, by JishinMaster, under the BSD 2-Clause license) come from these two:

```
Copyright (C) 2011  Julien Pommier

This software is provided 'as-is', without any express or implied
warranty.  In no event will the authors be held liable for any damages
arising from the use of this software.

Permission is granted to anyone to use this software for any purpose,
including commercial applications, and to alter it and redistribute it
freely, subject to the following restrictions:

1. The origin of this software must not be misrepresented; you must not
   claim that you wrote the original software. If you use this software
   in a product, an acknowledgment in the product documentation would be
   appreciated but is not required.
2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.
3. This notice may not be removed or altered from any source distribution.
```

```
Copyright (C) 2012 Giovanni Garberoglio
Interdisciplinary Laboratory for Computational Science (LISC)
Fondazione Bruno Kessler and University of Trento
via Sommarive, 18
I-38123 Trento (Italy)

This software is provided 'as-is', without any express or implied
warranty.  In no event will the authors be held liable for any damages
arising from the use of this software.

Permission is granted to anyone to use this software for any purpose,
including commercial applications, and to alter it and redistribute it
freely, subject to the following restrictions:

1. The origin of this software must not be misrepresented; you must not
   claim that you wrote the original software. If you use this software
   in a product, an acknowledgment in the product documentation would be
   appreciated but is not required.
2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.
3. This notice may not be removed or altered from any source distribution.
```

[cpuinfo](https://github.com/pytorch/cpuinfo), which ruy carries:

```
Copyright (c) 2019 Google LLC
Copyright (c) 2017-2018 Facebook Inc.
Copyright (C) 2012-2017 Georgia Institute of Technology
Copyright (C) 2010-2012 Marat Dukhan

All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

* Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

[darts-clone](https://github.com/s-yata/darts-clone), which SentencePiece carries:

```
Copyright (c) 2008-2011, Susumu Yata
All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

- Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer. 
- Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution. 
- Neither the name of the <ORGANIZATION> nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

[Protocol Buffers](https://github.com/protocolbuffers/protobuf) (lite), which SentencePiece carries:

```
Copyright 2008 Google Inc.  All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

    * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
    * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
    * Neither the name of Google Inc. nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

Code generated by the Protocol Buffer compiler is owned by the owner
of the input file used when generating it.  This code is not
standalone and requires a support library to be linked with it.  This
support library is itself covered by the above license.
```

[Xbyak](https://github.com/herumi/xbyak), the ITT API and a hash of Boost, which oneDNN carries (Windows alone):

```
Copyright (c) 2007 MITSUNARI Shigeo
All rights reserved.

3-Clause BSD License

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

Redistributions of source code must retain the above copyright notice, this
list of conditions and the following disclaimer.
Redistributions in binary form must reproduce the above copyright notice,
this list of conditions and the following disclaimer in the documentation
and/or other materials provided with the distribution.
Neither the name of the copyright owner nor the names of its contributors may
be used to endorse or promote products derived from this software without
specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF
THE POSSIBILITY OF SUCH DAMAGE.


ソースコード形式かバイナリ形式か、変更するかしないかを問わず、以下の条件を満た
す場合に限り、再頒布および使用が許可されます。

ソースコードを再頒布する場合、上記の著作権表示、本条件一覧、および下記免責条項
を含めること。
バイナリ形式で再頒布する場合、頒布物に付属のドキュメント等の資料に、上記の著作
権表示、本条件一覧、および下記免責条項を含めること。
書面による特別の許可なしに、本ソフトウェアから派生した製品の宣伝または販売促進
に、著作権者の名前またはコントリビューターの名前を使用してはならない。
本ソフトウェアは、著作権者およびコントリビューターによって「現状のまま」提供さ
れており、明示黙示を問わず、商業的な使用可能性、および特定の目的に対する適合性
に関する暗黙の保証も含め、またそれに限定されない、いかなる保証もありません。
著作権者もコントリビューターも、事由のいかんを問わず、 損害発生の原因いかんを
問わず、かつ責任の根拠が契約であるか厳格責任であるか（過失その他の）不法行為で
あるかを問わず、仮にそのような損害が発生する可能性を知らされていたとしても、
本ソフトウェアの使用によって発生した（代替品または代用サービスの調達、使用の
喪失、データの喪失、利益の喪失、業務の中断も含め、またそれに限定されない）直接
損害、間接損害、偶発的な損害、特別損害、懲罰的損害、または結果損害について、
一切責任を負わないものとします。
```

```
Copyright (c) 2011, Intel Corporation. All rights reserved.
Copyright (c) 2005-2014 Intel Corporation. All rights reserved.

3-Clause BSD License

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of Intel Corporation nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

```
Copyright 2005-2014 Daniel James.

Boost Software License - Version 1.0 - August 17th, 2003

Permission is hereby granted, free of charge, to any person or organization
obtaining a copy of the software and accompanying documentation covered by
this license (the "Software") to use, reproduce, display, distribute,
execute, and transmit the Software, and to prepare derivative works of the
Software, and to permit third-parties to whom the Software is furnished to
do so, all subject to the following:

The copyright notices in the Software and this entire statement, including
the above license grant, this restriction and the following disclaimer,
must be included in all copies of the Software, in whole or in part, and
all derivative works of the Software, unless such copies or derivative
works are solely in the form of machine-executable object code generated by
a source language processor.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE, TITLE AND NON-INFRINGEMENT. IN NO EVENT
SHALL THE COPYRIGHT HOLDERS OR ANYONE DISTRIBUTING THE SOFTWARE BE LIABLE
FOR ANY DAMAGES OR OTHER LIABILITY, WHETHER IN CONTRACT, TORT OR OTHERWISE,
ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## llama.cpp

Linea translates the other languages with Qwen3 on the `llama-server` of
[llama.cpp](https://github.com/ggml-org/llama.cpp), build b13368 (commit `7b923e60af99239b876f33c192b736623ab573cf`), under
the MIT license above ("Copyright (c) 2023-2026 The ggml authors"). It is the official release build for each system,
downloaded on first use (sha256 pinned in `crates/linea-translate/src/provision.rs`) and kept as it comes, with the
licenses it carries.

On Linux it needs three libraries of the system. The AppImage carries Ubuntu 24.04's, unmodified, in
`usr/lib/Linea/translator/`: `libgomp.so.1` (GCC's OpenMP, GNU GPL version 3 or later with the GCC Runtime Library Exception 3.1,
https://www.gnu.org/licenses/gcc-exception-3.1.html), and `libssl.so.3` and `libcrypto.so.3` (OpenSSL 3, Apache License 2.0).
Their notices and their source are where those of the other libraries are ("Inside the Linux AppImage").

## Qwen3 4B Instruct 2507

The model that translates is [Qwen3-4B-Instruct-2507](https://huggingface.co/Qwen/Qwen3-4B-Instruct-2507) by the Qwen team
(Alibaba Cloud), under the Apache License 2.0 (https://www.apache.org/licenses/LICENSE-2.0). Linea downloads on first use
Unsloth's conversion of it to 4 bits,
[unsloth/Qwen3-4B-Instruct-2507-GGUF](https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF) (`Q4_K_M`), under the same
license; Qwen publishes none of its own for this version.

## Opus-MT

The models that translate from English and from Spanish into Portuguese are
[opus-mt-tc-big-en-pt](https://huggingface.co/Helsinki-NLP/opus-mt-tc-big-en-pt) and
[opus-mt-tc-big-itc-itc](https://huggingface.co/Helsinki-NLP/opus-mt-tc-big-itc-itc) by Helsinki-NLP (University of
Helsinki, the OPUS-MT project and the Tatoeba Translation Challenge), under CC BY 4.0
(https://creativecommons.org/licenses/by/4.0/). Linea changed their format and nothing else: `scripts/translate/convert-opus.sh`
converts them to CTranslate2 with 8-bit weights. They are downloaded on first use, each with a `NOTICE` that says this.

## yt-dlp

Linea runs the official yt-dlp release binary (version 2026.12.06, https://github.com/yt-dlp/yt-dlp), released into the
public domain under the Unlicense (https://unlicense.org). It is a separate program, not linked into Linea: Linea
downloads it on first use, checks its sha256 and runs it as a child process to find and fetch the audio of the track
being played. It is never part of the installer. yt-dlp updates itself (`yt-dlp -U`, which checks its own checksums)
after an extraction error, at most once a day.

## espeak-ng (test fixture only)

`tests/media/fixtures/sync-fixture.m4a`, the audio of the sync e2e, was generated by
[espeak-ng](https://github.com/espeak-ng/espeak-ng) with `scripts/fixtures/make-sync-fixture.sh`. espeak-ng is a
GPL-3.0 tool; its output is not covered by that license, and Linea neither ships nor calls it. The spoken
sentences are original text written for the fixture.
