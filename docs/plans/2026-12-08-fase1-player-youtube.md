# Fase 1, plano 5: player oficial do YouTube (busca, fila e letra ao lado)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a pessoa busca clipes e músicas do YouTube dentro do Linea, monta uma fila local e toca no player oficial embutido (IFrame Player API). A letra sincronizada fica ao lado ou embaixo do vídeo. Enquanto toca, esse player é o dono do relógio, e a sincronia por áudio usa o próprio vídeo, sem buscar faixa equivalente.

**Architecture:**
- **Janela própria do player:** uma segunda janela do Tauri (`player`), servida por `http://localhost:<porta>` pelo `tauri-plugin-localhost`.
  - O spike mediu que o esquema `tauri://` dá erro 153 em 32 de 32 vídeos, porque o YouTube exige Referer. Por `http://localhost`, tocaram 32 de 32.
  - A janela flutuante continua em `tauri://`, com a sua CSP e as suas permissões.
  - A página do player é Svelte (`player.html`), com o iframe, a busca, a fila e a letra. Um motor só, igual nas três plataformas (spec 4.5).
- **Núcleo (`linea-core`):**
  - `player/`: a fila (pura) e o `YouTubePlayer`, que é um `NowPlayingSource` alimentado pelos relatórios da página e que manda comandos para ela.
  - `youtube/`: a busca. Sem chave, pela InnerTube; com a chave da API oficial nas configurações, pela YouTube Data API v3.
  - `SourceRouter`: ganha o player, com a ordem fake > player tocando > sistema tocando > player pausado > sistema.
- **Id do vídeo de ponta a ponta:**
  - `NowPlaying.video_id` entra na chave da faixa e no pedido de letra, e o cache de letra passa a usar a chave `youtube-video::<id>`, que já existe.
  - Também entra no pedido de sincronia: a sessão usa esse id e pula a busca da faixa equivalente (spec 4.4: "Vídeo do YouTube: baixa o próprio vídeo").
- **Caminho dos dados:**
  - **Página → Rust:** `player_report`, a cada evento do player e a cada 250 ms.
  - **Rust → página:** o evento `linea://player-command`, emitido só para a janela `player`.
  - **Estado:** a fila e o status do player entram no `AppState`, de modo que a UI e a CLI leem um estado só.

**Tech Stack:** Rust (tokio, reqwest, serde), Tauri 2.13 com `tauri-plugin-localhost` e `tauri-plugin-opener`, Svelte 5, TypeScript, YouTube IFrame Player API, InnerTube (`youtubei/v1/search`), YouTube Data API v3 (opcional), bun para e2e.

**Spec:** `docs/specs/2026-12-05-linea-revival-design.md`.
- **Escopo:** seção 4.5.
- **Também valem:**
  - 2, item 6;
  - 3;
  - 4.1 ("Or let Linea play" só para o YouTube);
  - 4.2 (regra de escolha do relógio) e 4.4 (sincronia);
  - 7.3, 7.4;
  - 8, itens 15 e 16.

**Números do spike:** `docs/spikes/sync-gate/results/embed.md` e `docs/spikes/sync-gate/RESULTS.md` (condição 3 da Fase 1: localhost, codecs do GStreamer, WKWebView e WebView2 não medidos).

**Regras do YouTube** citadas abaixo: "YouTube API Services: Required Minimum Functionality" (`developers.google.com/youtube/terms/required-minimum-functionality`).

## Global Constraints

- **Regras do YouTube (spec 4.5 e Required Minimum Functionality):**
  - **Visível:**
    - o player só toca com a janela dele visível;
    - nada cobre o vídeo nem os controles do YouTube;
    - a letra, a busca e a fila ficam fora do retângulo do vídeo.
  - **Tamanho:**
    - mínimo de 200 × 200 px (regra);
    - o Linea nunca deixa o vídeo abaixo de 480 × 270 (a recomendação para 16:9).
  - **Anúncios:** rodam normalmente. Nenhum `playerVars` esconde, pula ou bloqueia nada.
    - Os `playerVars` são só `playsinline: 1`, `enablejsapi: 1`, `origin` (a origem real da página) e `widget_referrer: "https://app.linea.desktop"` (o identificador do app, como pede a regra de identidade).
    - Os controles do YouTube ficam ligados.
  - **Autoplay:**
    - um player só, e ele nunca começa a tocar com a janela escondida ou minimizada;
    - tocar com a janela escondida primeiro mostra a janela.
  - **Miniatura que inicia a reprodução:** ≥ 120 × 70 px. O Linea usa 128 × 72.
  - **Links e janelas novas:** um link que abre janela nova (logo do YouTube, "assistir no YouTube", clique num anúncio) abre no navegador do sistema. Nunca abre janela do webview.
- **Sem login no YouTube no beta** (spec 8, item 16). A fila é local.
- **Servir a página:**
  - a janela `player` é servida por `http://localhost:<porta>`, com a porta escolhida na partida (bind em `127.0.0.1:0`, como o CrispASR);
  - o plugin serve só os arquivos estáticos do `dist/`, que já são públicos;
  - a capacidade `player` dá à origem `http://localhost:<porta>` só os comandos do player.
- **CSP:** a política global do `tauri.conf.json` (a da janela flutuante) não muda.
  - O `tauri-plugin-localhost` manda o `csp_header` do asset, que é a política global, e tem um gancho `on_request` que pode reescrever os cabeçalhos.
  - Por esse gancho, só o `/player.html` recebe `player_csp(global)`: a global mais `frame-src https://www.youtube.com` e `https://www.youtube.com` em `script-src` (o `iframe_api` carrega um script).
  - O `img-src` continua `'self' data:`.
  - As miniaturas passam pelo mesmo comando `data:` das capas. A lista de hosts permitidos ganha `i.ytimg.com`: https, sem porta e sem usuário.
- **Linux:** o `.deb` declara `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav`. Sem eles, o WebKitGTK não toca áudio e o player fica parado em −1 (spike).
  - Embutir o GStreamer no AppImage é do plano 8 (empacotamento, spec 7.2, item 8).
- **Busca, uma fonte dona por regra** (AGENTS.md, regra 1):
  - chave da API vazia ou ausente: InnerTube;
  - chave presente: Data API v3;
  - um erro de um nunca cai no outro. Cota esgotada ou chave recusada viram erro visível.
- **InnerTube:**
  - `POST {base}/youtubei/v1/search?prettyPrint=false`;
  - cliente `WEB` com `clientVersion` fixado no código;
  - `params: "EgIQAQ%3D%3D"` (só vídeos);
  - `hl` e `gl` vindos do idioma do sistema (`pt-BR` dá `pt`/`BR`; sem região, só `hl`);
  - teto de 10 s; até 20 resultados;
  - um resultado sem duração (ao vivo ou estreia) fica fora.
