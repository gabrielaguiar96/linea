# Fase 1, plano 7: extensão do navegador e letra no vídeo

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** com a extensão opcional instalada, o YouTube e o YouTube Music tocando no navegador da pessoa passam a dar ao Linea três coisas que a fonte do sistema não dá:
- o **id do vídeo**, que leva a sincronia direto ao áudio do próprio vídeo, sem buscar faixa equivalente, e abre as camadas de letra por vídeo (legenda curada e letra do YTM);
- a **posição exata** do `<video>`;
- a **geometria do vídeo**, para a janela do Linea virar a faixa de letra colada na base do clipe ("e no YouTube a letra vai para o vídeo", spec 4.1).

Sem a extensão, nada muda: a fonte do sistema continua sendo a dona do relógio.

**Architecture:**
- **A extensão não é fonte.** Ela só **enriquece** a faixa que a fonte do sistema já reporta (spec 4.2). Um relatório que não casa com a faixa do sistema não tem efeito.
  - A regra mora em `linea_core::browser::enrich`, pura.
  - O `EnrichedSystem` embrulha a fonte do sistema e entra no `SourceRouter` no lugar dela. O roteador do plano 5 não muda de ordem: fake > player tocando > sistema tocando > player pausado > sistema.
- **Caminho dos dados:**
  - **Página → app:** o content script manda um relatório ao service worker da extensão (`chrome.runtime.sendMessage`). O service worker faz `fetch` em `http://127.0.0.1:47731/v1/report`. É o mesmo caminho do repo antigo (`bridge-reporting.js` → `background.js`), só que com JSON e uma rota só.
  - **App → página:** só a resposta do relatório: `{ ok, attached, hideCaptions }`. A extensão não recebe comandos: tocar, pausar e pular continuam pela fonte do sistema (MPRIS, GSMTC, MediaRemote).
- **Letra no vídeo = a janela `main` vira a faixa.**
  - A janela não abre uma segunda janela: ela se reposiciona sobre a base do vídeo, fica transparente a cliques e mostra a superfície `attached` (`AttachedStrip.svelte`, transplantado).
  - Ao sair, volta para onde estava.
  - Toda a conta de coordenadas fica numa função pura em Rust (`attached::geometry`). A extensão reporta só os números crus do navegador.
- **Letra pelo id do vídeo:** duas camadas novas, que valem para qualquer id (extensão ou player do plano 5):
  - **letra do YTM** pela InnerTube (`WEB_REMIX`): a camada mais baixa do `Resolver`, sem tempo, em paralelo com as outras;
  - **legenda curada** do próprio vídeo, baixada pelo yt-dlp (`--skip-download --write-subs`): um upgrade depois do `found`, só na língua da letra encontrada. A letra do LRCLIB aparece antes, como hoje, sem esperar o yt-dlp.
  - A precedência fica a da spec 4.3: CC → LRCLIB → NetEase → YTM.
  - A legenda automática do YouTube não entra (Decisão 6).

**Tech Stack:** JavaScript puro (MV3, sem bundler), Rust (tiny_http, serde, reqwest, tokio), Tauri 2.13, Svelte 5, bun (testes por `node:vm`, como o repo antigo), Chrome for Testing com versão fixada para o e2e, yt-dlp (já fixado em `linea-sync`).

**Spec:** `docs/specs/2026-12-05-linea-revival-design.md`.
- **Escopo:** 7.2, item 7, e o que ele traz: "a extensão (~5 mil linhas, mais `content-script.test.js` com 6 mil)", "`video_bounds/` e `overlay/` (letra no vídeo)".
- **Também valem:**
  - 2, item 3 (navegador);
  - 4.1 (segundo ato);
  - 4.2 (a extensão não disputa o relógio, e a exceção "posição melhor, com teste");
  - 4.3 (camadas de letra) e 4.4 (sincronia);
  - 3 e 8, item 8 (conta da Chrome Web Store);
  - 7.3, 7.4.
- **Depende do plano 5 mergeado** (`docs/plans/2026-12-08-fase1-player-youtube.md`):
  - `SourceRouter::new(fake, player, system)`;
  - `PlaybackHub::with_options`;
  - `linea_media::own`;
  - `tauri-plugin-opener`;
  - `scripts/run-app.ts`;
  - a rota de controle `player/audio`.

  Este plano começa depois do merge. O id do vídeo no `NowPlaying` e na sincronia já existe (plano 5, Task 2, commits `9377f4c` e `40e4348`).

**Referências** (`OLD` = repo arquivado `lyric-overlay-plus`, commit `88cc64d6`, o `// Origem:` dos arquivos transplantados):
- **Extensão:** `browser-extension/` (manifesto MV3, 7 content scripts, `background.js`, `page-media-state.js`, `options.*` e os testes `content-script.test.js`, 153 casos, `background.test.js`, 16, e `video-bounds-payload.test.js`, 4).
- **Ponte:** `src-tauri/src/video_bounds/` (servidor HTTP na porta fixa 47731, `http_server/port.rs`; validação, `validation.rs`).
- **Letra no vídeo:**
  - `src-tauri/src/overlay/shared_attached.rs` (`video_frame`), `overlay/shell_kind_core.rs` (limiares e tamanho da faixa), `overlay/card_frame.rs` (`AttachedExitDebounce`);
  - `src-tauri/src/linux_host/attached_strip.rs` (o morph no Linux, só em X11);
  - `src/lib/AttachedStrip.svelte`.
- **Legendas:** `src-tauri/src/lyrics/captions.rs` (curada é texto e automática é só tempo; `captions_look_merged`).
- **Lições:** `docs/agent-memory/stale-artist-metadata-bug.md` e `extension-metadata-latent-crash.md`, lidas como lições.
  - As duas correções estão no código de `88cc64d6`: `bridge-reporting.js:127` tem `audioUrl: null`, e `youtube-metadata.js:70,89` confere `videoDetails.videoId`.
  - Os commits citados nelas (`dbe34a94`, `23005e1f`) não são ancestrais de `88cc64d6` (`git merge-base --is-ancestor` dá 1).

**O que o código antigo ensina e este plano muda** (lido nos arquivos acima):
- **A ponte aceitava qualquer origem.**
  - `cors.rs` libera qualquer `chrome-extension://…`, não o id da extensão.
  - `http_server/mod.rs` atende o `POST /video-bounds` sem olhar a origem; só a resposta ganha cabeçalhos de CORS.
  - A extensão mandava `no-cors` com `text/plain` (`makeFetchOptions`). Esse é um pedido "simples", que qualquer página aberta no navegador pode repetir sem preflight.
  - Aqui: origem exata, `Host` conferido, só `application/json` (força o preflight) e corpo limitado (Global Constraints).
- **Legendas por truques na página.**
  - `page-media-state.js` (linhas 340–382) troca o `fetch` e o `XMLHttpRequest` da página para capturar as URLs de legenda com o PO token do usuário.
  - `youtube-captions.js` clica sozinho no botão CC do YouTube (`ensureYouTubeCaptionsEnabled`, `promptYouTubeCaptionToken`).
  - Aqui a legenda curada vem do yt-dlp no app (Decisão 6), e a extensão não toca em rede nem em botão.
- **Três caminhos para o mesmo controle.** `media-control.js`, a fila `/media-control` e o `applyMediaControlInMainWorld` do `background.js` controlavam o player pela extensão, ao lado da fonte do sistema. Aqui o controle tem um dono só: a fonte do sistema.
- **Coordenadas em dois lugares.** O JS multiplicava pelo DPR (`makeVideoBoundsPayload`) e o Rust dividia (`video_frame`). Aqui a conta fica só no Rust, e a extensão manda os números crus.

## Global Constraints

- **A extensão nunca é dona do relógio** (spec 4.2; plano 2):
  - sem faixa do sistema, o relatório não faz nada;
  - quando o player do Linea toca (`source` começando por `linea:`), relatórios são ignorados e a faixa colada não existe.
- **Regra de enriquecimento** (a exceção da spec 4.2, decidida aqui): `enrich(system, reports, now_ms)`.
  - **Quem casa:** um relatório casa com a faixa do sistema quando todas estas valem:
    - **fresco:** `now_ms − position_at_ms ≤ BROWSER_FRESH_MS = 1_500`;
    - **mesmo título e artista:** iguais aos do sistema depois de `trim`. A extensão lê o `navigator.mediaSession.metadata`, que é o que o navegador publica ao sistema (o `system-source.test.ts` vê no MPRIS, GSMTC e MediaRemote exatamente o `title`/`artist` do `MediaMetadata` da página);
    - **mesmo estado:** `playing` igual ao do sistema, salvo durante anúncio (ver abaixo);
    - **posição plausível:** as duas posições extrapoladas para `now_ms` diferem em ≤ `BROWSER_MAX_SKEW_MS = 5_000`.
  - **Mais de um:** entre vários que casam (duas abas), vale o de `position_at_ms` mais recente. Desempate por `tab_id` menor, para a escolha ser determinística.
  - **O que o relatório troca no `NowPlaying` do sistema:**
    - `video_id`;
    - `position_ms` e `position_at_ms` (o `currentTime` do `<video>`, lido no `Date.now()` do navegador, o mesmo relógio de parede da máquina);
    - `duration_ms`, quando o relatório tem.
  - **O que não troca:** `source`, `title`, `artist`, `album`.
  - **Anúncio** (`ad: true`):
    - `playing = false`;
    - a posição é a última de conteúdo daquele vídeo na mesma aba (0 antes do primeiro quadro de conteúdo);
    - a regra de casamento durante o anúncio (título e estado que o sistema mostra) é a que a Task 1 medir.
- **Troca de faixa x enriquecimento** (hub): mesma `identity()` com o `video_id` passando de `None` para `Some` (ou o contrário) **não** é troca de faixa:
  - a letra e a capa ficam;
  - **o id gruda:** uma vez visto, o hub o guarda até a identidade mudar. Um relatório que envelhece (`Some → None → Some`) não recomeça nada;
  - com a letra ainda `loading`, a resolução recomeça com o id (nada foi mostrado, então nada pisca);
  - com `not-found`, tenta de novo com o id;
  - com a sincronia ainda não `corrected`, a sessão recomeça com o id, uma vez só por identidade;
  - dois ids `Some` diferentes continuam sendo duas faixas.
