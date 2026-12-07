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

The interface font, `public/fonts/inter-variable-latin.woff2`, is [Inter](https://rsms.me/inter/) by Rasmus
Andersson, under the SIL Open Font License 1.1 (https://openfontlicense.org).

## OpenCC

`crates/linea-sync/src/align/TSCharacters.txt` is the Traditional-to-Simplified character table of
[OpenCC](https://github.com/BYVoid/OpenCC) (`data/dictionary/TSCharacters.txt`), under the Apache License 2.0
(https://www.apache.org/licenses/LICENSE-2.0). Linea embeds it unmodified and uses it to fold Traditional Chinese
characters to Simplified before matching lyrics against transcribed words.

## symphonia, rubato, hound

Linea decodes the downloaded AAC audio with [symphonia](https://github.com/pdeljanov/Symphonia) (MPL-2.0), resamples
it to 16 kHz with [rubato](https://github.com/HEnquist/rubato) (MIT) and writes in-memory WAV files with
[hound](https://github.com/ruuda/hound) (Apache-2.0).