- **Data API v3:**
  - `GET {base}/youtube/v3/search?part=snippet&type=video&videoEmbeddable=true&maxResults=20&q=…&key=…` (100 unidades);
  - depois `GET {base}/youtube/v3/videos?part=contentDetails&id=…&key=…` para a duração ISO 8601 (1 unidade);
  - erros: `403` com `quotaExceeded` vira `quota`; `400`/`403` com `keyInvalid` ou `forbidden` vira `key-rejected`.
- **A chave da API:**
  - fica em `$LINEA_CONFIG_DIR/youtube-api-key` (ou na pasta de configuração do usuário), com modo `0600` no Unix;
  - nunca entra no `AppState`, nos logs, nem na resposta da CLI.
- **Fila:**
  - fica em `$LINEA_CONFIG_DIR/queue.json`, gravada atomicamente como o `settings.json`;
  - volta na abertura do app parada (`cue`), sem tocar sozinha.
- **Erros do player:** cada código da IFrame API tem uma regra só.
  - `2` → `invalid`; `5` → `html5`; `100` → `not-found`; `101` e `150` → `embed-blocked`:
    - o item fica marcado e a fila avança para o próximo tocável;
    - uma fila só de itens marcados termina, sem dar volta.
  - `153`:
    - para a fila com o status `failed { reason: "player-config" }`;
    - é erro do próprio Linea (falta de Referer) e atingiria todos os vídeos, por isso não marca o item nem avança.
- **Relógio do player (spec 4.5):**
  - a posição é o `getCurrentTime()`, lido no instante `Date.now()`;
  - `playing` só com o estado `1` (PLAYING);
  - os relatórios vêm a cada evento e a cada 250 ms por `setInterval`, nunca por `requestAnimationFrame` (que para em janela escondida);
  - um relatório de outro vídeo que não o atual é ignorado.
- **Seams de teste** (só no build `control`; o `release-guard` confere que nenhum aparece no binário de release):
  - `LINEA_INNERTUBE_URL` e `LINEA_DATA_API_URL`: base das buscas;
  - `LINEA_YT_FAKE=1`: o player falso no lugar do `iframe_api`.
- **Testes:**
  - nenhum toca som nem abre janela na máquina de quem desenvolve;
  - o e2e com o player falso roda em Xvfb no Linux e nas máquinas do GitHub no Mac e no Windows;
  - o YouTube real é testado fora do GitHub (tela anti-bot): na máquina Linux de testes, no macOS virtual e na máquina Windows de testes (spec 7.4).
  - Nenhum teste usa clique simulado de mouse: o `click` da CLI chama `element.click()`.
- **Textos de tela:** pt-BR e inglês, na tabela de `src/lib/i18n.ts`.
- **Toolchain:** Rust 1.100.1 (`rust-toolchain.toml`).
- **Fora deste plano, com motivo** (spec 7.2, ordem dos planos):
  - o texto "Or let Linea play" na landing: plano 9 (README e landing, spec 4.1);
  - o GStreamer embutido no AppImage: plano 8 (empacotamento);
  - o id do vídeo vindo do navegador: plano 7 (a extensão).

  O login no YouTube não entra no beta (spec 8, item 16).

## Review Focus

1. **Janela fechada, escondida ou minimizada no meio da música.**
   - Fechar para o vídeo e devolve o relógio ao sistema. Um relatório atrasado da página não traz o relógio de volta.
   - Minimizar pausa.
   - Nada toca escondido, nem o próximo da fila.
   - Depois de fechar, só a fila (ou abrir o player) volta a tocar.
   - Testes:
     - Task 3: `hiding_the_player_pauses_it`, `closing_stops_and_frees_the_clock` e `a_report_after_close_does_not_bring_the_clock_back`;
     - Task 7: `closing_the_player_stops_it_and_frees_the_clock` e `playing_from_the_queue_reopens_a_closed_player`.
2. **Vídeo que não aceita embed** (101/150, removido, idade).
   - O item fica marcado e a fila segue.
   - Uma fila só de bloqueados termina sem laço.
   - O 153 para tudo, em vez de marcar cada vídeo.
   - Testes `blocked_videos_are_marked_and_skipped`, `a_queue_of_blocked_videos_ends_without_looping` e `error_153_stops_instead_of_skipping_every_video` (Task 3); `ended_advances_and_a_blocked_video_is_skipped` (Task 7).
3. **Anúncio antes do vídeo.** A letra e a sincronia não andam no tempo do anúncio.
   - Teste `an_ad_keeps_the_content_position` (Task 6).
   - Teste `an_ad_never_moves_the_active_line` (Task 7), com o modo de anúncio do falso copiando o que a Task 1 mediu.
4. **A sessão de mídia que o próprio webview publica no sistema** (WebView2 → GSMTC, WKWebView → MediaRemote, talvez WebKitGTK → MPRIS).
   - Pausar o player não entrega o relógio a um "fantasma" dele mesmo.
   - Teste `lineas_own_session_is_never_a_candidate` (Task 3), com a regra de id que a Task 1 registrou; conferido no app real na Task 8.
5. **Cota da chave esgotada ou chave errada.** A busca mostra o erro e não cai na InnerTube.
   - Testes `data_api_quota_is_its_own_error` (Task 4) e `quota_error_never_falls_back_to_innertube` (Task 7).

---

### Task 1: Portão: player oficial no WKWebView e no WebView2

O spike só mediu o WebKitGTK. A spec 5.1, item 6, diz: "Se não rodar em algum webview, o player volta ao dono antes da Fase 1." Esta task mede antes de qualquer código. Ela não muda código do repo, só `docs/`.

**Files:**
- **Modify:** `docs/spikes/sync-gate/results/embed.md`, com uma seção nova "WKWebView e WebView2 (plano 5, Task 1)".

- [ ] **Step 1: Rodar o probe do spike servido por `http://localhost`.**
  - O probe é `spikes/sync-gate/embed-probe/` (repo arquivado `lyric-overlay-plus`), sobre os mesmos 32 clipes.
  - Roda num macOS virtual (WKWebView) e na máquina Windows de testes (WebView2), fora do GitHub.
  - Em cada vídeo, registrar:
    - se tocou ≥ 10 de 15 s;
    - o erro da IFrame API, se houver.
- [ ] **Step 2: Repetir com `origin` e `widget_referrer: "https://app.linea.desktop"`.**
  - Confirmar que continuam tocando.
  - Registrar o `Referer` que o YouTube recebe, pelo inspetor do webview.
- [ ] **Step 3: Medir o anúncio.** Em vídeos com anúncio (procurar até achar ao menos 1 em cada SO; senão, registrar "não observado"), gravar a cada 250 ms:
  - `getPlayerState()`;
  - `getCurrentTime()`;
  - `getDuration()`;
  - `getVideoData().video_id`.

  Isso decide o modo de anúncio do player falso (Task 7) e confirma a regra das Global Constraints: `playing` só no estado 1, com a posição do conteúdo.
- [ ] **Step 4: Medir a sessão de mídia do próprio webview.**
  - Com o probe tocando, rodar `cargo run -p linea-media --example probe` no mesmo SO.
  - Anotar o `source` e o título que a fonte do sistema vê. Fazer o mesmo no Linux de testes (WebKitGTK).
  - O probe é outro app, então o id dele não é o do Linea. O que se registra é **como cada SO deriva o id** da sessão de um app: bundle id, nome do executável ou AUMID, nome no barramento MPRIS ou pid.
  - A Task 3 calcula o id do próprio Linea com essa regra, na partida.