- **Controle:** um dono só, a fonte do sistema. A extensão não recebe comando.
- **O que sai da extensão antiga, com o motivo:**
  - `media-control.js`, a ponte com nonce do `page-media-state.js` e `applyMediaControlInMainWorld`: o controle é da fonte do sistema;
  - `youtube-captions.js` (e os ganchos de `fetch`/XHR): a legenda curada vem do yt-dlp (Decisão 6); a automática não entra;
  - `readYouTubePrefetchItems` (prefetch da playlist): o hub resolve a faixa que toca; prefetch seria um segundo caminho de letra;
  - capa (`readYouTubeArtwork`, Media Session artwork): a capa é só do iTunes (plano 3);
  - volume (`applyVolumeControl`, `volumePercent`): fora da UI (plano 3);
  - `apple-music-*.js` e `engine/*`: são do player antigo, que não volta (spec 2);
  - o heartbeat (`/extension-heartbeat`): o relatório é o único sinal;
  - os diagnósticos de legenda (`captionRequestDiagnostics`, `extensionDiagnostics`): sem legenda na extensão, não há o que diagnosticar.
- **Canal extensão ↔ app** (Decisão 4):
  - **Servidor:** `bridge::server`, `tiny_http`, bind em `127.0.0.1:47731` (`BRIDGE_PORT`, a porta do repo antigo, `http_server/port.rs`).
    - Porta ocupada (outro app de dev): a ponte fica desligada, com `state.browser.bridge = "port-busy"`. O app segue sem extensão.
    - Sem variável de ambiente nem arquivo de porta: a extensão tem a porta fixa no código.
  - **Rotas:** só `POST /v1/report` e o `OPTIONS /v1/report` do preflight. O resto dá 404.
  - **Toda requisição** passa por estas conferências, nesta ordem, cada uma com o seu código:
    1. `Host` exatamente `127.0.0.1:47731`, senão 403 (barra DNS rebinding);
    2. `Origin` exatamente uma de `EXTENSION_ORIGINS`, senão 403 (sem `Origin` também é 403);
    3. `Content-Type: application/json`, senão 415 (uma página não manda JSON para outra origem sem preflight, e o preflight só responde às origens da lista);
    4. corpo ≤ `MAX_REPORT_BYTES = 16_384`, senão 413;
    5. JSON no formato `BrowserReport`, versão `v == 1` e id de vídeo válido (11 caracteres `[A-Za-z0-9_-]`), senão 422.
  - **Respostas:**
    - o preflight responde `Access-Control-Allow-Origin` (a origem da lista, ecoada), `Access-Control-Allow-Methods: POST`, `Access-Control-Allow-Headers: content-type`, e nada para outra origem;
    - a resposta do relatório é exatamente `{ "ok": true, "attached": bool, "hideCaptions": bool }`. Nunca leva letra, título nem estado do app.
  - **`EXTENSION_ORIGINS`:**
    - `chrome-extension://<id de dev>`. O id vem da chave pública no campo `key` do manifesto; a chave privada não existe no repo nem é necessária (Decisão 4);
    - mais os ids da Chrome Web Store e do Edge Add-ons, quando o dono publicar (Task 8).
  - **Ameaça coberta:** páginas da web e outras extensões. Um processo local do mesmo usuário consegue forjar `Origin`, mas esse processo já lê o cache e a configuração do Linea: fica fora do modelo, e o `AGENTS.md` diz isso.
- **Relatório** (`BrowserReport`, JSON em camelCase):
  - `{ v: 1, tabId, provider: "youtube" | "youtube-music", videoId, title, artist, durationMs?, positionMs, positionAtMs, playing, ad, pageVisible, windowFocused, geometry? }`;
  - `geometry: { screenX, screenY, outerWidth, outerHeight, innerWidth, innerHeight, devicePixelRatio, video: { x, y, width, height }, controlsVisible, fullscreen }`, em pixels CSS, crus;
  - nada de URL, capa, legenda nem playlist. Dados que saem da página: só esses campos, e só para `127.0.0.1` (a política de privacidade da loja diz isso, Task 8).
- **Cadência** (do `bridge-reporting.js` e do `video-geometry.js` antigos):
  - relatório a cada `REPORT_INTERVAL_MS = 500` enquanto há vídeo;
  - sonda de geometria a cada `GEOMETRY_PROBE_INTERVAL_MS = 100`; quando a assinatura muda, relatório na hora e uma rajada de `GEOMETRY_BURST_FRAME_COUNT = 8` quadros por `requestAnimationFrame`;
  - relatório também em `visibilitychange`, `fullscreenchange`, `resize`, `focus` e `blur`;
  - um relatório em voo por vez.
- **Faixa colada** (do `shell_kind_core.rs`, `card_frame.rs` e `shared_attached.rs` antigos):
  - **Tamanho:** `ATTACHED_W = 320` × `ATTACHED_H = 72` (pontos lógicos), presa à esquerda do vídeo. Com os controles do YouTube visíveis, sobe `min(30 % da altura do vídeo, 80)` para não cobri-los (`video_frame`).
  - **Para colar, vale tudo isto:**
    - o relatório que enriqueceu a faixa tem geometria;
    - vídeo ≥ 480 × 270 CSS;
    - `pageVisible` e `windowFocused` verdadeiros;
    - fração visível do vídeo ≥ `ATTACHED_ENTER_RATIO = 0.50` para entrar e ≥ `ATTACHED_EXIT_RATIO = 0.40` para ficar;
    - a letra `found`;
    - a janela do Linea visível: a pessoa não a escondeu (bandeja ou fechar). Colar nunca mostra uma janela escondida;
    - a superfície `youtube` do plano 5 fechada (`PlayerState.shown == false`), mesmo com o player pausado;
    - a plataforma pode posicionar janelas (abaixo);
    - fora de tela cheia, salvo se a Task 1 medir que a faixa aparece por cima da tela cheia naquele SO.
  - **Colar nunca tira o foco do navegador:** a janela colada não é ativada (`set_focusable(false)` enquanto colada, conforme a Task 1 medir por SO). Senão o navegador perderia o `windowFocused`, a faixa descolaria e o ciclo recomeçaria.
  - **Saída:** com debounce de 2 leituras (`AttachedExitDebounce`).
  - **Plataforma** (`attach_supported`, regra fixa por plataforma, regra 1 do `AGENTS.md`):
    - Linux só em X11, pela regra `x11_session_from_env` transplantada de `linux_host/attached_strip.rs`. No Wayland o compositor não deixa cliente se posicionar (Decisão 1);
    - Mac e Windows sim, se a Task 1 confirmar.
  - **Enquanto colada:**
    - transparente a cliques (`set_ignore_cursor_events(true)`, como o antigo);
    - sem foco;
    - sem mínimo de tamanho;
    - a janela volta exatamente à posição, ao tamanho e ao mínimo de antes.
  - **O que não muda:** nada de `Settings` (`dockLocked`, `lastTallSize`, `lastPlayerSize`) muda por colar ou descolar.
- **Legendas do YouTube na página:** a extensão as esconde (CSS, sem clique) só enquanto a resposta disser `hideCaptions: true`. O app só diz isso com:
  - a faixa colada;
  - a letra `found` e sincronizada;
  - a opção "Esconder as legendas do YouTube enquanto a letra está no vídeo" ligada (padrão ligado, Decisão 7; guardada em `chrome.storage.sync`).

  A extensão manda essa opção no relatório (`hideCaptionsPref`). Sem resposta (app fechado), ela mostra as legendas.
- **Letra pelo id do vídeo** (Task 6; uma fonte dona por camada, a ordem da spec 4.3, e a letra continua aparecendo em < 3 s):
  - **Resolução** (como hoje, sob o `PROVIDER_BUDGET` de 2,8 s):
    - com `video_id`, o YTM roda em paralelo com o LRCLIB e o NetEase, como a camada mais baixa;
    - vale LRCLIB > NetEase > YTM;
    - sem `video_id`, o `Resolver` de hoje, sem mudança.
  - **A legenda curada é um upgrade, não uma espera.**
    - Depois do `found`, com `video_id`, o hub pede a legenda curada no mesmo `epoch`, com prazo próprio (`CAPTION_BUDGET = 15 s`).
    - Ela só vale se for da **mesma língua da letra encontrada** (`linea_sync::session::language_of` sobre as linhas do documento; o yt-dlp é chamado só com essa língua). Sem letra encontrada, não há com o que comparar, e a legenda não é pedida: legenda de clipe muitas vezes é tradução (clipe de K-pop com legenda em inglês).
    - Ela também precisa não estar "colada" (`captions_look_merged`, transplantado) e ter ≥ 4 linhas.
    - **Chegou antes do `corrected`:** troca o documento (`source = "youtube-captions"`) e para a sessão de sincronia. É o tempo do próprio vídeo.
    - **Chegou depois do `corrected`:** é descartada. A letra corrigida fica, para o texto não trocar no meio da música.
  - **A legenda automática** (`kind == asr`) nunca entra, nem como texto nem como tempo (Decisão 6).
  - **A legenda curada é do vídeo, não da música:** ela só vale para o id do vídeo que toca (a extensão ou o player), nunca para o vídeo equivalente que a sincronia acha por busca.
- **Permissões do manifesto** (Decisão 5):
  - `permissions: ["storage", "scripting"]`. O `scripting` só serve para injetar nas abas do YouTube já abertas quando a extensão é instalada ou atualizada, como o `injectContentScript` antigo;
  - `host_permissions: ["https://www.youtube.com/*", "https://music.youtube.com/*", "http://127.0.0.1:47731/*"]`;
  - nenhum outro host. Sem `tabs`, `webRequest` nem `<all_urls>`. A CSP padrão do MV3 (sem `eval`, sem script remoto).
