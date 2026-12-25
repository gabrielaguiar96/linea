# Herança do código antigo

O Linea foi reescrito a partir do repo privado `lyric-overlay-plus` por transplante seletivo. Os módulos vieram com os seus testes, e o resto ficou arquivado lá. Este arquivo registra de onde veio cada parte. O "spec" e os "planos" citados aqui estão em `docs/specs/2026-12-05-linea-revival-design.md` e `docs/plans/`; os resultados do spike, em `docs/spikes/sync-gate/`.

## Módulos transplantados

| Módulo no repo novo | Origem (`ref:caminho`) | Testes que vieram |
|---|---|---|
| `src-tauri/Entitlements.plist`, `Info.plist`, `tauri.conf.json` (entitlements) | `48e7fbb4` (só a config) | `scripts/bundle-config.test.ts` (novo) |
| `crates/linea-core/src/types.rs` | `f31057fe:lyrics/types.rs` (sem as structs de diagnóstico), `timestamp_types.rs`, `document_wire.rs` | testes de `types.rs`, `timing_quality_tests`, `document_identity_wire_tests`, mais `normalization_strips_youtube_noise` (novo) |
| `crates/linea-core/src/identity.rs` | `f31057fe:lyrics/identity.rs` (só as funções puras; o que dependia do estado da extensão ficou) | `identity::tests` (3) |
| `crates/linea-core/src/lang/` (`detect`, `romanize/{ja,kana,zh,ko}`), `scripts/dictionaries/`, `src-tauri/src/aux_settings.rs`, `src/lib/auxLines.ts` | novos (plano 6). O `detect.rs` veio do `linea-sync` deste repo, sem mudar a regra | `lang::tests`, `playback::tests::romanization`, `aux_settings::tests`, `auxLines.test.ts`, `romanization.e2e.test.ts` |
| `crates/linea-core/src/track_normalization.rs` | `360b4df9:track_normalization.rs` (inteiro) | todos os do arquivo |
| `crates/linea-core/src/diag.rs` | novo: os `log_event` antigos viram `tracing::debug!` | — |
| `crates/linea-core/src/lyrics/{parse,netease}.rs`, `lyrics/lrclib/` | `f31057fe:lyrics/parse.rs`, `netease.rs`, `lrclib/*`. Mudanças: URL base como parâmetro; sem letra, uma falha de rede vira `Err` (o LRCLIB antigo engolia os erros, e o NetEase tratava código de erro no corpo como "sem letra"), para o hub poder tentar de novo | `parse` (4), `netease` (18), `lrclib/tests.rs` (48) |
| `crates/linea-core/src/lyrics/provider.rs` | novo: interface `LyricsProvider` sobre `lrclib::fetch_lyrics_with_match` e `netease::fetch_lyrics` | `provider::tests` (9) |
| `crates/linea-core/src/lyrics/cache.rs` | `f31057fe:lyrics/cache.rs`: chave e schema v4. O sentinela de calibração virou uma trava simples (um documento `Calibrated` não é sobrescrito por um `Provider`) | testes da chave (portados) e 5 novos de leitura, escrita e trava |
| `crates/linea-core/src/lyrics/guards.rs` | `f31057fe:lyrics/mod.rs` 59–63, 84–136, 852–870, 2887–3074 (validação cruzada, guarda de artista, recall do título, decisão de servir o cache) | `cross_validation_tests`, `wrong_track_guard_tests`, `lrclib_content_recall_bypass` |
| `crates/linea-core/src/playback/`, `src-tauri/src/app_state.rs`, `src-tauri/src/control/`, `tools/linea-ctl.ts`, `scripts/headless/run-linux.sh`, `scripts/headless/xvfb.sh`, `src/` | novos (o relógio, a CLI de controle e o teste em background substituem as costuras de dogfood antigas, spec 7.4) | `playback::tests` (66), `state.test.ts` (6), `linea-ctl.test.ts` (9), `control::tests` (6), `tests/e2e/base.e2e.test.ts` (5) |
| `crates/linea-core/src/lyrics/resolve.rs` | a regra do caminho principal de `resolve_lyrics_for_track` (`f31057fe:lyrics/mod.rs` 265–698), sem TTML, CC, QQ, YTM, emissão nem upgrades em background | `resolver_tests` (6, novos, mais 1 de rede `#[ignore]`) |
| `crates/linea-media/` (`choose`, `latest`), `crates/linea-core/src/playback/router.rs` | novos: escolha de sessão (tocando > pausado; quem já é dono fica), cache com tolerância de 1 s a metadado vazio, regra fake > sistema (spec 4.2). `presence.rs` (novo, plano 5): um player está presente enquanto o sistema o lista (`ListNames`, `GetSessions`), uma leitura sem resposta (e uma listagem sem resposta) vale a última resposta, e depois de `QUIET_LIMIT_MS` (30 s) sem resposta ele lê como pausado no relógio do limite (uma listagem sem resposta além do limite não lista mais ninguém); de duas carências ao mesmo tempo vale a mais curta, e nem a fonte sem resposta nem um relatório só da sessão do próprio Linea apagam o player que substitui o dono no fim dela; o `Latest` do MediaRemote, que não lista nada, segura a faixa pelo mesmo limite (`event_driven`, `unanswered`) | `linea-media` `tests.rs` (15), `tests::quiet_sources` (9), `playback::tests` (router, 4) |
| `crates/linea-media/src/mpris/` | `360b4df9:src-tauri/src/media/linux_mpris.rs` e `linux_mpris_metadata.rs`: parser e I/O D-Bus. Mudanças: vira `NowPlaying`, com relógio no ponto médio da chamada; sai o retrato de UI (capacidades, volume, capa, `player_kind`) e a guarda "navegador é da extensão"; `mpris:length` sem sinal também é lido; a presença de um player segue a regra de `presence.rs` (listado no barramento; `GetAll` ou `ListNames` sem resposta em 200 ms valem a última resposta, sob o limite) | `mpris::tests` (8), `dbus_io::tests` (6, 4 portados), `tests::quiet_sources` |
| `crates/linea-media/src/gsmtc/` | `360b4df9:src-tauri/src/media/windows_gsmtc.rs`: leitura e controle. Mudança: o relógio vale no `LastUpdatedTime` da sessão (o antigo usava a hora da leitura, o que atrasava a letra entre eventos); sai o retrato de UI; a presença de uma sessão segue a regra de `presence.rs` (listada por `GetSessions`, pelo app id; uma leitura que falha vale a última resposta, sob o limite; antes era pulada; cada sessão é conhecida pelo app id e pelo lugar dela entre as sessões listadas com esse app id, então a que falha vale a última resposta dela e as irmãs que respondem são lidas na hora; quando o número de sessões do app id muda, nenhuma resposta antiga é levada adiante; um gerenciador que não vem depois de uma listagem vale a listagem sem resposta) | `gsmtc::tests` (17), `tests::quiet_sources` |
| `crates/linea-media/src/mediaremote/`, `scripts/macos/build-mediaremote-adapter.sh` | novos: o `macos_mediaremote.rs` antigo só tinha o nome. Lê `mediaremote-adapter` (BSD-3, `THIRD_PARTY.md`) por `/usr/bin/perl`; depois de um seek, relê com `get`. O adapter roda atrás de um vigia em `sh` que o mata quando o app fecha ou cai. Um relatório vazio enquanto o processo do app dono da faixa ainda roda (`kill(pid, 0)` da libc; `EPERM` conta como rodando) é uma piscada e segura a faixa pausada; depois que ele fechou, a faixa sai na hora (`mediaremote::blank`, `Feed`), e a piscada segurada confere o app de novo a cada 250 ms, pela mesma regra, mesmo depois de um relatório do próprio webview; um relatório do próprio webview por cima da faixa de outro app (sem piscada segurada) passa pela mesma regra, sem app nomeado, e fica conferido do mesmo jeito; o adapter parado (reiniciando) a segura como estava; as duas carências são os 30 s de `QUIET_LIMIT_MS` (`Latest::event_driven`) | `mediaremote::tests` (21), `stream_tests` (6), `tests::quiet_sources` (3) |
| `crates/linea-core/src/artwork/` | `346c2e17:src-tauri/src/artwork/album_resolver.rs` (funções puras, verbatim) e `data_url.rs`. Mudanças: o provedor tem URL base (testado contra servidor local), só baixa capas de `https://*.mzstatic.com` (guardadas em disco) e miniaturas de `https://i.ytimg.com` e `https://yt3.googleusercontent.com` (a arte quadrada de uma música do YouTube Music; nunca em disco), teto de 2 MB; a capa segue a faixa no hub com o mesmo epoch e o mesmo backoff da letra; a busca lê a música de um vídeo do YouTube (`cover_identity`: canal `…VEVO`/`- Topic` e "Artista - Música", com a normalização do núcleo); `88cc64d6` tem o mesmo `album_resolver.rs` que `346c2e17` | `itunes_tests` (9, portados), `artwork::tests` (18), `playback::tests` (capa, 5) |
| `crates/linea-core/src/player/` (a fila, o relógio do player, as regras de erro e de janela), `crates/linea-core/src/youtube/` (a busca do YouTube Music, WEB_REMIX, da 🔍; a busca de vídeos do YouTube, WEB, da sincronia), `crates/linea-media/src/own.rs` (a sessão do próprio webview) | novos (plano 5; o motor é a página do YouTube Music desde o plano de 2026-12-23) | `player::tests`, `youtube::tests`, os de sessão própria em `linea-media` `tests.rs` (`tests::own_session`) |
| `src-tauri/src/player/` (`window.rs`, `store.rs`, `commands.rs`), `src/player/` (o lugar do vídeo, a busca, a fila e o layout) | novos (plano 5). O player oficial num quadro (`frame.rs`, `yt-frame.js`, a ponte com a página e o portão `embed_gate`) saiu em 2026-12-24: quem toca é a página do YouTube Music (`src-tauri/src/ytmusic/`) | `player::store`, `player::window`, `layout.test.ts`, `search.test.ts` |
| `src/player/PlayerChrome.svelte`, `PlayerStrip.svelte`, `QueueRow.svelte`, `QueuePanel.svelte`, `SearchResultRow.svelte`, `SearchPanel.svelte`, `queue.ts` (o visual antigo no modo YouTube, plano 5, Task 9, decisão do dono de 2026-12-15) | `88cc64d6:src/lib/ChromeBar.svelte` (pílulas de vidro; ✕ esconde, — minimiza, o terceiro botão volta à letra no modo YouTube; na janela comum a mesma barra fica sobre a coluna da capa com ✕ —, o "dock" do seletor de layout numa bolha, e 🔍 (o ⚙ saiu com a chave da Data API, que era tudo o que ele guardava, decisão do dono de 2026-12-15), e a busca entra no retângulo da letra; escolher um resultado chama `player_choose`, que pausa o player do sistema e toca no modo YouTube, com a capa 28% mais escura em duas colunas, como o `searchColumn` antigo (plano 5, Task 10); sem recado, marca, "Tocar no Linea", spinner nem auto-hide), o cantinho de `PlayingTwoCol.svelte` (título e anterior · tocar · próxima, numa faixa própria sob o vídeo), `QueueRow.svelte` e `SearchResultRow.svelte` (a miniatura de 48 → 56, quadrada na música e 16:9 no vídeo; o cartão toca, ＋ põe na fila), `QueueBody.svelte` ("A seguir · N", com a fila local inteira), `SearchBody.svelte` (a coluna de busca: campo-pílula de vidro, a lupa busca, ✕ limpa), `queue.ts` (de `upcomingItems` fica a conta). O fundo da superfície é a tinta da miniatura (`coverTint`), e a coluna ao lado do vídeo é o vidro do `PlayingTwoCol` | `layout.test.ts` (8), `queue.test.ts` (3), `player.e2e.test.ts` (`the_buttons_drive_the_player_in_every_form`) |
| `tests/e2e/player.e2e.test.ts`, `tests/e2e/player-youtube.e2e.test.ts`, `tests/media/youtube-fake.ts`, `scripts/run-app.ts`, `scripts/youtube-real.ts`, `.github/workflows/player.yml` | novos (plano 5): o e2e com a página falsa nos três sistemas e o e2e com o YouTube real em máquinas com IP residencial | `player.e2e.test.ts` (21), `player-youtube.e2e.test.ts` (1) |
| `src-tauri/src/update/`, `app_exit.rs`, `instance.rs`, `helpers.rs`, `log.rs`, `src-tauri/windows/hooks.nsh`, `scripts/release/`, `tests/release/`, `.github/workflows/{packages,package,update-e2e,release}.yml` | novos (plano 8). Os `verify-*-package.mjs` do repo arquivado serviram de lista de conferência; nenhuma linha veio de lá, nem chave ou endereço de atualização | `update::rules`, `update::agenda`, `scripts/release/*.test.ts`, `packaged.e2e.test.ts`, `update.e2e.test.ts` |
| `src-tauri/icons/app-icon.svg`, `menu-bar.svg` | `e396b9ea:docs/assets/brand/linea-app-icon.svg`, `5597044e:docs/assets/brand/linea-menu-bar-template.svg` (verbatim). Os PNG, `.icns` e `.ico` saem deles por `scripts/release/make-icons.sh`: os de antes tinham fundo branco, e os três PNG do pacote eram os do modelo do Tauri | `scripts/release/icons.test.ts` |

