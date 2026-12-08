# Fase 1, plano 2 — Fontes de mídia reais (MPRIS, GSMTC, MediaRemote)

> Registro histórico deste plano (texto como executado). O código antigo que ele cita fica no repo privado arquivado `lyric-overlay-plus`.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** o Linea passa a seguir o player que está tocando de verdade nos três sistemas, e a controlá-lo (tocar, pausar, pular, buscar):
- Linux: MPRIS;
- Windows: GSMTC;
- Mac: MediaRemote, via `mediaremote-adapter`.

A letra aparece com a linha ativa certa. Tudo é provado com player real em background (navegador tocando um tom local, sem som e sem tela) nas máquinas do GitHub e numa máquina Linux de testes.

**Architecture:**
- Crate novo `crates/linea-media`:
  - **Parsers puros**, compilados e testados em qualquer SO: retrato do sistema → `NowPlaying`.
  - **Leitores por plataforma** (`#[cfg]`): cada um roda em uma thread própria e grava o último `NowPlaying` num cache. Assim `current()` só lê memória.
- O núcleo ganha `SourceRouter`, com a regra de escolha da seção 4.2 escrita e testada: a fonte falsa vence quando tem faixa (só em build `control`); fora isso, vence a fonte do sistema.
- O trait `NowPlayingSource` ganha `act()`. A CLI `action` passa a controlar o player real.

**Tech Stack:**
- Rust 2021.
- `dbus` 0.9 (Linux); `windows` 0.62 só com `Media_Control` e `Foundation` (Windows).
- `/usr/bin/perl` + `mediaremote-adapter` (Mac): BSD-3, commit `9e9dcbe4f05e322a35e818c256b3e960c3a74f28`.
- Testes de player real: bun + Chrome por CDP.

**Spec:** `docs/specs/2026-12-05-linea-revival-design.md`, seções 4.2 e 7.4. Os números do relógio estão em `docs/spikes/sync-gate/results/clock.md`.

**Referências no repo antigo** (`origin/master`):
- `src-tauri/src/media/linux_mpris.rs` e `linux_mpris_metadata.rs`: parser MPRIS, I/O D-Bus e testes de wire. É transplante.
- `src-tauri/src/media/windows_gsmtc.rs`: leitura e controle GSMTC. É transplante, com uma correção de relógio (Task 4).
- O `macos_mediaremote.rs` antigo só tem o nome. O leitor do Mac é escrito do zero.

## Global Constraints

- **Regra de escolha (AGENTS.md):** uma fonte dona por decisão, com regra explícita e testada. Não se constrói uma cadeia de reserva: o AppleScript do spec 4.2 é contingência só se o MediaRemote quebrar, e **não entra**.
- **A extensão nunca é dona do relógio** (spec 4.2). Navegador tocando YouTube é lido pela fonte do sistema, e esse é o caso principal. Não se transplanta a guarda antiga "navegador é da extensão".
- **`position_at_ms` vem do relógio da própria fonte**, nunca da hora da leitura:
  - GSMTC: `LastUpdatedTime`;
  - MediaRemote: `timestampEpochMicros / 1000`;
  - MPRIS: ponto médio da chamada D-Bus, porque ali `Position` é ao vivo.
- **Nenhum player é chamado dentro de `current()`.** A leitura acontece numa thread de fundo, a cada 250 ms.
- **O processo do adapter morre com o app:** `kill_on_drop` / kill no `Drop`. É a lição do vazamento do yt-dlp.
- **Sem correção constante de latência por fonte.** Os ~75 ms do Windows e os ~146 ms do Mac foram medidos só com o Chrome. Quem desconta o atraso global é a calibração por áudio (spec 4.4, plano 4); uma constante medida num único player erraria nos outros.
- **Empacotar e assinar** o `MediaRemoteAdapter.framework` dentro do `.app` é do **plano 8**. Aqui o app acha o adapter por `LINEA_MEDIAREMOTE_DIR` (dev e CI).
- Nenhum teste toca áudio nem abre janela na máquina de quem desenvolve. Player real só roda em Xvfb com áudio nulo, ou nas máquinas do GitHub (spec 7.4).
- Clippy com `-D warnings` em cada SO. O clippy do CI é mais novo que o da máquina local.
- Arquivo transplantado leva o cabeçalho `// Origem: lyric-overlay-plus <ref>:<caminho>`. A licença do adapter vai para `THIRD_PARTY.md`.

## Review Focus