- **Testes:**
  - nenhum toca som nem abre janela na máquina de quem desenvolve;
  - nada de clique simulado: o navegador é dirigido por CDP `Runtime.evaluate`, e o app pela CLI de controle;
  - a extensão do e2e é a mesma do pacote: o mesmo manifesto e a mesma porta. O YouTube falso é servido em `https://www.youtube.com` por `--host-resolver-rules` e certificado próprio do teste;
  - o navegador do e2e é o Chrome for Testing, numa versão fixada (`scripts/extension/chrome-for-testing.sh`), porque o Chrome de marca deixou de aceitar `--load-extension` (não verificado aqui; a Task 1 confirma);
  - YouTube real só em máquinas com IP residencial (plano 5, decisão 8): o PC Linux de testes sob Xvfb e sem som, o Mac do dono uma vez por medição, e a VM Windows;
  - builds e testes nunca no Mac do dono (16 GB): CI ou o PC Linux, por `on-pc`.
- **Seams** (só no build `control`; o `release-guard` confere que nenhum aparece no release):
  - a rota de controle `extension/report`, que injeta um `BrowserReport` no mesmo ponto em que a ponte entrega (spec 7.4), com `tabId` dado;
  - `LINEA_YTM_URL`, a base da InnerTube do YTM;
  - `LINEA_YTDLP_SUBS_FILE`: a legenda curada vem de um arquivo local em vez do yt-dlp, como o `LINEA_SYNC_OFFLINE`.
- **Arquivos transplantados** começam com `// Origem: lyric-overlay-plus 88cc64d6:<caminho>` (regra 6). Os globais `__lyricOverlayPlus*` viram `__linea*`.
- **Sem infraestrutura pessoal** (regra 7): sem ids de máquina, hosts ou caminhos pessoais nos scripts e docs.
- **Textos:**
  - a extensão usa `_locales/{pt_BR,en}/messages.json`;
  - o app usa a tabela de `src/lib/i18n.ts`.
- **Toolchain:** Rust 1.100.1. A extensão é JavaScript puro sem passo de build, empacotada por `scripts/extension/pack.ts`.
- **Fora deste plano, com motivo:**
  - a extensão como fonte do relógio no Mac se o MediaRemote quebrar (a contingência "AppleScript + a extensão" da spec 4.2): contradiz a regra "sem faixa do sistema, sem efeito", e o MediaRemote funciona hoje (plano 2). Se ele quebrar, a contingência vira um plano próprio, decidido pelo dono naquele momento;
  - Safari: a extensão do Safari exige um app em Xcode e a conta Apple, e o MediaRemote já lê o Safari (Decisão 2);
  - Firefox: Decisão 2;
  - a linha secundária (romanização e tradução) na faixa: é do plano 6, que a põe em todas as superfícies;
  - o GIF e a gravação da landing: plano 9.

## Review Focus

1. **O id chega depois da faixa** (o sistema reporta primeiro; a extensão, ~0,5 s depois).
   - A letra, a capa e a sincronia não recomeçam do zero. Perder a extensão (aba fechada, relatório velho) também não é troca de faixa.
   - Um id que vai e volta (relatório que envelhece) recomeça a sincronia no máximo uma vez.
   - Testes `enrichment_is_not_a_track_change`, `losing_the_id_keeps_the_lyrics`, `the_id_restarts_a_sync_that_has_not_corrected` e `a_flapping_id_restarts_the_sync_at_most_once` (Task 2); `the_extension_enriches_the_browser_track` (Task 7).
2. **Navegação SPA e metadado velho** (`stale-artist-metadata-bug.md`).
   - Um relatório nunca mistura título, artista ou posição do vídeo anterior com o id do novo.
   - Testes portados `drops a STALE videoDetails (old videoId) …` (os dois) e `ignores stale YouTube player responses for a previous SPA video` (Task 4); `spa_navigation_never_mixes_videos` (Task 7).
3. **Anúncio antes do vídeo.** A linha ativa não anda no anúncio, e a sincronia não usa a posição dele.
   - Testes `an_ad_freezes_the_position` (Task 2) e os portados `detects active YouTube ads …`, `detects YouTube ads by duration mismatch …` e `does not trust a lingering ad-showing class …` (Task 4); `an_ad_freezes_the_lyrics` (Task 7).
4. **Duas abas do YouTube, ou o Spotify tocando a mesma música.** Só o relatório que casa com a faixa do sistema enriquece, e a faixa colada segue a aba dele.
   - Testes `only_the_matching_tab_enriches`, `a_report_for_another_song_does_nothing` e `two_matching_tabs_pick_the_freshest` (Task 2); `two_tabs_only_the_matching_one_enriches` (Task 7).
5. **Navegador coberto por outro app, ou perdendo o foco.** A faixa, que fica sempre por cima, não pode boiar sobre o editor da pessoa. Ela descola e volta exatamente para onde estava, sem mexer em `dockLocked`, `lastTallSize` nem no mínimo da janela.
   - Colar não rouba o foco do navegador (o que faria a faixa colar e descolar sem parar), nem mostra uma janela que a pessoa escondeu.
   - Testes `unfocused_browser_detaches`, `detaching_restores_the_frame_and_minimum`, `attaching_never_writes_settings`, `a_hidden_window_never_attaches` e `the_youtube_surface_blocks_the_strip` (Task 5); `the_strip_leaves_when_the_browser_loses_focus` e `attaching_keeps_the_browser_focused` (Task 7).
6. **Uma página da web tentando falar com a ponte.**
   - Outra origem, sem origem, `Host` trocado, `text/plain` e corpo grande dão erro. A resposta nunca vaza estado.
   - Testes da matriz de segurança (Task 3).
7. **Legenda de clipe que é tradução** (clipe oficial de K-pop com legenda curada em inglês). Ela nunca vira a letra: só vale na língua da letra encontrada, e sem letra encontrada nem é pedida.
   - Testes `a_translated_subtitle_never_becomes_the_lyrics` e `no_found_lyrics_no_caption_request` (Task 6).
8. **O construtor do relatório roda de verdade nos testes** (`extension-metadata-latent-crash.md`: um `ReferenceError` ficou escondido porque a suíte não fazia parse).
   - Teste `every_content_script_loads_and_builds_a_report` (Task 4), que carrega todos os arquivos do manifesto no `vm` e monta um relatório completo.

---

### Task 1: Portão: o que ninguém mediu ainda

Antes de transplantar, medir as cinco coisas de que o resto depende e que nem o repo antigo mediu. Se alguma falhar, o plano para e os números vão ao dono, como no plano 5.

**Files:**
- **Create:**
  - `scripts/extension/chrome-for-testing.sh`: baixa uma versão fixada do Chrome for Testing para `$LINEA_CACHE_DIR/chrome-for-testing/<versão>` (por `bunx @puppeteer/browsers install chrome@<versão>`) e imprime o caminho do binário;
  - `tests/extension/harness.ts`:
    - sobe o Chrome for Testing com `--load-extension=<dir>`, perfil temporário, `--host-resolver-rules="MAP www.youtube.com 127.0.0.1:<porta>, MAP music.youtube.com 127.0.0.1:<porta>"` e `--ignore-certificate-errors-spki-list=<spki do certificado do teste>`;
    - no Linux, sem saída de áudio (as mesmas bandeiras do `tests/media/cdp.ts`);
    - fala CDP com a aba e com o service worker da extensão (`Target.getTargets`, tipo `service_worker`);
  - `tests/extension/youtube-fake.ts`:
    - servidor HTTPS com certificado gerado na partida (`openssl req -x509 …`, num diretório temporário);
    - páginas `/watch?v=<id>` com `#movie_player.html5-video-player` e um `<video>` que toca o tom do `tone-server.ts`, com fundo magenta liso e tamanho dado por query;
    - `navigator.mediaSession.metadata`, `ytInitialPlayerResponse.videoDetails`, modo anúncio por query (`?ad=<ms>`, que põe `ad-showing` no player) e navegação SPA (`history.pushState` + o evento `yt-navigate-finish`, disparados por CDP);
  - `tests/extension/probe-ext/`: uma extensão mínima, só para o portão, com o mesmo caminho da de produção (content script → `sendMessage` → service worker → `fetch` em `127.0.0.1:47731`), que manda os números crus de geometria e o `mediaSession`;
  - `tests/extension/gate.e2e.test.ts` (`LINEA_EXTENSION_GATE=1`);
  - `src-tauri/examples/attach_gate.rs` (feature `attach-gate`, `required-features`, como o `embed_gate`): recebe os relatórios da sonda em `127.0.0.1:47731` e põe uma janela Tauri transparente, sempre por cima, nas coordenadas calculadas, com `set_ignore_cursor_events(true)`; grava cada medição em JSONL;
  - `.github/workflows/extension-gate.yml`: `workflow_dispatch` e PR com filtro de caminho; `ubuntu-24.04` (Xvfb), `macos-15` e `windows-2025`; publica os JSONL e as capturas.
- **Modify:**
  - `src-tauri/Cargo.toml` (feature `attach-gate`);
  - `.github/workflows/ci.yml` (`release-guard` ganha `attach-gate-record`);
  - `docs/spikes/` ganha `extension-gate.md` com os números.

**Interfaces:**
- **Produces:** `tests/extension/harness.ts` (`launchWithExtension(extDir, fakePort): Promise<ExtBrowser>`, com `page.evaluate`, `worker.evaluate`, `screenshot()` e `close()`) e `tests/extension/youtube-fake.ts` (`startYouTubeFake(): { port, spki, url(id, opts), stop }`), que as Tasks 4, 7 e 8 usam.