## Extensão do navegador: origem de cada módulo

Do `browser-extension/` de `88cc64d6` ficou só o que diz qual vídeo toca, onde e em que ponto. Ficaram lá o Apple Music, as letras e legendas lidas da página, o controle da página e a fila do YouTube Music (plano 7). A `Origem` exata está no cabeçalho de cada arquivo.

| Módulo | Origem (`ref:caminho`) | Testes |
|---|---|---|
| `extension/` (`provider`, `player`, `page-state`, `video-geometry`, `report`, `lifecycle`, `background`, `options`) | `88cc64d6:browser-extension/` (`provider.js`, `youtube-metadata.js`, `page-media-state.js`, `video-geometry.js`, `bridge-reporting.js`, `lifecycle.js`, `background.js`, `options.js`). Mudanças: um relatório só, com o `mediaSession` cru; a geometria vai em números crus e a conta é do app; o zoom e o começo da página vêm do service worker; a página se despede no `pagehide`; as permissões são `storage`, `scripting`, o YouTube e a ponte | `extension/tests/` (os casos da antiga que ainda valem, reescritos sobre uma página falsa) |
| `extension/captions-hide.js`, `consent.js`, `content-scripts.js`, `fonts/` (a Inter do app, OFL), `_locales/`, `store/`, `PRIVACY.md`, `scripts/extension/` | novos | `manifest.test.js`, `pack.test.ts` |
| `crates/linea-core/src/browser/` (`report`, `cell`, `enrich`) | novo: o relatório só acrescenta à faixa que o sistema mostra, por uma regra (os nomes do `mediaSession` e o relógio) | `browser/tests.rs` (39) |
| `src-tauri/src/bridge/` | novo: duas rotas em `127.0.0.1:17931`, só para a origem da extensão | `bridge/tests.rs` (15) |
| `src-tauri/src/attached/` (`geometry`, `policy`, `screens`) | `88cc64d6:src-tauri/src/overlay/shared_attached.rs` (`video_frame`), `shell_kind_core.rs` (`overlay_shell_kind_from_parts`, o tamanho da faixa) e `card_frame.rs` (`AttachedExitDebounce`, aqui por tempo). Mudanças: a conta conta com a borda de baixo do navegador; `screens.rs` é novo | `attached/tests.rs` (23) |
| `tests/e2e/extension.e2e.test.ts`, `tests/extension/`, `tests/e2e/extension-youtube.e2e.test.ts` | novos: a extensão de verdade num Chrome, com um YouTube local, nos três sistemas; e, à mão, no YouTube real | 27 e 1 |

