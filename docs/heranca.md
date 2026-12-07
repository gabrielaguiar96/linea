# Herança do código antigo

O Linea foi reescrito a partir do repo privado `lyric-overlay-plus` por transplante seletivo. Os módulos vieram com os seus testes, e o resto ficou arquivado lá. Este arquivo registra de onde veio cada parte.

## Módulos transplantados

| Módulo no repo novo | Origem (`ref:caminho`) | Testes que vieram |
|---|---|---|
| `src-tauri/Entitlements.plist`, `Info.plist`, `tauri.conf.json` (entitlements) | `48e7fbb4` (só a config) | `scripts/bundle-config.test.ts` (novo) |
| `crates/linea-core/src/types.rs` | `f31057fe:lyrics/types.rs` (sem as structs de diagnóstico), `timestamp_types.rs`, `document_wire.rs`; `360b4df9:sync_pipeline/calibration/types.rs` (`SyncCalibrationAnchor`); `360b4df9:audio/audio_types.rs` (`SpeechTranscriptionSegment`) | testes de `types.rs`, `timing_quality_tests`, `document_identity_wire_tests`, mais `normalization_strips_youtube_noise` (novo) |
| `crates/linea-core/src/identity.rs` | `f31057fe:lyrics/identity.rs` (só as funções puras; o que dependia do estado da extensão ficou) | `identity::tests` (3) |
| `crates/linea-core/src/track_normalization.rs` | `360b4df9:track_normalization.rs` (inteiro) | todos os do arquivo |
| `crates/linea-core/src/calibration/` (`fit`, `interpolate`, `sections`, `gate`) | `f31057fe:lyrics/mod.rs`, linhas 1788–2565 e 3233–3275 (o ajuste era privado dentro do módulo de letras) | `quality_gate`, `interpolation`, `calibrated_document`, `interpolate_intro_outro`, `global_transform` (menos o teste de âncoras de legenda), `multi_section` |
| `calibration::calibrate` | decisão de `align_lyrics_to_whisper` (`f31057fe:lyrics/mod.rs` 2579–2662), sem emitir, cachear nem sentinela | `calibrate_tests` (2, novos) |
| `crates/linea-core/src/diag.rs` | novo: os `log_event` antigos viram `tracing::debug!` | — |
| `crates/linea-core/src/lyrics/{parse,netease}.rs`, `lyrics/lrclib/` | `f31057fe:lyrics/parse.rs`, `netease.rs`, `lrclib/*`. Mudanças: URL base como parâmetro; sem letra, uma falha de rede vira `Err` (o LRCLIB antigo engolia os erros, e o NetEase tratava código de erro no corpo como "sem letra"), para o hub poder tentar de novo | `parse` (4), `netease` (18), `lrclib/tests.rs` (48) |
| `crates/linea-core/src/lyrics/provider.rs` | novo: interface `LyricsProvider` sobre `lrclib::fetch_lyrics_with_match` e `netease::fetch_lyrics` | `provider::tests` (9) |
| `crates/linea-core/src/lyrics/cache.rs` | `f31057fe:lyrics/cache.rs`: chave e schema v4. O sentinela de calibração virou uma trava simples (um documento `Calibrated` não é sobrescrito por um `Provider`) | testes da chave (portados) e 5 novos de leitura, escrita e trava |
| `crates/linea-core/src/lyrics/guards.rs` | `f31057fe:lyrics/mod.rs` 59–63, 84–136, 852–870, 2887–3074 (validação cruzada, guarda de artista, recall do título, decisão de servir o cache) | `cross_validation_tests`, `wrong_track_guard_tests`, `lrclib_content_recall_bypass` |
| `crates/linea-core/src/playback/`, `src-tauri/src/app_state.rs`, `src-tauri/src/control/`, `tools/linea-ctl.ts`, `scripts/headless/run-linux.sh`, `src/` | novos (o relógio, a CLI de controle e o teste em background substituem as costuras de dogfood antigas, spec 7.4) | `playback::tests` (27), `state.test.ts` (6), `linea-ctl.test.ts` (9), `control::tests` (6), `tests/e2e/base.e2e.test.ts` (5) |
| `crates/linea-core/src/lyrics/resolve.rs` | a regra do caminho principal de `resolve_lyrics_for_track` (`f31057fe:lyrics/mod.rs` 265–698), sem TTML, CC, QQ, YTM, emissão nem upgrades em background | `resolver_tests` (6, novos, mais 1 de rede `#[ignore]`) |
| `crates/linea-media/` (`choose`, `latest`), `crates/linea-core/src/playback/router.rs` | novos: escolha de sessão (tocando > pausado; quem já é dono fica), cache com tolerância de 1 s a metadado vazio, regra fake > sistema (spec 4.2) | `linea-media` `tests.rs` (15), `playback::tests` (router, 4) |
| `crates/linea-media/src/mpris/` | `360b4df9:src-tauri/src/media/linux_mpris.rs` e `linux_mpris_metadata.rs`: parser e I/O D-Bus. Mudanças: vira `NowPlaying`, com relógio no ponto médio da chamada; sai o retrato de UI (capacidades, volume, capa, `player_kind`) e a guarda "navegador é da extensão"; `mpris:length` sem sinal também é lido | `mpris::tests` (8), `dbus_io::tests` (5, 4 portados) |
| `crates/linea-media/src/gsmtc/` | `360b4df9:src-tauri/src/media/windows_gsmtc.rs`: leitura e controle. Mudança: o relógio vale no `LastUpdatedTime` da sessão (o antigo usava a hora da leitura, o que atrasava a letra entre eventos); sai o retrato de UI | `gsmtc::tests` (10) |
| `crates/linea-media/src/mediaremote/`, `scripts/macos/build-mediaremote-adapter.sh` | novos: o `macos_mediaremote.rs` antigo só tinha o nome. Lê `mediaremote-adapter` (BSD-3, `THIRD_PARTY.md`) por `/usr/bin/perl`; depois de um seek, relê com `get`. O adapter roda atrás de um vigia em `sh` que o mata quando o app fecha ou cai | `mediaremote::tests` (12), `stream_tests` (5) |
| `crates/linea-core/src/artwork/` | `346c2e17:src-tauri/src/artwork/album_resolver.rs` (funções puras, verbatim) e `data_url.rs`. Mudanças: o provedor tem URL base (testado contra servidor local), só baixa de `https://*.mzstatic.com`, teto de 2 MB; a capa segue a faixa no hub com o mesmo epoch e o mesmo backoff da letra | `itunes_tests` (9, portados), `artwork::tests` (6), `playback::tests` (capa, 5) |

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
- **Teste:** o do Mac passa a ter os mesmos limites do Linux e do Windows.

Ficaram fora de propósito: QQ (não está na seção 4.3 do spec), TTML/Apple Music (não há player da Apple), `url_policy` (só servia TTML e capas), letra do YTM e CC do YouTube (plano da extensão).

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