- [ ] **Step 1: O arnês funciona.** `harness_loads_the_extension_on_the_fake_youtube`:
  - o Chrome for Testing abre `https://www.youtube.com/watch?v=lineaext001` servido pelo falso;
  - o content script da sonda roda;
  - o service worker aparece no CDP.

  Registrar também se o Chrome de marca da máquina aceita `--load-extension` (esperado: não).
  - O `www.youtube.com` está na lista HSTS embutida do Chrome e pode ter pinos de chave. Se o `--ignore-certificate-errors-spki-list` não bastar, a outra forma é uma CA do teste instalada no repositório NSS do perfil temporário (âncoras locais não passam pela conferência de pinos). O portão escolhe uma e o arnês fica só com ela.
  - **Foco sob o Xvfb:** `document.hasFocus()` e o `windowFocused` do relatório ficam verdadeiros com a janela do Chrome ativa? Sem gerenciador de janelas, talvez nunca fiquem. Se não ficarem, o `run-linux.sh` passa a subir um gerenciador mínimo (conferir qual está no apt do `ubuntu-24.04`) só no e2e da extensão.
- [ ] **Step 2: Rede local.**
  - O `fetch` do service worker para `http://127.0.0.1:47731` chega sem pedido de permissão. Registrar a versão do Chrome e qualquer aviso de Local Network Access.
  - Uma página comum (`https://www.youtube.com` falso) tentando o mesmo `fetch` com JSON recebe erro de CORS, conferido pelo console da página.
- [ ] **Step 3: Coordenadas.**
  - Para vídeos de 640 × 360 e 1280 × 720, com a janela em 3 posições e, onde o runner deixar, com escala de 100 %, 150 % e 200 %:
    - a sonda manda os números crus;
    - a captura de tela acha o retângulo magenta, que é a verdade.
  - Registrar, por SO, o erro de cada fórmula candidata. A base é a do repo antigo, `screenX + (outerWidth − innerWidth) / 2 + x` e `screenY + (outerHeight − innerHeight) + y`, vezes o DPR, com e sem a barra de favoritos.
  - **Aprovação:** pior caso ≤ 8 px físicos.
  - O Mac e o Windows com escala ≠ 100 % que o CI não tiver são medidos na VM Windows (150 %) e no Mac do dono (Retina), uma vez.
- [ ] **Step 4: A janela colada.**
  - O `attach_gate` põe a janela nas coordenadas e relê `outer_position`. A captura mostra a janela sobre o vídeo.
  - O clique transparente: um `document.elementFromPoint` disparado pelo CDP no ponto da janela acerta o `<video>`. O clique real fica para o dono julgar no app.
  - **Tela cheia** (`Browser.setWindowBounds { windowState: "fullscreen" }`): a janela aparece por cima? No Mac, também com `set_visible_on_all_workspaces(true)`.
  - **Linux sob Wayland:** registrar só que `set_position` não tem efeito, se houver um runner com Wayland. Senão, "não medido", e vale a regra do repo antigo.
  - **Foco:** com a janela colada, o Chrome continua com `document.hasFocus()` verdadeiro por 3 s, por SO. Registrar o que é preciso para isso (`set_focusable(false)`, a janela não ativada ao mover).
- [ ] **Step 5: Casamento e anúncio, no YouTube real** (PC Linux de testes e Mac do dono, com a sonda e o `probe watch` do `linea-media` lado a lado), nos 32 clipes de `scripts/fixtures/embed-gate-videos.json`:
  - o `title`/`artist` do sistema é igual ao do `mediaSession` em quantos clipes;
  - durante um anúncio: o que o sistema mostra (título do anúncio ou do vídeo, estado, posição), o que o `mediaSession` mostra e o que a classe `ad-showing` e o `getVideoData()` dizem. Isso fixa a regra de anúncio da Task 2.
- [ ] **Step 6: Legenda curada pelo yt-dlp** (PC Linux de testes), nos mesmos 32 clipes, com o yt-dlp fixado em `linea-sync`:
  - `--skip-download --write-subs --sub-format json3 --sub-langs "<lang>,<lang>-.*"`;
  - registrar:
    - quantos têm legenda curada;
    - o tempo de cada chamada (o upgrade precisa chegar antes da correção do ASR com o id, que levou 3,8–4,8 s, `docs/heranca.md`);
    - quantas legendas curadas estão numa língua diferente da letra do LRCLIB (a regra da língua da Task 6);
    - qualquer erro de PO token.
- [ ] **Step 6b: O id da loja** (documentação da Chrome Web Store e do Edge Add-ons, não verificado aqui):
  - a loja aceita um pacote com o campo `key`?
  - o painel da loja mostra a chave pública do item, que pode ir no `key` do manifesto de dev, para o id de dev ser o mesmo da loja?
  - Se a loja recusar o `key`, o `pack.ts` o tira do zip. Se o painel der a chave, a lista do Chrome fica com um id só. O resultado vai para as Decisões 3 e 4.
- [ ] **Step 7: Decidir.**
  - Passa se todas estas valem:
    - Step 2 sem pedido de permissão;
    - Step 3 dentro do erro;
    - Step 4 sem perder o foco do navegador;
    - Step 5 com casamento ≥ 30/32;
    - Step 6 com a mediana ≤ 4 s.
  - Cada falha volta ao dono com os números e a alternativa daquele ponto:
    - Step 3 ou 4 falhando: a letra desenhada dentro da página (Decisão 1);
    - Step 6 falhando: a legenda pela extensão (Decisão 6);
    - Step 2 falhando: o native messaging (Decisão 4).
- [ ] **Step 8:** commit `test(extensão): portão da extensão: rede local, coordenadas, janela colada, casamento e legenda curada`.

### Task 2: Núcleo: relatório, enriquecimento e a regra do hub

**Files:**
- **Create:** `crates/linea-core/src/browser/{mod.rs,report.rs,enrich.rs,cell.rs,tests.rs}`.
- **Modify:**
  - `crates/linea-core/src/{lib.rs,playback/now_playing.rs,playback/hub.rs,playback/tests.rs}`;
  - `crates/linea-sync/src/fetch/tests.rs`: o `linea-sync` não depende do `linea-core` (`crates/linea-sync/Cargo.toml`), então a regra do id fica nos dois crates. Os dois testes usam a mesma tabela de casos.

**Interfaces:**
- **Produces** (`linea_core::browser`):
  - `struct BrowserReport` e `struct Geometry`, com os campos das Global Constraints, `Deserialize` com `deny_unknown_fields`, em camelCase; mais `hide_captions_pref: bool`;
  - `fn validate(report: &BrowserReport) -> Result<(), ReportError>`, com `enum ReportError { Version, VideoId, Provider, Numbers }`:
    - números finitos;
    - `devicePixelRatio > 0`;
    - tamanhos ≥ 0;
    - `positionAtMs > 0`;
  - `pub fn is_video_id(id: &str) -> bool`: 11 caracteres `[A-Za-z0-9_-]`, a mesma regra de `linea_sync::fetch::youtube_video_id`;
  - `BROWSER_FRESH_MS = 1_500`, `BROWSER_MAX_SKEW_MS = 5_000`;
  - `struct BrowserCell`, `Arc<Mutex<…>>`:
    - `accept(&self, report: BrowserReport)`: guarda o último relatório por `tab_id`; um relatório mais velho (`position_at_ms` menor) da mesma aba é ignorado;
    - `reports(&self, now_ms) -> Vec<BrowserReport>`: só os frescos;
    - guarda também, por aba e por vídeo, a última posição de conteúdo (fora de anúncio), para a regra de anúncio;
  - `fn enrich(system: Option<NowPlaying>, reports: &[BrowserReport], last_content_ms: impl Fn(u32, &str) -> Option<u64>, now_ms: u64) -> Enriched`:
    - `Enriched { now_playing: Option<NowPlaying>, matched_tab: Option<u32> }`;
    - a regra das Global Constraints, inteira; a regra de anúncio é a que a Task 1 mediu;
  - `struct EnrichedSystem { inner: Arc<dyn NowPlayingSource>, cell: BrowserCell }`, com `impl NowPlayingSource`:
    - `name()` é o do `inner`;
    - `current()` é `enrich(inner.current(), …).now_playing`;
    - `act()` vai direto ao `inner`;
    - `matched(&self, now_ms) -> Option<BrowserReport>`: o relatório que casou, para a faixa colada (Task 5).
  - `NowPlaying::identity(&self) -> String`: o `document_identity` de hoje. `track_key()` passa a usá-lo.
  - **Hub:**
    - `Current` guarda a `identity`, o `sticky_video_id: Option<String>` e `id_restarted: bool` ao lado da `key`;
    - `fn is_enrichment(current_identity: &str, current_key: &str, np: &NowPlaying) -> bool`, pura: mesma identidade e um dos dois sem id;
    - o `NowPlaying` que o hub segue leva o `sticky_video_id` quando o da fonte vem `None` com a mesma identidade;
    - as consequências estão nas Global Constraints.

- [ ] **Step 1: Testes que falham** (`browser/tests.rs` e `playback/tests.rs`):
  - `a_report_that_matches_gives_the_id_and_the_position`;
  - `a_report_for_another_song_does_nothing`;
  - `no_system_track_no_effect`: sem faixa do sistema, nem o relatório mais fresco cria uma;
  - `the_player_is_never_enriched`: `source == "linea:youtube"` passa intacto;
  - `a_stale_report_does_nothing` (1.501 ms);
  - `a_far_position_does_nothing` (5.001 ms de diferença);
  - `only_the_matching_tab_enriches`;
  - `two_matching_tabs_pick_the_freshest`, com o desempate por `tab_id`;
  - `an_older_report_from_the_same_tab_is_ignored`;
  - `an_ad_freezes_the_position`: com `ad: true`, `playing == false` e a posição é a última de conteúdo (0 sem nenhuma);
  - `validation_refuses_bad_reports`: versão 2, id `"abc"`, `"../x"` e `"OA2YUsJyQI0x"`, DPR 0, `NaN`;
  - `unknown_fields_are_refused`;
  - `video_id_rule_matches_linea_sync`: a mesma tabela de casos que o teste de `youtube_video_id`;
  - **Hub:**
    - `enrichment_is_not_a_track_change`: com a letra `found`, o id chegando não muda o `epoch`, a letra nem a capa;
    - `losing_the_id_keeps_the_lyrics`;
    - `the_id_restarts_a_sync_that_has_not_corrected`: o `SyncProvider` que grava recebe um 2º pedido, com `video_id`; depois de `Corrected`, não;
    - `a_flapping_id_restarts_the_sync_at_most_once`: o id vai `None → Some → None → Some → None → Some`; o `SyncProvider` recebe exatamente 2 pedidos, e o `NowPlaying` do estado mantém o id grudado;
    - `the_id_restarts_a_loading_resolution`;
    - `a_not_found_track_retries_with_the_id`;
    - `two_ids_are_two_tracks`.