1. **Dois players tocando ao mesmo tempo.** O dono do relógio não alterna entre eles: fica o atual enquanto ele toca. Teste na Task 2: `two_playing_sessions_keep_the_current_owner`.
2. **Metadado vazio por um instante na troca de faixa** (o título chega antes do artista, ou some por ~300 ms). A letra não pisca e a busca não recomeça. Teste na Task 2: `brief_empty_metadata_keeps_the_last_track`.
3. **Pausa longa e retomada.**
   - Pausado, com o timestamp da fonte 5 min velho, a posição não anda.
   - Tocando, com o timestamp 5 s velho, a posição anda 5 s.
   - Testes na Task 4 (`gsmtc_position_runs_from_last_updated_time`, `gsmtc_paused_position_does_not_run`) e na Task 5 (o mesmo, para o adapter).
4. **Player ou adapter morre no meio da música e volta.**
   - Na próxima leitura, `current()` vira `None`.
   - Quando o player volta, a leitura retorna sozinha.
   - O adapter é reiniciado com espera crescente, sem processo órfão.
   - Testes: `reader_error_clears_the_current_track` (Task 2) e `adapter_restart_backs_off` (Task 5).
5. **Seek no Mac.** O spike mediu um pulo que ficou ~1,6 s errado por mais de 10 s. Depois de um seek, a posição fica a ≤ 300 ms da referência em até 3 s. É o teste de aceitação `seek_is_exact_within_3s` (Task 6) no runner macOS. Se reprovar, o dono é avisado antes do merge.

---

### Task 1: Controle pela interface da fonte e regra de escolha no núcleo

**Files:**
- Modify:
  - `crates/linea-core/src/playback/now_playing.rs`: `act` no trait; `Next` e `Previous` em `PlaybackAction`.
  - `crates/linea-core/src/playback/fake_source.rs`
  - `crates/linea-core/src/playback/mod.rs`
  - `src-tauri/src/control/server.rs`
  - `tools/linea-ctl.ts`
- Create: `crates/linea-core/src/playback/router.rs`
- Test:
  - `crates/linea-core/src/playback/tests.rs`
  - `src-tauri/src/control/mod.rs`
  - `tools/linea-ctl.test.ts`
  - `tests/e2e/base.e2e.test.ts`

**Interfaces:**
- Produces:
  - `trait NowPlayingSource { fn name(&self) -> &'static str; fn current(&self) -> Option<NowPlaying>; fn act(&self, action: PlaybackAction, now_ms: u64) -> bool { false } }`.
  - `enum PlaybackAction { Play, Pause, Seek(u64), Next, Previous }`.
  - `SourceRouter::new(fake: Option<Arc<FakeSource>>, system: Option<Arc<dyn NowPlayingSource>>) -> SourceRouter`, que implementa `NowPlayingSource`.
  - A CLI `action next|previous`. O 409 passa a ser `{"error":"not applied"}`.

- [ ] **Step 1: Testes que falham**
  - `router_prefers_the_fake_while_it_has_a_track`: `current()` devolve a faixa falsa quando ela existe e a do sistema quando a falsa é `None`.
  - `router_acts_on_the_source_that_owns_the_clock`: `act(Pause)` vai à falsa quando ela tem faixa, senão à do sistema.
  - `router_without_sources_is_empty`: `current() == None` e `act` dá `false`.
  - `fake_source_cannot_skip`: `Next` e `Previous` dão `false`.
  - Roteamento `action next` e `action previous`.
  - `action_response(false)` dá 409 `not applied`.
  - No ts, `buildRequest(["action","next"])`.
  - No e2e, a ação recusada espera `{ error: "not applied" }`.
- [ ] **Step 2:** `cargo test -p linea-core` e `bun test` falham pelos símbolos que faltam.
- [ ] **Step 3: Implementar.**
  - `FakeSource` move o seu `act` inerente para o trait.
  - O router decide por `fake.current().is_some()`.
  - `server.rs` chama `context.router.act`.
- [ ] **Step 4:** `cargo test -p linea-core -p linea --features control` e `bun test` passam.
- [ ] **Step 5:** commit `feat(playback): ação pelo trait da fonte e regra de escolha fake > sistema`.

### Task 2: Crate `linea-media`: escolha de sessão, cache e ligação no app

**Files:**
- Create:
  - `crates/linea-media/{Cargo.toml,src/lib.rs,src/choose.rs,src/latest.rs,src/tests.rs}`;
  - `THIRD_PARTY.md`.
