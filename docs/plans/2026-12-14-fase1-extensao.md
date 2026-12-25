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
  - O `EnrichedSource` embrulha a **saída** do `SourceRouter` do plano 5, que não muda nem de ordem (fake > player tocando > sistema tocando > player pausado > sistema). O `enrich` deixa passar intacta a faixa do player (`source` começando por `linea:`) e enriquece qualquer outra: a do sistema e, só no build `control`, a do `fake`. Assim o `capture-modes.sh` e os testes sem navegador montam a faixa colada com `fake` + `extension/report` (`router.rs`: o fake ganha quando tem faixa).
- **Caminho dos dados:**
  - **Página → app:** o content script manda um relatório ao service worker da extensão (`chrome.runtime.sendMessage`). O service worker faz `fetch` em `http://127.0.0.1:17931/v1/report`. É o mesmo caminho do repo antigo (`bridge-reporting.js` → `background.js`), só que com JSON e uma rota só.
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
- **Depende do plano 5** (`docs/plans/2026-12-08-fase1-player-youtube.md`), que está em `feat/youtube-music`:
  - `SourceRouter::new(fake, player, system)`;
  - `PlaybackHub::with_options`;
  - `linea_media::own`;
  - `tauri-plugin-opener`;
  - `scripts/run-app.ts`;
  - a rota de controle `player/audio`.

  O id do vídeo no `NowPlaying` e na sincronia já existe (plano 5, Task 2, commits `9377f4c` e `40e4348`).

**Referências** (`OLD` = repo arquivado `lyric-overlay-plus`, commit `88cc64d6`, o `// Origem:` dos arquivos transplantados):
- **Extensão:** `browser-extension/` (manifesto MV3, 7 content scripts, `background.js`, `page-media-state.js`, `options.*` e os testes `content-script.test.js`, 153 casos, `background.test.js`, 16, e `video-bounds-payload.test.js`, 4).
- **Ponte:** `src-tauri/src/video_bounds/` (servidor HTTP na porta fixa 47731, `http_server/port.rs`; validação, `validation.rs`).
- **Letra no vídeo:**
  - `src-tauri/src/overlay/shared_attached.rs` (`video_frame`), `overlay/shell_kind_core.rs` (limiares e tamanho da faixa), `overlay/card_frame.rs` (`AttachedExitDebounce`);
  - `src-tauri/src/linux_host/attached_strip.rs` (o morph no Linux, só em X11);
  - `src/lib/AttachedStrip.svelte`.
- **Legendas:** `src-tauri/src/lyrics/captions.rs` (curada é texto e automática é só tempo; `captions_look_merged`).
- **Duas lições de bugs do antigo**, ambas corrigidas no código de `88cc64d6`:
  - **metadado velho na navegação SPA:** depois de trocar de vídeo, o `videoDetails` da página ainda trazia o autor do vídeo anterior, e o artista ficava uma faixa atrasado. A correção é o `freshVideoDetails` de `bridge-reporting.js:643-648`, que só usa o `videoDetails` cujo `videoId` é o do vídeo atual;
  - **erro escondido no construtor do relatório:** um `ReferenceError` (`metadata` sem definição) passou porque a suíte não carregava o arquivo inteiro. Hoje `bridge-reporting.js:127` tem `audioUrl: null`.
  - Os commits que as corrigiram (`dbe34a94`, `23005e1f`) não são ancestrais de `88cc64d6` (`git merge-base --is-ancestor` dá 1), mas o conteúdo está lá.

**O que o código antigo ensina e este plano muda** (lido nos arquivos acima):
- **A ponte aceitava qualquer origem.**
  - `cors.rs` libera qualquer `chrome-extension://…`, não o id da extensão.
  - `http_server/mod.rs` atende o `POST /video-bounds` sem olhar a origem; só a resposta ganha cabeçalhos de CORS.
  - O `background.js:483-487` já mandava `application/json` (o `makeFetchOptions` de `bridge-reporting.js:372`, com `no-cors` e `text/plain`, é código morto). Mas o servidor aceitava qualquer formato de qualquer origem, então uma página podia mandar um pedido "simples" (`text/plain`, sem preflight) e ser atendida.
  - Aqui: origem exata, `Host` conferido, só `application/json` (força o preflight) e corpo limitado (Global Constraints).
- **Legendas por truques na página.**
  - `page-media-state.js` (linhas 339–403) troca o `fetch` e o `XMLHttpRequest` da página para capturar as URLs de legenda com o PO token do usuário.
  - `youtube-captions.js` clica sozinho no botão CC do YouTube (`ensureYouTubeCaptionsEnabled`, `promptYouTubeCaptionToken`).
  - Aqui a legenda curada vem do yt-dlp no app (Decisão 6), e a extensão não toca em rede nem em botão.
- **Três caminhos para o mesmo controle.** `media-control.js`, a fila `/media-control` e o `applyMediaControlInMainWorld` do `background.js` controlavam o player pela extensão, ao lado da fonte do sistema. Aqui o controle tem um dono só: a fonte do sistema.
- **Coordenadas em dois lugares.** O JS multiplicava pelo DPR (`makeVideoBoundsPayload`) e o Rust dividia (`video_frame`). Aqui a conta fica só no Rust, e a extensão manda os números crus.

## Emenda de 2026-12-24: o plano contra o código de hoje

Conferido contra `feat/youtube-music` (`4e61ddd`), de onde sai a branch `feat/extensao`. O player em quadro saiu (`daad2ca`), quem toca no Linea é a página do YouTube Music (`src-tauri/src/ytmusic/`), e a janela tem três formas (`docs/plans/2026-12-24-modos-da-janela.md`). **Onde esta seção e o resto do plano discordam, vale esta seção.** As Tasks 1 a 4 e 6 já estão corrigidas no texto; a Task 5 fica como estava, com a lista do que nela não vale mais.

### Três pontos em que uma decisão do dono batia com outra (resolvidos)

1. **A porta (Decisão 4): resolvido em 2026-12-24, é 17931.** A 47731 está na faixa que o Linux dá às conexões de saída (32768 a 60999): qualquer conexão da máquina pode estar com ela quando o Linea abre, e a extensão ficaria muda até o app reabrir. Foi o que derrubou o CI em 47900, e por isso as portas passaram a 179xx (`168b342`); o `scripts/ports.test.ts` reprova qualquer porta fixa de 32768 para cima. O app e a extensão antigos usam a mesma 47731. Nada foi publicado, então a troca não custa nada.
2. **A letra do YouTube Music (Decisão 8): resolvido em 2026-12-24, vale a Decisão 8.** O "Fora" do design de 23/12 (`docs/specs/2026-12-23-youtube-music-design.md`, seção 7) era o escopo daquele plano. A Task 6 fica inteira.
3. **A janela virar a faixa sozinha (Decisão 1): decidido pelo dono em 2026-12-24.** Automática: com o vídeo do YouTube no navegador em foco, ela entra sozinha, sem botão na janela. Quem não quer desliga na **bandeja** ou na **página da extensão**. É a única exceção à regra de 24/12 de que tocar não muda a forma.
   - **Um dono da preferência: o app.** `attachToVideo` (ligada de início) é do app, lembrada em `extension.json`, na pasta de configuração (arquivo próprio: a página da janela regrava o `settings.json` inteiro, e apagaria o que a ponte mudou). A página da extensão não guarda cópia: lê e muda pela ponte, em `POST /v1/preferences` (`{}` só pergunta, `{ "attachToVideo": bool }` muda, e as duas respondem o que vale), com as mesmas regras de origem, `Host`, JSON e tamanho do relatório. Com o Linea fechado, a página diz que ele está fechado e o interruptor fica desabilitado.
   - Desligada, a faixa não entra e `attach_blocked` é `off` (`AttachBlocked::Off`). Desligar com a faixa no vídeo descola na hora.
   - **Onde entra:** a preferência e a rota na Task 3, a página na Task 4, a bandeja e o efeito na Task 5. A Task 5 espera só o aviso sobre os arquivos da janela.

### O que mudou, por tema

| O plano dizia | Vale agora |
| --- | --- |
| Depende do plano 5 mergeado | Depende de `feat/youtube-music`, que traz o plano 5. O PR tem base nela, não na `main` |
| O player do plano 5 é o quadro do YouTube | É a página do YouTube Music, com o mesmo `source` (`linea:youtube`); a ordem do `SourceRouter` não mudou |
| `LINEA_YT_FAKE`, `yt-frame`, `embed_gate`, `embed-gate.yml` | Saíram. O player falso é `LINEA_YTMUSIC_URL` (`tests/media/ytmusic-fake.ts`). A lista dos 32 clipes volta de `daad2ca^` para `scripts/fixtures/`, só ela |
| Um YouTube falso em `tests/extension/youtube-fake.ts` | `tests/media/youtube-fake.ts` já é a busca falsa: o da extensão chama-se `watch-fake.ts` |
| Portas 479xx | 179xx; toda porta fixa fica abaixo de 32768 |
| `LINEA_YTM_URL` | Não nasce: a letra usa o cliente `WEB_REMIX` que já existe (`youtube::YouTubeMusic`, com a versão dele) e a base `LINEA_INNERTUBE_URL`. As rotas falsas entram em `tests/media/youtube-fake.ts` |
| O `linea-sync` não depende do `linea-core`, e a regra do id fica nos dois | Depende: a regra é uma só, `linea_core::youtube::is_video_id`, e a do `linea-sync` sai |
| `linea_core::lang` (plano 6) | O plano 6 não foi feito: a língua é a de `linea_sync::session::language_of` |
| `tiny_http` | É opcional, da feature `control`. A ponte vai no release, então passa a dependência normal |
| `HubOptions { artwork, sync, player }` | Igual; ganha `browser` e, na Task 6, `captions` |

### Hub: a regra contra o `Current` de hoje

O `Current` hoje segue também as duas gravações da mesma música (`video_id`, `pair`, `heard`, `done`, `recording`, `turn()`), só para o player do Linea.

- **Enriquecer exige a mesma fonte.** `is_enrichment` pede o mesmo `source`, que não seja `linea:`, a mesma identidade e um dos dois sem id. Só pela identidade, ir do player do Linea pausado (com id) para o Spotify na mesma música contaria como enriquecimento, e o id errado grudaria. O `Current` passa a guardar o `source`.
- **O id que chega** atualiza `key` e `video_id` no lugar, sem mudar o `epoch`. O que já foi mostrado fica.
- **Recomeçar a sincronia com o id sobe o `recording`**, não o `epoch`: é por ele que uma atualização velha é descartada (`land_sync`).
- `heard` e `done` são por id de vídeo. Os tempos ouvidos sem id não têm onde ficar e continuam só no documento mostrado, então depois de `corrected` o id não recomeça nada.
- `request` ganha o id quando a letra ainda está `loading`, `not-found` ou `retrying`: a chave do cache muda com ele (`cache_key_for_track`).
- `EnrichedSource` repassa `answered()`: o padrão do trait é `true`, e o Linea abriria no Início antes de o sistema responder. O `AppContext` guarda o `SourceRouter` concreto, para `act` e `pause_system`.
- **A velocidade.** O `NowPlaying` tem `rate_permille`, e o relatório ganha `ratePermille` (o `playbackRate` do `<video>`). Sem ele, um vídeo em 1,5× erraria até 250 ms entre dois relatórios.

### UI: o id não diz mais que a música é do Linea

A tela lê `view.videoId !== null` como "é o player do Linea" (`App.svelte` em `playerItem` e `goesOn`, `transportPlaying`, `begins`), e o `trackKey` leva o id. Com o id da extensão, uma aba mostraria a capa da fila do Linea, o play mandaria no player errado, um vídeo pausado ao abrir contaria como tocando e o id que chega pareceria outra faixa. **Conserto num lugar só, na Task 3:** `applyState` (`src/lib/state.ts`) só leva o `videoId` quando `nowPlaying.source` começa por `linea:`. O `App.svelte` não muda. Teste: `a_browser_video_id_is_not_the_players`.

### Task 6: de quem é a legenda

- **YTM feito em 2026-12-25. A legenda curada espera uma decisão:** as 18 reais têm `♪`, sons entre colchetes e duas linhas por fala, e como relógio da letra já achada servem todas (`docs/spikes/extension-gate.md`, Passo 6). As opções foram ao coordenador.
- A legenda curada é da **gravação** que toca, não da faixa: o clipe e a música do mesmo item têm tempos diferentes. Ela é guardada pelo id do vídeo, como `heard`, e o `turn()` não leva os tempos dela para a outra gravação sem passar pelo mapa.
- O `subtitles` passa pelo mesmo caminho do download (`YtDlp::run`, a trava do binário, a pausa do robô). Com os downloads pausados, não pergunta nada. Uma resposta de robô marca a mesma pausa de 30 minutos, porque a rede é a mesma. Erro de legenda nunca vira estado na tela.

### Task 5: o que nela não vale mais (reescrever quando for liberada)

- `PlayerState.shown` hoje é "o player do Linea está no comando", e continua verdadeiro com ele pausado. Como bloqueio, seguraria a faixa muito depois de a pessoa ir para o navegador. Quem decide é o dono do relógio (`source`).
- Falta um bloqueio: no **Início**, quem chegou pela casinha fica até escolher (dono, 23/12). `AttachBlocked` ganha `Home`, e a tela diz ao Rust que está nele.
- `lastTallSize`, `sizeBeforeCompact` e o `COMPACT_SIZE` fixo saíram. Os tamanhos por forma estão em `WindowSettings`, e só um arraste da borda os muda.
- Todo tamanho passa por `window_size.rs`; o `reconcile` não chama `set_size` por fora.
- Voltar sempre a 320 × 54 está errado: o mínimo depende da tela (Início, clipe, mini-player).
- `main` tem dois webviews: é `Window`, nunca `WebviewWindow`. A página do YouTube Music fica fora da vista com a faixa.
- Colunas e barra são uma árvore só (`Playing.svelte`, `places.ts`, `morph.ts`). Reavaliar se a faixa é mais um lugar dela em vez de um `AttachedStrip.svelte` à parte.

### Ordem e o que depende do dono

- **Portão:** Steps 1, 2, 6 e 5 (Linux) primeiro. Os Steps 3 e 4, que só valem com a faixa, vão ao CI: a máquina Linux de testes não tem gerenciador de janelas. O `workflow_dispatch` só existe para um arquivo que já está na branch padrão, então o `extension-gate.yml` roda pelo `pull_request` com filtro de caminho.
- **Pedido ao dono, com tudo pronto antes** (abre o Chrome e toca som no Mac dele): coordenadas em Retina, foco e tela cheia (Steps 3 e 4), e o casamento e o anúncio com a conta dele (Step 5).
- **Na VM Windows, quando houver acesso:** escala de 150 % (Steps 3 e 4) e o Edge (Step 2).

## Global Constraints

- **A extensão nunca é dona do relógio** (spec 4.2; plano 2):
  - sem faixa da fonte (a do sistema ou, no build `control`, a do `fake`), o relatório não faz nada;
  - quando o player do Linea toca (`source` começando por `linea:`), relatórios são ignorados e a faixa colada não existe.