- [ ] **Step 2:** `cargo test -p linea-core` falha.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test -p linea-core -p linea-sync -p linea-media` passa; o clippy passa.
- [ ] **Step 5:** commit `feat(extensão): o relatório do navegador só enriquece a faixa do sistema, sem trocar de faixa`.

### Task 3: A ponte no app

**Files:**
- **Create:** `src-tauri/src/bridge/{mod.rs,server.rs,security.rs,tests.rs}`.
- **Modify:**
  - `src-tauri/src/{lib.rs,app_state.rs}`: o `EnrichedSystem` no lugar da fonte do sistema no roteador;
  - `crates/linea-core/src/playback/hub.rs` (`AppState.browser`);
  - `src-tauri/src/control/{server.rs,mod.rs}` (rota `extension/report`);
  - `tools/linea-ctl.ts`, `tools/linea-ctl.test.ts`;
  - `.github/workflows/ci.yml` (`release-guard`).

**Interfaces:**
- **Consumes:** Task 2.
- **Produces:**
  - `bridge::security`:
    - `BRIDGE_PORT = 47731`, `MAX_REPORT_BYTES = 16_384`, `EXTENSION_ORIGINS: &[&str]`;
    - `fn check(method: &str, host: Option<&str>, origin: Option<&str>, content_type: Option<&str>, length: usize) -> Result<(), u16>`, pura, na ordem das Global Constraints;
    - `fn extension_id_from_key(key_base64: &str) -> String`: sha256 do DER, os 32 primeiros dígitos hexadecimais trocados de `0-f` para `a-p`. É a regra do Chrome para o id.
  - `bridge::server::start(cell: BrowserCell, reply: Arc<dyn Fn(Option<u32>) -> Reply + Send + Sync>) -> Result<BridgeServer, BridgeError>`:
    - `BridgeError::PortBusy` quando o bind falha;
    - uma thread que atende até o `drop`;
    - `Reply { attached: bool, hide_captions: bool }`, calculado pelo app para a aba que pediu.
  - `AppState.browser: BrowserState { bridge: "on" | "port-busy", tabs: usize, matched_tab: Option<u32>, attached: bool, attach_blocked: Option<String> }`, em camelCase. O `attach_blocked` vem da Task 5 e é um de `"platform" | "fullscreen" | "unfocused" | "hidden" | "small" | "no-lyrics" | "player"`.
  - **Controle:**
    - `POST extension/report <BrowserReport>` chama o mesmo `cell.accept` da ponte e responde o mesmo `Reply`;
    - `linea-ctl extension report FILE|-`;
    - `linea-ctl wait --attached true|false`.

- [ ] **Step 1: Testes que falham** (contra o servidor de verdade num socket local, com um `cell` e um `reply` falsos):
  - `the_bridge_listens_only_on_loopback`;
  - `the_extension_report_is_accepted`: com a origem da lista, `Host` certo e JSON, dá 200 e o `cell` recebe;
  - `a_web_page_origin_is_refused`: `https://evil.example` dá 403, sem `Access-Control-Allow-Origin`;
  - `another_extension_is_refused`: `chrome-extension://` com outro id dá 403;
  - `no_origin_is_refused`;
  - `a_rebinding_host_is_refused`: `Host: evil.example:47731` dá 403;
  - `plain_text_is_refused`: `text/plain` dá 415, o formato que o antigo usava;
  - `the_preflight_only_answers_the_extension`;
  - `a_big_body_is_refused` (16.385 bytes dá 413);
  - `a_bad_report_is_422` (id inválido, campo desconhecido);
  - `the_reply_carries_no_state`: as chaves da resposta são exatamente `ok`, `attached` e `hideCaptions`;
  - `unknown_routes_are_404` (`/video-bounds`, `/media-control`, `/v1/report` por GET);
  - `a_busy_port_leaves_the_app_running`: com a porta ocupada, `BridgeError::PortBusy`, e o `AppState` diz `port-busy`;
  - `the_allowlist_has_the_manifest_key_id`: `extension_id_from_key(<key do manifesto>)` está em `EXTENSION_ORIGINS`. Conferido contra o id que o Chrome mostra na Task 1;
  - `the_control_route_feeds_the_same_cell` (`control/mod.rs`);
  - `linea-ctl.test.ts`: os pedidos dos dois subcomandos novos.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O `release-guard` ganha `extension/report` e `LINEA_YTDLP_SUBS_FILE`.
- [ ] **Step 4:** os testes passam; o clippy passa com e sem `control`; o e2e base continua verde.
- [ ] **Step 5:** commit `feat(extensão): ponte local com origem, host e formato conferidos`.

### Task 4: A extensão

**Files:**
- **Create** (todos JavaScript puro; os transplantados com o cabeçalho `// Origem: lyric-overlay-plus 88cc64d6:browser-extension/<arquivo>`):
  - `extension/manifest.json`: MV3, `name` e `description` de `_locales`, `key` (a chave pública de dev), as permissões das Global Constraints, `minimum_chrome_version` (a versão que a Task 1 mediu);
  - `extension/provider.js`: de `provider.js`, sem `CONTROL_ENDPOINT` nem as constantes de legenda;
  - `extension/video-geometry.js`: de `video-geometry.js`, mais `readGeometry()` com os números crus das Global Constraints e `fullscreen`;
  - `extension/youtube-metadata.js`: de `youtube-metadata.js`, só título, artista, id, a guarda de vídeo velho e a detecção de anúncio (`isYouTubeAdShowing`, `isYouTubeAdMedia`). Sai capa, playlist e prefetch;
  - `extension/page-state.js` (MAIN world): de `page-media-state.js`, só `readVideoDetails`, `readMediaSession` e o `postMessage` do estado, sem `fetch`/XHR observados, sem transcript, sem controle;
  - `extension/report.js`: de `bridge-reporting.js`, `makeReport` (sem DPR, sem legenda, sem URL), `makeScheduler`, `makeGeometryChangeDetector`, `makeGeometryBurstScheduler`, `computeVideoVisibleRatio` e `sendReport` (pelo service worker);
  - `extension/captions-hide.js`: um `<style>` com id fixo que esconde `.ytp-caption-window-container`, ligado e desligado só pela resposta;
  - `extension/lifecycle.js`: de `lifecycle.js`, com a guarda de versão e a limpeza em `pagehide`;
  - `extension/background.js`: de `background.js`:
    - repassa o relatório ao app com `fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body })`, com teto de 1.200 ms (`FETCH_TIMEOUT_MS`);
    - acrescenta `tabId` (de `sender.tab.id`);
    - devolve a resposta ao content script;
    - injeta nas abas abertas ao instalar ou atualizar (`injectContentScript`, sem o `reloadExistingYoutubeTabs`);
  - `extension/options.{html,js}`: a opção das legendas (`chrome.storage.sync`) e o estado da ponte ("Linea conectado" ou "Linea não encontrado: abra o app"), lido da última resposta;
  - `extension/_locales/{pt_BR,en}/messages.json`, `extension/icons/` (os 4 PNGs do antigo);
  - `extension/tests/{content.test.js,background.test.js,manifest.test.js}` e `extension/tests/helpers/bun-timer-compat.mjs` (de `__test-helpers__/bun-timer-compat.mjs`);
  - `scripts/extension/pack.ts`: o zip da extensão, só com os arquivos do manifesto (sem `tests/`), com a versão do `package.json`.
- **Modify:**
  - `bunfig.toml`: `extension/tests` entra no `bun test`;
  - `AGENTS.md` (layout: `extension/`);
  - `THIRD_PARTY.md`, se algum ícone tiver licença própria (conferir no antigo).

**Interfaces:**
- **Consumes:** o formato `BrowserReport` (Task 2) e a resposta da ponte (Task 3).
- **Produces:** a extensão carregável, que as Tasks 7 e 8 usam, e o zip.

- [ ] **Step 1: Testes que falham.** O carregamento é o do antigo (`node:vm`, um `sandbox` por teste).
  - **Portados de `content-script.test.js`, pelo nome:**
    - provider detection (3);
    - os dois de guarda de versão e `tears down every registered listener and interval …`;
    - `detects active YouTube ads so they do not enter lyric sync`, `does not suppress a playing SPA video for a hidden advertisement module`, `retains a visible advertisement when another indicator is hidden`, `detects YouTube ads by duration mismatch with the target player response`, `does not trust a lingering ad-showing class once the real media is back`;
    - `selects the largest visible video rect above the minimum area`;
    - `includes the current video playback clock in reports`, `includes page visibility and window focus …`, `carries YouTube player controls visibility …` (os 3 de controles);
    - `includes YouTube artist metadata …`, `prefers mediaSession artist over videoDetails author …`, os dois `drops a STALE videoDetails …`, `includes the current YouTube video id …`, `reads YouTube artist metadata from the player response`, `normalizes YouTube channel artist suffixes …`, `ignores stale YouTube player responses for a previous SPA video`, `prefers visible YouTube watch metadata after playlist navigation`;
    - `coalesces scheduler bursts into one report`, `detects video geometry changes without waiting for the sync heartbeat`, `uses a short animation-frame burst for geometry changes`;
    - `does not report YouTube home hover previews as active video bounds`;
    - `reports YouTube Music playback even when there is no attachable video rectangle`, `uses YouTube Music page media state when playback keeps the root URL`, `reports YouTube Music playback from a zero-size media element`;
    - `skips reports while a fetch is already in flight`, `clears reporting intervals and listeners on pagehide …`;
    - os 3 de `ytInitialPlayerResponse` × script.

    Onde o nome antigo cita "bounds", o teste novo fala em relatório e geometria crua.
  - **Portados de `background.test.js`:** os de injeção nas abas existentes. Os de controle de mídia não vêm.
  - **Novos:**
    - `every_content_script_loads_and_builds_a_report`: carrega os arquivos na ordem do `manifest.json` e monta um relatório com todos os campos, sem exceção (Review Focus 7);
    - `the_report_has_raw_css_numbers`: nenhum campo multiplicado pelo DPR;
    - `the_report_never_carries_the_url_or_artwork`;
    - `background_posts_json_with_the_tab_id`: `Content-Type: application/json`, corpo com `tabId`, para `http://127.0.0.1:47731/v1/report`;
    - `captions_follow_only_the_reply`: `hideCaptions: true` põe o `<style>`; `false`, erro de rede ou sem resposta o tiram;
    - `no_control_listener_exists`: nenhum `chrome.runtime.onMessage` aceita outro tipo além do relatório;
    - `the_page_world_never_patches_fetch`: depois de carregar `page-state.js`, `window.fetch` e `XMLHttpRequest.prototype.open` são os originais.
  - **`manifest.test.js`:**
    - `permissions_are_exactly_the_allowed_ones`;
    - `hosts_are_only_youtube_and_the_bridge`;
    - `every_script_in_the_manifest_exists_and_has_its_origin_header` (transplantados) ou nenhum (novos);
    - `the_key_gives_the_dev_id` (o mesmo cálculo da Task 3, em JS);
    - `both_locales_have_every_message`.