- Modify:
  - `Cargo.toml` (workspace);
  - `src-tauri/Cargo.toml`;
  - `src-tauri/src/app_state.rs`: `AppContext { hub, router, fake }`, e o hub recebe o router;
  - `docs/heranca.md`.

**Interfaces:**
- Consumes: Task 1 (`SourceRouter`, trait com `act`).
- Produces:
  - `pub fn choose(candidates: Vec<NowPlaying>, owner: Option<&str>) -> Option<NowPlaying>`: ordem tocando > pausado com faixa; empate pelo `position_at_ms` mais recente, depois pelo `source`. `owner` é o `source` atual, que fica com o relógio enquanto ainda toca.
  - `pub struct Latest`: `Arc<Mutex<…>>`, com `fn update(&self, read: Result<Vec<NowPlaying>, String>, now_ms: u64)` e `fn current(&self) -> Option<NowPlaying>`.
    - Aplica `choose` com o dono anterior.
    - Com metadado vazio (título e artista em branco), mantém a última faixa por até `EMPTY_GRACE_MS = 1000`.
    - `Err` limpa na hora e registra uma vez por sequência de erros.
  - `pub fn spawn_poller(name: &'static str, interval: Duration, latest: Latest, read: impl FnMut() -> Result<Vec<NowPlaying>, String> + Send + 'static) -> PollerHandle`. Para quando o handle cai.
  - `pub fn system_source() -> Option<Arc<dyn NowPlayingSource>>`: `None` em SO sem leitor ou quando o leitor não sobe.

- [ ] **Step 1: Testes que falham** (`src/tests.rs`)
  - `playing_beats_paused`
  - `paused_with_track_beats_nothing`
  - `two_playing_sessions_keep_the_current_owner`
  - `owner_that_paused_loses_to_one_playing`
  - `brief_empty_metadata_keeps_the_last_track`: vazio por 900 ms mantém a faixa; vazio por 1100 ms dá `None`.
  - `reader_error_clears_the_current_track`
  - `poller_stops_when_the_handle_drops`
- [ ] **Step 2:** `cargo test -p linea-media` falha.
- [ ] **Step 3:** implementar.
  - **Ligação no app:** `AppContext` monta `SourceRouter::new(fake, linea_media::system_source())`, e `fake` só existe em build `control`.
  - **`THIRD_PARTY.md`:** traz o aviso BSD-3 do mediaremote-adapter.
- [ ] **Step 4:** testes e clippy passam, e o e2e atual continua 5/5 (`… run-linux.sh`), porque a falsa vence.
- [ ] **Step 5:** commit `feat(media): crate de fontes do sistema com escolha de sessão e cache`.

### Task 3: Linux, MPRIS

**Files:**
- Create: `crates/linea-media/src/mpris/{mod.rs,metadata.rs,dbus_io.rs}`. O transplante adapta `MediaSessionSnapshot` para `NowPlaying`; não entram o retrato de UI (`capabilities`, `volume`, artwork) nem o `player_kind`.
- Modify: `crates/linea-media/Cargo.toml` (`[target.'cfg(target_os = "linux")'.dependencies] dbus = "0.9"`); `.github/workflows/ci.yml` (`libdbus-1-dev`).

**Interfaces:**
- Produces:
  - `pub(crate) fn now_playing_from_props(bus_name: &str, props: &MprisPlayerProps, read_at_ms: u64) -> Option<NowPlaying>`: `source = "mpris:<cauda do bus>"`; `None` sem título e sem artista; `Position` ausente vira 0.
  - `MprisSource` (Linux), que implementa `NowPlayingSource`: poller de 250 ms. `act`:
    - Play e Pause → `Play`/`Pause`;
    - `Seek` → `SetPosition` com trackid, ou `Seek` relativo sem trackid;
    - Next e Previous → `Next`/`Previous`.

- [ ] **Step 1: Testes que falham**
  - Os portados (`get_all_wire_*`, label, artistas juntados com ", ").
  - `mpris_position_is_stamped_at_the_read`: `position_at_ms == read_at_ms`.
  - `mpris_missing_position_is_zero`.
  - `mpris_without_title_and_artist_is_none`.
  - `no_session_bus_means_no_source` (Linux): com `DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent`, a leitura dá `Ok(vec![])`, sem pânico.
- [ ] **Step 2:** falham.
- [ ] **Step 3:** implementar.
  - A conexão D-Bus vive na thread do poller.
  - `act` abre conexão própria, porque o `dbus::blocking::Connection` não é `Sync`.
- [ ] **Step 4:** `cargo test -p linea-media` e clippy passam.
- [ ] **Step 5:** commit `feat(media): fonte MPRIS no Linux`.