Os números estão em `docs/spikes/extension-gate.md`.

## Sincronia por áudio: origem de cada módulo

O `crates/linea-sync` traduz para Rust o que o spike `spikes/sync-gate/` do repo antigo validou (resultados em `docs/spikes/sync-gate/RESULTS.md`), sem mudar as regras, menos duas: `align/sections.rs` separa a letra em trechos antes da janela de ±25 s, e a âncora de uma linha só conta as palavras dela cantadas juntas. A origem vem dos cabeçalhos `// Origem:` (regra 6); o que não tem cabeçalho é novo. A paridade com o JS do spike é conferida por `examples/parity.rs`, sobre letras e palavras reais que não entram no git.

| Módulo | Origem (`ref:caminho`) | Testes |
|---|---|---|
| `align/anchors.rs` (e `text/mod.rs` do `linea-core`, onde o `tokenize` está) | `10c20deb:spikes/sync-gate/word-align.mjs` (`tokenize`, `closeEnough`, `wordAnchors`, `alignUnsyncedWords`). Mudança, só em letra com tempo: contam as palavras da linha cantadas juntas (`together`), e um empate entre dois grupos só dá âncora onde as linhas vizinhas estão; o `examples/parity.rs` acusa `wordAnchors` diferente onde o JS juntava palavras distantes | `align/tests.rs` |
| `align/gate.rs` | `10c20deb:spikes/sync-gate/calibration.mjs` (`earlyOffsetGate`, `localOffsets`, constantes); `parity.mjs` (como `line_times` leva o offset do trecho confiável mais próximo, hoje só dentro do trecho). Mudança: enquanto falta áudio, as linhas só saem de onde estão na tela por uma posição que explique algo ouvido que a da tela não explica, um trecho de cada vez (`keep_unless_better`); com a música inteira ouvida, a resposta não depende do que estava na tela. Limites conhecidos: se um pedaço do áudio nunca chega, a regra segue valendo, e a última resposta pode depender de onde a sessão começou; e um trecho que fica ao lado de um que recua, ou avança, por cima dele empilharia linhas até a resposta seguinte (nas 45.055 respostas simuladas de 31 pares, nenhuma pilha a mais que sem a regra). Medida e não adotada: segurar a primeira correção enquanto outra posição da letra explica tantas palavras quanto a escolhida. Ganha quase só onde a letra já estava certa sem ajuste; com o áudio 15 ou 30 s mais tarde, como num clipe com introdução, ela deixa mais segundos errados na tela | `align/tests.rs` |
| `align/sections.rs` | novo: os trechos de deslocamento constante de um clipe com cenas inseridas ou cortes, e a pausa da voz, ou de todo o som, que explica a mudança. Numa música de um trecho só, `line_times` dá o mesmo que o JS; nas com cenas (Telephone e fufn, no spike), o `examples/parity.rs` acusa `lineTimes` diferente, e só ele. Um verso repetido só vale meio contra os deslocamentos em que outra linha com as palavras dele seria cantada ali; contra os outros vale inteiro, se há linha única ouvida antes e depois dele. Limite conhecido: num clipe com várias cenas, os versos que o reconhecedor não ouve ficam no trecho vizinho (no Telephone, de 9 a 24 linhas das 62, conforme onde o áudio é cortado; média 18,3). Outro: a linha ao lado de uma cena falada, se não dá âncora, pode ficar do lado errado (32,5 s fora no fufn, com dois de três cortes do áudio). A pausa não decide: a cena acrescenta 32,4 s, e a maior pausa ali tem de 3,2 a 10,4 s e acaba dentro da cena, não onde a música volta. Outro: com uma cena, um corte grande e quase nada ouvido, a regra do verso repetido pode aceitar uma letra que antes ficava sem ajuste (1 de 8.700 casos simulados, com 80% da música sem voz ouvida: 46 de 64 linhas erradas, erro médio de 36,8 s contra 23,8 s sem ajuste); ela piora 20 desses casos, todos com cena ou corte, e no total baixa as linhas erradas de 67.673 para 64.931 | `align/tests.rs` |
| `align/chunks.rs` | `10c20deb:spikes/sync-gate/word-align.mjs` (`mergeWordStreams`) | `align/tests.rs` |
| `text/zh.rs` do `linea-core` | `10c20deb:spikes/sync-gate/zh.mjs`, com a tabela `TSCharacters.txt` do OpenCC (Apache-2.0) caractere a caractere | `align/tests.rs` |
| `fetch/equivalent.rs` | `10c20deb:spikes/sync-gate/equivalent.mjs` (`pickEquivalent`, `ALTERNATE_VERSION`); `equivalent-clips.mjs` (`browserPick`) | `fetch/tests.rs` |
| `examples/common/mod.rs` | novo: o leitor de LRC dos exemplos é o do `linea-core` (`parse_lrc_lines`) | — |
| `fetch/mod.rs`, `fetch/ytdlp.rs` | novos: yt-dlp fixado e conferido, download sob demanda (a busca do yt-dlp saiu em 2026-12-15). Pode haver mais de um Linea na mesma máquina (no Mac, no `control`, com um `LINEA_CONFIG_DIR` próprio), então a atualização (`-U`) roda numa cópia ao lado, com trava de arquivo entre processos (`yt-dlp.updating.lock`), e só troca o binário, por `rename`, com `yt-dlp.in-use.lock` livre de downloads | `fetch/tests.rs` |
| `fetch/searched.rs` | novo (plano 5): o `SearchedAudio`, a busca de vídeos do YouTube (`linea-core` `youtube/videos.rs`) com `pick_equivalent` e o download do yt-dlp | `fetch::searched` (testes no próprio arquivo) |
| `audio/` (`mod.rs`, `webm.rs`) | novos: AAC (symphonia) e Opus em WebM (leitor próprio + libopus) para 16 kHz mono | `audio/tests.rs` |
| `asr/` (`crisp.rs`, `provision.rs`, `mod.rs`) | novos: servidor CrispASR residente e supervisionado, download conferido do modelo e do binário, regra Vulkan/CPU | `asr/tests.rs` |
| `session/` (`mod.rs`, `coverage.rs`, `cache.rs`, `lang.rs`) | novos: a sessão por faixa, os pedaços a partir do playhead, as palavras guardadas por upload, a língua da letra | `session/tests.rs` |
| `crates/linea-runtime/` (`download.rs`, `on_demand.rs`, `backend.rs`, `system.rs`, `server.rs`, `accelerator.rs`) | saiu de `asr/` e de `on_demand.rs` do `linea-sync` (plano 6, Task 2): o download conferido, o início no primeiro uso, a regra Vulkan/CPU, as DLLs do Windows e o servidor residente, que a sincronia e a tradução usam. Novo: a vez da sincronia antes do próximo lote (`accelerator.rs`) e a escolha do backend feita uma vez só quando os dois partem juntos | `linea-runtime` `tests.rs`, `on_demand::tests` |
| `crates/linea-translate/` | novo (plano 6, Tasks 5 e 6): a tabela de motores, os modelos fixados, o Opus-MT no CTranslate2, o Qwen no `llama-server`, a sessão por faixa e o cache. A regra de esconder a tradução igual à linha vem do LyricFever (MIT), só a ideia | `linea-translate` `tests.rs` |
| `crates/linea-core/src/playback/translation.rs`, `src-tauri/src/control/translate.rs`, `src/lib/translationPill.ts` | novos (plano 6, Tasks 4, 6 e 7): os tipos da tradução e a sessão no hub, o tradutor falso do build `control` e a pílula da tradução. `src/lib/Pills.svelte` é o antigo `SyncPill.svelte` | `playback/tests/translation.rs`, `translationPill.test.ts`, `translation.e2e.test.ts` |
| `crates/linea-proc/` | `src/unix.rs` vem de `linea ff4859c:crates/linea-media/src/mediaremote/stream.rs` (o vigia em `sh` do plano 2); `windows.rs` (Job Object) é novo | `linea-proc` `tests.rs` |
| `src-tauri/src/control/local_audio.rs`, `tests/e2e/sync.e2e.test.ts`, `tests/media/lrclib-fake.ts`, `scripts/fixtures/make-sync-fixture.sh`, `scripts/headless/provision-sync-runtime.sh`, `examples/anchors.rs` | novos: o áudio local do build `control` (`fake --audio`), o LRCLIB e o NetEase falsos e o e2e da sincronia | `local_audio::tests`, `sync.e2e.test.ts` (1) |