- [ ] **Step 2:** `bun test extension` falha.
- [ ] **Step 3: Implementar.** Gerar o par de chaves de dev (`openssl genrsa 2048`); só a pública vai para o `key`, e a privada é descartada (o id de dev só depende da pública).
- [ ] **Step 4: Verificar.**
  - `bun test` passa.
  - `bun scripts/extension/pack.ts` gera o zip, e a lista de arquivos dele é exatamente a do manifesto mais `_locales` e `icons`.
  - `wc -l extension/*.js` registrado no commit (a meta é bem abaixo das ~5 mil do antigo).
- [ ] **Step 5:** commit `feat(extensão): extensão MV3 que reporta id, posição e geometria do vídeo à ponte local`.

### Task 5: A faixa colada no vídeo

**Files:**
- **Create:**
  - `src-tauri/src/attached/{mod.rs,geometry.rs,policy.rs,window.rs,tests.rs}`;
  - `src/lib/AttachedStrip.svelte`, de `src/lib/AttachedStrip.svelte` do antigo, sem a capa desenhada (só a amostra de tinta, como lá);
  - `src/lib/attached.ts`, `src/lib/attached.test.ts`.
- **Modify:**
  - `src-tauri/src/{lib.rs,app_state.rs,window.rs}`;
  - `src/App.svelte`, `src/lib/{surface.ts,surface.test.ts,state.ts,state.test.ts,i18n.ts,fixtures.ts}`;
  - `scripts/snapshots.ts`: fixtures `attached-line`, `attached-words`, `attached-loading`, `attached-controls`.

**Interfaces:**
- **Consumes:** `EnrichedSystem::matched` (Task 2), `AppState.browser` (Task 3).
- **Produces:**
  - `attached::geometry`:
    - `fn screen_rect(os: Os, g: &Geometry) -> Option<PhysicalRect>`: a fórmula que a Task 1 aprovou para cada SO. `None` para números fora de `−10_000..20_000` (o `is_valid_video_bounds` antigo);
    - `fn strip_frame(video: PhysicalRect, scale: f64, controls_visible: bool) -> Frame`: o `video_frame` de `shared_attached.rs` transplantado, com `ATTACHED_W`/`ATTACHED_H` de `shell_kind_core.rs`;
    - `fn visible_ratio(g: &Geometry) -> f64`: o `computeVideoVisibleRatio` antigo, agora em Rust.
  - `attached::policy`:
    - `fn attach_supported(os: Os, xdg_session_type: Option<&str>, wayland_display: Option<&str>, display: Option<&str>) -> bool`: o `x11_session_from_env` antigo no Linux; Mac e Windows conforme a Task 1;
    - `fn decide(input: AttachInput, prev: AttachState) -> AttachState`, pura:
      - `AttachInput { report: Option<BrowserReport>, lyrics_found: bool, player_owns_clock: bool, player_shown: bool, window_hidden_by_user: bool, supported: bool, fullscreen_ok: bool }`;
      - `AttachState { attached: bool, blocked: Option<Blocked>, debounce: AttachedExitDebounce }`;
      - as regras de colar das Global Constraints;
      - `Blocked` em kebab-case: `platform | fullscreen | unfocused | hidden | small | no-lyrics | player | window-hidden`;
      - `window_hidden_by_user` é `true` depois do "esconder" da bandeja ou do botão de fechar (`window::hide_on_close`), e volta a `false` quando a pessoa mostra a janela de novo.
  - `attached::window`:
    - `fn reconcile(window: &WebviewWindow, state: &AttachState, frame: Option<Frame>, saved: &mut Option<SavedFrame>)`;
    - ao colar, guarda posição, tamanho e mínimo, tira o mínimo, `set_ignore_cursor_events(true)`, faz a janela não receber foco (o que a Task 1 mediu por SO), põe a moldura sem ativá-la e, no Mac, `set_visible_on_all_workspaces(true)` se a Task 1 aprovou a tela cheia;
    - ao descolar, desfaz tudo na ordem inversa.
  - **Quem chama:** o `reconcile` roda a cada relatório aceito pela ponte (a faixa segue a janela do navegador sem esperar o ticker) e no ticker de 250 ms (o relatório que envelheceu descola).
  - **Saída:** `AppState.browser.attached` e `attach_blocked`, e a resposta da ponte (`attached`, `hide_captions`) sai do mesmo `AttachState`.
  - **UI:**
    - `surfaceFor` ganha `attached: boolean`: `youtube` (plano 5) vem primeiro, depois `attached`, depois as regras de hoje;
    - na superfície `attached`, o `App.svelte` não roda o efeito do `wantsCompact`, não grava configurações no `onResize` e não monta o `WindowControls` (a faixa não recebe clique).
    - `Surface` ganha `"attached"`.

- [ ] **Step 1: Testes que falham:**
  - **Rust:**
    - `strip_sits_above_the_controls`: vídeo de 1280 × 720 com controles visíveis põe a faixa 80 px acima da base; sem controles, na base;
    - `strip_never_wider_than_the_video` (vídeo de 300 de largura);
    - `screen_rect_matches_the_gate`: os casos medidos na Task 1, por SO, dentro de 8 px;
    - `wild_numbers_give_no_rect`;
    - `wayland_never_attaches` (da tabela de `attached_strip.rs`: `x11`, `wayland`, só `DISPLAY`, `WAYLAND_DISPLAY` + `DISPLAY`);
    - `unfocused_browser_detaches` (Review Focus 5);
    - `a_hidden_tab_detaches`;
    - `small_video_never_attaches` (479 × 270);
    - `enter_and_exit_ratios_have_hysteresis` (0,45 não cola de fora, mas mantém colada);
    - `one_stale_reading_does_not_detach` (debounce de 2);
    - `no_lyrics_no_strip`;
    - `the_player_owns_the_clock_no_strip`;
    - `the_youtube_surface_blocks_the_strip`: `player_shown` com o player pausado dá `blocked: player`;
    - `a_hidden_window_never_attaches`: `window_hidden_by_user` dá `blocked: window-hidden`, e o `reconcile` não chama `show`;
    - `fullscreen_follows_the_gate`;
    - `detaching_restores_the_frame_and_minimum` (com uma `Surface` falsa que grava as chamadas, no molde do `Morph` antigo);
    - `attaching_never_writes_settings`: o arquivo de configurações não muda;
    - `the_reply_says_hide_captions_only_when_attached_synced_and_wanted`.
  - **UI:**
    - `the_attached_surface_comes_after_youtube_and_before_the_rest`;
    - `attached_skips_the_compact_and_resize_effects`;
    - `state_maps_the_browser_block`;
    - os testes do `AttachedStrip` (transplantados, se existirem no antigo para `dockLineFitScale` e `wordPieces`; senão os de hoje cobrem).
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4: Verificar.**
  - Os testes passam; o clippy passa; `bun run typecheck` limpo.
  - `scripts/snapshots.ts` gera as 4 capturas da faixa, lidas e medidas por mim: a linha cabe sem corte de glifo, o contraste é ≥ 4,5:1 sobre capa clara e escura e a altura é 72.
- [ ] **Step 5:** commit `feat(extensão): a janela vira a faixa de letra colada na base do vídeo`.

### Task 6: Letra pelo id do vídeo: legenda curada e letra do YTM

**Files:**
- **Create:**
  - `crates/linea-core/src/lyrics/{captions.rs,ytm.rs}` e os fixtures `crates/linea-core/src/lyrics/fixtures/{subs-curated.json3,subs-merged.json3,ytm-next.json,ytm-browse.json,ytm-no-lyrics.json}`;
  - `crates/linea-sync/src/fetch/subs.rs`;
  - `src-tauri/src/captions.rs`: o `CaptionUpgrade` do app, que junta a língua (`linea_sync::session::language_of`), o yt-dlp e o parser;
  - `scripts/fixtures/capture-ytm-lyrics.sh` e `scripts/fixtures/capture-subs.sh`: gravam e aparam uma resposta real. São metadados e a letra de um clipe com licença livre, a mesma regra de `capture-innertube.sh`.
- **Modify:**
  - `crates/linea-core/src/lyrics/{mod.rs,resolve.rs,provider.rs}`;
  - `crates/linea-core/src/playback/{hub.rs,sync.rs}`: o upgrade pela legenda e a regra do `corrected`;
  - `src-tauri/src/app_state.rs`.