- [ ] **Step 5: Decidir.**
  - Se os três webviews tocam: os números vão para `embed.md`.
  - Se algum webview não toca: **parar o plano e levar os números ao dono** (spec 5.1, item 6).
- [ ] **Step 6:** commit `docs(spike): player oficial no WKWebView e no WebView2 servido por localhost`.

### Task 2: Id do vídeo de ponta a ponta e sincronia sem busca

**Files:**
- **Modify:**
  - `crates/linea-core/src/playback/{now_playing.rs,hub.rs,sync.rs,tests.rs}`;
  - os construtores de `NowPlaying` em `crates/linea-media/src/{mpris,gsmtc,mediaremote}/mod.rs`, `crates/linea-media/src/tests.rs` e `src-tauri/src/control/server.rs` (todos com `video_id: None`);
  - `crates/linea-core/src/lyrics/lrclib/tests.rs`;
  - `crates/linea-sync/src/{session/mod.rs,session/tests.rs,fetch/mod.rs,fetch/ytdlp.rs,fetch/tests.rs}`, `crates/linea-sync/examples/sync_probe.rs`;
  - `src-tauri/src/app_state.rs`, `src-tauri/src/control/local_audio.rs`.

**Interfaces:**
- **Produces:**
  - `NowPlaying.video_id: Option<String>`, com `#[serde(default)]` e JSON `videoId`.
  - `NowPlaying::track_key()`: com id, `"{identidade}#{id}"`; sem id, igual a hoje.
  - `NowPlaying::to_request()` passa o `video_id`.
  - `SyncRequestCore.video_id` e `linea_sync::session::SyncRequest.video_id`, ambos `Option<String>`. O hub preenche a partir do `NowPlaying` vivo.
  - `AudioFetcher::known(&self, video_id: &str) -> Result<Option<String>, FetchError>`:
    - `YtDlp`/`OnDemandYtDlp`: confere o formato (11 caracteres `[A-Za-z0-9_-]`) sem rede; um id inválido é `Err(FetchError::BadVideoId)`.
    - `LocalAudio`: `Some(id)` só se o áudio local foi dado para esse id; senão, `None`.
  - **Sessão:**
    - com `video_id`, chama `known` no lugar de `find`;
    - `None` vira `unavailable("no-equivalent")`; `Err` vira `unavailable("search")`.
    - O resto do contrato de status não muda.
  - `control::local_audio`:
    - `AudioSlot` passa a guardar `Option<GivenAudio { file: PathBuf, video_id: Option<String> }>`;
    - `fake --audio` dá `video_id: None`; a rota `player/audio` (Task 7) dá `Some`.
  - `sync_probe` aceita `--video-id ID`, que pula a busca.

- [ ] **Step 1: Testes que falham:**
  - `track_key_tells_two_videos_of_the_same_song_apart`: mesmo título e canal, ids diferentes, chaves diferentes; sem id, a chave de hoje.
  - `to_request_carries_the_video_id`.
  - `the_sync_request_carries_the_video_id` (hub, com um `SyncProvider` que grava o pedido).
  - `known_video_id_skips_the_search`:
    - `AudioFetcher` falso cujo `find` entra em pânico;
    - `download` recebe o id dado;
    - o 1º `Times` sai normalmente.
  - `a_known_video_without_local_audio_is_no_equivalent`.
  - `ytdlp_known_checks_the_id_without_running_it`: `"OA2YUsJyQI0"` dá `Some`; `"../x"` e `"abc"` dão `BadVideoId`; o yt-dlp falso nunca roda.
  - `offline_audio_serves_a_player_video_only_for_its_id`: dado para `lineasyncfx`, `known("lineasyncfx")` dá `Some` e o `download` copia o arquivo; `known("outro_video")` dá `None`.
  - `youtube_video_metadata_reaches_lrclib_as_the_song`:
    - servidor LRCLIB local que grava a consulta;
    - o pedido `"Olivia Rodrigo - the cure (Official Video)"` / `"OliviaRodrigoVEVO"` consulta `track_name=the cure` e `artist_name=Olivia Rodrigo` na 1ª tentativa.
- [ ] **Step 2:** `cargo test -p linea-core -p linea-sync -p linea-media` e `cargo test -p linea --features control` falham.
- [ ] **Step 3: Implementar.** Toda fonte do sistema passa `video_id: None`. A extensão (plano 7) é quem vai trazer o id do navegador.
- [ ] **Step 4: Verificar.**
  - Os testes passam. O clippy passa com e sem `control`.
  - Na máquina Linux de testes, rodar `sync_probe --video-id` nas 3 faixas da seção "Sincronia: números medidos" do `docs/heranca.md`, no Vulkan quente.
  - O tempo até a 1ª correção vai para a mesma seção, ao lado do caminho com busca. Espera-se ~2 s a menos, o tempo da busca.
- [ ] **Step 5:** commit `feat(sync): o id do vídeo vai da fonte à sincronia, que então pula a busca da faixa equivalente`.

### Task 3: Fila, player como fonte do relógio e regra do roteador

**Files:**
- **Create:** `crates/linea-core/src/player/{mod.rs,queue.rs,source.rs,tests.rs}`, `crates/linea-media/src/own.rs`.
- **Modify:**
  - `crates/linea-core/src/{lib.rs,playback/router.rs,playback/hub.rs,playback/mod.rs,playback/tests.rs}`;
  - `crates/linea-media/src/{lib.rs,tests.rs,mpris/mod.rs,gsmtc/mod.rs,mediaremote/mod.rs}`;
  - `src-tauri/src/app_state.rs` (a assinatura nova do roteador, com `player: None` até a Task 5).