## Fontes de mídia: números medidos

Chrome tocando um tom local nas máquinas do GitHub (`tests/media/system-source.test.ts`, 2026-12-07). Erro = posição da fonte menos o `currentTime` do Chrome.

| SO, fonte | Relógio: mediana / p95 | Depois de um seek (+3 s) |
|---|---|---|
| Linux, MPRIS | 25 / 56 ms | 84 ms |
| Windows, GSMTC | 71 / 76 ms | 78 ms |
| Mac, MediaRemote (data de reprodução, PR #6) | 101 / 105 ms | 29 ms |
| Mac, MediaRemote (`timestamp`, antes do PR #6) | 246–427 ms atrasado, constante por evento | 166–674 ms atrasado |

**Mac: corrigido em 2026-12-07.**
- **Causa:** o Chrome publica a posição do seu último evento (play, seek, pausa) e a data desse evento, na chave `kMRMediaRemoteNowPlayingInfoCurrentPlaybackDate` (Chromium, `now_playing_info_center_delegate.mm`). O leitor usava o `timestamp` do MediaRemote, que marca quando a informação chegou, alguns centésimos de segundo depois. Por isso o atraso era fixo dentro de cada evento.
- **Correção:**
  - um patch no adapter emite essa data (`playbackDateEpochMicros`);
  - o leitor prefere a data ao `timestamp`;
  - sem a data, o leitor continua no `timestamp`. Os apps nativos não foram medidos.
- **Medido no Mac do CI, com o Chrome tocando:** contra o relógio do Chrome, o erro ficou em 27–71 ms com a data e em 129–386 ms de atraso com o `timestamp`. Vale tocando, depois de 4 seeks e depois de 2 pausas.
- **Teste (PR #6):** o do Mac passou a ter os mesmos limites do Linux e do Windows, medidos desde a partida. O plano 4 trocou isso pelo contrato do item abaixo.
- **Limite do próprio Chrome, na partida (plano 4, 2026-12-08):** quando a música começa, o Chrome publica "posição 0 na data do play" antes de o relógio dele andar, e mantém essa âncora enquanto toca: 20 s depois, o `get` do MediaRemote ainda diz posição 0 na mesma data. O Linea reproduz a âncora como foi publicada (erro de 523 ms contra 524 ms recalculados da data; 93 contra 95 ms em outra execução). No Mac virtual do CI público (M1, sem placa de som), esse atraso da partida foi de 0 a 524 ms; depois de qualquer seek ou pausa, de 23 a 45 ms. Por isso o teste do Mac exige duas coisas: a leitura igual à âncora publicada (até 5 ms) e o limite de 200 ms depois de um seek. O atraso da partida é medido e impresso, mas não reprova o teste. Num Mac com saída de áudio real ele não foi medido.

Ficaram fora de propósito: QQ (não está na seção 4.3 do spec), TTML/Apple Music (não há player da Apple), `url_policy` (só servia TTML e capas), e a letra e as legendas lidas da página do YouTube pela extensão antiga. A letra do YouTube Music e a legenda curada vieram depois, novas (plano 7, Task 6).

## Sincronia: números medidos

Sessão real (`crates/linea-sync/examples/sync_probe.rs`, 2026-12-07), num desktop Linux com AMD Radeon RX 6750 XT e 12 núcleos, sob carga de outros processos (~29).

- **Pipeline:** YouTube real, yt-dlp com `-f 251/140` e CrispASR com o nano Q8.
- **Fonte:** `mediaremote:com.google.Chrome` (regra de navegador), com o título que o navegador mostra.
- **Playhead:** parte do 1º verso − 3 s e anda em tempo real.
- **Cache de palavras:** nenhum; cada rodada começa sem ele.
- **Formato:** o yt-dlp escolheu o 251 (Opus em WebM) nas 3 faixas.

**Colunas:**
- **Tempo:** até a 1ª correção, contado desde o início da sessão. Inclui a busca (~2 s), o download (~3 s) e a decodificação.
- **Quente:** o servidor já estava de pé (subiu em 0,3–0,5 s antes).
- **1º uso:** o servidor sobe no 1º pedaço, como no app, com a carga do modelo (0,3–1,2 s).
- **Offset:** mediana de `tempo − tempo do LRC` nas linhas, na 1ª correção.

| faixa (vídeo) | Vulkan quente | Vulkan 1º uso | CPU quente | CPU 1º uso |
|---|---|---|---|---|
| olivia-the-cure (`OA2YUsJyQI0`) | 6,6 s · −30 ms | 8,2 s · −165 ms | 7,0 s · −162 ms | 7,9 s · −159 ms |
| love-wins-all (`JleoAppaxi0`) | 6,8 s · 32798 ms | 7,2 s · 32801 ms | 7,3 s · 32831 ms | 7,6 s · 32825 ms |
| light-years (`T4SimnaiktU`) | 5,7 s · −186 ms | 6,4 s · −190 ms | 5,7 s · −132 ms | 6,5 s · −16 ms |

- **Metas de tempo:** cumpridas em todas as rodadas (quente: ≤ 10 s no Vulkan, ≤ 60 s na CPU). O 1º uso também ficou abaixo de 10 s.
- **Offset contra a legenda de referência:** a meta deixou de ser a igualdade com o offset de uma rodada do spike, que varia de uma rodada para outra. Agora ela mede o erro mediano da letra corrigida contra a legenda curada nos 30 s depois do 1º verso (`spikes/sync-gate/offset-truth.mjs` do repo antigo). Esse erro precisa ficar em até 300 ms e não pode passar o da letra do LRCLIB sem correção em mais de 50 ms. Cumprida nas 12 rodadas:

| faixa | LRCLIB sem correção | Vulkan quente | Vulkan 1º uso | CPU quente | CPU 1º uso |
|---|---|---|---|---|---|
| olivia-the-cure | 247 ms | 217 ms | 82 ms | 85 ms | 88 ms |
| love-wins-all | 32.792 ms | 20 ms | 20 ms | 50 ms | 44 ms |
| light-years | 265 ms | 126 ms | 122 ms | 133 ms | 249 ms |
- **Por que o offset da mesma faixa varia:** o 1º pedaço começa no playhead do fim da decodificação, e esse ponto muda de rodada para rodada (5,0–6,4 s depois do início). Pedaços diferentes dão âncoras diferentes.
- **Sessão inteira:** 10–15 s no Vulkan, 19–26 s na CPU.
- **Formato 251 real:** decodifica com o leitor WebM próprio + libopus. Ex.: `OA2YUsJyQI0.webm`, 5.193.212 bytes → 4.745.176 amostras = 296,57 s (faixa de 297 s), em ~0,6 s.
- **Rodada anterior, com o formato 140 (AAC):** antes desta correção, olivia deu +10 ms (Vulkan) e −127 ms (CPU) na 1ª correção. A regra de formato vem desta medição:
  - o 140 chega 36 ms depois do 251;
  - nas 15 faixas do spike, o erro por trecho do 1º verso soma 4926 ms com o 251 e 5124 ms com o 140;
  - na 1ª correção de olivia, o erro contra a legenda é de 50 ms com o 251 e de 230 ms com o 140.
- **Língua:** `language_of` acerta 15/15 nos LRCs do spike (`examples/lang_check.rs`).
- **e2e da sincronia** (`tests/e2e/sync.e2e.test.ts`): o fixture de espeak-ng dá 8 âncoras em 8 linhas. O download do runtime sai do prazo do teste: `provision-sync-runtime.sh` o faz antes, cronometrado à parte (no mesmo desktop Linux, 2026-12-08, cache frio: 112,9 s para o modelo e o CrispASR Vulkan; quente: 1,0 s). Contado desde `found`, a 1ª correção chegou em 2,6 s nesse desktop (Vulkan, frio ou quente; 2,6 s também na CPU quente) e em 21,3 s no 1º `sync-linux` do CI (CPU; CrispASR baixado e escolhido dentro desse tempo, modelo do cache).
- **Mac (Metal):** sem sessão real medida num Mac. O job `asr-macos` do CI prova a transcrição com Metal, não a sessão: a meta de ≤ 10 s no Mac não foi medida (a rede do GitHub não alcança o YouTube).

**Com o id do vídeo** (`sync_probe --video-id`, 2026-12-14): o player do Linea sabe qual vídeo toca, e a sessão pula a busca da faixa equivalente.
- **Rodadas:** mesmo desktop Linux (RX 6750 XT, 12 núcleos, carga ~10), Vulkan quente, sem cache de palavras, com os mesmos títulos, LRCs e playheads da 1ª tabela.
- **Comparação:** em cada faixa, o caminho com busca rodou logo antes, na mesma hora.
- **Colunas:**
  - **Com busca** e **com o id:** tempo até a 1ª correção · offset, como na 1ª tabela.
  - **Busca:** quanto a busca levou na rodada com busca.
  - **Ganho:** com busca − com o id.

| faixa (vídeo) | com busca | com o id | busca | ganho |
|---|---|---|---|---|
| olivia-the-cure (`OA2YUsJyQI0`) | 6,5 s · −160 ms | 4,0 s · −31 ms | 2,5 s | 2,5 s |
| love-wins-all (`JleoAppaxi0`) | 6,3 s · 32888 ms | 4,8 s · 32840 ms | 2,0 s | 1,5 s |
| light-years (`T4SimnaiktU`) | 6,2 s · −190 ms | 3,8 s · −114 ms | 1,9 s | 2,4 s |

- **Ganho:** fica perto do tempo da busca, mais ou menos a variação do download, que levou de 2,6 a 3,9 s nestas 6 rodadas.
  - love-wins-all ganhou 0,5 s menos que a busca: o download da rodada com o id levou 3,9 s, contra 3,4 s.
  - light-years ganhou 0,5 s mais: o download da rodada com o id levou 2,7 s, contra 3,3 s.

## Player do YouTube: números medidos

Medidos no player em quadro, que saiu em 2026-12-24; os da página do YouTube Music ainda não foram tirados.

O app inteiro com o YouTube real (`tests/e2e/player-youtube.e2e.test.ts`, plano 5, Task 8, 2026-12-14), em
máquinas com IP residencial. O detalhe de cada rodada e as medições 1 a 5 ficam em
`docs/spikes/sync-gate/results/embed.md` ("YouTube real no app").

As faixas abaixo deixam de fora a rodada B do Windows (PC sob carga de 50 a 66, VM travando), que está só no
`embed.md`. Os números do AppImage vêm de um build local com `bundleMediaFramework: true`, chave que não está no
repositório: o dono dela é o plano 8, Task 1 (sem ela, o AppImage não toca: erro 5).

- **Tocar:** da ordem de tocar ao estado `playing`, 1,9 a 2,9 s no Linux e no Windows (carga do PC de 3 a 36) e
  1,8 a 3,2 s no Mac do dono (6,3 s na 1ª rodada do AppImage, carga ~10); 10 s de posição em 11,8 a
  13,1 s (16,2 s no AppImage); o relógio do player andou no ritmo do relógio da parede
  (0,9996 a 1,0001).
- **Letra:** `found` 2,9 a 5,3 s depois da ordem de tocar no Linux e no Windows (7,2 s na 1ª rodada do AppImage),
  3,8 e 6,3 s no Mac; sempre do LRCLIB.
- **Sincronia:** `corrected` 10,9 a 16,5 s depois de `found` no PC Linux em build debug e 4,9 s no AppImage
  (release), com o CrispASR em Vulkan (o teste imprime o `backend.json` do runtime: `{"backend":"vulkan"}`);
  na VM Windows (só CPU, build debug), 20,4 e 24,2 s com o PC quieto (carga ~3) e 68,7 s com carga ~14; 14,8 s
  no Mac (Metal, build debug). Por partes (log do app): no Linux, o download leva 3,1 a 3,6 s, a decodificação
  7,2 s no debug e 0,7 s no release, e a transcrição da faixa inteira 4 a 5 s em 23 a 24 pedaços; no Windows
  quieto, o download leva 7,1 e 10,6 s, a decodificação (debug) 10,5 a 10,8 s, e cada pedaço 1,0 a 1,9 s no CPU
  (6 e 8 pedaços até o fim do teste); no Mac, o download 8,5 s, a decodificação (debug) 5,6 s, e a faixa inteira
  2,7 s em 23 pedaços de 50 a 432 ms.
- **Download do áudio:** o YouTube responde 403 a cerca de 1 em 6 downloads do yt-dlp, sem relação com o player
  tocar ou com a versão do yt-dlp. Foi o que parou a sincronia no `.deb`; a 1ª rodada do Mac do dono é a 1ª
  ocorrência vista, provável e sem prova. Desde a decisão do dono (2026-12-15), o download recusado roda de novo
  uma vez (medição e regra no `embed.md`).
- **Paradas falsas:** 0 em 660 pares de leituras no Linux, 0 em 530 no Windows e 0 em 224 no Mac; só aparecem
  nas travadas da VM sob carga.
- **Minimizar e voltar:** minimizar pausa; `action play` mostra a janela em 12 a 133 ms (Windows) e 382 a 464 ms
  (Mac) e volta a tocar em 277 a 386 ms (Windows) e 485 a 628 ms (Mac), do mesmo ponto. No Linux não é medido
  (Xvfb sem gerenciador de janelas).
- **Anúncio:** nenhum visto.
- **Sessão do próprio webview:** no Linux, o nome MPRIS é `org.webkit.app-<sha256 do executável>`, sem nome de
  GApplication, também no `.deb` extraído e no AppImage (o caminho do executável montado, que muda a cada
  abertura); `OwnIdentity` calcula o mesmo nome nos três. Com a janela escondida (o player para), a sessão
  continua visível no Mac e quase sempre no Linux (sumiu em 1 das 9 rodadas de bf1c6ce); no Windows, só na
  rodada C (carga ~14), não em B (VM travando) nem em D1 e D2 (PC quieto): ao acaso ou por carga, ainda não
  separado. O relógio do app nunca a toma; o teste diz se o
  filtro foi exercitado (a prova ao vivo no Windows é a rodada C).
- **Identidade:** o quadro não recebe Referer nos três sistemas (no Windows, desde o `referrerpolicy="no-referrer"`
  no iframe, decisão 7 do dono) e o `widget_referrer` chega como pedido (`https://app.linea.desktop`), sem
  `gporigin`. Antes, no Windows, a IFrame API o trocava pelo Referer da página (`http://tauri.localhost/`).

## Inventário das branches nunca mergeadas (spec 7.1)

São 25 branches remotas fora do master. Só 4 commits trazem correção de produto que ainda falta:

| Commit | O que é | Destino |
|---|---|---|
| `f31057fe` | Letras: identidade corrigida no mesmo vídeo, `LyricTimingQuality`, cache v4 | **Trazer.** Fonte dos arquivos de letra (plano 1) |
| `48e7fbb4` | Assinatura macOS: entitlements separados do `Info.plist` | **Trazer** só a config (plano 1, Task 1), sem `automation.apple-events` |
| `5fa935bc` | Fundo compartilhado do painel flutuante (`FloatingPanel.svelte`) | **Trazer** no plano da UI flutuante |
| `3e474418` | Ação de superfície tipada (`resolveSurfaceAction`) | **Trazer só o padrão** no plano da UI; os comandos dependiam do player antigo |

O resto foi descartado:

| Branches | Por quê |
|---|---|
| `chore/beta2..4-*-provenance`, `chore/beta4-windows-build`, `fix/lyrics-metadata-correction` | Cadeia da beta: só o que está acima é produto; o restante é CI, versão, evidência e Swift |
| `fix/moss-vulkan-runtime`, `feat/private-beta-delivery` | Já no master antigo; empacotamento da beta privada |
| `fix/linux-mpris-metadata`, `fix/beta-diagnostics-delivery`, `fix/onboarding-window-ownership`, `fix/mandatory-updater-signing`, `chore/restore-linux-ci-runner` | Já no master antigo |
| `feat/beta-package-candidate-80` (`-v2`, `-v3`) | Vazias |
| `chore/closed-beta-readiness` | Só docs da beta fechada |
| `fix/web-ui-parity-gaps` | Só faz sentido com o painel Swift, que não vem |
| `devin/*` | Provisionamento de ASR contrário ao rumo atual; skill de teste do Windows antigo |
| `spike/cross-platform-shell-bakeoff` | Spike Electron × Tauri, decidido (Tauri) |