- **Regra de enriquecimento** (a exceção da spec 4.2, decidida aqui): `enrich(system, reports, now_ms)`.
  - **Quem casa:** um relatório casa com a faixa do sistema quando todas estas valem:
    - **fresco:** `now_ms − position_at_ms ≤ BROWSER_FRESH_MS = 1_500`;
    - **mesmo título e artista:** `sessionTitle` e `sessionArtist` do relatório iguais ao `title`/`artist` da fonte depois de `trim`, e nenhum dos dois nulo.
      - São os valores **crus** de `navigator.mediaSession.metadata.{title,artist}`, que é o que o navegador publica ao sistema (o `system-source.test.ts` vê no MPRIS, GSMTC e MediaRemote exatamente o `title`/`artist` do `MediaMetadata` da página).
      - A extensão **nunca** os normaliza (sem tirar `VEVO`/`- Topic`, sem separar CamelCase, como o `normalizeYouTubeArtistName` de `youtube-metadata.js:204-245` fazia) e **nunca** os troca pelo `videoDetails` ou pelo DOM (o antigo preferia o `freshVideoDetails.title`, `bridge-reporting.js:652-662`). O título que o sistema mostra pode ser o traduzido ("Ed Sheeran - A Sua Forma" no Mac, plano 5, Task 1) e o artista é o canal (`docs/spikes/sync-gate/results/embed.md:104-106`); o `mediaSession` cru é igual a eles, qualquer outra leitura não é. A normalização para buscar letra continua no `linea-core`, como hoje.
      - Sem `mediaSession.metadata` na página, os dois vão `null` e o relatório não casa.
    - **metadado do vídeo certo:** depois de a aba trocar de `videoId`, um relatório cujo `sessionTitle` ainda é o do vídeo anterior daquela aba não casa, até o título mudar. O `BrowserCell` guarda, por aba, o último par (`videoId`, `sessionTitle`). Custo aceito: um vídeo novo com o mesmo título do anterior na mesma aba não enriquece. A Task 1, Step 5, mede quanto o `mediaSession` atrasa na navegação SPA;
    - **mesmo estado:** `playing` igual ao do sistema, salvo durante anúncio (ver abaixo);
    - **posição plausível:** as duas posições extrapoladas para `now_ms` diferem em ≤ `BROWSER_MAX_SKEW_MS = 5_000`, salvo durante anúncio.
  - **Mais de um:** entre vários que casam (duas abas), vale o de `position_at_ms` mais recente. Desempate por `tab_id` menor, para a escolha ser determinística.
  - **O que o relatório troca no `NowPlaying` do sistema:**
    - `video_id`;
    - `position_ms` e `position_at_ms` (o `currentTime` do `<video>`, lido no `Date.now()` do navegador, o mesmo relógio de parede da máquina);
    - `duration_ms`, quando o relatório tem;
    - `rate_permille`, quando o relatório tem.
  - **O que não troca:** `source`, `title`, `artist`, `album`.
  - **Anúncio** (`ad: true`; a extensão manda o relatório com `ad: true` em vez de calar, como o antigo fazia em `bridge-reporting.js:580-592`):
    - `playing = false`;
    - a posição é a última de conteúdo daquele vídeo na mesma aba (0 antes do primeiro quadro de conteúdo);
    - nem o estado nem a posição entram no casamento: o `<video>` toca o anúncio (de 0 a 15 s num anúncio no meio de um vídeo em 90 s), e o sistema pode mostrar outra coisa;
    - **os nomes, medidos na Task 1** (`docs/spikes/extension-gate.md`): no anúncio, o sistema e o `mediaSession` mostram o título, o artista e a duração **do anúncio**, tocando; o `videoDetails` do player já é o do vídeo. Por isso:
      - o relatório leva também `videoTitle` e `videoArtist`, do `videoDetails`, só quando o id dele é o `videoId` do relatório;
      - o nome do vídeo é o do `mediaSession` visto fora de anúncio naquela aba e naquele vídeo; num anúncio antes disso (o vídeo ainda não tocou), o do `videoDetails`. Sem nenhum dos dois, o relatório não casa;
      - o sistema chega até 2 s depois do `mediaSession`. Então a aba casa também quando o sistema mostra o nome do vídeo com o anúncio já no ar, ou um dos dois últimos anúncios daquele vídeo com o vídeo já de volta;
      - a faixa que sai tem o nome do vídeo, sem o álbum nem a duração do anúncio.
    - Custo aceito: quem troca de vídeo no meio de um anúncio vê o nome do anúncio por até 2 s, como sem a extensão.