**Interfaces:**
- **Produces** (`linea_core::player`, JSON em camelCase):
  - `QueueItem { video_id: String, title: String, channel: String, duration_ms: Option<u64>, thumbnail_url: Option<String>, unplayable: Option<Unplayable> }`.
  - `enum Unplayable { Invalid, Html5, NotFound, EmbedBlocked }`, em kebab-case. A função `unplayable_for(code: u16) -> Option<Unplayable>` segue a tabela das Global Constraints.
  - `enum QueueOp { Add { items: Vec<QueueItem>, next: bool }, Remove { index: usize }, Move { from: usize, to: usize }, Play { index: usize }, Clear }`, com `#[serde(tag = "op", rename_all = "kebab-case")]`.
  - `struct Queue { items: Vec<QueueItem>, current: Option<usize> }`, pura e com `Serialize`/`Deserialize`:
    - `apply(&mut self, op: &QueueOp)`: Remove e Move mantêm o `current` apontando para o mesmo item;
    - `next_playable(&self) -> Option<usize>`;
    - `previous(&self) -> Option<usize>`.
  - `enum PlayerStatus { Idle, Loading, Playing, Paused, Buffering, Ended, Failed { reason: String } }`, com tag `status`.
  - `struct PlayerState { queue: Vec<QueueItem>, current: Option<usize>, status: PlayerStatus, visible: bool }`.
  - `enum ReportedState { Unstarted, Ended, Playing, Paused, Buffering, Cued }`.
  - `struct PlayerReport { video_id: String, state: ReportedState, position_ms: u64, position_at_ms: u64, duration_ms: Option<u64>, error: Option<u16> }`.
  - `enum PlayerCommand { Show, Load { video_id: String, play: bool }, Play, Pause, Seek { position_ms: u64 }, Stop }`, com `#[serde(tag = "command", rename_all = "kebab-case")]`.
  - `struct YouTubePlayer`:
    - `new(queue: Queue, sink: Arc<dyn Fn(PlayerCommand) + Send + Sync>, persist: Arc<dyn Fn(&Queue) + Send + Sync>) -> Self`;
    - `queue(&self, op: QueueOp) -> PlayerState`;
    - `report(&self, report: PlayerReport)`;
    - `set_visible(&self, visible: bool)`;
    - `close(&self)`;
    - `opened(&self)`: carrega o item atual com `play: false` se nada estiver carregado;
    - `state(&self) -> PlayerState`.
  - `impl NowPlayingSource for YouTubePlayer`:
    - `name()` é `"youtube"`.
    - `current()`: `NowPlaying { source: "linea:youtube", title, artist: channel, video_id: Some(id), duration_ms, position_ms, position_at_ms, playing }`, a partir do último relatório do item atual. `None` depois de `close`, ou sem relatório.
    - `act()`:
      - `Play`, `Pause` e `Seek` viram comando;
      - `Next` e `Previous` andam na fila e dão `Load { play: visible }`;
      - `Previous` no primeiro item volta ao início (`Seek { position_ms: 0 }`);
      - `false` sem item.
  - **Regras do `YouTubePlayer`** (todas testadas):
    - `Play` ou `Load { play: true }` com `visible == false`: manda `Show` antes;
    - `set_visible(false)` tocando: manda `Pause`;
    - relatório `Ended`: avança para o próximo tocável com `Load { play: visible }`. Sem próximo, o status vira `Ended`.
    - relatório com erro: aplica a tabela; o `153` vira `Failed { reason: "player-config" }` e nenhum `Load`.
    - `close`:
      - manda `Stop`;
      - `current()` fica `None`, e os relatórios são ignorados até o próximo `Load` ou `opened`;
      - a fila e o `current` ficam;
      - fechado, o player não é candidato no roteador, então `action play` dá 409. Volta a tocar pela fila (`QueueOp::Play`, que manda `Show` e `Load`) ou por `open_player`.
    - toda mudança da fila chama `persist`.
  - **`SourceRouter::new(fake: Option<Arc<FakeSource>>, player: Option<Arc<dyn NowPlayingSource>>, system: Option<Arc<dyn NowPlayingSource>>)`.** O dono do relógio é o primeiro que vale, nesta ordem:
    1. fake com faixa;
    2. player tocando;
    3. sistema tocando;
    4. player com faixa;
    5. sistema.
  - **`PlaybackHub::with_options(source, resolver, HubOptions { artwork, sync, player: Option<Arc<YouTubePlayer>> })`:**
    - os construtores de hoje viram atalhos dela;
    - `AppState.player: Option<PlayerState>`.
  - **`linea_media::own`:**
    - `OwnIdentity::current() -> OwnIdentity`: o id do próprio Linea, calculado na partida pela regra que a Task 1 registrou para cada SO, sem ids escritos no código;
    - `is_own_session(source: &str, own: &OwnIdentity) -> bool`;
    - os três leitores descartam a sessão do próprio Linea antes do `choose`.

- [ ] **Step 1: Testes que falham** (`player/tests.rs`, com um `sink` que grava os comandos):
  - `queue_ops_keep_the_current_item`: remover antes do atual e mover o atual mantêm o mesmo `video_id` como atual.
  - `add_next_goes_right_after_the_current`.
  - `play_while_hidden_shows_the_window_first`: os comandos são `[Show, Load{play:true}]`.
  - `hiding_the_player_pauses_it`.
  - `ended_advances_to_the_next_playable_video`.
  - `blocked_videos_are_marked_and_skipped`: erro 150 no item 0 marca `embed-blocked` e dá `Load` do item 1.
  - `a_queue_of_blocked_videos_ends_without_looping`: 3 itens, os 3 com erro 101; no fim, status `Ended` e exatamente 3 `Load`.
  - `error_153_stops_instead_of_skipping_every_video`.
  - `a_report_for_the_previous_video_is_ignored`.
  - `the_clock_is_the_players_last_report`: `position_now` extrapola a partir de `position_at_ms`, só no estado `Playing`.
  - `closing_stops_and_frees_the_clock`: depois de `close`, `current()` é `None` e o comando é `Stop`.
  - `a_report_after_close_does_not_bring_the_clock_back`: um relatório `Cued` do mesmo vídeo, chegando depois do `close`, deixa `current()` em `None`. Um `QueueOp::Play` depois volta a aceitar relatórios.
  - `every_queue_change_is_persisted`.
  - **Roteador** (`playback/tests.rs`):
    - `player_playing_owns_the_clock`: o Spotify também toca, e o player ganha;
    - `another_player_playing_takes_over_a_paused_player`;
    - `paused_player_keeps_the_clock_over_a_paused_system`;
    - `fake_still_owns_the_clock`.
  - **Hub:** `player_state_is_in_the_state_json`.
  - **`linea-media`:** `lineas_own_session_is_never_a_candidate`: uma `OwnIdentity` sintética de cada SO, montada pela regra da Task 1, descarta a sessão com esse id e mantém a de outro app.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** Um `Mutex` só no `YouTubePlayer` guarda a fila, o último relatório, o status e o `visible`. O `sink` e o `persist` são chamados fora dele.
- [ ] **Step 4:** os testes passam; o e2e base continua verde (o roteador mudou).
- [ ] **Step 5:** commit `feat(player): fila local e player do YouTube como dono do relógio enquanto toca`.

### Task 4: Busca: InnerTube e chave própria da API

**Files:**
- **Create:**
  - `crates/linea-core/src/youtube/{mod.rs,innertube.rs,data_api.rs,tests.rs}`;
  - `crates/linea-core/src/youtube/fixtures/{innertube-search.json,innertube-empty.json,data-api-search.json,data-api-videos.json}`;
  - `scripts/fixtures/capture-innertube.sh`: grava uma resposta real, aparada.
- **Modify:** `crates/linea-core/src/{lib.rs,artwork/data_url.rs,artwork/tests.rs}`.