### Task 4: Windows, GSMTC

**Files:**
- Create: `crates/linea-media/src/gsmtc/{mod.rs,winrt_io.rs}`.
- Modify:
  - `crates/linea-media/Cargo.toml`: `[target.'cfg(windows)'.dependencies] windows = { version = "0.62", features = ["Media_Control", "Foundation"] }`.
  - CI: job `media-windows` (Task 6).

**Interfaces:**
- Produces:
  - `pub(crate) struct GsmtcFields { app_id: String, title: String, artist: String, album: Option<String>, status: GsmtcStatus, position_ticks: i64, end_ticks: i64, last_updated_universal: i64 }`.
  - `pub(crate) fn now_playing_from_fields(f: &GsmtcFields) -> Option<NowPlaying>`.
  - `pub(crate) fn universal_time_to_unix_ms(t: i64) -> u64`: o `DateTime` do WinRT é em unidades de 100 ns desde 1601-01-01 UTC. A diferença para 1970 é `116_444_736_000_000_000`.
  - `GsmtcSource` (Windows): poller de 250 ms. `act` usa `TryPlayAsync`, `TryPauseAsync`, `TryChangePlaybackPositionAsync(ms * 10_000)`, `TrySkipNextAsync` e `TrySkipPreviousAsync`, na sessão escolhida.

- [ ] **Step 1: Testes que falham** (puros, rodam no Linux)
  - `universal_time_epoch_is_zero`: `universal_time_to_unix_ms(116_444_736_000_000_000) == 0`.
  - `gsmtc_position_runs_from_last_updated_time`: tocando, com `LastUpdatedTime` 5 s antes de `now`, dá `position_now(now) == pos + 5000`.
  - `gsmtc_paused_position_does_not_run`: mesmo caso, pausado e 5 min velho.
  - `gsmtc_without_title_and_artist_is_none`.
  - `gsmtc_zero_end_time_has_no_duration`.
- [ ] **Step 2:** falham no Linux.
- [ ] **Step 3:** implementar.
  - A I/O WinRT roda na thread do poller, com `.get()` bloqueante.
  - O `GetSessions()` inteiro vai para `choose`.
- [ ] **Step 4:** testes puros passam no Linux. A compilação, o clippy e os testes Windows passam no job `media-windows`.
- [ ] **Step 5:** commit `feat(media): fonte GSMTC no Windows, relógio pelo LastUpdatedTime`.

### Task 5: Mac, MediaRemote via mediaremote-adapter

**Files:**
- Create:
  - `crates/linea-media/src/mediaremote/{mod.rs,adapter_io.rs}`;
  - `scripts/macos/build-mediaremote-adapter.sh`: clona o commit fixado, roda `cmake -S . -B build && cmake --build build` e imprime o diretório que vai em `LINEA_MEDIAREMOTE_DIR`.

**Interfaces:**
- Produces:
  - `pub(crate) fn now_playing_from_payload(payload: &serde_json::Value) -> Option<NowPlaying>`:
    - lê o payload de `stream --no-diff --micros --no-artwork` e de `get --micros --no-artwork`;
    - `source = "mediaremote:<bundleIdentifier>"`, `position_at_ms = timestampEpochMicros / 1000`;
    - dá `None` com payload vazio ou `isAdvertisement == true`.
  - `pub(crate) fn needs_recheck(prev: Option<&NowPlaying>, next: &NowPlaying) -> bool`: verdadeiro quando é a mesma faixa e a posição nova difere da extrapolada em mais de 1000 ms (um seek).
  - `pub(crate) fn restart_delay(attempt: u32) -> Duration`: 1, 2, 4, 8 s e depois 30 s.
  - `MediaRemoteSource` (macOS). Com `LINEA_MEDIAREMOTE_DIR` ausente ou sem o framework, `system_source()` dá `None` e registra uma vez.
    - **Leitura:** um filho `/usr/bin/perl <dir>/mediaremote-adapter.pl <dir>/MediaRemoteAdapter.framework stream --no-diff --micros --no-artwork`.
    - **Seek:** depois de um seek (`needs_recheck`) ou de um `act(Seek)`, roda `get --micros --no-artwork` a +0,5 s, +1,5 s e +3 s e fica com o payload de `timestamp` mais novo.
    - **Ações:** `act` usa `send 0` (play), `send 1` (pause), `send 4` (next), `send 5` (previous) e `seek <µs>`. As unidades e os ids conferem com o README do adapter no commit fixado.