- **O sistema à frente da aba** (`Ahead`, medido no e2e do Linux): o sistema troca de nome na hora, e a aba só no relatório seguinte. Sem cuidado, o começo de um anúncio seria outra faixa por meio segundo, e a letra sumiria e voltaria. Então a faixa fica como estava até a próxima palavra da aba que casava, por no máximo `AHEAD_MS = 700`. Uma busca ou uma pausa feita no Linea também chega primeiro ao sistema: até a palavra seguinte da aba vale o relógio do sistema, com o id da aba, senão a posição voltaria atrás. Outro programa ou o fim aparecem na hora. A extensão manda um relatório na hora em que muda o vídeo, o anúncio, o nome da sessão ou tocar/pausar (olhados a cada 100 ms, como a geometria) e em cada `seeked`.
- **O mesmo vídeo com outro título é a mesma faixa** (hub): o `mediaSession` pode ter o título traduzido e o `videoDetails` o original (1 de 32 clipes, Task 1). Mesma fonte e mesmo `video_id` não recomeçam nada; o nome mostrado é o do momento.
- **Troca de faixa x enriquecimento** (hub): mesma fonte (que não seja `linea:`) e mesma `identity()`, com o `video_id` passando de `None` para `Some` (ou o contrário), **não** é troca de faixa:
  - a letra e a capa ficam;
  - **o id gruda:** uma vez visto, o hub o guarda até a identidade mudar. Um relatório que envelhece (`Some → None → Some`) não recomeça nada;
  - a mesma regra (`same_track`: chave igual, ou `is_enrichment`, com o id grudado) vale em todo lugar onde o hub compara a faixa: no `tick()`, no `state()` e no `start_pending_sync()` (hoje os dois comparam `current.key` com o `track_key()` vivo, e um id chegando entre dois ticks daria `loading` ou pularia a sincronia);
  - com a letra ainda `loading`, a resolução recomeça com o id (nada foi mostrado, então nada pisca);
  - com `not-found`, tenta de novo com o id;
  - com a sincronia ainda não `corrected`, a sessão recomeça com o id, uma vez só por identidade;
  - com a letra já `found` e a sincronia ainda não `corrected`, o id que chega pede a legenda curada (a mesma regra da Letra pelo id do vídeo, abaixo): a letra de um LRCLIB rápido ou do cache aparece antes do relatório da extensão, e sem isso a legenda nunca seria pedida;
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
  - **Servidor:** `bridge::server`, `tiny_http`, bind em `127.0.0.1:17931` (`BRIDGE_PORT`, abaixo de 32768; a do repo antigo era 47731, ver a Decisão 4).
    - Porta ocupada (outro app de dev): a ponte fica desligada, com `state.browser.bridge = "port-busy"`. O app segue sem extensão.
    - Sem variável de ambiente nem arquivo de porta: a extensão tem a porta fixa no código.
  - **Rotas:** `POST /v1/report`, e `POST /v1/preferences` (Emenda, ponto 3), com o `OPTIONS` do preflight de cada uma. O resto dá 404. Não há `GET`: a ponte confere o `Origin`, e o navegador não garante mandá-lo num `GET` de extensão com permissão de host. As conferências abaixo valem para as duas; o corpo de `/v1/preferences` é `{}` ou `{ "attachToVideo": bool }`, sem outro campo.
  - **Conferências**, nesta ordem, cada uma com o seu código. As duas primeiras valem para todo método; as outras, só para o `POST`:
    1. `Host` exatamente `127.0.0.1:17931`, senão 403 (barra DNS rebinding);
    2. `Origin` exatamente uma de `EXTENSION_ORIGINS`, senão 403 (sem `Origin` também é 403);
    3. **só no `POST`:** o tipo do `Content-Type` é `application/json`, comparado sem diferença de maiúsculas e ignorando parâmetros (`application/json; charset=utf-8` passa), senão 415. Uma página não manda JSON para outra origem sem preflight, e o preflight só responde às origens da lista;
    4. **só no `POST`:** corpo ≤ `MAX_BODY_BYTES = 16_384`, senão 413;
    5. **só no `POST`:** JSON no formato `BrowserReport`, versão `v == 1` e id de vídeo válido (11 caracteres `[A-Za-z0-9_-]`), senão 422.
  - **Respostas:**
    - o `OPTIONS` (preflight, que não tem `Content-Type` nem corpo) que passa nas conferências 1 e 2 responde 204 com `Access-Control-Allow-Origin` (a origem da lista, ecoada), `Access-Control-Allow-Methods: POST`, `Access-Control-Allow-Headers: content-type` e `Access-Control-Allow-Private-Network: true`. Este último é o que o preflight de Private/Local Network Access pede para um destino local (o `cors.rs` antigo já o mandava, `video_bounds/http_server/cors.rs:36-43`). Outra origem recebe 403 sem nenhum desses cabeçalhos;
    - a resposta do relatório é exatamente `{ "ok": true, "attached": bool, "hideCaptions": bool }`, com o mesmo `Access-Control-Allow-Origin`. Nunca leva letra, título nem estado do app.
  - **`EXTENSION_ORIGINS`** (Decisão 4), no máximo dois ids:
    - **o id do Chrome:** o da chave pública no campo `key` do `extension/manifest.json`. No começo é uma chave gerada aqui (a privada é descartada: o id só depende da pública). Depois do primeiro envio do dono à Chrome Web Store, ainda em rascunho, a chave pública do painel (aba "Package") substitui essa no `key`, e o id de dev passa a ser o da loja. É o caminho da documentação do Chrome (https://developer.chrome.com/docs/extensions/reference/manifest/key, "Keep a consistent extension ID");
    - **o id do Edge Add-ons**, que a loja do Edge dá por conta própria, quando o dono publicar (Task 8);
    - o zip das lojas nunca leva o `key` (`pack.ts` o tira): a Chrome Web Store recusa um `key` que não é o do item ("key field is not allowed in manifest", https://groups.google.com/a/chromium.org/g/chromium-extensions/c/x_NBS6_-NKs), e o Edge dá o próprio id de qualquer forma (não achei texto oficial do Edge sobre o campo; sem o `key` no zip, a pergunta não importa).
  - **Ameaça coberta:** páginas da web e outras extensões. Um processo local do mesmo usuário consegue forjar `Origin`, mas esse processo já lê o cache e a configuração do Linea: fica fora do modelo, e o `AGENTS.md` diz isso.
- **Relatório** (`BrowserReport`, JSON em camelCase):
  - `{ v: 1, tabId, provider: "youtube" | "youtube-music", videoId, sessionTitle: string | null, sessionArtist: string | null, durationMs?, videoTitle?, videoArtist?, positionMs, positionAtMs, ratePermille?, playing, ad, pageVisible, windowFocused, hideCaptionsPref, geometry? }`. O `sessionTitle`/`sessionArtist` é o `navigator.mediaSession.metadata` cru (regra de enriquecimento acima);
  - `geometry: { screenX, screenY, outerWidth, outerHeight, innerWidth, innerHeight, devicePixelRatio, video: { x, y, width, height }, controlsVisible, fullscreen }`, em pixels CSS, crus;
  - nada de URL, capa, legenda nem playlist. Dados que saem da página: só esses campos, e só para `127.0.0.1` (a política de privacidade da loja diz isso, Task 8).
- **Cadência** (do `bridge-reporting.js` e do `video-geometry.js` antigos):
  - relatório a cada `REPORT_INTERVAL_MS = 500` enquanto há vídeo;
  - sonda de geometria a cada `GEOMETRY_PROBE_INTERVAL_MS = 100`; quando a assinatura muda, relatório na hora e uma rajada de `GEOMETRY_BURST_FRAME_COUNT = 8` quadros por `requestAnimationFrame`;
  - relatório também em `visibilitychange`, `fullscreenchange`, `resize`, `focus` e `blur`;
  - um relatório em voo por vez.
- **Faixa colada** (do `shell_kind_core.rs`, `card_frame.rs` e `shared_attached.rs` antigos):
  - **Tamanho:** `ATTACHED_W = 320` × `ATTACHED_H = 72` (pontos lógicos), presa à esquerda do vídeo. Com os controles do YouTube visíveis, sobe `min(30 % da altura do vídeo, 80)` para não cobri-los (`video_frame`).
  - **Sem linha auxiliar:** a faixa é uma linha só em 72 px, a mesma forma da Barra (70 px), e o plano 6 decidiu "Nada na Barra" para a romanização e a tradução (decisão 8 de lá, `docs/plans/2026-12-14-fase1-traducao-romanizacao.md`). A faixa segue a mesma regra: o `AttachedStrip` não mostra `.ptc__aux` (Decisão 9).
  - **Para colar, vale tudo isto:**
    - o relatório que enriqueceu a faixa tem geometria;
    - vídeo ≥ 480 × 270 CSS;
    - `pageVisible` e `windowFocused` verdadeiros;
    - fração visível do vídeo ≥ `ATTACHED_ENTER_RATIO = 0.50` para entrar e ≥ `ATTACHED_EXIT_RATIO = 0.40` para ficar;
    - a letra `found`;
    - a janela do Linea visível: a pessoa não a escondeu (bandeja ou fechar). Colar nunca mostra uma janela escondida;
    - a superfície `youtube` do plano 5 fechada (`PlayerState.shown == false`), mesmo com o player pausado;
    - a plataforma pode posicionar janelas (abaixo);
    - fora de tela cheia, nos três sistemas (decidido em 2026-12-25).
  - **Colar nunca tira o foco do navegador:** a janela colada não é ativada (`set_focusable(false)` enquanto colada, conforme a Task 1 medir por SO). Senão o navegador perderia o `windowFocused`, a faixa descolaria e o ciclo recomeçaria.
  - **Saída:** com debounce de 2 leituras (`AttachedExitDebounce`).
  - **Plataforma** (`attach_supported`, regra fixa por plataforma, regra 1 do `AGENTS.md`):
    - Linux só em X11, pela regra `x11_session_from_env` transplantada de `linux_host/attached_strip.rs`. No Wayland o compositor não deixa cliente se posicionar (Decisão 1);
    - Mac e Windows sim, se a Task 1 confirmar.
  - **Enquanto colada:**
    - transparente a cliques (`set_ignore_cursor_events(true)`, como o antigo);
    - sem foco;
    - sem mínimo nem máximo de tamanho (o `App.svelte` fixa os dois no `nolyrics`, `setMaxSize(fixed)` na linha 182, e só os solta depois de `COMPACT_DEBOUNCE_MS`, linha 190);
    - ao descolar, a janela volta exatamente à posição e ao tamanho de antes, e o mínimo e o máximo voltam aos da janela flutuante, 320 × 54 e `None` (Task 5, `reconcile`: o Tauri 2.13 não lê de volta o mínimo nem o máximo). Só se desfaz o que o colar mudou: o `visibleOnAllWorkspaces: true` da janela `main` (`tauri.conf.json:24`) é permanente e nunca é desligado.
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
    - O hub pede a legenda curada no mesmo `epoch`, com prazo próprio (`CAPTION_BUDGET = 15 s`), uma vez por `epoch`, assim que valem as três: a letra `found`, o `video_id` conhecido (da fonte ou grudado pelo enriquecimento) e a sincronia ainda não `corrected`. Não importa a ordem: o `found` pode chegar antes ou depois do id.
    - Ela só vale se for da **mesma língua da letra encontrada** (`linea_sync::session::language_of` sobre as linhas do documento, que depois do plano 6 é o adaptador fino da regra única `linea_core::lang::language_of`; o yt-dlp é chamado só com essa língua). Sem letra encontrada, não há com o que comparar, e a legenda não é pedida: legenda de clipe muitas vezes é tradução (clipe de K-pop com legenda em inglês).
    - Ela também precisa não estar "colada" (`captions_look_merged`, transplantado) e ter ≥ 4 linhas.
    - **Chegou antes do `corrected`:** troca o documento (`source = "youtube-captions"`) e para a sessão de sincronia. É o tempo do próprio vídeo.
    - **Chegou depois do `corrected`:** é descartada. A letra corrigida fica, para o texto não trocar no meio da música.
  - **A legenda automática** (`kind == asr`) nunca entra, nem como texto nem como tempo (Decisão 6).
  - **A legenda curada é do vídeo, não da música:** ela só vale para o id do vídeo que toca (a extensão ou o player), nunca para o vídeo equivalente que a sincronia acha por busca.
- **Permissões do manifesto** (Decisão 5):
  - `permissions: ["storage", "scripting"]`. O `scripting` só serve para injetar nas abas do YouTube já abertas quando a extensão é instalada ou atualizada, como o `injectContentScript` antigo;
  - `host_permissions: ["https://www.youtube.com/*", "https://music.youtube.com/*", "http://127.0.0.1:17931/*"]`;
  - nenhum outro host. Sem `tabs`, `webRequest` nem `<all_urls>`. A CSP padrão do MV3 (sem `eval`, sem script remoto).
- **Testes:**
  - nenhum toca som nem abre janela na máquina de quem desenvolve;
  - nada de clique simulado: o navegador é dirigido por CDP `Runtime.evaluate`, e o app pela CLI de controle;
  - a extensão do e2e é a mesma do pacote: o mesmo manifesto e a mesma porta. O YouTube falso é servido em `https://www.youtube.com` por `--host-resolver-rules` e certificado próprio do teste;
  - o navegador do e2e é o Chrome for Testing, numa versão fixada (`scripts/extension/chrome-for-testing.sh`), porque o Chrome de marca deixou de aceitar `--load-extension` (não verificado aqui; a Task 1 confirma);
  - YouTube real só em máquinas com IP residencial (plano 5, decisão 8): o PC Linux de testes sob Xvfb e sem som, o Mac do dono uma vez por medição, e a VM Windows;
  - builds e testes nunca no Mac do dono (16 GB): no CI ou no PC Linux de testes;
  - **os e2e de hoje e os novos nunca saem para a rede** (o `LINEA_SYNC_OFFLINE=1` que o `run-linux.sh:28` exporta). Com ele:
    - a legenda curada só vem da dada pela rota de controle `captions` (abaixo), presa ao id do vídeo e à língua, como o áudio do `GivenAudio::for_video` (`control/local_audio.rs:27-29`); para outro id, outra língua ou sem legenda dada, o `CaptionUpgrade` dá `None` sem chamar o yt-dlp (testes `the_offline_captions_never_run_ytdlp` e `the_offline_captions_serve_only_their_video`, no molde de `the_offline_sync_never_runs_ytdlp`, `app_state.rs:310`);
    - a sincronia de ponta a ponta com o modelo e o CrispASR de verdade só roda como o `sync.e2e` roda: com `LINEA_E2E_SYNC=1`, no Linux, com o runtime baixado antes e à parte (`scripts/headless/provision-sync-runtime.sh`, no `LINEA_E2E_RUNTIME_DIR` guardado em cache pelo CI, `ci.yml:79-136`). É o único teste que baixa o modelo (`AGENTS.md`). O `extension.e2e` comum, nos três SOs, nunca chega ao modelo (Task 7, `the_sync_takes_the_video_by_its_id`);
    - o YTM só roda com o `LINEA_INNERTUBE_URL` apontado para o falso local: o `tests/media/youtube-fake.ts` ganha as rotas `/youtubei/v1/next` e `/youtubei/v1/browse`, e o `extension.yml` passa `LINEA_INNERTUBE_URL=http://127.0.0.1:17914`. Com `LINEA_SYNC_OFFLINE=1` e sem `LINEA_INNERTUBE_URL`, o `Resolver` é montado sem YTM, e nada sai para a rede sem que cada workflow precise lembrar da variável.
- **Seams** (só no build `control`; o `release-guard` confere que nenhum aparece no release):
  - a rota de controle `extension/report`, que injeta um `BrowserReport` no mesmo ponto em que a ponte entrega (spec 7.4), com `tabId` dado;
  - a rota de controle `captions {videoId, lang, file}`: a legenda curada daquele vídeo e daquela língua, num arquivo json3 local, em vez do yt-dlp. É o `GivenCaptions::for_video(file, video_id, lang) -> Option<Self>` (`None` para um id que não é de vídeo do YouTube), guardado num `CaptionSlot` ao lado do `AudioSlot`, no molde do `GivenAudio::for_video`. Um arquivo só, sem id, faria todo vídeo com letra `found` virar `youtube-captions` na mesma instância do e2e.
  - O `release-guard` (`ci.yml:46`) ganha `extension/report` e `attach-gate-record` (a rota `captions` mora no servidor de controle, que o release não tem).
- **Arquivos transplantados** começam com `// Origem: lyric-overlay-plus 88cc64d6:<caminho>` (regra 6). Os globais `__lyricOverlayPlus*` viram `__linea*`.
- **Sem infraestrutura pessoal** (regra 7): sem ids de máquina, hosts ou caminhos pessoais nos scripts e docs.
- **Textos:**
  - a extensão usa `_locales/{pt_BR,en}/messages.json`;
  - o app usa a tabela de `src/lib/i18n.ts`.
- **Toolchain:** Rust 1.100.1. A extensão é JavaScript puro sem passo de build, empacotada por `scripts/extension/pack.ts`.
- **Fora deste plano, com motivo:**
  - a extensão como fonte do relógio no Mac se o MediaRemote quebrar (a contingência "AppleScript + a extensão" da spec 4.2): contradiz a regra "sem faixa da fonte, sem efeito", e o MediaRemote funciona hoje (plano 2). Se ele quebrar, a contingência vira um plano próprio, decidido pelo dono naquele momento;
  - Safari: a extensão do Safari exige um app em Xcode e a conta Apple, e o MediaRemote já lê o Safari (Decisão 2);
  - Firefox: Decisão 2;
  - o GIF e a gravação da landing: plano 9.

## Review Focus

1. **O id chega depois da faixa** (o sistema reporta primeiro; a extensão, ~0,5 s depois).
   - A letra, a capa e a sincronia não recomeçam do zero. Perder a extensão (aba fechada, relatório velho) também não é troca de faixa.
   - Um id que vai e volta (relatório que envelhece) recomeça a sincronia no máximo uma vez.
   - Testes `enrichment_is_not_a_track_change`, `losing_the_id_keeps_the_lyrics`, `the_id_restarts_a_sync_that_has_not_corrected`, `a_flapping_id_restarts_the_sync_at_most_once` e `state_never_flashes_loading_on_enrichment` (Task 2); `an_id_after_found_still_asks_for_captions` (Task 6); `the_extension_enriches_the_browser_track` (Task 7).
2. **Navegação SPA e metadado velho** (a primeira lição do antigo, nas Referências).
   - Um relatório nunca mistura título, artista ou posição do vídeo anterior com o id do novo, e o título e o artista do relatório são os crus do `mediaSession`, iguais aos do sistema.
   - Testes `a_stale_session_title_after_navigation_never_pairs_with_the_new_id` (Task 2); o portado `ignores stale YouTube player responses for a previous SPA video` e os novos `the_report_sends_the_raw_media_session_metadata` e `no_media_session_no_title` (Task 4); `spa_navigation_never_mixes_videos` (Task 7).
3. **Anúncio antes ou no meio do vídeo.** A linha ativa não anda no anúncio, e a sincronia não usa a posição dele.
   - Testes `an_ad_freezes_the_position` e `a_mid_roll_ad_still_matches` (Task 2), `an_ad_is_reported_not_skipped` (Task 4) e os portados `detects active YouTube ads …`, `detects YouTube ads by duration mismatch …` e `does not trust a lingering ad-showing class …` (Task 4); `an_ad_freezes_the_lyrics` (Task 7).
4. **Duas abas do YouTube, ou o Spotify tocando a mesma música.** Só o relatório que casa com a faixa do sistema enriquece, e a faixa colada segue a aba dele.
   - Testes `only_the_matching_tab_enriches`, `a_report_for_another_song_does_nothing` e `two_matching_tabs_pick_the_freshest` (Task 2); `two_tabs_only_the_matching_one_enriches` (Task 7).
5. **Navegador coberto por outro app, ou perdendo o foco.** A faixa, que fica sempre por cima, não pode boiar sobre o editor da pessoa. Ela descola e volta exatamente para onde estava, sem mexer em `dockLocked`, `lastTallSize` nem no mínimo da janela.
   - Colar não rouba o foco do navegador (o que faria a faixa colar e descolar sem parar), nem mostra uma janela que a pessoa escondeu.
   - Testes `unfocused_browser_detaches`, `detaching_restores_the_frame_and_minimum`, `attaching_never_writes_settings`, `a_hidden_window_never_attaches` e `the_youtube_surface_blocks_the_strip` (Task 5); `the_strip_leaves_when_the_browser_loses_focus` e `attaching_keeps_the_browser_focused` (Task 7).
6. **Uma página da web tentando falar com a ponte.**
   - Outra origem, sem origem, `Host` trocado, `text/plain` e corpo grande dão erro. A resposta nunca vaza estado. O preflight da extensão passa, com o cabeçalho de rede local.
   - Testes da matriz de segurança (Task 3).
7. **Legenda de clipe que é tradução** (clipe oficial de K-pop com legenda curada em inglês). Ela nunca vira a letra: só vale na língua da letra encontrada, e sem letra encontrada nem é pedida.
   - Testes `a_translated_subtitle_never_becomes_the_lyrics` e `no_found_lyrics_no_caption_request` (Task 6).
8. **O construtor do relatório roda de verdade nos testes** (a segunda lição do antigo, nas Referências: um `ReferenceError` ficou escondido porque a suíte não carregava o arquivo inteiro).
   - Teste `every_content_script_loads_and_builds_a_report` (Task 4), que carrega todos os arquivos do manifesto no `vm` e monta um relatório completo.

---

### Task 1: Portão: o que ninguém mediu ainda

Antes de transplantar, medir as cinco coisas de que o resto depende e que nem o repo antigo mediu. Se alguma falhar, o plano para e os números vão ao dono, como no plano 5.

**Files:**
- **Create:**
  - `scripts/extension/chrome-for-testing.sh`: baixa uma versão fixada do Chrome for Testing para `$LINEA_CACHE_DIR/chrome-for-testing/<versão>` (por `bunx @puppeteer/browsers install chrome@<versão>`) e imprime o caminho do binário;
  - `tests/extension/harness.ts`, sobre o `launchChrome` de `tests/media/cdp.ts` (que ganha as bandeiras a mais e as outras abas), não um segundo lançador:
    - sobe o Chrome for Testing com `--load-extension=<dir>`, perfil temporário, `--host-resolver-rules="MAP www.youtube.com 127.0.0.1:<porta>, MAP music.youtube.com 127.0.0.1:<porta>"` e `--ignore-certificate-errors-spki-list=<spki do certificado do teste>`;
    - no Linux, sem saída de áudio (as mesmas bandeiras do `tests/media/cdp.ts`);
    - fala CDP com a aba e com o service worker da extensão (`Target.getTargets`, tipo `service_worker`);
  - `tests/extension/watch-fake.ts`:
    - servidor HTTPS com certificado gerado na partida (`openssl req -x509 …`, num diretório temporário);
    - páginas `/watch?v=<id>` com `#movie_player.html5-video-player` e um `<video>` que toca o tom do `tone-server.ts`, com fundo magenta liso e tamanho dado por query;
    - `navigator.mediaSession.metadata`, `ytInitialPlayerResponse.videoDetails`, modo anúncio por query (`?ad=<ms>`, que põe `ad-showing` no player) e navegação SPA (`history.pushState` + o evento `yt-navigate-finish`, disparados por CDP);
  - `tests/extension/probe-ext/`: uma extensão mínima, só para o portão, com o mesmo caminho da de produção (content script → `sendMessage` → service worker → `fetch` em `127.0.0.1:17930`, porta só da sonda: o que se mede não depende do número), que manda os números crus de geometria e o `mediaSession`;
  - `tests/extension/gate.e2e.test.ts` (`LINEA_EXTENSION_GATE=1`);
  - `src-tauri/examples/attach_gate.rs` (feature `attach-gate`, `required-features`, como o `embed_gate`): recebe os relatórios da sonda em `127.0.0.1:17930` e põe uma janela Tauri transparente, sempre por cima, nas coordenadas calculadas, com `set_ignore_cursor_events(true)`; grava cada medição em JSONL.
    - Abre janela, então só roda com `CI=true`, com `LINEA_ALLOW_WINDOWS=1` ou, no Linux, com o par `LINEA_HEADLESS=1` e `XVFB_DISPLAY` igual ao `DISPLAY`, a guarda do `capture-modes.sh` (regra 4);
  - `.github/workflows/extension-gate.yml`: PR com filtro de caminho (e `workflow_dispatch`, que só passa a existir com o arquivo na `main`); `ubuntu-24.04` (Xvfb), `macos-15` e `windows-2025`; publica os JSONL e as capturas.
    - No Linux, o Xvfb roda sempre com um gerenciador de janelas mínimo (`openbox`, do apt do `ubuntu-24.04`): sem ele não há `alwaysOnTop` (EWMH), tela cheia nem troca de foco entre janelas.
- **Modify:**
  - `src-tauri/Cargo.toml` (feature `attach-gate`);
  - `.github/workflows/ci.yml` (`release-guard` ganha `attach-gate-record`);
  - `scripts/headless/xvfb.sh`: `xvfb_wm_start`, que o `run-linux.sh` e o `run-media-linux.sh` chamam com `LINEA_HEADLESS_WM=1`: sobe o `openbox` no display do Xvfb antes do app, e o `on_exit` o derruba;
  - `scripts/fixtures/embed-gate-videos.json`, de volta de `daad2ca^`;
  - `docs/spikes/` ganha `extension-gate.md` com os números.

**Interfaces:**
- **Produces:** `tests/extension/harness.ts` (`launchWithExtension(extDir, fakePort): Promise<ExtBrowser>`, com `page.evaluate`, `worker.evaluate`, `screenshot()` e `close()`) e `tests/extension/watch-fake.ts` (`startYouTubeFake(): { port, spki, url(id, opts), stop }`), que as Tasks 4, 7 e 8 usam.

- [ ] **Step 1: O arnês funciona.** `harness_loads_the_extension_on_the_fake_youtube`:
  - o Chrome for Testing abre `https://www.youtube.com/watch?v=lineaext001` servido pelo falso;
  - o content script da sonda roda;
  - o service worker aparece no CDP;
  - o id que o Chrome dá à sonda (que tem um `key` de teste no manifesto) é registrado com a chave, para o teste `extension_id_from_key_matches_a_known_pair` da Task 2.

  Registrar também se o Chrome de marca da máquina aceita `--load-extension` (esperado: não).
  - O `www.youtube.com` está na lista HSTS embutida do Chrome e pode ter pinos de chave. O arnês usa só o `--ignore-certificate-errors-spki-list` (com o `--user-data-dir` temporário, que a bandeira exige), nos três SOs. Um repositório NSS do perfil só existiria no Linux (Mac e Windows usam o repositório do sistema), então não é alternativa. Se a bandeira não bastar em algum SO, o portão para e volta ao dono com o erro.
  - **Foco sob o Xvfb com o `openbox`:** `document.hasFocus()` e o `windowFocused` do relatório ficam verdadeiros com a janela do Chrome ativa, e falsos depois que o CDP ativa outra janela.
- [ ] **Step 2: Rede local.**
  - O `fetch` do service worker para `http://127.0.0.1:17930` chega sem pedido de permissão. Registrar a versão do Chrome e qualquer aviso de Local Network Access.
    - O pedido de permissão de rede local entrou no Chrome 142, e um service worker só faz o pedido se a permissão já foi dada antes (https://developer.chrome.com/blog/local-network-access). O Edge diz que extensões com permissão de host podem falar com a rede local (https://learn.microsoft.com/en-us/deployedge/ms-edge-local-network-access). Para o Chrome não achei texto que isente a extensão com permissão de host: é isso que este passo mede, no Chrome for Testing fixado e no Edge.
    - Registrar se chega o preflight com `Access-Control-Request-Private-Network: true`, e que a ponte responde a ele.
  - O Chrome de marca e o Edge não aceitam `--load-extension`: registrar que o resultado é do Chrome for Testing da mesma versão, e medir o Edge na VM Windows.
  - Uma página comum (`https://www.youtube.com` falso) tentando o mesmo `fetch` com JSON recebe erro de CORS, conferido pelo console da página.
- [ ] **Step 3: Coordenadas.**
  - Para vídeos de 640 × 360 e 1280 × 720, com a janela em 3 posições e, onde o runner deixar, com escala de 100 %, 150 % e 200 %:
    - a sonda manda os números crus;
    - a captura de tela acha o retângulo magenta, que é a verdade.
  - Registrar, por SO, o erro de cada fórmula candidata. A base é a do repo antigo, `screenX + (outerWidth − innerWidth) / 2 + x` e `screenY + (outerHeight − innerHeight) + y`, vezes o DPR, com e sem a barra de favoritos.
  - **Aprovação:** pior caso ≤ 8 px físicos.
  - O Mac e o Windows com escala ≠ 100 % que o CI não tiver são medidos na VM Windows (150 %) e no Mac do dono (Retina), uma vez.
- [ ] **Step 4: A janela colada.**
  - **Posição de ponta a ponta:** o `attach_gate` põe a janela Tauri nas coordenadas calculadas, relê `outer_position` e `outer_size`, e a captura acha a janela (pintada de verde liso) sobre o retângulo magenta. **Aprovação:** a base e a esquerda da janela a ≤ 8 px físicos da base e da esquerda do vídeo, nas mesmas posições e escalas do Step 3.
  - **Clique transparente:** `set_ignore_cursor_events(true)` dá `Ok`, e a bandeira nativa confirma: `ignoresMouseEvents` da `NSWindow` no Mac, `WS_EX_TRANSPARENT` no `GWL_EXSTYLE` no Windows, região de entrada vazia (XShape) no X11. O CDP não serve aqui: o `elementFromPoint` só vê o DOM do Chrome, não a janela por cima. O clique real fica para o dono julgar no app.
  - **Tela cheia** (`Browser.setWindowBounds { windowState: "fullscreen" }`): a janela aparece por cima? No Mac a janela `main` já é `visibleOnAllWorkspaces` (`tauri.conf.json:24`), o que não basta para o espaço de tela cheia de outro app: medir com `NSWindowCollectionBehaviorFullScreenAuxiliary` ligado na janela, pelo `ns_window()`.
  - **Linux sob Wayland:** registrar só que `set_position` não tem efeito, se houver um runner com Wayland. Senão, "não medido", e vale a regra do repo antigo.
  - **Foco:** com a janela colada, o Chrome continua com `document.hasFocus()` verdadeiro por 3 s, por SO. Registrar o que é preciso para isso (`set_focusable(false)`, a janela não ativada ao mover).
- [ ] **Step 5: Casamento e anúncio, no YouTube real** (PC Linux de testes e Mac do dono, com a sonda e o `probe watch` do `linea-media` lado a lado), nos 32 clipes de `scripts/fixtures/embed-gate-videos.json`:
  - o `title`/`artist` do sistema é igual ao `mediaSession.metadata` **cru** em quantos clipes (com os VEVO, os `- Topic` e os títulos traduzidos do Mac entre eles);
  - **navegação SPA:** depois do `pushState` para o vídeo seguinte, quanto tempo o `mediaSession` e o sistema ainda mostram o título do anterior com o id novo (a guarda do metadado velho da regra de enriquecimento);
  - durante um anúncio (antes e no meio do vídeo): o que o sistema mostra (título do anúncio ou do vídeo, estado, posição), o que o `mediaSession` mostra e o que a classe `ad-showing` e o `getVideoData()` dizem. Isso fixa a regra de título no anúncio da Task 2.
- [ ] **Step 6: Legenda curada pelo yt-dlp** (PC Linux de testes), nos mesmos 32 clipes, com o yt-dlp fixado em `linea-sync`:
  - exatamente os argumentos do `subs_args` da Task 6: `--skip-download --write-subs --no-write-auto-subs --sub-format json3 --sub-langs "<lang>,<lang>-.*" --no-js-runtimes --no-warnings -o <dir>/<id>`, com `<lang>` a língua da letra do LRCLIB daquele clipe;
  - antes, `--list-subs` de cada clipe, para saber quantos têm legenda curada naquela língua (a referência);
  - registrar:
    - quantos têm legenda curada e quantos a chamada de fato baixou;
    - o tempo de cada chamada (o upgrade precisa chegar antes da correção do ASR com o id, que levou 3,8–4,8 s, `docs/heranca.md`);
    - quantas legendas curadas estão numa língua diferente da letra do LRCLIB (a regra da língua da Task 6);
    - os nomes dos arquivos gravados, quando a chamada grava mais de um (`en`, `en-orig`, `en-US`), para conferir a regra de escolha da Task 6;
    - qualquer erro de PO token;
  - as chamadas vão espaçadas, e a medição para na primeira resposta de robô: a rede é a mesma dos outros testes.
- [ ] **Step 7: Decidir.**
  - Passa se todas estas valem:
    - Step 2 sem pedido de permissão;
    - Step 3 dentro do erro;
    - Step 4 com a janela Tauri a ≤ 8 px, a bandeira de clique transparente confirmada e sem perder o foco do navegador;
    - Step 5 com casamento ≥ 30/32;
    - Step 6 com todas as legendas curadas que o `--list-subs` lista baixadas, zero bloqueio de PO token e a mediana ≤ 4 s.
  - Cada falha para o plano e volta ao dono com os números daquele passo, para ele decidir de novo o ponto:
    - Step 3 ou 4 falhando: a Decisão 1;
    - Step 6 falhando: a Decisão 6;
    - Step 2 falhando: a Decisão 4.
- [ ] **Step 8:** commit `test(extensão): portão da extensão: rede local, coordenadas, janela colada, casamento e legenda curada`.

### Task 2: Núcleo: relatório, enriquecimento e a regra do hub

**Files:**
- **Create:** `crates/linea-core/src/browser/{mod.rs,report.rs,enrich.rs,cell.rs,key.rs,tests.rs}`.
- **Modify:**
  - `crates/linea-core/src/{lib.rs,playback/now_playing.rs,playback/hub.rs,playback/tests.rs}`;
  - `crates/linea-sync/src/fetch/{mod.rs,ytdlp.rs}` e `src-tauri/src/control/local_audio.rs`: usam a regra do id do `linea-core`, e a `youtube_video_id` sai.

**Interfaces:**
- **Produces** (`linea_core::browser`):
  - `struct BrowserReport` e `struct Geometry`, com os campos das Global Constraints, `Deserialize` com `deny_unknown_fields`, em camelCase; mais `hide_captions_pref: bool`;
  - `fn validate(report: &BrowserReport) -> Result<(), ReportError>`, com `enum ReportError { Version, VideoId, Provider, Numbers }`:
    - números finitos;
    - `devicePixelRatio > 0`;
    - tamanhos ≥ 0;
    - `positionAtMs > 0`;
  - `linea_core::youtube::is_video_id(id: &str) -> bool`: 11 caracteres `[A-Za-z0-9_-]`, a única regra do id nos três crates;
  - `BROWSER_FRESH_MS = 1_500`, `BROWSER_MAX_SKEW_MS = 5_000`;
  - `struct BrowserCell`, `Arc<Mutex<…>>`, **uma célula só**, com os relatórios, o que casou e o estado da ponte e da faixa (o plano previa duas, com o mesmo dono e os mesmos leitores):
    - `accept(&self, report: BrowserReport)`: guarda o último relatório por `tab_id`; um relatório mais velho (`position_at_ms` menor) da mesma aba é ignorado. Uma aba calada por 10 min é esquecida;
    - `fresh(&self, now_ms) -> Vec<Seen>`: só os frescos, cada um com o que os anteriores da aba contam dele: `Seen { report, stale_title, content_ms, video, ads }`. `stale_title` é a guarda do metadado velho (o par bom só é trocado por um relatório não velho e com título, senão o 2º relatório velho seguido já casaria); `content_ms` é a última posição fora de anúncio; `video` e `ads`, os nomes da regra de anúncio;
    - `matched(&self) -> Option<BrowserReport>`: o relatório que casou no último `enrich`. Quem escreve é só o `EnrichedSource::current()`;
    - `set_bridge(BridgeStatus)`, da ponte (Task 3); `set_attach(attached, blocked)`, da faixa colada (Task 5); `state(now_ms) -> BrowserState`, para o hub;
  - `fn enrich(source: Option<NowPlaying>, seen: &[Seen], now_ms: u64) -> Enriched`, pura:
    - `Enriched { now_playing: Option<NowPlaying>, matched: Option<BrowserReport> }`;
    - a faixa com `source` começando por `linea:` passa intacta, com `matched: None`;
    - a regra das Global Constraints, inteira;
  - `struct EnrichedSource { inner: Arc<dyn NowPlayingSource>, cell: BrowserCell }`, com `impl NowPlayingSource`. O `inner` é o `SourceRouter` inteiro (Architecture):
    - `name()` é o do `inner`;
    - `current()` é `enrich(inner.current(), …)`: grava o `matched` no `cell.set_matched` e devolve o `now_playing`;
    - `act()` e `answered()` vão direto ao `inner`;
    - `matched(&self) -> Option<BrowserReport>`: o `cell.matched()`, para a faixa colada (Task 5).
  - `pub fn extension_id_from_key(key_base64: &str) -> Option<String>` (`None` quando não é base64): sha256 do DER, os 32 primeiros dígitos hexadecimais trocados de `0-f` para `a-p` (a regra do Chrome para o id). Fica aqui porque o `linea-core` já depende do `base64` (`crates/linea-core/Cargo.toml:19`) e a regra é pura;
  - **O estado do navegador**, que o hub mostra e o app escreve:
    - `enum AttachBlocked`, em kebab-case: `Off | Platform | Fullscreen | Unfocused | Hidden | Small | NoLyrics | Player | WindowHidden | Home` (`off | platform | fullscreen | unfocused | hidden | small | no-lyrics | player | window-hidden | home`);
    - `struct BrowserState { bridge: BridgeStatus, tabs: usize, matched_tab: Option<u32>, attached: bool, attach_blocked: Option<AttachBlocked> }`, em camelCase, com `enum BridgeStatus { Off, On, PortBusy }` (`off | on | port-busy`);
  - `NowPlaying::identity(&self) -> String`: o `document_identity` de hoje. `track_key()` passa a usá-lo.
  - **Hub:**
    - `HubOptions` (do plano 5) ganha `browser: Option<BrowserCell>`; o `state()` preenche `AppState.browser: Option<BrowserState>` a partir dela (`None` sem extensão configurada);
    - `Current` guarda o `source` e a `identity` ao lado da `key`; o id que gruda é o `video_id` que ele já tem;
    - cada busca da letra tem um número (`Lookup`): a letra achada entra venha de qual busca da faixa vier, e um "não achei" só da mais nova, para a busca sem o id não apagar a que tem;
    - `fn is_enrichment(current: &Current, np: &NowPlaying) -> bool`, pura: mesma fonte, que não seja `linea:`, e ou a mesma identidade com um dos dois sem id, ou o mesmo id;
    - `fn same_track(current: &Current, np: Option<&NowPlaying>) -> bool`, pura: `current.key == np.track_key()` ou `is_enrichment`. É a única comparação de faixa do hub: o `tick()`, o `state()` e o `start_pending_sync()` a usam (a virada para a outra gravação, `turn()`, continua à parte) no lugar do `current.key == key`;
    - o `NowPlaying` que o hub segue e mostra no `state()` leva o id grudado quando o da fonte vem `None` com a mesma identidade;
    - as consequências estão nas Global Constraints.

- [ ] **Step 1: Testes que falham** (`browser/tests.rs` e `playback/tests.rs`):
  - `a_report_that_matches_gives_the_id_and_the_position`;
  - `a_report_for_another_song_does_nothing`;
  - `no_system_track_no_effect`: sem faixa da fonte, nem o relatório mais fresco cria uma;
  - `the_player_is_never_enriched`: `source == "linea:youtube"` passa intacto;
  - `the_fake_source_is_enriched_like_the_system`: o `EnrichedSource` sobre um `SourceRouter` com o `fake` tocando dá o id do relatório que casa;
  - `the_raw_session_metadata_must_match`: `sessionArtist` `"OliviaRodrigoVEVO"` casa com o artista `"OliviaRodrigoVEVO"` do sistema e não com `"Olivia Rodrigo"`; `sessionTitle: null` nunca casa;
  - `a_stale_session_title_after_navigation_never_pairs_with_the_new_id`: a aba vai de `lineaext001` para `lineaext002` com o `sessionTitle` ainda o do primeiro, em dois relatórios seguidos a 500 ms; nenhum dos dois casa, e o primeiro com o título novo casa;
  - `a_stale_report_does_nothing` (1.501 ms);
  - `a_far_position_does_nothing` (5.001 ms de diferença);
  - `only_the_matching_tab_enriches`;
  - `two_matching_tabs_pick_the_freshest`, com o desempate por `tab_id`;
  - `an_older_report_from_the_same_tab_is_ignored`;
  - `an_ad_freezes_the_position`: com `ad: true`, `playing == false` e a posição é a última de conteúdo (0 sem nenhuma);
  - `an_ad_before_the_video_shows_the_video_waiting_at_its_start`, `an_ad_amid_the_video_keeps_the_names_its_session_had`, `the_system_a_step_behind_an_ad_still_shows_the_video`, `an_ad_whose_video_has_no_name_yet_does_nothing`, `an_ad_of_another_video_does_nothing`: os nomes no anúncio;
  - `a_mid_roll_ad_still_matches`: conteúdo em 90 s, `<video>` do anúncio em 3 s e o sistema em outro estado; o relatório com `ad: true` casa e congela em 90 s;
  - `validation_refuses_bad_reports`: versão 2, id `"abc"`, `"../x"` e `"OA2YUsJyQI0x"`, DPR 0, `NaN`;
  - `unknown_fields_are_refused`;
  - `only_eleven_id_characters_are_a_video_id`: a tabela de casos do teste de `youtube_video_id`, que sai do `linea-sync`;
  - `the_playback_rate_moves_the_position`: um relatório a 1.500 ‰ leva a taxa ao `NowPlaying`;
  - `the_enriched_source_answers_when_the_system_does`: `answered()` é o do `inner`;
  - `extension_id_from_key_matches_a_known_pair`: um par chave/id do Chrome (o da Task 1, Step 1);
  - `attach_blocked_serializes_in_kebab_case`: todas as variantes;
  - **Hub:**
    - `enrichment_is_not_a_track_change`: com a letra `found`, o id chegando não muda o `epoch`, a letra nem a capa;
    - `state_never_flashes_loading_on_enrichment`: chama `state()` direto, sem `tick()`, logo depois de o id chegar e logo depois de o relatório envelhecer; a letra e a capa continuam `found` e o `nowPlaying` tem o id grudado;
    - `a_pending_sync_starts_after_the_id_arrives`: com a sincronia pendente, o `start_pending_sync()` chamado com o id já chegado (antes do próximo `tick()`) começa a sessão;
    - `the_state_carries_the_browser_cells`: o `AppState.browser` mostra o `bridge`, o `attached` e o `attach_blocked` escritos nas células;
    - `losing_the_id_keeps_the_lyrics`;
    - `the_same_song_in_another_player_is_another_track`: do `linea:youtube` com id para o `mpris:` sem id, com o mesmo título e artista, é troca de faixa, e o id não gruda;
    - `a_late_update_of_the_session_before_the_id_is_dropped`: depois do recomeço, os tempos da sessão velha não entram;
    - `the_id_restarts_a_sync_that_has_not_corrected`: o `SyncProvider` que grava recebe um 2º pedido, com `video_id`; depois de `Corrected`, não;
    - `a_flapping_id_restarts_the_sync_at_most_once`: o id vai `None → Some → None → Some → None → Some`; o `SyncProvider` recebe exatamente 2 pedidos, e o `NowPlaying` do estado mantém o id grudado;
    - `the_id_restarts_a_loading_resolution`;
    - `a_not_found_track_retries_with_the_id`;
    - `the_same_video_under_another_title_is_the_same_track`;
    - `two_ids_are_two_tracks`.
- [ ] **Step 2:** `cargo test -p linea-core` falha.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test -p linea-core -p linea-sync -p linea-media` passa; o clippy passa.
- [ ] **Step 5:** commit `feat(extensão): o relatório do navegador só enriquece a faixa do sistema, sem trocar de faixa`.

### Task 3: A ponte no app

**Files:**
- **Create:** `src-tauri/src/bridge/{mod.rs,server.rs,security.rs,preference.rs,tests.rs}`.
- **Modify:**
  - `src-tauri/src/{lib.rs,app_state.rs}`: o `EnrichedSource` embrulha o `SourceRouter` (Task 2), e o `HubOptions.browser` recebe a célula;
  - `src-tauri/src/control/{server.rs,mod.rs}`: rota `extension/report`, e o `GET window` passa a dar a posição (abaixo);
  - `src-tauri/Cargo.toml`: `tiny_http` deixa de ser só da feature `control`;
  - `src/lib/{state.ts,state.test.ts}`: o `videoId` da tela é só o do player do Linea (Emenda, "UI");
  - `tools/linea-ctl.ts`, `tools/linea-ctl.test.ts`;
  - `.github/workflows/ci.yml` (`release-guard`).

**Interfaces:**
- **Consumes:** Task 2 (`BrowserCell`, `BrowserState`, `extension_id_from_key`).
- **Produces:**
  - `bridge::security`:
    - `BRIDGE_PORT = 17931`, `MAX_BODY_BYTES = 16_384`, `EXTENSION_ORIGINS: &[&str]`;
    - `fn check(head: &Head, host: &str) -> Result<&'static str, u16>`, pura, na ordem das Global Constraints; o que devolve é a origem da lista, a que a resposta ecoa. `Head { method, host, origin, content_type }`; um cabeçalho repetido conta como ausente.
  - `bridge::preference::PreferenceStore::{open(dir), get(), set(Preferences)}`, dono do `extension.json` (`Preferences { attach_to_video }`).
  - `bridge::server`:
    - `Served { cell, preferences, reply }`, o que a ponte serve; o controle usa o mesmo (`AppContext.bridge`);
    - `start(port: u16, served: Arc<Served>) -> Option<BridgeServer>`: `None` com a porta ocupada, e o `bridge` da célula fica `PortBusy`; no bind certo, `On`. Uma thread atende até o `drop`;
    - `Reply { attached: bool, hide_captions: bool }`, calculado pelo app para a aba que pediu (`BrowserCell::attached_to`);
    - `take_report(report, &Served) -> Option<Reply>`: o caminho único do relatório, da ponte e do controle.
  - `AppState.browser: Option<BrowserState>`, o da Task 2 (`None` sem extensão configurada); o `attach_blocked` vem da Task 5, uma das variantes de `AttachBlocked`.
  - **Controle:**
    - `POST extension/report <BrowserReport>` chama o mesmo `cell.accept` da ponte e responde o mesmo `Reply`;
    - `GET window` ganha `x`, `y`, `outerWidth`, `outerHeight` e `scaleFactor`: `x`/`y` do `outer_position` e `outerWidth`/`outerHeight` do `outer_size`, em pixels físicos; os campos de hoje (`width`, `height`, `visible`, `minimized`, `seenSizes`) não mudam;
    - `linea-ctl extension report FILE|-`;
    - `linea-ctl wait --attached true|false`.

- [ ] **Step 1: Testes que falham** (contra o servidor de verdade num socket local, com um `cell` e um `reply` falsos):
  - `the_bridge_listens_only_on_loopback`;
  - `the_extension_report_is_accepted`: com a origem da lista, `Host` certo e JSON, dá 200 e o `cell` recebe;
  - `a_web_page_origin_is_refused`: `https://evil.example` dá 403, sem `Access-Control-Allow-Origin`;
  - `another_extension_is_refused`: `chrome-extension://` com outro id dá 403;
  - `no_origin_is_refused`;
  - `a_rebinding_host_is_refused`: `Host: evil.example:17931` dá 403;
  - `plain_text_is_refused`: `text/plain` dá 415, o formato que um pedido "simples" de página usaria;
  - `json_with_a_charset_is_accepted`: `Application/JSON; charset=utf-8` dá 200;
  - `the_preflight_passes_without_a_content_type`: um `OPTIONS` da origem da lista, com `Access-Control-Request-Method: POST`, `Access-Control-Request-Headers: content-type` e `Access-Control-Request-Private-Network: true` e sem `Content-Type`, dá 204 com os quatro cabeçalhos, `Access-Control-Allow-Private-Network: true` entre eles;
  - `the_preflight_only_answers_the_extension`: o mesmo `OPTIONS` de outra origem dá 403 sem nenhum cabeçalho de CORS;
  - `a_big_body_is_refused` (16.385 bytes dá 413);
  - `a_bad_report_is_422` (id inválido, campo desconhecido);
  - `the_preference_is_the_apps`: `{}` dá o que vale; `{ attachToVideo }` muda e grava, e a pergunta seguinte e o app reaberto mostram o novo; um campo desconhecido dá 422;
  - `a_web_page_cannot_read_nor_change_the_preference`: outra origem dá 403;
  - `the_reply_carries_no_state`: as chaves da resposta são exatamente `ok`, `attached` e `hideCaptions`;
  - `unknown_routes_are_404` (`/video-bounds`, `/media-control`, `/v1/report` por GET);
  - `a_busy_port_leaves_the_app_running`: com a porta ocupada, `start` dá `None`, e o `AppState` diz `port-busy`;
  - `the_allowlist_has_the_manifest_key_id`: `extension_id_from_key(<key do manifesto>)` está em `EXTENSION_ORIGINS`. Conferido contra o id que o Chrome mostra na Task 1;
  - `the_control_route_feeds_the_same_cell` (`control/mod.rs`);
  - `the_window_says_where_it_is_on_the_screen` (`tests/e2e/extension.e2e.test.ts`, porque precisa de uma janela de verdade): o `GET window` tem `x`, `y`, `outerWidth`, `outerHeight` e `scaleFactor`, e `width`/`height` não mudam;
  - `a_browser_video_id_is_not_the_players` (`state.test.ts`): com `source` do navegador, `view.videoId` é `null`, o `trackKey` não muda quando o id chega e o `transportPlaying` segue o relógio; com `linea:youtube`, tudo como hoje;
  - `linea-ctl.test.ts`: os pedidos dos dois subcomandos novos.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O `release-guard` ganha `extension/report`.
- [ ] **Step 4:** os testes passam; o clippy passa com e sem `control`; o e2e base continua verde.
- **Emenda (24/12):** o `bridge` é montado no `AppContext::assemble`, que recebe a pasta de configuração no lugar dos dois caminhos de arquivo.
- [ ] **Step 5:** commit `feat(extensão): ponte local com origem, host e formato conferidos`.

### Task 4: A extensão

> **Como ficou (2026-12-24).** O desenho abaixo é de 14/12; onde os dois diferem, vale isto:
> - **Os detalhes do vídeo** vêm do `getPlayerResponse()` do próprio player, no mundo da página (`page-state.js`), que é o que o player tem agora. Não se lê `<script>`: o `ytInitialPlayerResponse` do HTML é o do primeiro vídeo da navegação. Saem o `youtube-metadata.js` e os 3 testes de `ytInitialPlayerResponse`. O que depende do DOM (id, anúncio) está em `player.js`.
> - **Sem guarda de versão:** o script injetado por último toma o lugar do anterior, qualquer que seja a versão (`injected_again_the_newest_takes_the_place`). Um que ficou para trás depois de atualizar a extensão para sozinho.
> - **`pagehide` para tudo e `pageshow` recomeça**, para a página que o navegador guardou inteira (voltar e avançar).
> - **A página da extensão pergunta ao app, pelo service worker, a cada 2 s** enquanto está aberta. Não há `{ reachable, atMs }` em `chrome.storage.session`: a resposta é a prova, e nada fica velho. A mesma página é a da engrenagem e a do botão da barra (`action.default_popup`).
> - **`minimum_chrome_version` 111**, a primeira que aceita `world: "MAIN"` no manifesto.
> - **Testes** com uma página própria (`extension/tests/page.js`), sem o `bun-timer-compat.mjs`.

**Files:**
- **Create** (todos JavaScript puro; os transplantados com o cabeçalho `// Origem: lyric-overlay-plus 88cc64d6:browser-extension/<arquivo>`):
  - `extension/manifest.json`: MV3, `name` e `description` de `_locales`, `key` (a chave pública de dev; Global Constraints, `EXTENSION_ORIGINS`), as permissões das Global Constraints, `minimum_chrome_version` (a versão que a Task 1 mediu);
  - `extension/provider.js`: de `provider.js`, sem `CONTROL_ENDPOINT` nem as constantes de legenda;
  - `extension/video-geometry.js`: de `video-geometry.js`, mais `readGeometry()` com os números crus das Global Constraints e `fullscreen`;
  - `extension/youtube-metadata.js`: de `youtube-metadata.js`, só o id do vídeo, a guarda de resposta velha do player (`readInitialPlayerResponse` com o `videoId` conferido) e a detecção de anúncio (`isYouTubeAdShowing`, `isYouTubeAdMedia`). Sai o título e o artista (vêm crus do `mediaSession`, pelo `page-state.js`), o `normalizeYouTubeArtistName`, a capa, a playlist e o prefetch;
  - `extension/page-state.js` (MAIN world): de `page-media-state.js`, só `readVideoDetails` (para o id e a duração), `readMediaSession` (o `title`/`artist` crus do `navigator.mediaSession.metadata`, ou `null`) e o `postMessage` do estado, sem `fetch`/XHR observados, sem transcript, sem controle;
  - `extension/report.js`: de `bridge-reporting.js`, `makeReport` (sem DPR, sem legenda, sem URL; `sessionTitle`/`sessionArtist` sem nenhuma troca nem normalização), `makeScheduler`, `makeGeometryChangeDetector`, `makeGeometryBurstScheduler` e `sendReport` (pelo service worker). O `computeVideoVisibleRatio` não vem: a fração visível é do Rust (`attached::geometry::visible_ratio`, Task 5). Durante anúncio, o relatório sai com `ad: true`, em vez do `return` cedo de `bridge-reporting.js:580-592`;
  - `extension/captions-hide.js`: um `<style>` com id fixo que esconde `.ytp-caption-window-container`, ligado e desligado só pela resposta;
  - `extension/lifecycle.js`: de `lifecycle.js`, com a guarda de versão e a limpeza em `pagehide`;
  - `extension/background.js`: de `background.js`:
    - repassa o relatório ao app com `fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body })`, com teto de 1.200 ms (`FETCH_TIMEOUT_MS`);
    - acrescenta `tabId` (de `sender.tab.id`);
    - devolve a resposta ao content script;
    - grava o estado da ponte em `chrome.storage.session` (`{ reachable: bool, atMs }`) a cada resposta ou erro, porque o service worker do MV3 dorme e perde o que está em memória;
    - injeta nas abas abertas ao instalar ou atualizar (`injectContentScript` por `chrome.scripting.executeScript`, sem o `reloadExistingYoutubeTabs`);
  - `extension/options.{html,js}`: o interruptor "Letra no vídeo", lido e mudado no app por `/v1/preferences` (pelo service worker), sem cópia na extensão e desabilitado com o Linea fechado; a opção das legendas (`chrome.storage.sync`) e o estado da ponte, lido do `chrome.storage.session`: "Linea conectado" se `reachable` e `atMs` tem ≤ 5 s; senão "Linea não encontrado: abra o app" (sem registro também);
  - `extension/_locales/{pt_BR,en}/messages.json`, `extension/icons/` (os 4 PNGs do antigo);
  - `extension/tests/{content.test.js,background.test.js,manifest.test.js}` e `extension/tests/helpers/bun-timer-compat.mjs` (de `__test-helpers__/bun-timer-compat.mjs`);
  - `scripts/extension/pack.ts`: o zip das lojas, só com os arquivos do manifesto (sem `tests/`), com a versão do `package.json` e o `manifest.json` **sem o campo `key`** (Global Constraints, `EXTENSION_ORIGINS`). O `extension/manifest.json` do repo continua com o `key`, para o id de dev.
- **Modify:**
  - `AGENTS.md` (layout: `extension/`). O `bun test` já acha `extension/tests/*.test.js` sozinho (não há `bunfig.toml` no repo);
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
    - `includes the current YouTube video id …` e `ignores stale YouTube player responses for a previous SPA video` (o id e a duração). Os de título e artista não vêm (`includes YouTube artist metadata …`, `prefers mediaSession artist over videoDetails author …`, os dois `drops a STALE videoDetails …`, `reads YouTube artist metadata from the player response`, `normalizes YouTube channel artist suffixes …`, `prefers visible YouTube watch metadata after playlist navigation`): todos testam a escolha ou a normalização de título e artista a partir do `videoDetails` ou do DOM, que o relatório novo não faz;
    - `coalesces scheduler bursts into one report`, `detects video geometry changes without waiting for the sync heartbeat`, `uses a short animation-frame burst for geometry changes`;
    - `does not report YouTube home hover previews as active video bounds`;
    - `reports YouTube Music playback even when there is no attachable video rectangle`, `uses YouTube Music page media state when playback keeps the root URL`, `reports YouTube Music playback from a zero-size media element`;
    - `skips reports while a fetch is already in flight`, `clears reporting intervals and listeners on pagehide …`;
    - os 3 de `ytInitialPlayerResponse` × script.

    Onde o nome antigo cita "bounds", o teste novo fala em relatório e geometria crua.
  - **Portados de `background.test.js`:** os do repasse ao app, com o relatório no lugar dos "bounds": `forwards video bounds messages to the native companion server`, `ignores unknown runtime messages`, `forwards the app's accept verdict and status for bounds responses`, `forwards a rejected snapshot as accepted:false while the app stays reachable` e `reports ok:false only when the app is unreachable`.
    - Não vêm: os dois de abas (`background.test.js:365-393`), que testam o `chrome.tabs.reload` que sai (no lugar, os testes novos de injeção abaixo); o do heartbeat; e os do controle de mídia e do motor (`media-control`, comandos drenados, `nextVideo`, payloads do mundo MAIN).
  - **Novos:**
    - `every_content_script_loads_and_builds_a_report`: carrega os arquivos na ordem do `manifest.json` e monta um relatório com todos os campos, sem exceção (Review Focus 8);
    - `the_report_sends_the_raw_media_session_metadata`: com `mediaSession.metadata = { title: "Olivia Rodrigo - drivers license (Official Video)", artist: "OliviaRodrigoVEVO" }` e um `videoDetails` com outro título e autor, o relatório leva exatamente os dois do `mediaSession`;
    - `no_media_session_no_title`: sem `mediaSession.metadata`, `sessionTitle` e `sessionArtist` vão `null`, mesmo com `videoDetails` e título no DOM;
    - `an_ad_is_reported_not_skipped`: com `ad-showing` e a mídia do anúncio, sai um relatório com `ad: true`;
    - `install_injects_into_open_youtube_tabs`: no `onInstalled` (`install` e `update`), o `chrome.scripting.executeScript` é chamado para cada aba do YouTube e do YouTube Music aberta, com os arquivos do manifesto na ordem, e `chrome.tabs.reload` nunca;
    - `chrome_update_injects_nothing`: no `onInstalled` com `reason: "chrome_update"`, nenhuma injeção;
    - `the_bridge_status_survives_the_worker`: a resposta grava `{ reachable, atMs }` no `chrome.storage.session`; o `options.js` mostra "conectado" com o registro de ≤ 5 s e "não encontrado" com um mais velho ou sem registro;
    - `the_report_has_raw_css_numbers`: nenhum campo multiplicado pelo DPR;
    - `the_report_never_carries_the_url_or_artwork`;
    - `background_posts_json_with_the_tab_id`: `Content-Type: application/json`, corpo com `tabId`, para `http://127.0.0.1:17931/v1/report`;
    - `captions_follow_only_the_reply`: `hideCaptions: true` põe o `<style>`; `false`, erro de rede ou sem resposta o tiram;
    - `the_attach_switch_is_the_apps`: a página mostra o que o app responde, muda por ele, nunca grava em `chrome.storage` e fica desabilitada sem resposta;
    - `no_control_listener_exists`: nenhum `chrome.runtime.onMessage` aceita outro tipo além do relatório e da preferência, e a preferência só da página da extensão (`sender.tab` ausente);
    - `the_page_world_never_patches_fetch`: depois de carregar `page-state.js`, `window.fetch` e `XMLHttpRequest.prototype.open` são os originais.
  - **`manifest.test.js`:**
    - `permissions_are_exactly_the_allowed_ones`;
    - `hosts_are_only_youtube_and_the_bridge`;
    - `every_script_in_the_manifest_exists_and_has_its_origin_header` (transplantados) ou nenhum (novos);
    - `the_key_gives_the_dev_id` (o mesmo cálculo do `extension_id_from_key` da Task 2, em JS);
    - `the_store_zip_has_no_key` (`scripts/extension/pack.test.ts`): o `manifest.json` de dentro do zip não tem `key` e, fora isso, é igual ao do repo;
    - `both_locales_have_every_message`.
- [ ] **Step 2:** `bun test extension` falha.
- [ ] **Step 3: Implementar.** Gerar o par de chaves de dev (`openssl genrsa 2048`); só a pública vai para o `key`, e a privada é descartada (o id de dev só depende da pública). Essa chave vale até o dono mandar o primeiro rascunho à Chrome Web Store (Task 8, Step 5).
- [ ] **Step 4: Verificar.**
  - `bun test` passa.
  - `bun scripts/extension/pack.ts` gera o zip; a lista de arquivos dele é exatamente a do manifesto mais `_locales` e `icons`, e o manifesto dele não tem `key`.
  - `wc -l extension/*.js` registrado no commit (a meta é bem abaixo das ~5 mil do antigo).
- [ ] **Step 5:** commit `feat(extensão): extensão MV3 que reporta id, posição e geometria do vídeo à ponte local`.

### Task 5: A faixa colada no vídeo

> **Não começar.** Espera o aviso de quem coordena sobre os arquivos da janela. O texto abaixo é o de 14/12; o que nele não vale mais está na Emenda.

**Files:**
- **Create:**
  - `src-tauri/src/attached/{mod.rs,geometry.rs,policy.rs,window.rs,tests.rs}`;
  - `src/lib/AttachedStrip.svelte`, de `src/lib/AttachedStrip.svelte` do antigo, sem a capa desenhada (só a amostra de tinta, como lá). O que ele importa já existe aqui: `dockLineFitScale` e as constantes `DOCK_*` em `src/lib/dock.ts`, `wordPieces` em `src/lib/wordHighlight.ts`, `sampleEdgeHSB` e `glassColorForWhiteLyrics` em `src/lib/coverTint.ts`;
  - `src/lib/attached.ts`, `src/lib/attached.test.ts`: `attachedProps(view: ViewState, cover: string | null, positionMs: number): AttachedProps`, a tradução do estado da UI (`ViewState`, `state.ts:50`; o `AppState` só existe no Rust) e da capa já resolvida (o `cover` de `App.svelte:80-81`, fora do `ViewState`) para as props do `AttachedStrip` (`title`, `cover`, `currentLine`, `currentLineData`, `currentLineEndsAtMs`, `currentWordIndex`, `positionMs`, `lyricsPhase`), com a mesma linha ativa de `activeLine.ts` que as outras superfícies usam.
- **Modify:**
  - `src-tauri/src/{lib.rs,app_state.rs,window.rs}`;
  - `src/App.svelte`, `src/lib/{surface.ts,surface.test.ts,state.ts,state.test.ts,i18n.ts,fixtures.ts}`;
  - `scripts/snapshots.ts`: fixtures `attached-dark` (capa escura), `attached-light` (capa clara), `attached-words` (destaque por palavra) e `attached-loading`. Os controles do YouTube visíveis só sobem a janela no Rust (`strip_frame`), não mudam o desenho, então não têm fixture.

**Interfaces:**
- **Consumes:** `BrowserCell` (`matched`, `set_attach`) e `AttachBlocked` (Task 2).
- **Produces:**
  - `attached::geometry`:
    - `fn screen_rect(os: Os, g: &Geometry) -> Option<PhysicalRect>`: a fórmula que a Task 1 aprovou para cada SO. `None` para números fora de `−10_000..20_000` (o `is_valid_video_bounds` antigo);
    - `fn strip_frame(video: PhysicalRect, scale: f64, controls_visible: bool) -> Frame`: o `video_frame` de `shared_attached.rs` transplantado, com `ATTACHED_W`/`ATTACHED_H` de `shell_kind_core.rs`;
    - `fn visible_ratio(g: &Geometry) -> f64`: o `computeVideoVisibleRatio` antigo, agora em Rust.
  - `attached::policy`:
    - `fn attach_supported(os: Os, xdg_session_type: Option<&str>, wayland_display: Option<&str>, display: Option<&str>) -> bool`: o `x11_session_from_env` antigo no Linux; Mac e Windows conforme a Task 1;
    - `fn decide(input: AttachInput, prev: AttachState) -> AttachState`, pura:
      - `AttachInput { report: Option<BrowserReport>, lyrics_found: bool, player_owns_clock: bool, player_shown: bool, window_hidden_by_user: bool, supported: bool }`;
      - `AttachState { attached: bool, blocked: Option<AttachBlocked>, debounce: AttachedExitDebounce }`, com o `AttachBlocked` da Task 2;
      - as regras de colar das Global Constraints;
      - `window_hidden_by_user` vem da última leitura da janela `main` que o plano 5 (Task 5) mantém para o ticker de 4 Hz: `true` quando ela não é `(visível, não minimizada)`. Esses pontos a escrevem na hora: o `hide_main` (botão de fechar da UI, o "esconder" da `YouTubeSurface` e o `ctl window --hide`) e o caminho da bandeja põem `(false, false)`; o `show_main` e a bandeja ao mostrar põem `(true, false)`; o `window::hide_on_close` (`window.rs:50-56`), que o plano 5 deixa só com o ticker, passa a pô-la também, para o fechar pelo SO não esperar 250 ms. O ticker cobre o que o SO fizer por fora (minimizar). Colar nunca esconde nem minimiza a janela, então essa leitura só muda pela pessoa ou pelo SO.
  - `attached::window`:
    - `fn reconcile(window: &WebviewWindow, state: &AttachState, frame: Option<Frame>, saved: &mut Option<SavedFrame>)`;
    - `SavedFrame { position, size }`: guarda só o que dá para ler de volta. O Tauri 2.13 não tem leitor do mínimo nem do máximo da janela (só `set_min_size` e `set_max_size`, `tauri-2.13.0/src/webview/webview_window.rs:2409-2415`), e o mínimo e o máximo do compacto não devem voltar;
    - **ao colar:**
      - guarda o `SavedFrame`. Se a janela está no tamanho compacto do `nolyrics` (`COMPACT_SIZE`, o que o `App.svelte` fixa com mínimo e máximo), guarda o tamanho de antes do compacto (o `sizeBeforeCompact` de `App.svelte:167-184`), nunca o `COMPACT_SIZE` passageiro. O `App.svelte` o informa ao Rust pelo comando novo `compact_frame(before: Option<Size>)`, chamado quando aplica e quando solta o compacto;
      - tira o mínimo e o máximo (`set_min_size(None)` e `set_max_size(None)`);
      - `set_ignore_cursor_events(true)`;
      - faz a janela não receber foco (o que a Task 1 mediu por SO) e põe a moldura sem ativá-la;
      - o `visibleOnAllWorkspaces` já é da janela (`tauri.conf.json:24`) e não é tocado;
    - **ao descolar:** desfaz, na ordem inversa, só o que o colar mudou: cliques e foco voltam ao de antes; o mínimo e o máximo voltam sempre aos da janela flutuante (`set_max_size(None)` e `set_min_size(FLOATING_MIN_SIZE)`, com `FLOATING_MIN_SIZE = 320 × 54`, o `minWidth`/`minHeight` de `tauri.conf.json:19-20` e o `MIN_SIZE` de `App.svelte:123`), e só então `set_size(saved.size)` e `set_position(saved.position)`. Se a letra não estiver mais `found`, o efeito do compacto do `App.svelte` volta a valer sozinho. O `visibleOnAllWorkspaces` fica ligado.
  - **Quem chama:** a cada relatório aceito pela ponte ou pela rota `extension/report` (a faixa segue a janela do navegador sem esperar o ticker) e no ticker de 250 ms (o relatório que envelheceu descola). Nos dois:
    - primeiro `enriched.current()` (uma leitura em memória da fonte), que atualiza o `cell.matched()` com o relatório que acabou de chegar; senão o `matched()` ficaria velho até o próximo tick, a rajada de geometria não serviria e a primeira resposta diria `attached: false`;
    - depois o `decide`, pura, na própria thread; a resposta da ponte sai desse `AttachState`, sem esperar a janela;
    - e o `reconcile` vai para a thread principal por `window.run_on_main_thread` (`tauri-2.13.0/src/webview/webview_window.rs:1688`): o `ns_window()` e a `collectionBehavior` do AppKit só podem ser tocados lá, e o `tiny_http` atende em outra thread.
  - **Saída:** o `BrowserCell.set_attach(attached, blocked)` (que o hub mostra em `AppState.browser`), e a resposta da ponte (`attached`, `hide_captions`) sai do mesmo `AttachState`.
  - **UI:**
    - `surfaceFor` ganha `attached: boolean`: `youtube` (plano 5) vem primeiro, depois `attached`, depois as regras de hoje;
    - na superfície `attached`, o `App.svelte` não roda o efeito do `wantsCompact`, não grava configurações no `onResize` e não monta o `WindowControls` (a faixa não recebe clique);
    - ao entrar em `attached`, o `App.svelte` cancela o temporizador pendente do compacto (`COMPACT_DEBOUNCE_MS`, `App.svelte:190`) sem redimensionar, e esquece o `compactApplied`: quem devolve o tamanho ao descolar é o `reconcile`, com o `SavedFrame`.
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
    - `every_hide_path_blocks_the_strip_at_once`: depois de `hide_main`, do esconder da bandeja e do `hide_on_close`, a leitura dá `window_hidden_by_user` sem esperar o ticker; depois de `show_main`, não;
    - `fullscreen_is_never_attached`;
    - `detaching_restores_the_frame_and_minimum` (com uma `Surface` falsa que grava as chamadas, no molde do `Morph` antigo): posição e tamanho voltam aos de antes, o mínimo vira `FLOATING_MIN_SIZE` e o máximo `None`, antes do `set_size`;
    - `detaching_from_compact_never_clamps_to_compact`: colar com o mínimo e o máximo do compacto fixados e descolar dá o `set_size(before)` sem nenhum `set_max_size(Some(COMPACT_SIZE))` depois;
    - `the_floating_minimum_matches_the_config`: `FLOATING_MIN_SIZE` é igual ao `minWidth`/`minHeight` de `tauri.conf.json`;
    - `detaching_keeps_visible_on_all_workspaces`: nenhuma chamada a `set_visible_on_all_workspaces` ao colar nem ao descolar;
    - `attaching_clears_min_and_max`: colar com o mínimo e o máximo do compacto fixados chama `set_min_size(None)` e `set_max_size(None)` antes do `set_size(320 × 72)`;
    - `attaching_from_compact_saves_the_size_before_it`: com o `compact_frame(Some(before))` informado, o `SavedFrame` guarda `before`, não o `COMPACT_SIZE`;
    - `attaching_never_writes_settings`: o arquivo de configurações não muda;
    - `the_reply_says_hide_captions_only_when_attached_synced_and_wanted`;
    - `the_first_report_already_attaches`: com tudo pronto, o primeiro relatório aceito responde `attached: true`, sem esperar o ticker (o `current()` roda antes do `decide`).
  - **UI:**
    - `the_attached_surface_comes_after_youtube_and_before_the_rest`;
    - `the_strip_has_no_aux_line`: com romanização e tradução no `ViewState` (o `aux` do plano 6), o `AttachedStrip` não tem `.ptc__aux`;
    - `attached_skips_the_compact_and_resize_effects`;
    - `entering_attached_cancels_the_pending_compact`: o temporizador do compacto não dispara depois de entrar em `attached`;
    - `state_maps_the_browser_block`;
    - `attached_props_follow_the_active_line` (`attached.test.ts`): a linha, a palavra e o fim da linha são os de `activeLine.ts` para a mesma posição; sem linha, o título;
    - o `dockLineFitScale` e o `wordPieces` já têm testes aqui (`dock.test.ts`, `wordHighlight.test.ts`).
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4: Verificar.**
  - Os testes passam; o clippy passa; `bun run typecheck` limpo.
  - `scripts/snapshots.ts` gera as 4 capturas da faixa, lidas e medidas por mim: a linha cabe sem corte de glifo, o contraste é ≥ 4,5:1 em `attached-dark` e em `attached-light` e a altura é 72.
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
  - `crates/linea-core/src/types.rs`: o comentário de `LyricTimingQuality` (`types.rs:39-40`, "Only a trusted audio fit may promote provider timing") ganha a segunda origem confiável, a legenda curada do próprio vídeo;
  - `crates/linea-core/src/playback/{hub.rs,sync.rs}`: o upgrade pela legenda e a regra do `corrected`;
  - `crates/linea-sync/src/fetch/ytdlp.rs`: o `subtitles` no `YtDlp` e no `OnDemandYtDlp` (o que o `app_state.rs` guarda, `ytdlp.rs:366`);
  - `src-tauri/src/app_state.rs`: o `CaptionUpgrade` e o YTM no `Resolver`, com a regra do modo sem rede (Global Constraints, Testes);
  - `src-tauri/src/control/{server.rs,mod.rs,local_audio.rs}`: a rota `captions`, o `GivenCaptions` e o `CaptionSlot` (Global Constraints, Seams);
  - `AGENTS.md`: o item do `LINEA_SYNC_OFFLINE` passa a dizer que, com ele, também a legenda curada só vem da rota de controle `captions` (presa ao id do vídeo e à língua) e o YTM só roda com `LINEA_INNERTUBE_URL`;
  - `crates/linea-core/src/youtube/music.rs`: o `call` do cliente `WEB_REMIX` fica ao alcance de `lyrics::ytm`;
  - `tests/media/youtube-fake.ts`: as rotas da InnerTube do YTM (`/youtubei/v1/next` e `/youtubei/v1/browse`), servidas dos fixtures `ytm-*.json`; por padrão, sem aba de letra.

**Interfaces:**
- **Produces:**
  - `linea_core::lyrics::captions`:
    - `fn parse_json3(body: &str) -> Result<Vec<CaptionCue>, CaptionError>`, com `CaptionCue { start_ms, text }`; junta os `segs`, descarta os eventos vazios e as quebras soltas;
    - `fn captions_look_merged(doc: &LyricDocument) -> bool`, transplantado de `captions.rs` com os 3 testes dele que só olham o documento (`merged_verse_captions_are_detected`, `one_verse_per_line_captions_are_not_merged`, `a_proper_noun_here_and_there_does_not_flag_the_document`, `captions.rs:300-339` do antigo). O 4º, `merged_captions_rank_below_synced_lrclib`, usa o `tier_for_document` e os `TIER_*`, que não existem aqui, e não vem: a ordem das camadas é testada pelos testes do hub abaixo;
    - `fn document_from_cues(cues: &[CaptionCue], track: &LyricsTrackRequest) -> LyricDocument`: `source = "youtube-captions"`, `synced = true`, `timing_quality = LyricTimingQuality::Calibrated` (o tempo já é o do próprio vídeo; o documento nunca vai ao cache, então não disputa com a calibração guardada).
  - `linea_sync::fetch::subs`:
    - `fn subs_args(video_id: &str, lang: &str, dir: &Path) -> Vec<String>`: `--skip-download --write-subs --no-write-auto-subs --sub-format json3 --sub-langs <lang>,<lang>-.* --no-js-runtimes --no-warnings -o <dir>/<id>`, as mesmas bandeiras de rede do `download_args` de hoje . A língua é obrigatória: sem ela não se pede legenda;
    - `fn pick_subtitle_file(video_id: &str, lang: &str, files: &[String]) -> Option<String>`, pura (regra 1): `<id>.<lang>.json3`; senão `<id>.<lang>-orig.json3`; senão o primeiro, em ordem lexicográfica, dos `<id>.<lang>-*.json3`; senão `None`;
    - `YtDlp::subtitles(&self, video_id: &str, lang: &str) -> Result<Option<String>, FetchError>` e o mesmo método no `OnDemandYtDlp`, que provisiona o yt-dlp como o `download` (`ytdlp.rs:388`): o corpo json3 do arquivo escolhido, ou `None` sem legenda curada naquela língua;
    - o teto é o `CAPTION_BUDGET` (15 s). A chamada passa por `YtDlp::run` (a trava do binário, o processo que morre no `drop`) e pela pausa do robô: pausada, nada é pedido; uma resposta de robô marca a pausa.
  - `linea_core::lyrics::ytm`:
    - `YtmLyrics::new(YouTubeMusic)`: o cliente, a base e a versão são os da busca;
    - `impl LyricsProvider for YtmLyrics` (`name() == "ytm"`). O `fetch(&self, track)` usa o `track.video_id` (o `LyricsTrackRequest` já o tem, `types.rs:19`); sem id, `Ok(None)`. Faz duas chamadas: `POST {base}/youtubei/v1/next` (cliente `WEB_REMIX`) acha o `browseId` da aba de letra, e `POST {base}/youtubei/v1/browse` lê o texto (formato não verificado aqui; os fixtures da captura o fixam). O resultado é um `ProviderHit { exact: true }` com `source = "ytm"`, `synced = false`, linhas sem tempo;
    - sem aba de letra: `Ok(None)`;
    - formato desconhecido: `Err(ProviderError::Changed(String))`, a variante nova de `ProviderError` (hoje só `Http`, `Timeout` e `Parse`, `provider.rs:15-22`).
  - **Resolver:**
    - `Resolver::with_ytm(lrclib, netease, cache, ytm: Option<Arc<dyn LyricsProvider>>)`;
    - `ResolutionOrigin` ganha `Ytm` (`"ytm"`) e `YoutubeCaptions` (`"youtube-captions"`), em kebab-case como os de hoje;
    - com `video_id`, o YTM é perguntado junto com os outros, sob o mesmo `PROVIDER_BUDGET`, e só vale quando o LRCLIB e o NetEase dão nada. Ninguém espera por ele quando os outros têm letra (emenda de 2026-12-25: no mesmo `tokio::join!` ele atrasaria a letra dos outros);
    - o documento do YTM não passa pelo filtro de relevância nem pelo `lrclib_doc_fails_content_recall`: veio pelo id do próprio vídeo, não por busca de título;
    - uma falha do YTM (`Changed`, `Http`, `Timeout`) nunca liga o `provider_failed`: ele continua sendo `lrclib_failed || netease_failed` (`resolve.rs:127`), então o hub não fica tentando de novo por causa do YTM (`hub.rs:242`);
    - sem `video_id`, o YTM não roda;
    - só o LRCLIB continua indo para o cache, como hoje.
  - **Upgrade pela legenda** (hub):
    - `#[async_trait] trait CaptionUpgrade: Send + Sync { async fn fetch(&self, video_id: &str, found: &LyricDocument) -> Option<LyricDocument>; }`. A implementação do app tira a língua de `found` (`linea_sync::session::language_of`, `session/lang.rs:26`; o plano 6 o deixa como adaptador da regra de `linea_core::lang`, com a mesma assinatura) e chama o yt-dlp só nela; a língua desconhecida dá `None`;
    - com `LINEA_SYNC_OFFLINE=1`, a implementação do app lê só o `CaptionSlot`: dá a legenda dada só quando o `video_id` e a língua de `found` são os dela, e `None` em todo o resto, sem chamar o yt-dlp;
    - `HubOptions` ganha `captions: Option<Arc<dyn CaptionUpgrade>>`;
    - `Current` ganha `captions_requested: bool`. O hub chama `fetch` uma vez por `epoch`, sob `CAPTION_BUDGET`, no primeiro momento em que a letra está `found`, o `video_id` é conhecido e a sincronia não está `corrected`: no fim da resolução (o id veio da fonte) ou no `tick()` do enriquecimento (o id chegou depois do `found`);
    - a resposta aplica a regra das Global Constraints: antes do `corrected`, troca o documento, põe `lyrics.origin = YoutubeCaptions`, para a sessão e põe `lyrics.sync = None` (senão o estado ficaria preso no último `FindingAudio`/`Transcribing`); depois do `corrected`, é descartada;
    - `LyricsState` (`hub.rs:30-38`) mostra `origin` e não ganha outro campo.

- [ ] **Step 1: Testes que falham:**
  - `json3_cues_become_synced_lines`;
  - os 3 testes de `captions_look_merged` transplantados, mais `merged_captions_are_not_used` no hub;
  - `lrclib_shows_first_and_the_caption_upgrades_it`: o LRCLIB falso responde em 300 ms e a legenda em 2 s; o estado mostra o LRCLIB antes de 1 s e a legenda depois, no mesmo `epoch`, sem passar por `loading`;
  - `a_caption_before_corrected_replaces_and_stops_the_sync`: a sessão para, `lyrics.origin == "youtube-captions"` e `lyrics.sync == None`;
  - `the_subtitle_file_rule_is_fixed`: `pick_subtitle_file` com `{en, en-orig, en-US}`, `{en-orig, en-US}`, `{en-GB, en-US}` e `{pt}` dá `en`, `en-orig`, `en-GB` e `None`;
  - `the_offline_captions_never_run_ytdlp` (`app_state.rs`): com `LINEA_SYNC_OFFLINE=1` e sem legenda dada, o `CaptionUpgrade` dá `None` e nenhum processo do yt-dlp roda;
  - `the_offline_captions_serve_only_their_video` (`app_state.rs`): com a legenda dada para `lineaextcc1` em `en`, o `CaptionUpgrade` a dá para `lineaextcc1` com letra em inglês, e `None` para `lineaext001` e para `lineaextcc1` com letra em coreano;
  - `given_captions_refuse_a_bad_video_id` (`control/mod.rs`): `GivenCaptions::for_video` com `"../x"` dá `None`, e a rota responde 400;
  - `an_id_after_found_still_asks_for_captions`: a letra fica `found` sem id; o id chega pelo enriquecimento; o `CaptionUpgrade` é chamado uma vez, com o id, e a legenda troca o documento;
  - `a_caption_stays_with_its_recording`: a legenda do clipe não dá tempo à música quando o player vira para ela sem mapa, e volta com o clipe;
  - `paused_downloads_ask_for_no_caption` e `a_robot_answer_to_a_caption_pauses_the_downloads` (yt-dlp falso);
  - `captions_are_asked_once_per_epoch`: o id que vai e volta (`Some → None → Some`) não pede a legenda de novo;
  - `the_offline_ytm_never_leaves_the_machine` (`app_state.rs`): com `LINEA_SYNC_OFFLINE=1` e sem `LINEA_INNERTUBE_URL`, o `Resolver` é montado sem YTM;
  - `a_ytm_failure_never_retries`: com o LRCLIB e o NetEase dando nada sem erro e o YTM dando `Changed`, `provider_failed == false`;
  - `ytm_skips_the_title_recall`: um documento do YTM cujo texto não cita o título passa;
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
  - `tests/media/fixtures/sync-fixture.words.json`: as palavras da fixture da sincronia, gravadas pelo `make-sync-fixture.sh` e versionadas ao lado do `sync-fixture.m4a` e do `sync-fixture.lrc`;
  - `.github/workflows/extension.yml`: `extension-linux` (`run-linux.sh`), `extension-macos` (`macos-15`) e `extension-windows` (`windows-2025`), com o Chrome for Testing do cache e a extensão de `extension/`. Em todos:
    - `LINEA_E2E_EXTENSION=1`, `LINEA_YTMUSIC_URL=http://127.0.0.1:17915` (a página falsa, para `the_player_owns_the_clock_and_the_extension_is_ignored`), `LINEA_LRCLIB_URL` e `LINEA_NETEASE_URL` em `http://127.0.0.1:17910` e `LINEA_INNERTUBE_URL=http://127.0.0.1:17914`;
    - cada job cria o `dist/` antes de compilar (`bun install --frozen-lockfile && bun run build`, como o `ci.yml`);
    - `extension-macos` compila o `mediaremote-adapter` por `scripts/macos/build-mediaremote-adapter.sh` e exporta `LINEA_MEDIAREMOTE_DIR`, como o `media.yml` e o `embed-gate.yml` do plano 5 (sem isso não há fonte `mediaremote:`).
- **Modify:**
  - `scripts/headless/run-linux.sh`: o Chrome do teste roda no mesmo `dbus-run-session` do app (o MPRIS do Chrome precisa estar no barramento que o app lê), com a sessão X11 do Xvfb e o `openbox` da Task 1;
  - `scripts/run-app.ts` (do plano 5): também sobe o Chrome for Testing com a extensão, quando o teste pede;
  - `tests/extension/watch-fake.ts`: o modo anúncio com o comportamento que a Task 1 mediu;
  - `scripts/fixtures/make-sync-fixture.sh`: grava também `sync-fixture.words.json` (as palavras de cada frase nos tempos em que o script as põe, no formato `Stored` de `session/cache.rs`, com `covered = [[0, 44000]]`);
  - `tools/linea-ctl.ts`, `tools/linea-ctl.test.ts`: `linea-ctl captions VIDEO_ID LANG FILE`;
  - `tests/media/lrclib-fake.ts`: as letras de "Linea extension one" (`lineaext001`, o `sync-fixture.lrc` que o `scripts/fixtures/make-sync-fixture.sh` gera), da faixa de `lineaextad1` e da de `lineaextcc1` (que precisa de letra `found` antes de o `CaptionUpgrade` rodar);
  - `scripts/macos/capture-modes.sh`: a captura da faixa colada no Mac do CI, sem navegador: `ctl fake` com a faixa e `ctl extension report` com um relatório que casa e tem geometria (o `EnrichedSource` enriquece o `fake`, Task 2). Um relatório envelhece em 1,5 s (`BROWSER_FRESH_MS`) e a faixa descola duas leituras depois, antes dos 2,5 s de espera do `shoot` (`capture-modes.sh:25`). Então o script manda um relatório novo (com `positionAtMs` de agora) a cada 500 ms, num laço em segundo plano, enquanto captura a faixa, e espera `ctl wait --attached true` antes do `shoot`.

**Interfaces:**
- **Consumes:** tudo das Tasks 2–6; `player/audio` (plano 5) para o áudio local do vídeo; a rota `captions` (Task 6) para a legenda de `lineaextcc1`.
- **Catálogo do falso:**
  - `lineaext001`: "Linea extension one", "Linea E2E", 44 s (a duração do `sync-fixture.m4a`, `make-sync-fixture.sh:20`);
  - `lineaext002`: "Linea extension two", 40 s;
  - `lineaextad1`: 5 s de anúncio e depois 30 s;
  - `lineaextcc1`: com legenda curada dada só para ele (`ctl captions lineaextcc1 en <json3>`); os outros vídeos não têm legenda.

- [ ] **Step 1: Testes que falham.** Instância própria, com o LRCLIB e o NetEase falsos.
  - `the_extension_enriches_the_browser_track`:
    - `nowPlaying.source` é a fonte do sistema (`mpris:`, `gsmtc:` ou `mediaremote:`) e `videoId == "lineaext001"`;
    - a posição fica a ≤ 150 ms do `currentTime` do Chrome, lido por CDP;
    - o `epoch` da letra não muda quando o id chega.
  - `the_sync_takes_the_video_by_its_id`: prova que o id que a extensão trouxe chega à sessão e que ela pula a busca, sem o modelo e sem rede.
    - Antes de tocar: `player audio lineaext001 <sync-fixture.m4a>` (o `GivenAudio::for_video` do plano 5) e as palavras de `lineaext001` já no cache (`$LINEA_CACHE_DIR/sync/words/lineaext001.json`, o `sync-fixture.words.json` que o `make-sync-fixture.sh` passa a gravar, no formato `Stored` de `session/cache.rs`, cobrindo os 44 s).
    - Com o id, a sessão acha o vídeo por `known(id)`, lê as palavras completas e chega a `corrected` sem `prepare()` (sem baixar modelo nem CrispASR) e sem `download` (`session/mod.rs:230-252`).
    - Sem o id, ela iria a `find`, e o `LocalAudio::find` com um `GivenAudio` de vídeo dá `None` (`control/local_audio.rs:78-83`): a sessão terminaria em `unavailable("no-equivalent")`. Então `corrected` só acontece pelo id.
    - O teste confere `lyrics.sync.status == "corrected"` em ≤ 5 s desde o id e, no fim, que o yt-dlp nunca rodou (`LINEA_SYNC_OFFLINE=1`).
  - `without_the_id_the_sync_has_no_equivalent`: a mesma faixa e o mesmo áudio dado, com a extensão sem relatório; a sessão termina em `unavailable("no-equivalent")`.
  - `the_strip_attaches_to_the_video`:
    - **Linux (X11 do Xvfb) e Windows:** `data-surface="attached"`, `state.browser.attached == true` e a janela, lida pelo `GET window` (`x`, `y`, `outerHeight`, Task 3), a ≤ 8 px da esquerda e da base do vídeo calculadas pela captura;
    - **Mac:** a mesma conferência, se a Task 1 aprovou.
  - `the_strip_leaves_when_the_browser_loses_focus`: o CDP abre e ativa outra janela do Chrome. A faixa descola em ≤ 1 s e a janela volta à posição e ao tamanho de antes (o `GET window` antes de colar e depois de descolar dá os mesmos `x`, `y`, `width` e `height`).
  - `attaching_keeps_the_browser_focused`: depois de colar, `document.hasFocus()` da aba continua verdadeiro e `state.browser.attached` não muda, amostrados a cada 100 ms por 3 s.
  - `the_strip_leaves_when_the_tab_hides`: outra aba ativada pelo CDP.
  - `two_tabs_only_the_matching_one_enriches`: `lineaext002` tocando mudo numa 2ª aba, sem ser a faixa do sistema, nunca dá o id dele.
  - `spa_navigation_never_mixes_videos`: depois de `pushState` para `lineaext002`, nenhum estado traz o título de um com o id do outro, amostrado a cada 100 ms por 3 s.
  - `an_ad_freezes_the_lyrics`: durante os 5 s de `lineaextad1`, a linha ativa é nula e a posição não anda.
  - `curated_captions_upgrade_the_lyrics_and_stop_the_sync`: em `lineaextcc1`, com `ctl captions lineaextcc1 en <json3>` dado antes, a letra do LRCLIB falso aparece primeiro e depois vira `lyrics.origin == "youtube-captions"`, com `lyrics.sync == null`. A sessão de `lineaextcc1` não tem áudio dado e termina cedo; a parada de uma sessão viva é provada no hub (`a_caption_before_corrected_replaces_and_stops_the_sync`, Task 6).
  - `captions_are_hidden_only_while_attached`: o `<style>` de esconder existe na página só com `state.browser.attached`.
  - `the_player_owns_the_clock_and_the_extension_is_ignored`: com o player do Linea tocando (a página falsa), o relatório do navegador não muda o `nowPlaying` e nada cola.
  - `without_the_app_the_extension_stays_quiet`: com o app fechado, a página não tem erro no console além do `fetch` recusado, e as legendas não são escondidas.
  - `a_page_cannot_reach_the_bridge`: um `fetch` com JSON feito pela página falsa dá erro de CORS, e o `cell` não muda.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar** o que faltar no arnês.
- [ ] **Step 4: Verificar.**
  - Na máquina Linux de testes: `extension.e2e.test.ts` passa 15/15, e os e2e de hoje continuam verdes.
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
  - `.github/workflows/extension.yml`: um job que gera o zip (`pack.ts`) e o publica como artefato a cada push na `main`, mais o job manual do teste real, que em `macos-15` e `windows-2025` também publica o exemplo `transcribe`, o `first.wav` e, no Mac, o CrispASR Metal (Step 1);
  - `scripts/run-app.ts` (do plano 5): com `LINEA_E2E_RUNTIME_DIR`, liga `models/` e `bin/` dele no cache novo, e repassa um `LINEA_SYNC_OFFLINE=0` dado em vez de forçar `1`;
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
  - Como o `sync.e2e`, o modelo e o CrispASR são baixados antes e à parte, num `LINEA_E2E_RUNTIME_DIR`, e a partida do app não conta no tempo. O teste só roda com `LINEA_E2E_YOUTUBE=1`, nunca no CI comum. Por SO:
    - **Linux:** o `scripts/headless/provision-sync-runtime.sh`, pelo `run-linux.sh`, com `LINEA_E2E_SYNC=1` e `LINEA_E2E_RUNTIME_DIR` (o plano 6 faz o `run-linux.sh` só provisionar a sincronia com os dois). O script é só do Linux: mede o tempo com `date +%s%3N` (do GNU), chama o exemplo sem `.exe` e lê o `models/backend.json`, que no Mac não existe (`provision-sync-runtime.sh:11,15,21,27-28`);
    - **Mac e Windows:** o aquecimento é uma rodada do exemplo `transcribe` com o `LINEA_CACHE_DIR` apontado para o `LINEA_E2E_RUNTIME_DIR`: `LINEA_CACHE_DIR=<dir> transcribe first.wav en`. O exemplo baixa e confere o modelo (`ensure_model`), sobe o servidor como o app (`start_for_machine`) e imprime ele mesmo os tempos ("server ready in", "transcribed in"), sem `date` (`crates/linea-sync/examples/transcribe.rs`). No Windows ele baixa o CrispASR da release para `<dir>/bin` e grava o `models/backend.json`; no Mac não há `backend.json`, e o CrispASR é o Metal de `scripts/macos/build-crispasr.sh` em `LINEA_CRISPASR_BIN` (sem ele, `ensure_crispasr` dá `NoMacBinary`, `asr/provision.rs:52-55`);
    - o binário do `transcribe`, o CrispASR Metal e o `first.wav` (os 6 primeiros segundos de `sync-fixture.m4a` a 16 kHz mono, feitos com `ffmpeg` como o script do Linux faz) vêm de artefatos do job manual do `extension.yml` em `macos-15` e `windows-2025`: sem cargo nem ffmpeg no Mac do dono;
    - depois, o `scripts/run-app.ts` sobe o app com `LINEA_SYNC_OFFLINE=0` e liga `models/` e `bin/` do `LINEA_E2E_RUNTIME_DIR` no cache novo, como o `run-linux.sh:43-47` faz (no Windows, por junção de diretório, que não pede privilégio de administrador).
- [ ] **Step 2: Rodar** no PC Linux de testes (Xvfb, sem som) e, pelo `scripts/run-app.ts`, no Mac do dono e na VM Windows. Registrar, por SO:
  - o tempo do id e da faixa colada;
  - o erro da posição;
  - a camada de letra.
- [ ] **Step 3: Pacote.**
  - O `extension/` sem compactação, carregado no Chrome for Testing e no Edge (VM Windows), tem o id de dev (`extension_id_from_key` do `key`).
  - O zip do CI não tem `key` no manifesto, e o resto do manifesto é igual ao do repo (`the_store_zip_has_no_key`).
  - Os textos da loja e o `PRIVACY.md` ficam prontos para o dono enviar.
- [ ] **Step 4: Mandar ao dono:**
  - as capturas e um vídeo da faixa colada gravados na tela virtual (Linux) e no Mac do CI, já lidos e medidos por mim;
  - o zip;
  - os textos da loja.

  Ele julga a beleza e publica nas lojas com a conta dele (Decisão 3). O merge espera o OK dele (spec 7.4).
- [ ] **Step 5: Depois do envio do dono:**
  - **Chrome Web Store:** depois do primeiro envio, ainda em rascunho, o dono copia a chave pública da aba "Package" do painel; ela substitui a de dev no `key` do `extension/manifest.json`, e o id do Chrome em `EXTENSION_ORIGINS` passa a ser o da loja (um id só para dev e loja; https://developer.chrome.com/docs/extensions/reference/manifest/key). O `the_allowlist_has_the_manifest_key_id` continua passando, agora com o id da loja;
  - **Edge Add-ons:** o id que a loja dá entra em `EXTENSION_ORIGINS`;
  - o link das lojas entra no estado `idle`, e o teste `the_allowlist_has_the_store_ids` passa (a lista tem exatamente o id do `key` e o do Edge).
- [ ] **Step 6:** commit `docs(extensão): YouTube real nos três sistemas, pacote e textos da loja`.

---

## Decisões do dono

As nove foram decididas pelo dono em 2026-12-14, como recomendadas.

1. **Como a letra vai para o vídeo.** Decidida pelo dono em 2026-12-14.
   - A janela do Linea vira a faixa por cima do vídeo (spec 4.2 e 7.2: "geometria do vídeo" e `overlay/`). Reusa a UI Svelte, a sincronia e, depois, a tradução, sem duplicar nada.
   - **Automática, com o interruptor na bandeja e na página da extensão, sem botão na janela.** Decidida pelo dono em 2026-12-24 (Emenda, ponto 3): a preferência é do app, lembrada, e a página da extensão a lê e muda pelo app.
   - **A faixa só com o navegador em foco** (`pageVisible` e `windowFocused`). Quem assiste num segundo monitor enquanto digita em outro app vê a letra na janela flutuante, não no vídeo. Colar sem foco faria a faixa, que fica sempre por cima, boiar sobre o app da pessoa quando ele cobre o navegador, e a extensão não tem como saber disso.
   - **No Wayland não há faixa** (o compositor não deixa posicionar janela). A janela flutuante segue normal, com `attach_blocked: "platform"` e uma linha no README.
   - **Em tela cheia não há faixa, igual nos três sistemas** (decidido em 2026-12-25, com os números do portão: ela só aparecia no Windows). A janela flutuante segue como sempre.
   - **Gatilho:** o portão (Task 1, Steps 3 e 4) decide se a faixa colada aguenta. Se reprovar, o plano para e o ponto volta ao dono com os números.
2. **Navegadores no beta.** Decidida pelo dono em 2026-12-14.
   - Chrome e Edge: o mesmo pacote MV3, e só o id da loja do Edge entra na lista.
   - Firefox e Safari ficam fora deste plano (Global Constraints, "Fora deste plano").
3. **Publicação.** Decidida pelo dono em 2026-12-14.
   - Chrome Web Store (conta de US$ 5, spec 8, item 8) e Edge Add-ons (grátis), publicadas pelo dono com o zip e os textos da Task 8.
   - O zip das lojas vai sem `key`. No primeiro envio à Chrome Web Store, ainda em rascunho, o dono copia a chave pública do painel para o `key` de dev (Task 8, Step 5), o caminho documentado pelo Chrome para o id de dev ser o da loja. O Edge dá um id próprio, que entra como segundo id da lista.
   - Custos aceitos: revisão de dias, a política de privacidade (`PRIVACY.md`) e a justificativa de cada permissão.
4. **Canal extensão ↔ app, porta e id.** Decidida pelo dono em 2026-12-14.
   - **A porta mudou de 47731 para 17931 em 2026-12-24**, por conserto técnico: 47731 está na faixa que o Linux dá às conexões de saída (32768 a 60999), então outra conexão podia ocupá-la e deixar a extensão muda; o `scripts/ports.test.ts` a reprova; e o app e a extensão antigos já a usam. Para quem usa, nada muda.
   - HTTP local em `127.0.0.1:17931` fixa, com origem exata, `Host`, só JSON, corpo limitado, preflight com o cabeçalho de rede local e resposta sem estado. Zero instalação além da extensão.
   - **Ids na lista: dois, no máximo.** O do Chrome vem da chave pública no `key` do `extension/manifest.json`: primeiro uma chave gerada aqui, depois a do painel da Chrome Web Store. O do Edge é o que a loja do Edge der. A regra do id a partir da chave é conferida na Task 1 contra o que o Chrome mostra.
   - Custos aceitos: um processo local do mesmo usuário consegue fingir ser a extensão (fora do modelo de ameaça, documentado); dois apps de dev na mesma máquina não têm extensão os dois (o segundo diz `port-busy`).
   - **Gatilho:** se o portão (Task 1, Step 2) mostrar pedido de permissão de rede local, o ponto volta ao dono com os números.
5. **Permissões.** Decidida pelo dono em 2026-12-14.
   - `storage` e `scripting`, mais os hosts `www.youtube.com`, `music.youtube.com` e `127.0.0.1:17931`. O `scripting` só injeta nas abas já abertas ao instalar ou atualizar.
6. **Legendas.** Decidida pelo dono em 2026-12-14.
   - A legenda curada vem do yt-dlp no app, pelo id do vídeo (o mesmo yt-dlp fixado da sincronia).
   - Ela entra como upgrade depois do `found`, só na língua da letra encontrada.
   - A legenda automática não entra. É um desvio aceito da spec 4.4, item 2 ("a legenda automática calibra primeiro, sem baixar nada"): fica uma fonte só de calibração (o ASR), a extensão não captura o PO token nem clica no CC, e a regra vale também para o player do plano 5.
   - **Gatilho:** se o portão (Task 1, Step 6) reprovar o yt-dlp para as curadas, o ponto volta ao dono com os números.
7. **Esconder as legendas do YouTube enquanto a letra está no vídeo.** Decidida pelo dono em 2026-12-14.
   - Ligado por padrão, com a opção na página da extensão, e só com a faixa colada e a letra sincronizada.
8. **Letra do YouTube Music pela InnerTube.** Decidida pelo dono em 2026-12-14.
   - Entra como a última camada (spec 4.3), com o risco jurídico aceito: é letra licenciada pelo YouTube a terceiros, a mesma classe de risco da busca do plano 5 (decisão 6 de lá).
9. **Linha auxiliar na faixa colada.** Decidida pelo dono em 2026-12-14.
   - A faixa colada não mostra a romanização nem a tradução: fica igual à Barra ("Nada na Barra", decisão 8 do plano 6), uma linha só em 72 px.

O YouTube real roda onde o plano 5 decidiu (decisão 8 de lá): o PC Linux de testes, o Mac do dono uma vez por medição e a VM Windows.