**Interfaces:**
- **Produces:**
  - `SearchResult { video_id: String, title: String, channel: String, duration_ms: u64, thumbnail_url: Option<String> }`, com `impl From<SearchResult> for QueueItem`.
  - `#[async_trait] trait Searcher: Send + Sync { async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError>; }`
  - `enum SearchError { Network(String), Changed, Quota, KeyRejected }`. Para a UI, em kebab-case: `network | changed | quota | key-rejected`.
    - `Changed`: a InnerTube respondeu 200 num formato sem `twoColumnSearchResultsRenderer` (o YouTube mudou).
    - Zero vídeos num formato conhecido é `Ok(vec![])`.
  - `InnerTube::new(base_url: String, locale: Option<String>)`, com as constantes `INNERTUBE_BASE_URL = "https://www.youtube.com"` e `INNERTUBE_CLIENT_VERSION` (fixada).
  - `DataApi::new(base_url: String, key: String)`, com `DATA_API_BASE_URL = "https://www.googleapis.com"`.
  - `searcher_for(key: Option<&str>, innertube: InnerTube, data_api_base: String) -> Arc<dyn Searcher>`: a chave, depois de `trim`, vazia ou ausente dá InnerTube; senão, `DataApi`.
  - `artwork::allowed`: aceita `https://i.ytimg.com/...` com as mesmas travas do `mzstatic.com` (https, sem porta, sem usuário).

- [ ] **Step 1: Testes que falham**, contra um servidor local com os fixtures:
  - `innertube_results_parse_id_title_channel_duration_thumbnail`: `lengthText` `"3:34"` dá 214.000 ms e `"1:02:03"` dá 3.723.000; a miniatura é a maior da lista.
  - `live_streams_are_left_out`.
  - `innertube_request_is_fixed`: o corpo leva `clientName: "WEB"`, a versão fixada, `params: "EgIQAQ%3D%3D"` e `hl`/`gl` de `"pt-BR"`.
  - `an_unknown_shape_is_changed_not_empty`.
  - `no_results_is_an_empty_list`.
  - `data_api_needs_two_calls_and_reads_iso_durations`: `PT3M34S` dá 214.000 e `PT1H2M3S` dá 3.723.000; o 1º pedido leva `videoEmbeddable=true`.
  - `data_api_quota_is_its_own_error`.
  - `a_rejected_key_is_its_own_error`.
  - `the_key_decides_the_backend`: `None`, `""` e `"  "` dão InnerTube; `"k"` dá a Data API.
  - `ytimg_thumbnails_are_allowed_and_lookalikes_are_not`: `https://i.ytimg.com/vi/x/hqdefault.jpg` passa; `http://i.ytimg.com/…`, `https://i.ytimg.com.evil.example/…` e `https://i.ytimg.com:8443/…` não passam.
  - `#[ignore] innertube_live_search_finds_a_known_clip`: a busca real `"Olivia Rodrigo the cure"` tem `OA2YUsJyQI0` entre os resultados.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O fixture da InnerTube vem do `capture-innertube.sh`. São metadados públicos de vídeo, sem letra.
- [ ] **Step 4: Verificar.**
  - Os testes passam.
  - Na máquina Linux de testes: `cargo test -p linea-core -- --ignored innertube_live` passa, e o tempo da busca real vai para a mensagem do commit.
- [ ] **Step 5:** commit `feat(youtube): busca pela InnerTube, ou pela Data API com a chave da pessoa`.

### Task 5: A janela do player no app

**Files:**
- **Create:**
  - `src-tauri/src/player/{mod.rs,window.rs,store.rs,commands.rs}`;
  - `src-tauri/capabilities/player.json`;
  - `player.html`, `src/player/main.ts` (monta uma página vazia com `data-player-ready`; a UI é a Task 6).
- **Modify:**
  - `src-tauri/Cargo.toml` (`tauri-plugin-localhost`, `tauri-plugin-opener`);
  - `src-tauri/src/{lib.rs,app_state.rs,window.rs}`;
  - `src-tauri/tauri.conf.json`: só `bundle.linux.deb.depends` (a CSP global não muda);
  - `vite.config.ts`: duas entradas, `index.html` e `player.html`;
  - `scripts/bundle-config.test.ts`, `THIRD_PARTY.md`.

**Interfaces:**
- **Consumes:** Tasks 3 e 4.
- **Produces:**
  - `player::window`:
    - `pub fn player_url(port: u16) -> String`: dá `http://localhost:{port}/player.html`. Em `tauri dev`, vale o `devUrl` + `/player.html`.
    - `pub enum NewWindow { OpenInBrowser, Deny }`, com `pub fn new_window_action(url: &str) -> NewWindow`: `http`/`https` vão para o navegador (`tauri-plugin-opener`); o resto é negado.
    - `pub fn open(app: &AppHandle)`: mostra, desminimiza e foca a janela, ou a cria:
      - rótulo `player`, com moldura do sistema, sem `alwaysOnTop`;
      - 960 × 600, mínimo 480 × 520;
      - `on_new_window` com a regra acima;
      - depois chama `YouTubePlayer::opened`.
  - O fechar da janela `player` esconde e chama `YouTubePlayer::close`.
  - O ticker de 4 Hz lê `is_visible() && !is_minimized()` da janela `player` e chama `set_visible`.
  - **`sink` do `YouTubePlayer`:**
    - `Show` é tratado no Rust (`open`);
    - o resto vai como `app.emit_to("player", "linea://player-command", cmd)`.
  - **`player::store`:**
    - `queue_path()` e `key_path()`, em `$LINEA_CONFIG_DIR`;
    - `load_queue(&Path) -> Queue`: arquivo corrompido dá fila vazia;
    - `save_queue(&Path, &Queue) -> io::Result<()>`;
    - `load_key(&Path) -> Option<String>`;
    - `save_key(&Path, Option<&str>) -> io::Result<()>`: modo `0600` no Unix; `None` apaga.
  - **Comandos Tauri:**
    - `open_player()`;
    - `player_search(query: String) -> Result<Vec<SearchResult>, String>`. O erro é o kebab de `SearchError`, e o buscador é escolhido por `searcher_for` a cada busca, com a chave do disco.
    - `player_queue(op: QueueOp) -> PlayerState`;
    - `player_report(report: PlayerReport)`;
    - `player_config() -> PlayerConfig { iframe_api: "youtube" | "fake", widget_referrer: String }`. No release é sempre `"youtube"`.
    - `youtube_key_present() -> bool` e `set_youtube_key(key: Option<String>) -> bool`.
  - **Capacidade `player`:** janela `player`, `remote.urls` só para `http://localhost:*` (conferir a sintaxe do curinga de porta no schema do Tauri 2.13), só os comandos acima mais `artwork_data_url`, `get_state` e `control_media`.
    - No build `control`, `control::server::start` acrescenta em tempo de execução (`AppHandle::add_capability`) uma capacidade que libera `control_dom_reply` para a janela `player`. Sem ela, `dom`, `eval` e `click --window player` nunca respondem.
  - `player::window::player_csp(global: &str) -> String`: a CSP que o `on_request` do plugin põe no `/player.html`.
  - **`AppContext`:**
    - ganha `player: Arc<YouTubePlayer>`, a porta do localhost e o `InnerTube` com o idioma do sistema;
    - o hub é criado por `with_options`, com `player: Some(...)`;
    - o roteador recebe o player.