**Interfaces:**
- **Produces:**
  - `linea_core::lyrics::captions`:
    - `fn parse_json3(body: &str) -> Result<Vec<CaptionCue>, CaptionError>`, com `CaptionCue { start_ms, text }`; junta os `segs`, descarta os eventos vazios e as quebras soltas;
    - `fn captions_look_merged(doc: &LyricDocument) -> bool`, transplantado de `captions.rs` com os testes dele;
    - `fn document_from_cues(cues: &[CaptionCue], track: &LyricsTrackRequest) -> LyricDocument`: `source = "youtube-captions"`, `synced = true`, tempo de qualidade exata.
  - `linea_sync::fetch::subs`:
    - `fn subs_args(video_id: &str, lang: &str, dir: &Path) -> Vec<String>`: `--skip-download --write-subs --no-write-auto-subs --sub-format json3 --sub-langs <lang>,<lang>-.*`, `-o <dir>/<id>`. A língua é obrigatória: sem ela não se pede legenda;
    - `YtDlp::subtitles(&self, video_id: &str, lang: &str) -> Result<Option<String>, FetchError>`: o corpo json3, ou `None` sem legenda curada naquela língua;
    - o teto é o `CAPTION_BUDGET` (15 s), e a chamada é morta no `drop`, como o download de hoje (`kill_on_drop`).
  - `linea_core::lyrics::ytm`:
    - `YtmLyrics::new(base_url: String)`, com `YTM_BASE_URL = "https://music.youtube.com"` e `YTM_CLIENT_VERSION` fixada;
    - `fetch(&self, video_id: &str) -> Result<Option<LyricDocument>, ProviderError>`. Faz duas chamadas: `POST {base}/youtubei/v1/next` (cliente `WEB_REMIX`) acha o `browseId` da aba de letra, e `POST {base}/youtubei/v1/browse` lê o texto (formato não verificado aqui; os fixtures da captura o fixam). O resultado tem `source = "ytm"`, `synced = false`, linhas sem tempo;
    - sem aba de letra: `Ok(None)`;
    - formato desconhecido: `Err(Changed)`.
  - **Resolver:**
    - `Resolver::with_ytm(lrclib, netease, cache, ytm: Option<Arc<dyn LyricsProvider>>)`;
    - `ResolutionOrigin` ganha `Ytm`;
    - com `video_id`, o YTM roda em paralelo com os outros, sob o mesmo `PROVIDER_BUDGET`, e só vale quando o LRCLIB e o NetEase dão nada;
    - sem `video_id`, o YTM não roda;
    - só o LRCLIB continua indo para o cache, como hoje.
  - **Upgrade pela legenda** (hub):
    - `#[async_trait] trait CaptionUpgrade: Send + Sync { async fn fetch(&self, video_id: &str, found: &LyricDocument) -> Option<LyricDocument>; }`. A implementação do app tira a língua de `found` e chama o yt-dlp só nela; a língua desconhecida dá `None`;
    - `HubOptions` ganha `captions: Option<Arc<dyn CaptionUpgrade>>`;
    - o hub chama `fetch` uma vez por `epoch`, depois do `found` e com `video_id`, sob `CAPTION_BUDGET`;
    - a resposta aplica a regra das Global Constraints: antes do `corrected`, troca o documento (`origin: "youtube-captions"`) e para a sessão; depois, é descartada;
    - `LyricsState` mostra `origin` e não ganha outro campo.

- [ ] **Step 1: Testes que falham:**
  - `json3_cues_become_synced_lines`;
  - `merged_captions_are_not_used` (os 4 testes de `captions.rs` transplantados, mais o caso do hub);
  - `lrclib_shows_first_and_the_caption_upgrades_it`: o LRCLIB falso responde em 300 ms e a legenda em 2 s; o estado mostra o LRCLIB antes de 1 s e a legenda depois, no mesmo `epoch`, sem passar por `loading`;
  - `a_caption_before_corrected_replaces_and_stops_the_sync`;
  - `a_caption_after_corrected_is_dropped`;
  - `a_translated_subtitle_never_becomes_the_lyrics`: letra do LRCLIB em coreano e a única legenda curada em inglês; o yt-dlp falso é chamado só com `ko` e a letra fica a do LRCLIB;
  - `no_found_lyrics_no_caption_request`: com `not-found`, o `CaptionUpgrade` nunca é chamado;
  - `without_a_video_id_nothing_new_runs`: nem o YTM nem a legenda são chamados;
  - `ytm_runs_in_parallel_and_only_wins_alone`: o YTM é chamado junto com os outros, e o documento dele só vale quando o LRCLIB e o NetEase dão nada; o tempo total fica dentro dos 2,8 s;
  - `ytm_lyrics_are_unsynced_lines`;
  - `ytm_unknown_shape_is_changed`;
  - `subs_args_never_ask_for_auto_captions`: os argumentos têm `--no-write-auto-subs` e não têm `--write-auto-subs`;
  - `a_video_without_curated_subs_is_none` (yt-dlp falso);
  - `#[ignore] ytm_live_lyrics_for_a_known_video` e `#[ignore] curated_subs_live_for_a_known_video`: um id real com legenda curada e letra no YTM, escolhido na Task 1.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** Os fixtures vêm dos scripts de captura.
- [ ] **Step 4: Verificar.**
  - Os testes passam.
  - No PC Linux de testes: os dois `--ignored` passam, e o tempo de cada camada real vai para a mensagem do commit.
- [ ] **Step 5:** commit `feat(letra): legenda curada do próprio vídeo e letra do YTM quando o id do vídeo é conhecido`.

### Task 7: Prova em background nos três sistemas, com o YouTube falso

**Files:**
- **Create:**
  - `tests/e2e/extension.e2e.test.ts` (`LINEA_E2E_EXTENSION=1`);
  - `.github/workflows/extension.yml`: `extension-linux` (`run-linux.sh`), `extension-macos` (`macos-15`) e `extension-windows` (`windows-2025`), com o Chrome for Testing do cache e a extensão de `extension/`.
- **Modify:**
  - `scripts/headless/run-linux.sh`: o Chrome do teste roda no mesmo `dbus-run-session` do app (o MPRIS do Chrome precisa estar no barramento que o app lê) e com a sessão X11 do Xvfb;
  - `scripts/run-app.ts` (do plano 5): também sobe o Chrome for Testing com a extensão, quando o teste pede;
  - `tests/extension/youtube-fake.ts`: o modo anúncio com o comportamento que a Task 1 mediu;
  - `tests/media/lrclib-fake.ts`: a letra de "Linea extension one".
  - `scripts/macos/capture-modes.sh`: a captura da faixa colada no Mac do CI.

**Interfaces:**
- **Consumes:** tudo das Tasks 2–6; `player/audio` (plano 5) para o áudio local do vídeo; `LINEA_YTDLP_SUBS_FILE` para a legenda.
- **Catálogo do falso:**
  - `lineaext001`: "Linea extension one", "Linea E2E", 40 s;
  - `lineaext002`: "Linea extension two", 40 s;
  - `lineaextad1`: 5 s de anúncio e depois 30 s;
  - `lineaextcc1`: com legenda curada no arquivo de `LINEA_YTDLP_SUBS_FILE`.

- [ ] **Step 1: Testes que falham.** Instância própria, com o LRCLIB e o NetEase falsos.
  - `the_extension_enriches_the_browser_track`:
    - `nowPlaying.source` é a fonte do sistema (`mpris:`, `gsmtc:` ou `mediaremote:`) e `videoId == "lineaext001"`;
    - a posição fica a ≤ 150 ms do `currentTime` do Chrome, lido por CDP;
    - o `epoch` da letra não muda quando o id chega.
  - `the_sync_uses_the_video_without_searching`: com `player audio lineaext001 <fixture>`, a sincronia chega a `corrected` sem nenhuma busca de faixa equivalente.
  - `the_strip_attaches_to_the_video`:
    - **Linux (X11 do Xvfb) e Windows:** `data-surface="attached"`, `state.browser.attached == true` e a `outer_position` da janela a ≤ 8 px da base do vídeo calculada pela captura;
    - **Mac:** a mesma conferência, se a Task 1 aprovou.
  - `the_strip_leaves_when_the_browser_loses_focus`: o CDP abre e ativa outra janela do Chrome. A faixa descola em ≤ 1 s e a janela volta à posição e ao tamanho de antes.
  - `attaching_keeps_the_browser_focused`: depois de colar, `document.hasFocus()` da aba continua verdadeiro e `state.browser.attached` não muda, amostrados a cada 100 ms por 3 s.
  - `the_strip_leaves_when_the_tab_hides`: outra aba ativada pelo CDP.
  - `two_tabs_only_the_matching_one_enriches`: `lineaext002` tocando mudo numa 2ª aba, sem ser a faixa do sistema, nunca dá o id dele.
  - `spa_navigation_never_mixes_videos`: depois de `pushState` para `lineaext002`, nenhum estado traz o título de um com o id do outro, amostrado a cada 100 ms por 3 s.
  - `an_ad_freezes_the_lyrics`: durante os 5 s de `lineaextad1`, a linha ativa é nula e a posição não anda.
  - `curated_captions_upgrade_the_lyrics_and_stop_the_sync`: em `lineaextcc1`, a letra do LRCLIB falso aparece primeiro e depois vira `lyrics.origin == "youtube-captions"`, e a sessão de sincronia para.
  - `captions_are_hidden_only_while_attached`: o `<style>` de esconder existe na página só com `state.browser.attached`.
  - `the_player_owns_the_clock_and_the_extension_is_ignored`: com o player do plano 5 tocando (YT falso), o relatório do navegador não muda o `nowPlaying` e nada cola.
  - `without_the_app_the_extension_stays_quiet`: com o app fechado, a página não tem erro no console além do `fetch` recusado, e as legendas não são escondidas.
  - `a_page_cannot_reach_the_bridge`: um `fetch` com JSON feito pela página falsa dá erro de CORS, e o `cell` não muda.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar** o que faltar no arnês.