- [ ] **Step 1: Testes que falham** (puros, rodam no Linux)
  - `payload_maps_title_artist_and_clock`
  - `empty_payload_is_none`
  - `advertisement_is_none`
  - `adapter_paused_position_does_not_run`
  - `seek_jump_needs_recheck`, com o par `steady_playback_does_not_need_recheck`
  - `adapter_restart_backs_off`
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O filho é morto no `Drop` da fonte. EOF ou saída dispara restart com `restart_delay`.
- [ ] **Step 4:** testes puros passam no Linux. A compilação, o clippy e os testes macOS passam no job `media-macos`.
- [ ] **Step 5:** commit `feat(media): fonte MediaRemote no Mac via mediaremote-adapter`.

### Task 6: Player real em background nos três sistemas

**Files:**
- Create:
  - `crates/linea-media/examples/probe.rs`:
    - `probe watch <s>` imprime uma linha JSONL por 100 ms: `{wallMs, nowPlaying}`;
    - `probe act <play|pause|next|previous|seek> [ms]` sai com código 0 se aplicou.
  - `tests/media/tone-server.ts`: transplante de `spikes/sync-gate/clock/local_media_server.mjs` (spike, no repo arquivado `lyric-overlay-plus`), com título e artista da Media Session por query string.
  - `tests/media/cdp.ts`: abre a página, lê `currentTime` e `paused`. Vem de `cdp_reference.mjs`.
  - `tests/media/system-source.test.ts`: roda só com `LINEA_MEDIA_E2E=1`.
  - `tests/e2e/media.e2e.test.ts`: app inteiro no Linux lendo MPRIS.
  - `scripts/headless/run-media-linux.sh`: Xvfb, `dbus-run-session`, Chrome com `--disable-audio-output` e áudio nulo.
  - `.github/workflows/media.yml`: jobs `media-linux` (ubuntu-24.04), `media-macos` (macos-15) e `media-windows` (windows-2025).
    - Cada job roda build, clippy e testes de `linea-media`, mais o `system-source.test.ts`.
    - O macOS constrói o adapter antes.
    - O Linux roda também `media.e2e.test.ts`.
    - Gatilho: PR e push na `main` com `paths` em `crates/linea-media/**`, `crates/linea-core/src/playback/**`, `tests/media/**`, `scripts/headless/**`, `scripts/macos/**` e no próprio workflow, mais `workflow_dispatch`.

**Interfaces:**
- Consumes: `system_source()` (Task 2) e as fontes das Tasks 3–5.

- [ ] **Step 1: Escrever os testes de aceitação**
  - O Chrome toca o tom em `?title=the cure&artist=Olivia Rodrigo`.
  - **`system_source_reads_the_browser`:** em até 5 s, o probe mostra `title == "the cure"`, `artist == "Olivia Rodrigo"` e `playing == true`.
  - **`clock_matches_the_reference`:** em 20 s, a mediana de |posição do probe interpolada no `wallMs` − `currentTime` do CDP| fica ≤ 200 ms.
  - **`act_pause_and_play_reach_the_player`:**
    - `probe act pause` sai com 0;
    - em até 2 s, o CDP vê `paused == true` e o probe vê `playing == false`;
    - `play` faz o caminho de volta.
  - **`seek_is_exact_within_3s`:** `probe act seek 60000`; 3 s depois, o CDP mostra 60 s ± 1 s e o erro do probe fica ≤ 300 ms.
  - **`app_shows_lyrics_from_mpris` (`media.e2e`):** só Linux, sem fonte falsa.
    - `linea-ctl wait --state found` passa em até 3 s depois de o Chrome tocar;
    - `activeLine != null`;
    - `nowPlaying.source` começa com `mpris:`.
- [ ] **Step 2: Rodar na máquina Linux de testes** com `sh scripts/headless/run-media-linux.sh` e ver passar. Esses testes ainda não existiam, e o Linux tem fonte desde a Task 3.
- [ ] **Step 3: Abrir o PR e ler os três jobs.**
  - Mac ou Windows reprovando em `clock_matches_the_reference`, `act_*` ou `seek_is_exact_within_3s`: corrigir na task da fonte e repetir.
  - Mac reprovando no seek mesmo com o `get` de reconferência: parar e levar ao dono com os números.
- [ ] **Step 4: Registrar os números medidos** em `docs/heranca.md`, seção "Fontes de mídia": mediana e p95 por SO.
- [ ] **Step 5:** commit `test(media): player real em background nos três sistemas`.