- [ ] **Step 1: Testes que falham:**
  - `player_url_is_localhost_on_the_chosen_port`.
  - `new_windows_open_in_the_browser`: `https://www.youtube.com/watch?v=x` e `https://ads.example/x` vão para o navegador; `file:///etc/passwd` e `javascript:x` são negados.
  - `queue_survives_a_restart`: a gravação e a leitura dão a mesma fila; um arquivo corrompido dá fila vazia.
  - `the_key_file_is_private` (Unix, modo `0600`) e `clearing_the_key_removes_the_file`.
  - `the_key_never_reaches_the_state_json`: com chave salva, o JSON do `AppState` não contém o valor.
  - Em `bundle-config.test.ts`:
    - `player_window_has_its_own_capability_for_localhost`: a capacidade `default` continua só da `main`.
    - `the_global_csp_is_unchanged`: a política global continua igual à de hoje.
  - `player_csp_adds_only_youtube_frames_and_script` (Rust):
    - o resultado tem `frame-src https://www.youtube.com` e `https://www.youtube.com` em `script-src`;
    - o `img-src` continua `'self' data:`;
    - o resto é igual à global.
  - Esses testes conferem as strings. Que o cabeçalho servido é mesmo esse, quem prova é o e2e da Task 7: o iframe carrega pela página servida.
    - `deb_declares_the_gstreamer_codecs`.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
  - A porta vem de bind em `127.0.0.1:0` e é solta antes de passar ao plugin.
  - O `.deb` ganha `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav`.
  - O menu da bandeja ganha "YouTube" (pt-BR e inglês), que chama `open`.
- [ ] **Step 4: Verificar.**
  - Os testes passam. O clippy passa com e sem `control`.
  - O e2e base continua verde.
  - O build de release (`cargo build -p linea --release`) compila.
- [ ] **Step 5:** commit `feat(player): janela do player servida por localhost, com fila salva e comandos`.

### Task 6: A página do player: vídeo, letra, fila e busca

**Files:**
- **Create:**
  - `src/player/{PlayerWindow.svelte,iframeApi.ts,youtubePlayer.ts,report.ts,report.test.ts,layout.ts,layout.test.ts}`;
  - `src/player/{SearchPanel.svelte,QueuePanel.svelte,PlayerLyrics.svelte,KeySettings.svelte,fixtures.ts}`.
- **Modify:**
  - `src/player/main.ts`;
  - `src/lib/{state.ts,state.test.ts,i18n.ts,i18n.test.ts}`;
  - `src/App.svelte`, `src/lib/LyricsStates.svelte`: o estado "nada tocando" ganha o botão `data-action="openPlayer"` ("Ou deixe o Linea tocar: YouTube"), conforme a spec 4.1;
  - `scripts/snapshots.ts`: fixtures do player.

**Interfaces:**
- **Consumes:** os comandos e o evento da Task 5.
- **Produces:**
  - `playerLayout(width: number, height: number): { mode: "beside" | "below"; video: Rect; panel: Rect }`:
    - `beside` quando `width >= 800 && width / height >= 1.3`;
    - no `beside`, o painel tem `clamp(round(width * 0.36), 320, 440)` de largura e o vídeo fica com o resto, em 16:9 centralizado na altura;
    - no `below`, o vídeo tem a largura toda e a altura `min(round(width * 9 / 16), height − 200)`; a largura cai para manter 16:9 quando a altura limita;
    - o vídeo nunca fica abaixo de 480 × 270 dentro do mínimo da janela (480 × 520);
    - `Rect = { x, y, width, height }`.
  - `toReport(snap: { videoId: string; state: number; currentTimeS: number; durationS: number; nowMs: number; error: number | null }): PlayerReport`:
    - `playing` só com o estado `1`;
    - a posição é `round(currentTimeS * 1000)`, no instante `nowMs`;
    - `durationMs` é `null` quando `durationS <= 0`.
    - Se a Task 1 mediu que o anúncio aparece de outro jeito, a regra que a medição pedir entra aqui, coberta por `an_ad_keeps_the_content_position`.
  - `loadIframeApi(config: PlayerConfig): Promise<YTNamespace>`:
    - `"youtube"` injeta `https://www.youtube.com/iframe_api` uma vez;
    - `"fake"` usa o `window.__lineaFakeYT` do script de inicialização (Task 7);
    - nenhum outro caminho.
  - `youtubePlayer.ts`: liga `linea://player-command` às chamadas do `YT.Player`:
    - `Load{play:true}` → `loadVideoById`;
    - `Load{play:false}` → `cueVideoById`;
    - `Play` → `playVideo`; `Pause` → `pauseVideo`; `Seek` → `seekTo(s, true)`; `Stop` → `stopVideo`.
    - Ela manda `player_report` em cada `onStateChange` e `onError` e a cada 250 ms.
  - **DOM:**
    - `data-player-layout="beside|below"`;
    - `data-yt-player` no contêiner do iframe;
    - `data-player-tab="lyrics|queue|search"`;
    - `data-result-index`, `data-queue-index`, `data-queue-current`, `data-unplayable`;
    - `data-search-error`, `data-player-status`.
  - `WireState.player` e `WireNowPlaying.videoId` em `state.ts`.

- [ ] **Step 1: Testes que falham:**
  - `video_never_smaller_than_480x270`: uma grade de tamanhos de 480 × 520 a 1920 × 1200.
  - `wide_windows_put_lyrics_beside` (1100 × 600) e `tall_windows_put_lyrics_below` (520 × 900).
  - `the_panel_never_overlaps_the_video`: retângulos disjuntos na grade toda.
  - `buffering_is_not_playing`.
  - `an_ad_keeps_the_content_position`: um retrato com o estado e a posição que a Task 1 mediu durante o anúncio dá a posição do conteúdo e `playing` conforme a regra.
  - `error_codes_pass_through`.
  - `state_maps_the_player_and_the_video_id`.
  - `i18n_has_every_key_in_both_languages` (o teste que já existe, agora com as chaves novas).
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
  - **Painel:** o que não é vídeo (letra, fila e busca) fica em abas, dentro do retângulo do painel.
  - **Busca:** roda ao apertar Enter ou o botão, nunca a cada tecla.
  - **Resultados:**
    - miniatura de 128 × 72 por `artwork_data_url`;
    - título, canal e duração;
    - "Tocar" adiciona como próximo e toca;
    - "Adicionar à fila".
  - **Fila:** item atual marcado, motivo de "indisponível", tocar, remover, subir e descer.
  - **Letra (`PlayerLyrics`):** usa as peças puras de hoje (`activeLineId`, `instrumentalDisplayLines`, `wordHighlight`, as medidas de `design.ts`), com uma linha pequena de status da sincronia.
    - A lente do `PlayingTwoCol` não é extraída: ela é amarrada à capa e ao vidro da janela flutuante.
  - **`KeySettings`:** "Usar a minha chave da API do YouTube", com campo, salvar, remover e a indicação de chave presente. Nunca mostra o valor salvo.