- [ ] **Step 4: Verificar.**
  - Na máquina Linux de testes: `extension.e2e.test.ts` passa 14/14, e os e2e de hoje continuam verdes.
  - No CI: `extension-linux`, `extension-macos` e `extension-windows` verdes, com os testes de faixa colada pulados onde a Task 1 reprovou, cada um com o motivo impresso.
  - O `release-guard` está verde.
  - As capturas da faixa colada no Linux e no Mac do CI são lidas e medidas por mim.
- [ ] **Step 5:** commit `test(extensão): id, posição, faixa colada, anúncio, abas e legenda em background nos três sistemas`.

### Task 8: YouTube real, pacote para as lojas, documentação e entrega ao dono

**Files:**
- **Create:**
  - `tests/e2e/extension-youtube.e2e.test.ts` (`LINEA_E2E_YOUTUBE=1`);
  - `extension/PRIVACY.md` (pt-BR e inglês): o que a extensão lê, o que manda, para onde (só `127.0.0.1`) e o que nunca faz;
  - `extension/store/{listing.pt-BR.md,listing.en.md}`: textos da loja e a justificativa de cada permissão.
- **Modify:**
  - `.github/workflows/extension.yml`: um job que gera o zip (`pack.ts`) e o publica como artefato a cada push na `main`, mais o job manual do teste real;
  - `src-tauri/src/bridge/security.rs` (`EXTENSION_ORIGINS` com os ids das lojas, depois da publicação do dono);
  - `src/lib/i18n.ts` e o estado `idle` do `App.svelte`: "Letra no vídeo do YouTube: instale a extensão", que abre a página da loja pelo `tauri-plugin-opener` (`data-action="openExtensionPage"`);
  - `AGENTS.md`: a seção da extensão (o que ela faz e não faz, a ponte e o modelo de ameaça, como rodar cada e2e);
  - `docs/heranca.md`: as linhas da extensão, da ponte e da faixa, com os testes que vieram, e os números da Task 1 e deste passo.

- [ ] **Step 1: Teste que falha.** `real_youtube_is_enriched_attached_and_synced`, com um clipe dos 32:
  - a faixa do sistema ganha o id certo;
  - a posição fica a ≤ 150 ms do `<video>`;
  - a faixa cola (onde a Task 1 aprovou);
  - a letra fica `found`;
  - com `LINEA_SYNC_OFFLINE=0`, `lyrics.sync.status` chega a `corrected`, ou a origem é `youtube-captions`. O tempo desde `found` é impresso.
- [ ] **Step 2: Rodar** no PC Linux de testes (Xvfb, sem som) e, pelo `scripts/run-app.ts`, no Mac do dono e na VM Windows. Registrar, por SO:
  - o tempo do id e da faixa colada;
  - o erro da posição;
  - a camada de letra.
- [ ] **Step 3: Pacote.**
  - O zip do CI é carregado sem aviso no Chrome for Testing e no Edge (VM Windows), com o mesmo id de dev.
  - Os textos da loja e o `PRIVACY.md` ficam prontos para o dono enviar.
- [ ] **Step 4: Mandar ao dono:**
  - as capturas e um vídeo da faixa colada gravados na tela virtual (Linux) e no Mac do CI, já lidos e medidos por mim;
  - o zip;
  - os textos da loja.

  Ele julga a beleza e publica nas lojas com a conta dele (Decisão 3). O merge espera o OK dele (spec 7.4).
- [ ] **Step 5: Depois da publicação:** os ids das lojas entram em `EXTENSION_ORIGINS`, o link da loja entra no estado `idle`, e o teste `the_allowlist_has_the_store_ids` passa.
- [ ] **Step 6:** commit `docs(extensão): YouTube real nos três sistemas, pacote e textos da loja`.

---

## Decisões para o dono

1. **Como a letra vai para o vídeo**, com as duas regras que vêm junto.
   - **Recomendado:** a janela do Linea vira a faixa por cima do vídeo (spec 4.2 e 7.2: "geometria do vídeo" e `overlay/`).
     - Reusa a UI Svelte, a sincronia e, depois, a tradução, sem duplicar nada.
     - **A faixa só com o navegador em foco** (`pageVisible` e `windowFocused`). Quem assiste num segundo monitor enquanto digita em outro app vê a letra na janela flutuante, não no vídeo. Colar sem foco faria a faixa, que fica sempre por cima, boiar sobre o app da pessoa quando ele cobre o navegador, e a extensão não tem como saber disso.
     - **No Wayland não há faixa** (o compositor não deixa posicionar janela). A janela flutuante segue normal, com `attach_blocked: "platform"` e uma linha no README. Desenhar na página só no Wayland seria um segundo caminho para a mesma coisa (regra 1).
     - Na tela cheia do Mac, depende do portão.
   - **Alternativa:** a extensão desenha a letra dentro da página, sobre o vídeo, em todo lugar.
     - Funciona no Wayland, na tela cheia, com qualquer escala e com o navegador sem foco, e segue a rolagem sem atraso.
     - Contra: um segundo desenhista de letra dentro da extensão; o app teria de mandar a letra e a linha ativa à página; foge da spec.
   - O portão (Task 1, Steps 3 e 4) decide se a recomendada aguenta. Se não aguentar, a pergunta volta com os números.
2. **Navegadores no beta.**
   - **Recomendado:** Chrome e Edge. É o mesmo pacote MV3; só o id da loja do Edge entra na lista.
   - **Firefox:** o `moz-extension://` tem um UUID por instalação (não verificado aqui), então a origem exata não serve. Precisaria de pareamento por token, que é outra tela e outro segredo.
   - **Safari:** exige um app em Xcode e a conta Apple. O MediaRemote já lê o Safari; só falta o id e a geometria lá.
   - Brave, Vivaldi e Opera instalam da Chrome Web Store, com o mesmo id (não verificado), e funcionam se publicarem a mídia no sistema (não medido).
3. **Publicação.**
   - **Recomendado:** Chrome Web Store (conta de US$ 5, spec 8, item 8) e Edge Add-ons (grátis), publicadas pelo dono com o zip e os textos da Task 8.
   - **Contra:**
     - revisão de dias;
     - a loja exige a política de privacidade (`PRIVACY.md`) e a justificativa de cada permissão;
     - o id da loja pode diferir do de dev. A Task 1, Step 6b, confere se a chave pública do painel da loja pode ir no `key` de dev, para ser um id só.
   - **Alternativa:** só "carregar sem compactação", pelo README. Sem custo e sem revisão, mas pede o modo de desenvolvedor, e o Chrome avisa a cada partida: atrito na instalação, contra o objetivo 5 da spec.
4. **Canal extensão ↔ app, porta e id.**
   - **Recomendado:** HTTP local em `127.0.0.1:47731` fixa, como o antigo, mas com origem exata, `Host`, só JSON, corpo limitado e resposta sem estado. O id de dev é fixo pela chave pública no `key` do manifesto (a regra do id a partir da chave, não verificada aqui, é conferida na Task 3 contra o que o Chrome mostra).
     - Zero instalação além da extensão.
     - Contra:
       - um processo local do mesmo usuário consegue fingir ser a extensão (fora do modelo de ameaça, documentado);
       - dois apps de dev na mesma máquina não têm extensão os dois (o segundo diz `port-busy`).
   - **Alternativa:** native messaging.
     - O navegador garante o id da extensão.
     - Contra:
       - manifesto do host por navegador e por SO (no Windows, no registro);
       - um executável de host que fala com o app por outro canal local;
       - o AppImage muda de caminho;
       - os navegadores em Flatpak/Snap não chamam hosts de fora;
       - tudo isso cai no plano 8.
   - Procurar o app numa faixa de portas não é alternativa: é tentativa e erro (regra 1) e abre mais portas para varrer.
5. **Permissões.**
   - **Recomendado:** `storage` e `scripting`, mais os hosts `www.youtube.com`, `music.youtube.com` e `127.0.0.1:47731`.
     - O `scripting` só injeta nas abas já abertas ao instalar.
     - Contra: mais uma permissão para justificar na loja.
   - **Alternativa:** sem `scripting`, e a pessoa recarrega a aba depois de instalar.
6. **Legendas.**
   - **Recomendado:**
     - a legenda curada vem do yt-dlp no app, pelo id do vídeo (o mesmo yt-dlp fixado da sincronia);
     - ela entra como upgrade depois do LRCLIB e só na língua da letra encontrada;
     - a legenda automática não entra.
     - Contra: desvia da spec 4.4, item 2 ("a legenda automática calibra primeiro, sem baixar nada"). Numa máquina só com CPU, a 1ª correção pela automática viria antes da do ASR (que, com o id, levou 3,8–4,8 s no Vulkan, `docs/heranca.md`).
     - A favor:
       - uma fonte só de calibração (o ASR), sem corrida entre duas;
       - nada de capturar o PO token da pessoa trocando o `fetch` da página;
       - nada de clicar no CC sozinho, como o antigo fazia (`page-media-state.js` e `youtube-captions.js`), o que é frágil e arrisca a revisão da loja;
       - vale também para o player do plano 5.
   - **Alternativa:** transplantar a captura do antigo para a extensão.
   - O portão (Task 1, Step 6) mede se o yt-dlp consegue as curadas a tempo.
7. **Esconder as legendas do YouTube enquanto a letra está no vídeo.**
   - Recomendado: ligado por padrão, com a opção na página da extensão (como o antigo, e só com a faixa colada).
   - Contra: quem usa legenda para entender o clipe pode estranhar; a opção resolve.
8. **Letra do YouTube Music pela InnerTube**, a última camada (spec 4.3).
   - Recomendado: entra. É a mesma classe de risco da busca do plano 5 (decisão 6 de lá).
   - Contra: é letra licenciada pelo YouTube a terceiros, um risco jurídico novo. A spec 3 só aceitou o LRCLIB e o NetEase. Se o dono não aceitar, a Task 6 perde a metade do YTM e nada mais muda.

O YouTube real roda onde o plano 5 decidiu (decisão 8 de lá): o PC Linux de testes, o Mac do dono uma vez por medição e a VM Windows.