- [ ] **Step 4: Verificar.**
  - Os testes passam; `bun run typecheck` limpo.
  - `scripts/snapshots.ts` gera `player-beside`, `player-below`, `player-search`, `player-queue-blocked` e `player-lyrics-unsynced`.
  - Lidos e medidos por mim:
    - nada sobre o vídeo;
    - vídeo ≥ 480 × 270;
    - espaços iguais entre grupos;
    - nada cortado no meio do glifo.
- [ ] **Step 5:** commit `feat(player): página do player com vídeo, letra ao lado ou embaixo, fila e busca`.

### Task 7: Prova em background nos três sistemas, com player e busca falsos

**Files:**
- **Create:**
  - `src-tauri/src/control/yt_fake.js`: o `YT.Player` falso.
  - `tests/media/fixtures/youtube-catalog.json`;
  - `tests/media/youtube-fake.ts`: InnerTube e Data API falsas, no formato real, a partir do catálogo e contando os acessos.
  - `tests/e2e/player.e2e.test.ts`;
  - `scripts/run-app.ts`: sobe o app de teste no Mac e no Windows e roda um comando. Recusa rodar sem `LINEA_ALLOW_WINDOWS=1`, para nunca abrir janela na máquina de quem desenvolve.
  - `.github/workflows/player.yml`: `player-linux` (`run-linux.sh`), `player-macos` (`macos-15`) e `player-windows` (`windows-2025`).
- **Modify:**
  - `src-tauri/src/control/{server.rs,mod.rs}`, `src-tauri/src/app_state.rs` (`LINEA_INNERTUBE_URL`, `LINEA_DATA_API_URL` e `LINEA_YT_FAKE`, só no `control`);
  - `tools/linea-ctl.ts`, `tools/linea-ctl.test.ts`;
  - `scripts/headless/run-linux.sh` (passa as variáveis novas);
  - `tests/e2e/sync.e2e.test.ts`;
  - `.github/workflows/ci.yml`: o `release-guard` ganha os três nomes novos; o `sync-linux` ganha `LINEA_YT_FAKE=1` e `LINEA_INNERTUBE_URL`.
  - `scripts/macos/capture-modes.sh`: captura também a janela do player, `beside` e `below`, com o falso.

**Interfaces:**
- **Rotas de controle:**
  - `POST player/search {query}` → `{results}` ou `{error}`;
  - `POST player/queue {op...}` → `PlayerState`;
  - `POST player/window {open: bool}`;
  - `POST player/key {key: string | null}`;
  - `POST player/audio {videoId, file}`: o áudio local da sincronia para aquele vídeo, como `GivenAudio`.
  - `dom`, `click`, `eval` e `window` aceitam `window: "main" | "player"` (padrão `main`).
- **`linea-ctl`:**
  - `player search Q`;
  - `player add --id --title --channel --duration [--next]`;
  - `player play N`, `player remove N`, `player move A B`, `player clear`;
  - `player open|close`;
  - `player key K|--clear`;
  - `player audio ID FILE`;
  - `--window player` em `dom`, `click`, `eval` e `window`;
  - `wait --player playing|paused|ended|idle|failed`.
- **Catálogo** (ids de 11 caracteres, canal "Linea E2E"):
  - `lineaplay01`: "Linea player one", 20 s;
  - `lineaplay02`: "Linea player two", 20 s;
  - `lineablock1`: "Linea player blocked", erro 150;
  - `lineaadvid1`: "Linea player ad", 5 s de anúncio, com o comportamento medido na Task 1, e depois 30 s;
  - `lineasyncfx`: "Linea sync fixture", 44 s.
- **As buscas falsas:**
  - devolvem os itens cujo título contém a consulta, sem diferenciar maiúsculas;
  - a Data API falsa responde `403 quotaExceeded` para a chave `quota` e `400 keyInvalid` para `bad`.
- **O `YT.Player` falso:**
  - cria um `<iframe srcdoc>` vazio no lugar, para o layout ser o mesmo;
  - o relógio anda com o relógio de parede, só tocando;
  - implementa `loadVideoById`, `cueVideoById`, `playVideo`, `pauseVideo`, `seekTo`, `stopVideo`, `getCurrentTime`, `getDuration`, `getPlayerState` e `getVideoData`;
  - dispara `onReady`, `onStateChange` e `onError` como a API real.

- [ ] **Step 1: Testes que falham.** Instância própria (`LINEA_E2E_PLAYER=1`), com LRCLIB e NetEase falsos que conhecem "Linea player one" / "Linea E2E" e o LRC de `tests/media/fixtures/sync-fixture.lrc`:
  - `the_player_page_answers_the_control_cli`, o primeiro, porque todos os outros dependem dele: `player open`, e `eval --window player "location.origin"` devolve `http://localhost:<porta>`.
  - `search_queue_play_and_the_player_owns_the_clock`:
    - a busca `"linea player"` devolve os 4 itens `lineaplay01`, `lineaplay02`, `lineablock1` e `lineaadvid1`, sem chave e só pela InnerTube falsa;
    - adicionar `lineaplay01` e tocar dá `nowPlaying.source == "linea:youtube"` e `videoId == "lineaplay01"`;
    - a posição anda;
    - a letra fica `found` em < 3 s;
    - a linha ativa aparece.
  - `the_video_is_never_covered`:
    - em 1100 × 600 (`beside`) e em 520 × 900 (`below`), `eval --window player` amostra uma grade de 5 × 5 com `document.elementFromPoint` sobre o retângulo do iframe;
    - os 25 pontos caem no iframe;
    - o retângulo tem ≥ 480 × 270.
  - `ended_advances_and_a_blocked_video_is_skipped`: fila `[lineaplay01, lineablock1, lineaplay02]`; `action seek 19000`; depois o item 1 fica `embed-blocked` e `lineaplay02` toca.
  - `closing_the_player_stops_it_and_frees_the_clock`: `player close` deixa `state.player.visible == false` e `nowPlaying == null` (sem fonte do sistema no Xvfb).
  - `playing_from_the_queue_reopens_a_closed_player`: depois de `player close`, `action play` dá 409 e `player play 0` deixa a janela visível e o player tocando.
  - `an_ad_never_moves_the_active_line`: com `lineaadvid1` no anúncio, `positionMs < 500` e a linha ativa nula durante os 5 s.
  - `quota_error_never_falls_back_to_innertube`: com `player key quota`, a busca dá `data-search-error="quota"`, e os acessos à InnerTube falsa não mudam.
  - `transport_from_the_floating_window_drives_the_player`: `click [data-action=playPause]` na janela `main` pausa o player.
  - **Em `sync.e2e.test.ts`:** `player_video_is_corrected_from_its_own_audio`. Com `player audio lineasyncfx <fixture>`, adicionar e tocar `lineasyncfx` leva `lyrics.sync.status` a `corrected` em ≤ 60 s desde `found`, sem nenhuma busca de faixa equivalente.
  - `linea-ctl.test.ts`: os pedidos de cada subcomando novo.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
  - Com `LINEA_YT_FAKE=1`, a janela `player` recebe o `yt_fake.js` como script de inicialização (`include_str!`, com o catálogo embutido), e `player_config().iframe_api` dá `"fake"`.
  - O `run-app.ts` faz no Mac e no Windows o que o `run-linux.sh` faz no Linux:
    - cache e configuração novos;
    - `LINEA_SYNC_OFFLINE=1`;
    - espera a CLI responder;
    - roda o comando;
    - mata o app.
- [ ] **Step 4: Verificar.**
  - Na máquina Linux de testes, com o `run-linux.sh`:
    - os e2e de hoje continuam verdes;
    - `player.e2e.test.ts` passa 9/9;
    - `sync.e2e.test.ts` passa 2/2 com `LINEA_E2E_SYNC=1`.
  - No CI: `player-linux`, `player-macos` e `player-windows` verdes; o `release-guard` verde.
  - As capturas do player no Mac (`ui.yml`) são lidas e medidas como na Task 6.
- [ ] **Step 5:** commit `test(player): busca, fila, relógio, erros e anúncio em background nos três sistemas`.

### Task 8: YouTube real, documentação e entrega ao dono

**Files:**
- **Create:** `tests/e2e/player-youtube.e2e.test.ts` (`LINEA_E2E_YOUTUBE=1`; sem ele, pula; com ele, a falta de rede ou de codec reprova).
- **Modify:**
  - `scripts/headless/run-linux.sh`:
    - `GST_PLUGIN_FEATURE_RANK=pulsesink:NONE,pipewiresink:NONE,alsasink:NONE,osssink:NONE,jackaudiosink:NONE`, para o `autoaudiosink` do WebKitGTK cair no `fakesink`: o player anda e nenhum som sai;
    - `LINEA_SYNC_OFFLINE` passa a aceitar `0` explícito, só para este teste.
  - `AGENTS.md`: a seção do player (janela por localhost, seams, como rodar cada e2e).
  - `docs/heranca.md`: os módulos novos ("novos") e os números medidos.
  - `docs/spikes/sync-gate/results/embed.md`, `THIRD_PARTY.md` (`tauri-plugin-localhost`, `tauri-plugin-opener`).

- [ ] **Step 1: Teste que falha.** `real_youtube_plays_with_lyrics_and_sync`:
  - a busca real `"Olivia Rodrigo the cure official video"` tem `OA2YUsJyQI0`;
  - adicionar e tocar leva a posição a ≥ 10 s em ≤ 30 s, sem erro (nem 153);
  - a posição anda no ritmo do relógio de parede, com ±10 % de folga. Sem isso, um `fakesink` que não segue o relógio passaria e invalidaria o tempo da sincronia;
  - a letra fica `found`;
  - com `LINEA_SYNC_OFFLINE=0` e `LINEA_E2E_RUNTIME_DIR`, `lyrics.sync.status` chega a `corrected`. O tempo desde `found` é impresso.
- [ ] **Step 2: Rodar na máquina Linux de testes** (WebKitGTK, Xvfb, com os codecs do GStreamer instalados):
  - com `GST_DEBUG=autodetect:4`, o log mostra o `fakesink`;
  - o teste passa.
- [ ] **Step 3: Rodar o mesmo teste pelo `scripts/run-app.ts`** no macOS virtual e na máquina Windows de testes (fora do GitHub, como na Task 1).
  - Registrar, por SO:
    - o tempo até tocar;
    - o tempo até `corrected`.
  - Conferir que a sessão do próprio webview não toma o relógio (`OwnIdentity`). Vale tanto no build `control` quanto no app empacotado (`cargo tauri build`), porque o bundle id e o executável mudam entre os dois.
- [ ] **Step 4: Documentar.**
  - `AGENTS.md`, `docs/heranca.md` (números do Step 2 e do Step 3) e `embed.md`.
  - O `AGENTS.md` diz: "o player do YouTube é a janela `player`, servida por `http://localhost`; o e2e com YouTube real só roda fora do GitHub".
- [ ] **Step 5: Mandar ao dono.** As capturas do player (Mac do CI e Linux de testes, nos layouts `beside` e `below`, com busca e fila), já lidas e medidas por mim. Ele julga a beleza; o merge espera o OK dele (spec 7.4).
- [ ] **Step 6:** commit `test(player): YouTube real nos três webviews; docs`.

---

## Decisões para o dono

1. **O player é uma janela própria**, normal e com a moldura do sistema, não um modo da janela flutuante.
   - A janela flutuante é transparente, fica por cima e tem scrims e áreas de arrastar sobre a capa. O iframe ali ficaria coberto, contra a regra do YouTube.
   - A janela do player também precisa de outra origem (`http://localhost`) e de outra CSP, só para ela.
   - **Recomendo:** janela própria. Enquanto o player toca, a janela flutuante mostra a mesma letra, porque o player é o dono do relógio. Ela não muda.
2. **Fechar, minimizar e cobrir a janela.**
   - **Recomendo:**
     - fechar = parar (o relógio volta ao player do sistema);
     - minimizar = pausar;
     - janela apenas coberta por outra continua tocando.
   - Pausar quando coberta seria mais rígido que o próprio youtube.com e atrapalharia ouvir com o editor na frente. "Escondido" fica sendo fechada ou minimizada.
3. **Onde rodam o portão (Task 1) e o teste real no Mac e no Windows.**
   - As máquinas do GitHub recebem a tela anti-bot, e a regra proíbe abrir janela ou tocar som na máquina de desenvolvimento.
   - **Recomendo** o macOS virtual e a máquina Windows de testes da spec 7.4. O dono precisa deixá-los disponíveis antes da Task 1.
4. **Onde guardar a chave da API.**
   - **Recomendo:** um arquivo próprio com modo `0600` na pasta de configuração.
   - O chaveiro do sistema exige o Team ID no Mac e uma dependência por SO. Uma chave da Data API vale pouco e pode ser revogada pela pessoa.
5. **A fila volta ao reabrir o app?**
   - **Recomendo** que sim, parada no item em que estava, sem tocar sozinha.
6. **A busca.**
   - **Recomendo:** cliente InnerTube próprio (leitura direta da spec 4.5; ~1 pedido HTTP).
   - A alternativa seria `yt-dlp ytsearch`: ~2 s por busca, mas que se conserta sozinha com o `-U`.
   - Nunca uma como reserva da outra. Se a InnerTube mudar, a busca mostra "changed" até a próxima versão do app. Quem quiser pode usar a própria chave.
7. **Identidade do cliente para o YouTube.**
   - A regra de identidade pede um Referer `https://<id do app>` (`https://app.linea.desktop`). O caminho medido manda `http://localhost:<porta>`. Não há como pôr um Referer https próprio num iframe do WKWebView e do WebKitGTK.
   - O plano manda também `widget_referrer` com o id do app. A regra prevê só "funcionalidade reduzida" para quem não cumpre.
   - **Recomendo** aceitar o risco e acompanhar no teste real (Task 8).
