# Fase 1, plano 5: player oficial do YouTube (busca, fila e letra ao lado)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a pessoa busca clipes e músicas do YouTube dentro do Linea, monta uma fila local e toca no player oficial embutido (IFrame Player API). O player é um **modo da janela flutuante** (decisão do dono, 2026-12-08): no modo YouTube, a janela mostra o vídeo e, ao lado ou embaixo, a letra sincronizada, a fila e a busca. Enquanto toca, esse player é o dono do relógio, e a sincronia por áudio usa o próprio vídeo, sem buscar faixa equivalente.

**Architecture:**
- **Uma janela só, a `main`.** O modo YouTube é uma superfície a mais (`youtube`), ao lado de `idle`, `column`, `wide`, `bar` e `nolyrics`.
  - Quem decide se o modo está aberto é o Rust (`PlayerState.shown`). A UI mostra a superfície `youtube` quando o estado diz `shown`.
  - Ao entrar no modo, a janela cresce para o tamanho do player (padrão 960 × 600, mínimo 480 × 520). Ao sair, volta ao tamanho de antes.
  - Na superfície `youtube` não há vidro, lente, scrim nem área de arrastar sobre o vídeo. A faixa de cima (arrastar e botões) fica fora do retângulo do vídeo.
- **Origem do vídeo: um quadro intermediário por `http://localhost`.**
  - O spike mediu que o YouTube dá erro 153 em 32 de 32 vídeos quando o pai direto do iframe está no esquema `tauri://` (falta Referer), e toca 32 de 32 por `http://localhost`.
  - A janela `main` continua na origem própria do Tauri (`tauri://localhost` no Mac e no Linux, `http://tauri.localhost` no Windows), com a CSP e as permissões de hoje. Nenhum comando do app passa a vir de origem remota.
  - Dentro da superfície `youtube`, a `main` emoldura uma página mínima, `http://localhost:<porta>/yt-frame.html`, e é essa página que cria o `YT.Player`. O YouTube recebe o Referer dela.
  - Essa página é servida por um servidor HTTP próprio e mínimo no Rust (`tiny_http`, que o build `control` já usa), com duas ou três rotas fixas, os cabeçalhos escritos à mão e a porta presa desde o bind em `127.0.0.1:0` até o fim do app.
  - A página do quadro não tem IPC. Ela fala só com a janela pai, por `postMessage`, e os dois lados conferem a origem exata do outro.
  - Ninguém mediu esse encaixe ainda (pai `tauri://` → quadro `http://localhost` → YouTube). Por isso ele é o portão da Task 1, nos três webviews.
- **Núcleo (`linea-core`):**
  - `player/`: a fila (pura) e o `YouTubePlayer`, que é um `NowPlayingSource` alimentado pelos relatórios do quadro e que manda comandos para ele.
  - ~~`youtube/`: a busca. Sem chave, pela InnerTube; com a chave da API oficial nas configurações, pela YouTube Data API v3.~~ (Como foi feito: `youtube/` tem as duas buscas da emenda de 2026-12-15, a do YouTube Music para a 🔍 e a de vídeos do YouTube para a sincronia, sem chave; a Data API saiu.)
  - `SourceRouter`: ganha o player, com a ordem fake > player tocando > sistema tocando > player pausado > sistema.
- **Id do vídeo de ponta a ponta:**
  - `NowPlaying.video_id` entra na chave da faixa e no pedido de letra, e o cache de letra passa a usar a chave `youtube-video::<id>` que já existe (com o prefixo de versão de hoje, `v4::`).
  - Também entra no pedido de sincronia: a sessão usa esse id e pula a busca da faixa equivalente (spec 4.4: "Vídeo do YouTube: baixa o próprio vídeo").
- **Caminho dos dados:**
  - **Quadro → Rust:** o quadro manda à janela pai um retrato do player a cada evento e a cada 250 ms; a pai converte (`toReport`) e chama `player_report`.
  - **Rust → quadro:** o evento `linea://player-command`, emitido só para a janela `main`; a pai repassa ao quadro por `postMessage`.
  - **Quadro pronto:** o quadro avisa a pai quando o `YT.Player` dispara `onReady`; a pai chama `player_frame_ready`. Antes disso, o Rust guarda o último `Load` e não manda nada.
  - **Estado:** a fila e o status do player entram no `AppState`, de modo que a UI e a CLI leem um estado só.

**Tech Stack:** Rust (tokio, reqwest, serde, tiny_http), Tauri 2.13 com `tauri-plugin-opener`, Svelte 5, TypeScript, YouTube IFrame Player API, InnerTube (`youtubei/v1/search`, os clientes `WEB_REMIX` e `WEB`), ~~YouTube Data API v3 (opcional)~~ (saiu em 2026-12-15), bun para e2e.

**Spec:** `docs/specs/2026-12-05-linea-revival-design.md`.
- **Escopo:** seção 4.5.
- **Também valem:**
  - 2, item 6;
  - 3;
  - 4.1 ("Or let Linea play" só para o YouTube);
  - 4.2 (regra de escolha do relógio) e 4.4 (sincronia);
  - 5.1, item 6 (o portão);
  - 7.3, 7.4;
  - 8, itens 15 e 16.

**Números do spike:** `docs/spikes/sync-gate/results/embed.md` e `docs/spikes/sync-gate/RESULTS.md` (condição 3 da Fase 1: localhost, codecs do GStreamer, WKWebView e WebView2 não medidos; tela anti-bot do YouTube observada nas máquinas do GitHub, `RESULTS.md`, item 115).

**Regras do YouTube** citadas abaixo: "YouTube API Services: Required Minimum Functionality" (`developers.google.com/youtube/terms/required-minimum-functionality`) ~~e, para a chave da pessoa, as "YouTube API Services Developer Policies" (guarda de dados por no máximo 30 dias)~~ (a chave saiu em 2026-12-15).

## Global Constraints

- **Emenda de 2026-12-15** (decisões do dono depois da Task 9, no PR #10; onde o resto do plano diz outra coisa, vale esta emenda, e os itens superados estão riscados no lugar):
  - **A 🔍 busca sempre no YouTube Music, só músicas e vídeos** (`crates/linea-core/src/youtube/music.rs`: `youtubei/v1/search` com o cliente `WEB_REMIX`, sem chave, e depois `music/get_queue`, que dá título, artistas, duração e miniatura dos ids mantidos; a ordem é a do YouTube Music). Motivo medido no teste ao vivo do dono: a busca WEB deslogada devolve 0 resultados para uma consulta com restrição de idade, e o YouTube Music devolve a música. O resultado guarda os artistas da linha de crédito, um por um (`SearchResult::artists`, que a sessão própria do webview usa até o primeiro relatório do player).
  - **A opção da chave da Data API saiu inteira:** a configuração (`KeySettings` e o ⚙, que só guardava a chave), o buscador `DataApi`, `searcher_for`, a guarda de 30 dias (`fetched_at_ms`, `expire`), `ItemSource::DataApi`, a rota `player/key`, o `player key` da CLI e o seam `LINEA_DATA_API_URL`. Um build antigo deixado para trás: a chave salva em `youtube-api-key` é apagada na partida, sem ir para o log; um item `data-api` do `queue.json` antigo é lido como item do player só com o id (`Queue::from_json`), e o player preenche o resto ao tocar.
  - **A sincronia busca na busca de vídeos do YouTube** (`youtube/videos.rs`: o cliente `WEB`, filtro "Vídeo", uma chamada), escolhida por medição: ela acha o upload exato que toca, com a duração e a introdução dele, que o YouTube Music deixa fora (WEB 6 de 6, YouTube Music 0 de 4). São duas decisões, cada uma com o seu buscador (regra 1): a 🔍 responde "qual música a pessoa quer"; a sincronia, "qual vídeo está tocando". O `SearchedAudio` (`crates/linea-sync/src/fetch/searched.rs`) junta essa busca, `pick_equivalent` e o download do yt-dlp; a busca do próprio yt-dlp (`ytsearch`) saiu.
  - **A barra antiga volta na janela comum** (✕ e — sobre a coluna da capa; o "dock" numa bolha; a 🔍): a 🔍 abre a busca no retângulo da letra, e escolher um resultado chama `player_choose`, que pausa o player do sistema e toca o vídeo no modo YouTube.
  - **A pílula "Sincronizando com o áudio…"** (`src/lib/syncPill.ts`), com o passo da sincronia ("procurando o vídeo", "baixando", "preparando o modelo N%", "ouvindo"), sobre letra sem tempo; sem sincronia andando, ela diz que a letra não tem tempo. Na janela comum aparece só sobre letra sem tempo; no modo YouTube fica no pé da coluna da letra.
  - **A faixa que some da fonte:** a regra de 60 s no hub (`TRACK_GONE_AFTER_MS`, uma faixa sumida por até 60 s mantinha a sessão) saiu na revisão final, e o leitor de cada sistema ficou dono da presença do player, com uma regra só (`crates/linea-media/src/presence.rs`): um player está presente enquanto o sistema o lista (`ListNames` no Linux, `GetSessions` no Windows), e uma leitura sem resposta vale a última resposta dele (o mesmo para a listagem inteira sem resposta: a última listagem fica). A causa medida: um player MPRIS listado que não respondia o `GetAll` em 200 ms sob carga era lido como "nada tocando" (visto no log do leitor, um sumiço de 1 s; o de 44 s, num build sem esse log, é compatível com a mesma causa, sob carga de 26 a 53). No Mac e no Windows o registro também tem sumiços: o re-detect do epoch 1 para o 3 que reiniciou a sincronia no meio da transcrição, e a lacuna de ~37 s no Mac do dono, inferida como uma segunda sessão (Task 10). O MediaRemote do Mac não lista nada e só manda mudanças, então o `Latest` dele (`Latest::event_driven`) é o dono: um relatório vazio enquanto o processo do app dono da faixa ainda roda é uma piscada e segura a faixa pausada onde o relógio estava; depois que esse app fechou, a faixa sai na hora (a regra é `mediaremote::blank`, conferida de novo a cada 250 ms enquanto a piscada é segurada, porque um app pode limpar o que toca um instante antes de o processo sair); o adapter parado (reiniciando em 1, 2, 4 e 8 s) a segura como estava; a mesma faixa voltando mantém o epoch, outra faixa troca na hora. O limite é um só, `QUIET_LIMIT_MS` (30 s): sem resposta por esse tempo, um player listado passa a ler como pausado no relógio do limite (nunca além da duração), e assim outro player que toca pega o relógio; uma listagem sem resposta além dele não lista mais ninguém; a faixa do Mac é largada; de duas carências ao mesmo tempo vale a mais curta. No Windows, um navegador lista várias sessões com o mesmo app id e o WinRT não dá outra identidade a elas, então cada sessão é conhecida pelo app id e pelo lugar dela entre as sessões listadas com esse app id: a que falha vale a última resposta dela, sob o mesmo limite, e as que respondem são lidas na hora (uma aba que falha não entrega o relógio à irmã pausada nem esconde a irmã que começa a tocar); quando o número de sessões do app id muda, os lugares podem nomear outras sessões, e nenhuma resposta antiga é levada adiante (a aba fechada durante uma falha some; a que falha nesse instante fica de fora até responder: são duas trocas de faixa, para a irmã e de volta, quando há uma irmã). Custo conhecido: o lugar supõe que o `GetSessions` mantém a ordem enquanto o número de sessões não muda; uma reordenação, ou uma aba fechada e outra aberta dentro de uma mesma leitura (250 ms), enquanto a sessão deslocada falha, lê a última resposta de outra sessão por até 30 s (`QUIET_LIMIT_MS`); falta medir no Windows se o WinRT devolve os mesmos objetos de sessão de uma listagem para a outra (uma identidade que poderia substituir o lugar). Uma sessão cujo `SourceAppUserModelId` falha fica sem nome (é lida quando responde e fica de fora quando não responde) e não conta sob nenhum app id, então o lugar e o número das irmãs mudam como se ela tivesse fechado. No Mac, um relatório da sessão do próprio Linea por cima da faixa de outro app é, para esse app, um relatório sem faixa: passa pela mesma regra `mediaremote::blank` (o app fechado sai na hora, o que ainda roda é conferido a cada 250 ms), e durante a carência de 1 s ele não apaga o player que substitui o dono. Testes `tests::quiet_sources` (9) em `linea-media`, mais os do leitor de cada sistema (`dbus_io`, `gsmtc`, `mediaremote`); o hub troca de faixa no mesmo tick em que a fonte diz outra coisa (`a_track_missing_from_the_source_is_gone_at_once`). Um erro da fonte inteira (o gerenciador do GSMTC que não vem antes de qualquer listagem com sessões) continua limpando a faixa na hora (`reader_error_clears_the_current_track`); depois de uma listagem com sessões, ele vale a listagem sem resposta.
  - **A capa vem do iTunes** (`artwork/itunes.rs`, transplantado): a regra é a capa da fonte, senão o iTunes; hoje nenhuma fonte dá capa, então é o iTunes para toda faixa, sem cadeia. A busca lê a música de um título de vídeo (`cover_identity`). O seam `LINEA_ITUNES_URL` (só no `control`) aponta para o falso dos testes.
  - **Duas regras do player, da revisão final:** um relatório PLAYING encerra qualquer `failed` (o vídeo começou: um começo depois dos 10 s da regra do −1, um anúncio que segurou o −1, o play do próprio YouTube depois de um erro), e minimizar sempre pausa um quadro pronto, qualquer que seja o status. Testes `a_failure_stays_until_the_next_load_or_a_playing_report`, `a_load_that_plays_after_the_anti_bot_limit_is_playing`, `minimizing_while_failed_pauses` (core) e `a_load_that_starts_after_the_anti_bot_limit_plays_with_a_running_clock` (e2e).

- **Regras do YouTube (spec 4.5 e Required Minimum Functionality):**
  - **Visível:**
    - o player só toca no modo YouTube, com a janela visível e não minimizada;
    - nada cobre o vídeo nem os controles do YouTube: na superfície `youtube` não há vidro, lente, scrim, área de arrastar nem controle sobre o retângulo do vídeo;
    - a letra, a busca, a fila e a faixa de cima ficam fora do retângulo do vídeo.
  - **Fora do modo, o vídeo não existe:** sair do modo desmonta o quadro. Um player desmontado não toca, então "nada toca escondido" vale pela estrutura, não por um teste de tempo.
  - **Tamanho:**
    - mínimo de 200 × 200 px (regra);
    - o Linea nunca deixa o vídeo abaixo de 480 × 270 (a recomendação para 16:9). Por isso o modo YouTube não existe na Barra nem no mini-player, e a janela tem mínimo de 480 × 520 nele.
  - **Anúncios:** rodam normalmente. Nenhum `playerVars` esconde, pula ou bloqueia nada.
    - Como um anúncio aparece no player (estado, posição, id) **não foi medido**: o portão da Task 1 não viu nenhum anúncio nos 32 vídeos. Os modos de anúncio do player falso (`lineaadvid1`, `lineaadply1`) são um **modelo** do que poderia acontecer (estado não-PLAYING com a posição parada; PLAYING com a posição parada em 0), não uma cópia de algo medido. Os testes de anúncio provam a regra contra esse modelo, não contra o YouTube.
    - Os `playerVars` são só `playsinline: 1`, `enablejsapi: 1`, `origin` (a origem real do quadro, `http://localhost:<porta>`) e `widget_referrer: "https://app.linea.desktop"` (o identificador do app, como pede a regra de identidade).
    - Os controles do YouTube ficam ligados.
    - O quadro declara `<meta name="referrer" content="strict-origin-when-cross-origin">`, para o Referer ser sempre a origem do quadro.
  - **Autoplay:**
    - um player só, e ele nunca começa a tocar fora do modo YouTube ou com a janela escondida ou minimizada;
    - tocar fora do modo (pela fila, pela bandeja, pela CLI) primeiro abre o modo e mostra a janela.
  - **Miniatura que inicia a reprodução:** ≥ 120 × 70 px. O Linea usa 128 × 72.
  - **Links e janelas novas:** um link que abre janela nova (logo do YouTube, "assistir no YouTube", clique num anúncio) abre no navegador do sistema. Nunca abre janela do webview.
    - **No máximo uma a cada `POPUP_GAP_MS` (5 s)** (`player::window::PopupGate`, teste `the_browser_opens_at_most_once_per_gap`): o `on_new_window` do wry 0.58.2 não diz se houve gesto (`NewWindowFeatures` não tem esse campo), e no WebView2 um `window.open` sem gesto, vindo do quadro, chega ao `on_new_window` (medido na VM Windows em 2026-12-15: 3 de 3; `docs/spikes/sync-gate/results/embed.md`, "Janelas novas sem gesto"). Uma janela recusada não move a janela de tempo.
  - **O quadro não tira a `main` do app:** o iframe do quadro leva `sandbox="allow-scripts allow-same-origin allow-popups allow-presentation"` e `allow="autoplay; encrypted-media; fullscreen; picture-in-picture"`, sem `allow-top-navigation` (nem por gesto), e `referrerpolicy="no-referrer"` (emenda da Task 8, decisão do dono de 2026-12-14: no Windows a página `http://tauri.localhost` mandava Referer ao quadro, e a IFrame API trocava o `widget_referrer` pedido pelo Referer e acrescentava `gporigin`; sem Referer, o `widget_referrer` chega como pedido nos três sistemas, medido em `docs/spikes/sync-gate/results/embed.md`, "Identidade"). O sandbox vale também para o iframe do YouTube dentro dele, então nenhum dos dois navega o topo. Não há `on_navigation`: no WKWebView e no WebKitGTK o wry chama esse gancho também para a navegação dos quadros, só com a URL, e uma regra de "só o app" barraria o quadro e o YouTube (conferido na fonte do `wry` 0.58.2: `wkwebview/navigation.rs` e `webkitgtk/mod.rs`, sem distinção de quadro; no WebView2 só o quadro principal).
- **Sem login no YouTube no beta** (spec 8, item 16). A fila é local.
- **Fechar, minimizar, sair do modo** (decisão do dono, 2026-12-08):
  - sair do modo YouTube (voltar à letra, à Coluna ou à Barra) **pausa**; voltar ao modo mostra o vídeo parado no mesmo ponto;
  - fechar ou esconder a janela flutuante (botão de fechar, bandeja, `hide`) **para** e devolve o relógio ao player do sistema;
  - minimizar (quando o SO deixa) **pausa**;
  - a janela apenas coberta por outra continua tocando (a flutuante fica por cima de tudo, então isso só acontece com outra janela também "sempre por cima").
- **O quadro por `http://localhost`:**
  - servido pelo servidor próprio `player::frame`, com bind em `127.0.0.1:0` na partida e o socket preso até o fim do app (sem soltar e reabrir a porta);
  - a URL é `http://localhost:<porta>/yt-frame.html` (a forma que o spike mediu); a Task 1 mede exatamente essa forma;
  - rotas: `GET /yt-frame.html`, `GET /yt-frame.js` e, só no build `control` com `LINEA_YT_FAKE=1`, `GET /yt-fake.js`. O resto dá 404;
  - cabeçalhos do `/yt-frame.html`: `Content-Security-Policy: default-src 'none'; script-src 'self' https://www.youtube.com; frame-src https://www.youtube.com; style-src 'unsafe-inline'; frame-ancestors <origens da pai>` e `Referrer-Policy: strict-origin-when-cross-origin`. No modo falso, `script-src 'self'` e `frame-src 'self'`. Só no modo do portão (Task 1), mais `connect-src 'self'`, para o roteiro gravar as medidas no próprio servidor; nos outros modos não há `connect-src` (o `default-src 'none'` o fecha);
  - as origens da pai são calculadas no Rust por uma regra só (`parent_origins(windows: bool, is_dev: bool)`, chamada com `(cfg!(windows), tauri::is_dev())`): `tauri://localhost` no Mac e no Linux, `http://tauri.localhost` no Windows e, só quando `tauri::is_dev()` (sem `custom-protocol`, quando a página vem do `devUrl`), a origem do `devUrl`. Não é `debug_assertions`: o binário de e2e é debug mas usa `custom-protocol`;
  - o quadro aceita mensagens só de `window.parent` e só das origens da pai (que o servidor escreve como atributo `data-parent-origins` no `<html>`, sem script inline); a pai aceita mensagens só de `http://localhost:<porta>` e só do `contentWindow` do quadro.
- **CSP da `main`:** a política global (`csp`) e a de desenvolvimento (`devCsp`) do `tauri.conf.json` ganham só `frame-src http://localhost:*`. O resto não muda: nenhum script, imagem ou conexão remota. (O Tauri só mexe em `script-src`/`style-src` para os hashes; o `frame-src` passa intacto, `tauri-2.13.0/src/manager/mod.rs`.)
  - As miniaturas passam pelo mesmo comando `data:` das capas. A lista de hosts permitidos ganha `i.ytimg.com`: https, sem porta e sem usuário.
- **Linux:** o `.deb` declara `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav`. Sem eles, o WebKitGTK não toca áudio e o player fica parado em −1 (spike).
  - Embutir o GStreamer no AppImage é do plano 8 (empacotamento, spec 7.2, item 8).
- ~~**Busca, uma fonte dona por regra** (AGENTS.md, regra 1; decisão do dono, 2026-12-08):~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - ~~chave da API vazia ou ausente: InnerTube;~~
  - ~~chave presente: Data API v3;~~
  - ~~um erro de um nunca cai no outro. Cota esgotada ou chave recusada viram erro visível.~~
- **InnerTube:** (Como foi feito: este pedido, com o cliente `WEB` e o filtro de vídeos, é hoje o da busca da sincronia, `youtube/videos.rs`; a 🔍 usa o YouTube Music com a mesma tabela de `hl` e o mesmo teto, emenda de 2026-12-15.)
  - `POST {base}/youtubei/v1/search?prettyPrint=false`;
  - cliente `WEB` com `clientVersion` fixado no código;
  - `params: "EgIQAQ%3D%3D"` (só vídeos);
  - `hl` e `gl` vindos do idioma do sistema:
    - `hl` sai de uma tabela fixa com os 83 valores do menu de idiomas do próprio YouTube (`account/account_menu`, 2026-12-14). A ordem de consulta é `idioma-Script`, depois `idioma-REGIÃO`, depois `idioma`, com apelidos para os idiomas cujo código sozinho não está na tabela (`zh`, `he`→`iw`, `nb`/`nn`→`no`, `tl`→`fil`). Fora da tabela, o pedido vai sem `hl`.
    - Exemplos: `pt-BR` dá `pt`, `pt-PT` dá `pt-PT`, `zh-Hant-TW` dá `zh-TW`, `sr-Latn-RS` dá `sr-Latn`.
    - O motivo, medido: um `hl` que o YouTube não conhece (`de-AT`, `pt-AO`, `xx`) faz a busca inteira responder 400.
    - `gl` é a região de duas letras, quando há. Um `gl` desconhecido não quebra nada (medido com `ZZ` e `AQ`: 200).
  - teto de 10 s para a busca inteira, nos dois backends ~~(na Data API, cobre as duas chamadas)~~ (no YouTube Music, cobre as duas chamadas); estourar vira `network`; até 20 resultados;
  - um resultado sem duração (ao vivo ou estreia) fica fora.
- ~~**Data API v3:**~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - ~~`GET {base}/youtube/v3/search?part=snippet&type=video&videoEmbeddable=true&maxResults=20&q=…&key=…` (100 unidades);~~
  - ~~depois `GET {base}/youtube/v3/videos?part=contentDetails&id=…&key=…` para a duração ISO 8601 (1 unidade);~~
  - ~~erros: `quotaExceeded` vira `quota` em qualquer status (o Google usa 403); `400`/`403` com `keyInvalid`, `forbidden`, `API_KEY_INVALID`, `accessNotConfigured` ou `SERVICE_DISABLED` vira `key-rejected`.~~
  - ~~**Guarda de 30 dias** (Developer Policies): um item da fila que veio da Data API guarda `fetched_at_ms`; depois de 30 dias, apaga-se dele o título, o canal, a duração e a miniatura (fica o id, que a política permite guardar). A expiração roda ao ler a fila na partida (e regrava o `queue.json` se algo expirou) e a cada abertura do modo YouTube (um app de bandeja fica aberto por semanas). Quando o vídeo toca, o título, o canal e a duração voltam do próprio player (`getVideoData()`, `getDuration()`), sem gastar cota. Miniaturas de `i.ytimg.com` não vão para o cache de disco das capas: ficam só na memória da página.~~ (Como foi feito: saiu com a chave; nada do YouTube vai para o disco, as miniaturas ficam só na memória.)
- ~~**A chave da API** (decisão do dono, 2026-12-08):~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - ~~fica em `$LINEA_CONFIG_DIR/youtube-api-key` (ou na pasta de configuração do usuário), com modo `0600` no Unix;~~
  - ~~nunca entra no `AppState`, nos logs, nem na resposta da CLI.~~
- **Fila** (decisão do dono, 2026-12-08):
  - fica em `$LINEA_CONFIG_DIR/queue.json`, gravada atomicamente como o `settings.json`;
  - volta na abertura do app parada no item em que estava (`cue` na posição salva), sem tocar sozinha.
  - **A posição é gravada** (uma regra só, em `YouTubePlayer`): ao congelar (`leave`, `hide`, minimizar), a cada `PLAYING_SAVE_MS` (10 s) enquanto um relatório diz PLAYING (nunca pausado, parado ou escondido), e ao sair do app por qualquer caminho: o "Sair" da bandeja, o Cmd+Q e o fim da sessão do SO (`RunEvent::ExitRequested` e `RunEvent::Exit`), e o SIGTERM no Unix, todos por `player::window::before_exit` → `YouTubePlayer::quit`. O `quit` grava ele mesmo e nunca espera um comando que outra thread esteja entregando (um `Show` pode precisar da própria thread que sai): a gravação dele é a última (as que estavam na fila caem e nenhuma chega ao disco depois), e ele só espera uma gravação já em curso. O SIGTERM pede `app.exit(143)`, e a gravação corre no `RunEvent::ExitRequested`, na thread principal. Testes `quitting_while_playing_keeps_where_it_was`, `quit_never_waits_for_a_delivery_and_its_save_is_the_last`, `quit_saves_where_the_video_was_while_another_thread_delivers`, `the_position_is_saved_while_playing_and_never_while_paused` (core), `quitting_while_playing_restores_the_position` (app) e `a_sigterm_saves_the_position_and_exits_143` (e2e).
- **Erros do player:** cada código da IFrame API tem uma regra só.
  - `2` → `invalid`; `5` → `html5`; `100` → `not-found`; `101` e `150` → `embed-blocked`:
    - o item fica marcado e a fila avança para o próximo tocável;
    - uma fila só de itens marcados termina, sem dar volta.
  - `153`:
    - para a fila com o status `failed { reason: "player-config" }`;
    - é erro do próprio Linea (falta de Referer) e atingiria todos os vídeos, por isso não marca o item nem avança.
  - `150` com `getVideoData().errorCode == "auth"` é a tela anti-bot do YouTube (medida no portão, nas máquinas do GitHub), não um vídeo bloqueado: para com `failed { reason: "anti-bot" }`, como o `153`, sem marcar nem avançar. O quadro manda o `errorCode` no retrato. No `onError` o `errorCode` ainda está vazio (31 de 31 no Linux e no Windows, run 49715929081, e `"auth"` 250 ms depois), então o quadro manda um `150` só quando o código chegou, ou depois de 1 s sem ele (`ERROR_CODE_WAIT_MS`, `yt-frame.js`); um `150` sem código depois disso é o bloqueio do próprio vídeo e marca o item. A segunda forma da tela (o player fica em −1, sem erro) tem a sua regra: um load que fica só em −1 (e 3) por `UNSTARTED_LIMIT_MS` (10 s) enquanto se quer tocá-lo à vista vira `failed { reason: "anti-bot" }`, sem nova tentativa (todo load medido saiu de −1 em até 194 ms). A contagem começa no `Load` com `play` ou no último `Play`; um cue, um `Pause` (o de minimizar também), um `Stop` ou esconder a encerram. Depois de qualquer falha, um `play` explícito carrega o item de novo (~~a falha ignora todo relatório até o próximo `Load`~~; como foi feito: a falha ignora todo relatório até o próximo `Load` ou até um PLAYING, emenda de 2026-12-15). Os dois parecidos nunca medidos, um webview que barrou o autoplay e um anúncio que segura o −1, podem começar depois dos 10 s: o PLAYING encerra a falha, e minimizar pausa qualquer que seja o status. Testes `a_minimize_during_a_load_ends_the_unstarted_count`, `a_cue_never_counts_until_it_is_played` e `play_after_a_failure_loads_the_item_again` (core). Cada erro leva o `loadId` do load cujo vídeo o `getVideoData()` nomeia, e o de um load anterior é descartado (um erro atrasado do vídeo anterior nunca marca o novo item). Testes `a_150_waits_for_its_error_code` (quadro), `a_late_error_of_the_previous_load_never_marks_the_new_item`, `a_load_that_stays_unstarted_is_the_anti_bot_screen` (core), `the_anti_bot_error_stops_the_queue_and_marks_nothing`, `a_load_that_never_starts_is_the_anti_bot_screen` e `a_late_error_of_the_previous_video_never_marks_the_next` (e2e).
  - Qualquer outro código para com `failed { reason: "player-error-<código>" }`.
  - A regra é `error_rule(code, error_code)` (`linea-core`, teste `each_error_has_one_rule`).
  - **A marca não é para sempre:** um `play` explícito do item (`QueueOp::Play`) a limpa antes do `Load`, e um relatório PLAYING do item a limpa também (o erro era passageiro). Por isso o botão de tocar de um item marcado continua ativo. Testes `playing_a_marked_item_on_purpose_clears_its_mark` e `a_marked_item_seen_playing_loses_its_mark`.
  - Todo retrato leva o `loadId` do load a que a leitura pertence, e `ends`, quantas vezes ele chegou ao fim (só sobe na mudança para ENDED); o core descarta o que é de outro load e o fim já contado (`PlayerReport`, emenda de 2026-12-23; antes só o retrato de erro levava o `loadId`). É o último load, salvo quando a leitura é atrasada e pertence ao anterior: o `getVideoData().video_id` ainda nomeia outro vídeo, ou o último load é o mesmo vídeo de novo e o player não disse nada desde ele (um PAUSED ou um ENDED não conta: pode ser do load anterior; uma leitura sem erro em −1 é sempre do último). Todo erro medido veio depois de uma mudança de estado do próprio load (estado 3 em 12–194 ms, run 49715929081). O core descarta o erro de um load anterior (teste `an_error_is_tagged_with_the_load_whose_video_the_data_names`, do quadro, e `a_late_error_of_the_previous_load_never_marks_the_new_item` e `a_late_error_never_marks_the_same_video_played_again`, do core).
- **Relógio do player (spec 4.5):**
  - a posição é o `getCurrentTime()`, lido no instante `Date.now()`;
  - `playing` só com o estado `1` (PLAYING);
  - os retratos vêm a cada evento e a cada 250 ms por `setInterval`, nunca por `requestAnimationFrame` (que para em janela escondida);
  - um relatório de outro vídeo que não o atual é ignorado;
  - a velocidade (`getPlaybackRate()`) vem no retrato e o relógio anda nela entre dois relatórios (`rate_permille`, inteiro, `None` = 1×; teste `the_clock_runs_at_the_playback_rate`).
- **Seams de teste** (só no build `control`; o `release-guard` confere que nenhum aparece no binário de release):
  - `LINEA_INNERTUBE_URL` ~~e `LINEA_DATA_API_URL`~~: base das buscas (as duas do YouTube; o `LINEA_DATA_API_URL` saiu em 2026-12-15); `LINEA_ITUNES_URL`: o iTunes das capas;
  - `LINEA_YT_FAKE=1`: o quadro carrega o player falso (`/yt-fake.js`) no lugar do `iframe_api`.
- **Testes:**
  - nenhum toca som nem abre janela na máquina de quem desenvolve;
  - o e2e com o player falso roda em Xvfb no Linux e nas máquinas do GitHub no Mac e no Windows;
  - o YouTube real (o portão da Task 1 e o teste da Task 8) roda em máquinas com IP residencial (decisões do dono 3 e 8): o PC Linux de testes sob Xvfb, sem som; o Mac do dono, uma vez por medição, no horário que ele escolher (exceção à regra 4 do `AGENTS.md`, decidida por ele); e a VM Windows 11 recriada no PC. As máquinas do GitHub recebem a tela anti-bot (medido em 2026-12-08), então lá o `embed-gate.yml` só compila, passa o clippy e os testes e publica os binários do Mac e do Windows (`gate-bin-*`); o portão em si só roda por `workflow_dispatch`. O Mac roda os exemplos do portão compilados nele mesmo (o dono liberou essa compilação em 2026-12-08, porque a fila de Macs do GitHub cancelava o job) ou o binário do artefato (`LINEA_GATE_EXAMPLES`); a VM Windows roda o binário do artefato.
  - Nenhum teste usa clique simulado de mouse: o `click` da CLI chama `element.click()`.
- **Textos de tela:** pt-BR e inglês, na tabela de `src/lib/i18n.ts`.
- **Toolchain:** Rust 1.100.1 (`rust-toolchain.toml`).
- **Fora deste plano, com motivo** (spec 7.2, ordem dos planos):
  - o texto "Or let Linea play" na landing: plano 9 (README e landing, spec 4.1);
  - o GStreamer embutido no AppImage: plano 8 (empacotamento);
  - o id do vídeo vindo do navegador: plano 7 (a extensão).

  O login no YouTube não entra no beta (spec 8, item 16).

## Review Focus

1. **Sair do modo, esconder ou minimizar a janela no meio da música.**
   - Sair do modo pausa e desmonta o quadro. Esconder para e devolve o relógio ao sistema; um relatório atrasado do quadro não traz o relógio de volta. Minimizar pausa.
   - Nada toca escondido, nem o próximo da fila.
   - Depois de esconder, só a fila (ou abrir o modo) volta a tocar.
   - Testes:
     - Task 3: `leaving_the_mode_pauses_and_unloads`, `hiding_the_window_stops_and_frees_the_clock`, `minimizing_pauses`, `a_report_after_hide_does_not_bring_the_clock_back`, `ended_while_hidden_never_plays`;
     - Task 7: `hiding_the_window_stops_the_player_and_frees_the_clock`, `leaving_the_mode_pauses_and_coming_back_shows_it_paused` e `playing_from_the_queue_reopens_the_mode`.
2. **Comando antes de o quadro existir** (a janela acabou de entrar no modo; o `YT.Player` ainda não disparou `onReady`).
   - O Rust guarda o último `Load` e só o manda depois de `player_frame_ready`; nada se perde na primeira abertura nem ao voltar ao modo.
   - Testes `commands_wait_for_the_frame` e `the_restored_queue_is_cued_not_played` (Task 3); `the_first_play_after_entering_the_mode_is_not_lost` (Task 7).
3. **Vídeo que não aceita embed** (101/150, removido, idade).
   - O item fica marcado e a fila segue.
   - Uma fila só de bloqueados termina sem laço.
   - O 153 para tudo, em vez de marcar cada vídeo.
   - Testes `blocked_videos_are_marked_and_skipped`, `a_queue_of_blocked_videos_ends_without_looping` e `error_153_stops_instead_of_skipping_every_video` (Task 3); `ended_advances_and_a_blocked_video_is_skipped` (Task 7).
4. **Anúncio antes do vídeo.** A letra e a sincronia não andam no tempo do anúncio.
   - Teste `an_ad_keeps_the_content_position` (Task 6).
   - Teste `an_ad_never_moves_the_active_line` (Task 7), com o modo de anúncio do falso. A Task 1 não viu anúncio nenhum: o modo é um modelo, não uma cópia de algo medido (Global Constraints, "Anúncios").
5. **A sessão de mídia que o próprio webview publica no sistema** (WebView2 → GSMTC, WKWebView → MediaRemote, talvez WebKitGTK → MPRIS).
   - Pausar o player não entrega o relógio a um "fantasma" dele mesmo.
   - Teste `lineas_own_session_is_never_a_candidate` (Task 3), com a regra de id que a Task 1 registrou; conferido no app real na Task 8.
6. **O quadro por localhost não abre porta para o resto da máquina.** Só o `127.0.0.1`, só as rotas fixas, `frame-ancestors` só com as origens da pai, mensagens só de origens conferidas.
   - Testes `the_frame_server_serves_only_its_routes`, `the_frame_page_has_the_player_csp` e `the_frame_refuses_other_parents` (Task 5); `frame_messages_from_other_origins_are_ignored` (Task 6).
7. ~~**Cota da chave esgotada ou chave errada.** A busca mostra o erro e não cai na InnerTube.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
   - ~~Testes `data_api_quota_is_its_own_error` (Task 4) e `quota_error_never_falls_back_to_innertube` (Task 7).~~

---

### Task 1: Portão: o encaixe do quadro por localhost nos três webviews

O spike só mediu o WebKitGTK, com a página do player servida direto por `http://localhost`. O encaixe novo (pai na origem do Tauri → quadro `http://localhost` → YouTube) não foi medido em nenhum webview. A spec 5.1, item 6, diz: "Se não rodar em algum webview, o player volta ao dono antes da Fase 1."

Esta task constrói o servidor do quadro de produção e um app de medição mínimo, e mede no Mac, no Windows e no Linux, primeiro nas máquinas do GitHub e depois, pela tela anti-bot de lá, em máquinas com IP residencial (decisão do dono 8). Se algo falhar, nada do resto do plano é escrito.

**Files:**
- **Create:**
  - `src-tauri/src/player/{mod.rs,frame.rs}`: o servidor do quadro (`FrameServer`), com a regra `parent_origins()` e os cabeçalhos das Global Constraints;
  - `src-tauri/src/player/frame/{yt-frame.js,gate.js}`: o script do quadro (o mesmo da produção) e o roteiro de medição do portão, em JavaScript puro, embutidos por `include_str!`;
  - `src-tauri/examples/embed_gate.rs` e `src-tauri/examples/embed_gate/{tauri.conf.json,dist/index.html}`: o app de medição (contexto por `tauri::generate_context!("examples/embed_gate/tauri.conf.json")`; conferir que o caminho alternativo compila com o `build.rs` do crate). A janela tem a mesma configuração da `main` (transparente, sem moldura, sempre por cima, 960 × 600) e a página pai é servida pelo esquema próprio do Tauri, como a `main`, com a mesma CSP global nova (`frame-src http://localhost:*`). Ela só emoldura o quadro, com os mesmos atributos `sandbox` e `allow` da produção; não usa IPC;
  - `scripts/fixtures/embed-gate-videos.json`: os 32 clipes do spike (copiados de `spikes/sync-gate/embed-probe/videos.json` do repo arquivado);
  - `.github/workflows/embed-gate.yml`: `workflow_dispatch` e PR com filtro de caminho; jobs `gate-linux` (`ubuntu-24.04`, Xvfb e os codecs do GStreamer), `gate-macos` (`macos-15`) e `gate-windows` (`windows-2025`); cada um cria o `dist/` antes de compilar (`bun install --frozen-lockfile && bun run build`, como o `ci.yml`: com `custom-protocol`, o `generate_context!` da `linea_lib` exige o `frontendDist`, e o `dist/` está no `.gitignore`), roda o clippy no exemplo (o `--workspace --all-targets` do CI pula exemplos com `required-features`), sobe o app de medição e, ao mesmo tempo, `cargo run -p linea-media --example probe -- watch 600`, e publica os JSONL como artefato. Preparação por SO:
    - `gate-macos`: compila o `mediaremote-adapter` por `scripts/macos/build-mediaremote-adapter.sh` e exporta `LINEA_MEDIAREMOTE_DIR`, como o `media.yml` (sem isso o `probe watch` sai na hora com código 3);
    - `gate-linux`: o app de medição e o `probe watch` rodam dentro do mesmo `dbus-run-session` (o MPRIS do webview só aparece no mesmo barramento), com `GST_PLUGIN_FEATURE_RANK` mandando o áudio para o `fakesink` (a mesma variável da Task 8).
- **Modify:**
  - `src-tauri/Cargo.toml`: `tiny_http` deixa de ser opcional (o servidor do quadro existe no release); a feature `control` continua só ligando o resto;
  - `src-tauri/src/lib.rs`: `mod player` e o `pub use` do servidor sob `embed-gate`;
  - `.github/workflows/ci.yml`: o `release-guard` ganha `gate-record`;
  - `THIRD_PARTY.md`: `tiny_http` (MIT/Apache-2.0), que passa a ir no release;
  - `docs/spikes/sync-gate/results/embed.md`: uma seção nova "Quadro por localhost nos três webviews (plano 5, Task 1)".

**Interfaces:**
- **Produces:**
  - `FrameServer::start(api: FrameApi) -> io::Result<FrameServer>`: bind em `127.0.0.1:0`, uma thread que atende até o `drop`; `port()`; `url() -> String` (`http://localhost:{port}/yt-frame.html`).
  - `enum FrameApi { YouTube, Fake, Gate }`: `Fake` só com a feature `control`; `Gate` só com a feature `embed-gate` (`#[cfg(any(test, feature = "embed-gate"))]`), que só o exemplo usa (`[[example]] required-features = ["embed-gate"]`). O release só conhece `YouTube`, e o `release-guard` confere, já nesta task, que `gate-record` não aparece no binário.
  - **Como o exemplo compila:** sempre com `--features embed-gate,tauri/custom-protocol`. Sem `custom-protocol`, o `generate_context!` do exemplo e o da `linea_lib` emitiriam os dois o `_EMBED_INFO_PLIST` no Mac (símbolo duplicado na linkagem, `tauri-codegen-2.8.0/src/context.rs`); com ele, a página pai vem embutida e a CSP é a de produção, como na `main` real. O `tauri.conf.json` do exemplo declara `"bundle": { "icon": ["../../icons/32x32.png"] }` (sem ícone, o `generate_context!` entra em pânico no Mac e no Linux). A `lib` expõe o servidor ao exemplo por `#[cfg(feature = "embed-gate")] pub use player::frame;`, com `pub mod frame;` em `player/mod.rs` (o `mod player` continua privado).
  - `fn parent_origins(windows: bool, is_dev: bool) -> Vec<String>`: a regra das Global Constraints, pura, testável em qualquer SO.
  - `fn frame_html(api: FrameApi, parents: &[String]) -> String` e `fn frame_csp(api: FrameApi, parents: &[String]) -> String`.
  - No modo `Gate`, o servidor também aceita `POST /gate-record` (uma linha JSON por chamada, gravada no arquivo de `LINEA_GATE_OUT`) e serve a lista de vídeos em `GET /gate-videos.json`.

- [ ] **Step 1: Testes do servidor** (`player/frame.rs`, contra o servidor de verdade num socket local):
  - `the_frame_server_listens_only_on_loopback`: o endereço local é `127.0.0.1`.
  - `the_frame_page_has_the_player_csp`: o `GET /yt-frame.html` traz a CSP e o `Referrer-Policy` das Global Constraints, com `frame-ancestors` igual a `parent_origins(…)`.
  - `parent_origins_follow_the_platform`: as 4 combinações de `(windows, is_dev)`: Windows dá `http://tauri.localhost`; Mac e Linux dão `tauri://localhost`; `is_dev` acrescenta o `devUrl`.
  - `only_the_gate_may_connect`: `connect-src 'self'` aparece só em `frame_csp(Gate, …)`.
  - `the_frame_server_serves_only_its_routes`: `/`, `/../Cargo.toml`, `/yt-fake.js` (fora do modo falso) e `/gate-record` (fora do portão) dão 404.
- [ ] **Step 2: Rodar o portão** com os 32 clipes no Linux (PC de testes, Xvfb, sem som), no Mac do dono e na VM Windows; os três jobs do GitHub já rodaram e deram a tela anti-bot (`embed.md`). O `gate.js` roda dentro do quadro, sem nenhum clique, e para cada vídeo registra a cada 250 ms:
  - `getPlayerState()`, `getCurrentTime()`, `getDuration()`, `getVideoData().video_id`, `isMuted()` e `Date.now()`;
  - o erro da IFrame API, se houver.

  E mede:
  - **tocou:** ≥ 10 s de conteúdo em 15 s;
  - **som sem gesto:** o vídeo é carregado por `loadVideoById` sem `mute()`, sem clique; registrar se chegou ao estado 1 com `isMuted() == false` (o wry liga o autoplay sem gesto por padrão; o portão confirma no quadro aninhado);
  - **precisão do relógio:** em reprodução normal, a diferença entre o avanço do `getCurrentTime()` e o do `Date.now()` em janelas de 5 s (mediana e pior caso), e o passo entre leituras;
  - **anúncio:** em vídeos com anúncio (procurar entre os 32; senão, registrar "não observado"), a sequência de estado, posição, duração e id durante o anúncio. Isso decide o modo de anúncio do player falso (Task 7) e confirma a regra das Global Constraints: `playing` só no estado 1, com a posição do conteúdo;
  - **Referer:** o quadro declara `strict-origin-when-cross-origin`, então o YouTube recebe `http://localhost:<porta>/`; registrar se algum vídeo deu 153;
  - **tela anti-bot:** registrar se o iframe mostrou a tela de "confirme que não é um robô" (`getVideoData().errorCode == "auth"`, que veio com o erro 150 nos três webviews do CI em 2026-12-08; ou estado −1 parado sem erro).
- [ ] **Step 3: Medir a sessão de mídia do próprio webview.**
  - O `probe watch` roda ao lado do app de medição, no mesmo job.
  - Anotar o `source` e o título que a fonte do sistema vê enquanto o quadro toca.
  - O app de medição é outro executável, então o id dele não é o do Linea. O que se registra é **como cada SO deriva o id** da sessão de um app: bundle id, nome do executável ou AUMID, nome no barramento MPRIS ou pid.
  - A Task 3 calcula o id do próprio Linea com essa regra, na partida.
- [ ] **Step 4: Decidir.**
  - Se o encaixe toca nos três webviews, com som sem gesto e sem 153: os números vão para `embed.md` e o plano segue.
  - Se algum webview não toca, se o som exige gesto, ou se a tela anti-bot aparece: **parar o plano e levar os números ao dono** (spec 5.1, item 6). A outra forma conhecida (a `main` inteira servida por `http://localhost`) só entra com uma decisão nova dele.
- [ ] **Step 5:** commit `feat(player): servidor do quadro por localhost e portão do player oficial nos três webviews`.

### Task 2: Id do vídeo de ponta a ponta e sincronia sem busca

**Files:**
- **Modify:**
  - `crates/linea-core/src/playback/{now_playing.rs,hub.rs,sync.rs,tests.rs}`;
  - os construtores de `NowPlaying` em `crates/linea-media/src/{mpris,gsmtc,mediaremote}/mod.rs`, `crates/linea-media/src/tests.rs` e `src-tauri/src/control/server.rs` (todos com `video_id: None`);
  - `crates/linea-core/src/lyrics/lrclib/tests.rs`;
  - `crates/linea-sync/src/{session/mod.rs,session/tests.rs,fetch/mod.rs,fetch/ytdlp.rs,fetch/tests.rs}`, `crates/linea-sync/examples/sync_probe.rs`;
  - `src-tauri/src/app_state.rs`, `src-tauri/src/control/{local_audio.rs,mod.rs}`.

**Interfaces:**
- **Produces:**
  - `NowPlaying.video_id: Option<String>`, com `#[serde(default)]` e JSON `videoId`.
  - `NowPlaying::track_key()`: com id, `"{identidade}#{id}"`; sem id, igual a hoje.
  - `NowPlaying::to_request()` passa o `video_id`.
  - `SyncRequestCore.video_id` e `linea_sync::session::SyncRequest.video_id`, ambos `Option<String>`. O hub preenche a partir do `NowPlaying` vivo.
  - `fn youtube_video_id(id: &str) -> bool` em `fetch/mod.rs`: exatamente 11 caracteres `[A-Za-z0-9_-]`. O `check_video_id` de hoje (1 a 32 caracteres, usado no nome do arquivo) não muda, e os testes que baixam `"abc"` continuam valendo.
  - `AudioFetcher::known(&self, video_id: &str) -> Result<Option<String>, FetchError>`, **síncrona** (sem rede; entra no `#[async_trait]` como `fn` comum):
    - `YtDlp`/`OnDemandYtDlp`: `youtube_video_id` verdadeiro dá `Some(id)`; falso dá `Err(FetchError::BadVideoId)`.
    - `LocalAudio`: `Some(id)` só se o áudio local foi dado para esse id; senão, `None`.
  - **Sessão:**
    - com `video_id`, chama `known` no lugar de `find`;
    - `None` vira `unavailable("no-equivalent")`; `Err` vira `unavailable("search")`.
    - O resto do contrato de status não muda.
  - `control::local_audio`:
    - `AudioSlot` passa a guardar `Option<GivenAudio { file: PathBuf, video_id: Option<String> }>`;
    - `fake --audio` dá `video_id: None` (o id continua `local-<hash>`, como hoje); a rota `player/audio` (Task 7) dá `Some`;
    - `LocalAudio::download` aceita o id do `GivenAudio` quando houver, e o `local-<hash>` quando não houver;
    - `LocalAudio::find` dá `Ok(None)` quando o `GivenAudio` tem `video_id` (o áudio de um vídeo do player nunca serve de faixa equivalente para outra música);
    - `control::sync_audio_of` e o teste dele em `control/mod.rs` passam a falar em `GivenAudio`.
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
  - `ytdlp_known_checks_the_id_without_running_it`: `"OA2YUsJyQI0"` dá `Some`; `"../x"`, `"abc"` e `"OA2YUsJyQI0x"` dão `BadVideoId`; o yt-dlp falso nunca roda.
  - `offline_audio_serves_a_player_video_only_for_its_id`: dado para `lineasyncfx`, `known("lineasyncfx")` dá `Some` e o `download` copia o arquivo; `known("outro_video")` dá `None`.
  - `fake_audio_keeps_its_local_id`: `fake --audio` continua servindo `local-<hash>` e só ele.
  - `a_player_video_audio_is_never_found_for_another_song`: com `GivenAudio { video_id: Some(..) }`, `find` dá `None`.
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
  - `crates/linea-media/src/{lib.rs,latest.rs,tests.rs,mediaremote/adapter_io.rs}`;
  - `src-tauri/src/app_state.rs` (a assinatura nova do roteador, com `player: None` até a Task 5).

**Interfaces:**
- **Produces** (`linea_core::player`, JSON em camelCase; enums em kebab-case):
  - `QueueItem { video_id: String, title: Option<String>, channel: Option<String>, duration_ms: Option<u64>, thumbnail_url: Option<String>, unplayable: Option<Unplayable>, from: ItemSource, ~~fetched_at_ms: u64~~ }` (como foi feito: ganhou `artists: Vec<String>`, os artistas da linha de crédito do YouTube Music; o `fetched_at_ms` saiu com a guarda, emenda de 2026-12-15).
    - `enum ItemSource { Innertube, ~~DataApi,~~ Player }` (o `DataApi` saiu em 2026-12-15; um item `data-api` antigo é lido como `Player`).
    - `title`, `channel` e `thumbnail_url` são `Option` ~~por causa da guarda de 30 dias~~ (hoje, por causa do item de um build antigo, que volta só com o id, e do item que o player preenche).
  - `enum Unplayable { Invalid, Html5, NotFound, EmbedBlocked }`. A função `unplayable_for(code: u16) -> Option<Unplayable>` segue a tabela das Global Constraints.
  - `enum QueueOp { Remove { index: usize }, Move { from: usize, to: usize }, Play { index: usize }, Clear }`, com `#[serde(tag = "op", rename_all = "kebab-case")]`. (Como foi feito: a adição saiu do `QueueOp`; é `YouTubePlayer::add(items, next, play)`, chamada pelo comando `player_add(result: SearchResult, next, play)`, que monta o `QueueItem` no Rust a partir do resultado da busca.)
  - `struct Queue { items: Vec<QueueItem>, current: Option<usize>, position_ms: u64 }`, pura e com `Serialize`/`Deserialize`:
    - `apply(&mut self, op: &QueueOp)`: Remove e Move mantêm o `current` apontando para o mesmo item;
    - `next_playable(&self) -> Option<usize>`;
    - `previous(&self) -> Option<usize>`;
    - ~~`expire(&mut self, now_ms: u64) -> bool`: a guarda de 30 dias dos itens `DataApi`. Ao limpar um item vencido, troca o `from` para `Player` (o que voltar a ele vem do player, não da API, e não expira de novo). Devolve `true` só quando limpou algum campo; só então há regravação.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - `enum PlayerStatus { Idle, Loading, Playing, Paused, Buffering, Ended, Failed { reason: String } }`, com `#[serde(tag = "status", rename_all = "kebab-case")]`.
  - `struct PlayerState { queue: Vec<QueueItem>, current: Option<usize>, status: PlayerStatus, shown: bool, visible: bool, frame_ready: bool }`.
    - `shown`: o modo YouTube está aberto. `visible`: `shown` e a janela visível e não minimizada.
  - `enum ReportedState { Unstarted, Ended, Playing, Paused, Buffering, Cued }`, em kebab-case.
  - `struct PlayerReport { video_id: String, state: ReportedState, position_ms: u64, position_at_ms: u64, duration_ms: Option<u64>, error: Option<u16>, title: Option<String>, author: Option<String>, error_code: Option<String>, rate_permille: Option<u32> }` (os dois últimos vieram da revisão final: o `errorCode` do `getVideoData()` e a velocidade).
    - `title` e `author` vêm de `getVideoData()`. Eles só **preenchem** o que falta no item atual (o caso ~~da guarda de 30 dias~~ do item de um build antigo, que volta só com o id, e a duração idem); nunca trocam um título ou canal que veio da busca. Assim o `track_key()` não muda no começo da música (mudar reiniciaria letra, capa e sincronia no hub); só muda quando um item ~~expirado~~ sem título ganha o título real, o único caso em que resolver a letra de novo é o certo.
  - `enum PlayerCommand { Show, Load { video_id: String, play: bool, start_ms: u64 }, Play, Pause, Seek { position_ms: u64 }, Stop }`, com `#[serde(tag = "command", rename_all = "kebab-case")]`.
  - `struct YouTubePlayer`:
    - `new(queue: Queue, sink: Arc<dyn Fn(PlayerCommand) + Send + Sync>, persist: Arc<dyn Fn(&Queue) + Send + Sync>) -> Self`;
    - `queue(&self, op: QueueOp) -> PlayerState`;
    - `report(&self, report: PlayerReport)`;
    - `show(&self)`: abre o modo (manda `Show`);
    - `leave(&self)`: sai do modo. Manda `Pause` se o quadro estiver pronto e, na hora, sem esperar relatório (o quadro vai ser desmontado e o `Paused` pode nunca chegar): se o status era `Playing`, `Loading` ou `Buffering`, vira `Paused` (`Idle`, `Ended` e `Failed` ficam como estão), o último relatório congelado com `playing = false` na posição extrapolada, `shown = false`, quadro não pronto;
    - `set_window(&self, visible: bool, minimized: bool)`: o ticker chama só quando o par observado muda (transição), e os caminhos de esconder chamam direto; escondida → `hide`; minimizada → pausa;
    - `hide(&self)`: idempotente (só age na primeira vez, com o player ainda vivo, aberto ou só pausado depois de `leave`): manda `Stop` se o quadro estiver pronto; `shown = false`; quadro não pronto e nenhum `Load` guardado (a UI desmonta o quadro); `status = Idle`; `current()` fica `None` e os relatórios são ignorados até o próximo `Load` aceito; a fila, o `current` e a posição ficam;
    - `frame_ready(&self, session: u64)`: o quadro está pronto; manda o `Load` guardado ou, sem ele, `Load { play: false, start_ms: posição salva }` do item atual. (Como foi feito: leva a `session`, a estadia no modo, `PlayerState::session`, que cada abertura de um modo fechado incrementa; um `ready` de um quadro de outra estadia é ignorado);
    - `state(&self) -> PlayerState`.
  - `impl NowPlayingSource for YouTubePlayer`:
    - `name()` é `"youtube"`.
    - `current()`: `NowPlaying { source: "linea:youtube", title, artist: channel, album: None, video_id: Some(id), duration_ms, position_ms, position_at_ms, playing }`, a partir do último relatório do item atual. `None` depois de `hide`, ou sem relatório. Sem título conhecido, o título é o id.
    - `act()`:
      - `Play`, `Pause` e `Seek` viram comando;
      - `Next` e `Previous` andam na fila e dão `Load { play: visible, start_ms: 0 }`;
      - `Previous` no primeiro item volta ao início (`Seek { position_ms: 0 }`);
      - `false` sem item.
  - **Regras do `YouTubePlayer`** (todas testadas):
    - **Quadro pronto:** nenhum comando vai ao `sink`, exceto `Show`, enquanto o quadro não estiver pronto. Um `Load` nesse tempo substitui o guardado; `Play` com um `Load` guardado o torna `play: true`; `Pause`, `Seek` e `Stop` sem quadro não fazem nada (não há o que tocar).
    - `Load { play: true }` com `visible == false` (vale para `QueueOp::Play`, `Next`, `Previous` e o avanço do `Ended` com `play: true`):
      - quadro não pronto (modo fechado): manda `Show` e guarda o `Load` até `frame_ready`;
      - quadro pronto (janela só minimizada): manda `Show` e logo o `Load`, sem esperar `player_frame_ready`.
    - `Play` com `visible == false`:
      - quadro não pronto (modo fechado) e sem `Load` guardado: manda `Show` e guarda `Load { play: true, start_ms: posição salva }` do item atual (voltar a tocar depois de sair do modo continua do mesmo ponto);
      - quadro pronto (janela só minimizada): manda `Show` e logo `Play`, sem esperar `player_frame_ready` (que não vai se repetir).
    - **Dono de `shown`:** só o `YouTubePlayer`. Ele põe `shown = true` e a janela como visível sob o `Mutex` e, fora dele, manda `Show`; o `sink` só mostra a janela (`show_main`, síncrono) e nunca escreve no estado.
    - `leave` tocando: manda `Pause` (com o quadro pronto) e guarda a posição do último relatório.
    - `set_window(false, _)`: `hide`, com o modo aberto ou não (esconder a janela sempre devolve o relógio). `set_window(true, true)` tocando: `Pause`.
    - relatório `Ended`: avança para o próximo tocável com `Load { play: visible, start_ms: 0 }`. Sem próximo, o status vira `Ended`.
    - relatório com erro: aplica a tabela; o `153` vira `Failed { reason: "player-config" }` e nenhum `Load`.
    - fechado (`hide`), o player não é candidato no roteador, então `action play` dá 409. Volta a tocar pela fila (`QueueOp::Play`, que manda `Show` e depois o `Load`) ou por `show`.
    - toda mudança da fila, e a posição a cada pausa, `leave` e `hide`, chama `persist`.
  - **`SourceRouter::new(fake: Option<Arc<FakeSource>>, player: Option<Arc<dyn NowPlayingSource>>, system: Option<Arc<dyn NowPlayingSource>>)`.** O dono do relógio é o primeiro que vale, nesta ordem:
    1. fake com faixa;
    2. player tocando;
    3. sistema tocando;
    4. player com faixa;
    5. sistema.
  - **`PlaybackHub::with_options(source, resolver, HubOptions { artwork, sync, player: Option<Arc<YouTubePlayer>> })`:**
    - os construtores de hoje (`new`, `with_artwork`, `with_sync`) viram atalhos dela;
    - `AppState.player: Option<PlayerState>`.
  - **`linea_media::own`:**
    - **A regra, por SO** (medida na Task 1, `embed.md`, "Sessão de mídia do próprio webview"; escolha fixa por plataforma, regra 1 do `AGENTS.md`):
      - **Linux:** a sessão é `mpris:org.webkit.app-<sha256 do caminho absoluto do executável>`, seguida do fim ou de `.` (o WebKitGTK acrescenta `.Sandboxed.instance-<n>`). O hash é calculado na partida, a partir de `std::env::current_exe()`. Só o `source` decide.
      - **Mac e Windows:** o `source` é o do webview, igual para qualquer app que o embuta (`mediaremote:com.apple.WebKit.GPU` e `gsmtc:msedgewebview2.exe`; esses dois nomes são do SO, não do app, e ficam no código). Só o `source` filtraria a mídia de outros apps com webview, por isso a sessão só é do Linea se, além do `source`, o **artista** for igual (sem espaços nas pontas) ao `author` do último relatório aceito do player. Não se usa o título: no Mac, a sessão mostrou o título traduzido do vídeo ("Ed Sheeran - A Sua Forma"), diferente do `getVideoData().title`; o canal bateu nos 32 vídeos nos dois sistemas (medido em 2026-12-14).
    - **A célula do item próprio:** `linea_core::player::OwnCell` (um `Arc<RwLock<Option<String>>>` com o `author`), com `OwnCell::global()` para o processo.
      - O `YouTubePlayer` escreve nela a cada relatório aceito que traga `author`. `leave` e `hide` **não** a limpam: o webview pode manter a sessão pausada por um instante depois de desmontar o quadro, e esse "fantasma" nunca pode tomar o relógio (Review Focus 5). Ela só muda quando um relatório de outro vídeo é aceito.
      - `YouTubePlayer::new` usa `OwnCell::global()`; `YouTubePlayer::with_own_cell(queue, sink, persist, cell)` serve aos testes.
    - `OwnIdentity::current() -> OwnIdentity`: a regra do SO em que roda, com `OwnCell::global()`; `OwnIdentity::for_os(os, exe_path, cell)` monta a de qualquer SO nos testes;
    - `is_own_session(np: &NowPlaying, own: &OwnIdentity) -> bool` (usa `source` e, no Mac e no Windows, `artist`);
    - `Latest::default()` carrega `OwnIdentity::current()` (os três leitores usam `Latest::default()`, então todos ficam filtrados sem mexer em `dbus_io.rs` e `winrt_io.rs`); `Latest::with_own(OwnIdentity)` serve aos testes sintéticos por SO;
    - o filtro fica no ponto único que escolhe: `Latest::update` (`latest.rs`) descarta a sessão do próprio Linea antes do `choose`, e `Latest::refresh_if_newer` recusa um relatório dela. No Mac, o `needs_recheck` de `mediaremote/adapter_io.rs` ignora a sessão do próprio Linea, só chamando `is_own_session` (testado em `latest.rs`): esse arquivo só compila no Mac, e a mudança nele fica numa chamada, conferida pelo `media-macos` do CI.

- [ ] **Step 1: Testes que falham** (`player/tests.rs`, com um `sink` que grava os comandos):
  - `queue_ops_keep_the_current_item`: remover antes do atual e mover o atual mantêm o mesmo `video_id` como atual.
  - `add_next_goes_right_after_the_current`.
  - `play_outside_the_mode_shows_it_first`: os comandos são `[Show]`; depois de `frame_ready`, `[Show, Load{play:true}]`.
  - `commands_wait_for_the_frame`: antes de `frame_ready`, `Pause` e `Seek` não chegam ao `sink`; dois `Load` seguidos deixam só o último, que sai em `frame_ready`.
  - `the_restored_queue_is_cued_not_played`: um `YouTubePlayer` criado com fila e posição salvas, depois de `show` e `frame_ready`, manda `Load { play: false, start_ms: posição }`.
  - `leaving_the_mode_pauses_and_unloads`: tocando, `leave` manda `Pause`; `shown` fica `false`; um `show` + `frame_ready` depois manda `Load { play: false, start_ms: posição do último relatório }`.
  - `hiding_the_window_stops_and_frees_the_clock`: `set_window(false, false)` manda `Stop`; `current()` fica `None`.
  - `minimizing_pauses`: `set_window(true, true)` tocando manda `Pause` e não `Stop`.
  - `play_after_minimize_does_not_wait_for_the_frame`: minimizada, com o quadro pronto, `act(Play)` manda `[Show, Play]` na hora, e `QueueOp::Play { index: 1 }` manda `[Show, Load{play:true}]` na hora.
  - `leave_freezes_the_clock_without_a_report`: depois de `leave`, sem nenhum relatório novo, `current().playing` é `false` e a posição é a do instante do `leave`.
  - `play_after_hide_waits_for_the_new_frame`: depois de `hide`, `QueueOp::Play` manda só `[Show]`; o `Load` sai depois do próximo `frame_ready`.
  - `hiding_after_leave_frees_the_clock`: `leave` e depois `set_window(false, false)` deixam `current()` em `None`; um segundo `set_window(false, false)` não manda nada (idempotente).
  - `a_report_after_hide_does_not_bring_the_clock_back`: um relatório `Cued` do mesmo vídeo, chegando depois do `hide`, deixa `current()` em `None`. Um `QueueOp::Play` depois volta a aceitar relatórios.
  - `ended_advances_to_the_next_playable_video`.
  - `ended_while_hidden_never_plays`: com `visible == false`, o `Ended` dá `Load { play: false }`.
  - `blocked_videos_are_marked_and_skipped`: erro 150 no item 0 marca `embed-blocked` e dá `Load` do item 1.
  - `a_queue_of_blocked_videos_ends_without_looping`: 3 itens, os 3 com erro 101; no fim, status `Ended` e exatamente 3 `Load`.
  - `error_153_stops_instead_of_skipping_every_video`.
  - `a_report_for_the_previous_video_is_ignored`.
  - `the_players_title_fills_a_stale_item`: um item sem título recebe o `title`/`author` do relatório.
  - `the_players_title_never_replaces_the_search_title`: um item com título da busca mantém título, canal e `track_key()` quando o relatório traz outro `author`.
  - ~~`data_api_items_expire_after_30_days`: `expire` apaga título, canal, duração e miniatura de um item `DataApi` com 31 dias e mantém os de 29 dias e os `Innertube`.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - ~~`opening_the_mode_expires_old_items`: `show` aplica `expire` e chama `persist` só quando algo expirou; um segundo `show` não chama `persist`.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - ~~`a_refilled_item_does_not_expire_again`: um item `DataApi` vencido, limpo, depois preenchido pelo relatório do player, mantém o título no `expire` seguinte (`from == Player`).~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - `the_clock_is_the_players_last_report`: `position_now` extrapola a partir de `position_at_ms`, só no estado `Playing`.
  - `every_queue_change_is_persisted`.
  - **Roteador** (`playback/tests.rs`):
    - `player_playing_owns_the_clock`: o Spotify também toca, e o player ganha;
    - `another_player_playing_takes_over_a_paused_player`;
    - `paused_player_keeps_the_clock_over_a_paused_system`;
    - `fake_still_owns_the_clock`.
  - **Hub:** `player_state_is_in_the_state_json`.
  - **`linea-media`** (em `latest.rs`, testável em qualquer SO, com `OwnIdentity::for_os` de cada SO):
    - `lineas_own_session_is_never_a_candidate`: o `Latest` descarta a sessão do próprio Linea e mantém a de outro app; `refresh_if_newer` recusa a dela;
    - `linux_own_session_is_the_exact_exe_hash`: `mpris:org.webkit.app-<hash>.Sandboxed.instance-3` é própria; o hash de outro caminho e um prefixo do hash não são;
    - `a_webview_session_of_another_app_is_kept`: no Mac e no Windows, o mesmo `source` com outro artista fica, e sem `author` na célula nada é descartado;
    - `the_own_session_stays_filtered_after_leave_and_hide`: com a célula preenchida, a sessão pausada do webview continua descartada depois de `leave` e `hide`.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** Um `Mutex` só no `YouTubePlayer` guarda a fila, o último relatório, o status, `shown`, `visible`, o quadro pronto e o `Load` guardado. O `sink` e o `persist` são chamados fora dele.
- [ ] **Step 4:** os testes passam; o e2e base continua verde (o roteador mudou).
- [ ] **Step 5:** commit `feat(player): fila local e player do YouTube como dono do relógio enquanto toca`.

### Task 4: Busca: InnerTube e chave própria da API

(Como foi feito: a Task 4 entregou a busca WEB e a Data API como está abaixo; em 2026-12-15 a 🔍 passou ao YouTube Music, a busca WEB passou à sincronia e a Data API saiu, emenda no início das Global Constraints. Os itens que saíram estão riscados.)

**Files:**
- **Create:**
  - `crates/linea-core/src/youtube/{mod.rs,innertube.rs,data_api.rs,tests.rs}` (hoje `{mod.rs,music.rs,videos.rs,tests.rs}`);
  - `crates/linea-core/src/youtube/fixtures/{innertube-search.json,innertube-empty.json,~~data-api-search.json,data-api-videos.json~~}` (hoje, as respostas do YouTube Music e de vídeos);
  - `scripts/fixtures/capture-innertube.sh`: grava uma resposta real, aparada (hoje `capture-youtube-music.sh` e `capture-youtube-videos.sh`).
- **Modify:** `crates/linea-core/src/{lib.rs,artwork/data_url.rs,artwork/tests.rs}`.

**Interfaces:**
- **Produces:**
  - `SearchResult { video_id: String, title: String, channel: String, duration_ms: u64, thumbnail_url: Option<String>, from: ItemSource }`, com `SearchResult::into_item(self, now_ms: u64) -> QueueItem` (como foi feito: o resultado diz se é música ou vídeo, `kind`, e traz os `artists`; `into_item(self)` não leva mais a hora).
  - `#[async_trait] trait Searcher: Send + Sync { async fn search(&self, query: &str) -> Result<Vec<SearchResult>, SearchError>; }`
  - `enum SearchError { Network(String), Changed, ~~Quota, KeyRejected~~ }`. Para a UI, em kebab-case: `network | changed` ~~`| quota | key-rejected`~~ (os dois da chave saíram em 2026-12-15).
    - `Changed`: a InnerTube respondeu 200 num formato sem `twoColumnSearchResultsRenderer` (o YouTube mudou).
    - Zero vídeos num formato conhecido é `Ok(vec![])`.
  - `InnerTube::new(base_url: String, locale: Option<String>)`, com as constantes `INNERTUBE_BASE_URL = "https://www.youtube.com"` e `INNERTUBE_CLIENT_VERSION` (fixada).
  - ~~`DataApi::new(base_url: String, key: String)`, com `DATA_API_BASE_URL = "https://www.googleapis.com"`.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - ~~`searcher_for(key: Option<&str>, innertube: InnerTube, data_api_base: String) -> Arc<dyn Searcher>`: a chave, depois de `trim`, vazia ou ausente dá InnerTube; senão, `DataApi`.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - `artwork::data_url::kind_of(url: &str) -> Option<ImageKind>` (`pub(crate)`, com `enum ImageKind { Cover, Thumbnail }`):
    - `https://i.ytimg.com/...` (e, desde 2026-12-15, `https://yt3.googleusercontent.com/...`, a arte quadrada de uma música do YouTube Music) dá `Thumbnail`, com as mesmas travas do `mzstatic.com` (https, sem porta, sem usuário);
    - `*.mzstatic.com` dá `Cover`;
    - qualquer outra URL dá `None`;
    - o tipo do host decide também o cache em disco.

    A mensagem de `ArtworkFetchError::NotAllowed` passa a citar os dois hosts.
  - O download de uma miniatura de `i.ytimg.com` não grava no cache de disco ~~(guarda de 30 dias)~~ (nada do YouTube vai para o disco; a regra veio da guarda, que saiu); a capa do `mzstatic.com` continua gravando.

- [ ] **Step 1: Testes que falham**, contra um servidor local com os fixtures:
  - `innertube_results_parse_id_title_channel_duration_thumbnail`: `lengthText` `"3:34"` dá 214.000 ms e `"1:02:03"` dá 3.723.000; a miniatura é a maior da lista.
  - `live_streams_are_left_out`.
  - `innertube_request_is_fixed`: o corpo leva `clientName: "WEB"`, a versão fixada, `params: "EgIQAQ%3D%3D"` e `hl`/`gl` de `"pt-BR"`.
  - `an_unknown_shape_is_changed_not_empty`.
  - `no_results_is_an_empty_list`.
  - ~~`data_api_needs_two_calls_and_reads_iso_durations`: `PT3M34S` dá 214.000 e `PT1H2M3S` dá 3.723.000; o 1º pedido leva `videoEmbeddable=true`.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - ~~`data_api_quota_is_its_own_error`.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - ~~`a_rejected_key_is_its_own_error`.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - ~~`the_key_decides_the_backend`: `None`, `""` e `"  "` dão InnerTube; `"k"` dá a Data API.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - `ytimg_thumbnails_are_allowed_and_lookalikes_are_not`: `https://i.ytimg.com/vi/x/hqdefault.jpg` passa; `http://i.ytimg.com/…`, `https://i.ytimg.com.evil.example/…` e `https://i.ytimg.com:8443/…` não passam.
  - `ytimg_thumbnails_are_not_kept_on_disk`: depois de baixar uma miniatura do servidor local (com o host permitido por um seam de teste do próprio módulo), o diretório do cache não tem arquivo novo; uma capa continua gravando.
  - `#[ignore] innertube_live_search_finds_a_known_clip`: a busca real `"Olivia Rodrigo the cure"` tem `OA2YUsJyQI0` entre os resultados.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O fixture da InnerTube vem do `capture-innertube.sh`. São metadados públicos de vídeo, sem letra.
- [ ] **Step 4: Verificar.**
  - Os testes passam.
  - Na máquina Linux de testes: `cargo test -p linea-core -- --ignored innertube_live` passa, e o tempo da busca real vai para a mensagem do commit.
- [ ] **Step 5:** commit `feat(youtube): busca pela InnerTube, ou pela Data API com a chave da pessoa`. (Como foi feito: o commit saiu assim; a emenda de 2026-12-15 mudou o resto.)

### Task 5: O modo YouTube no app (Rust)

**Files:**
- **Create:**
  - `src-tauri/src/player/{store.rs,commands.rs,window.rs}`.
- **Modify:**
  - `src-tauri/Cargo.toml` (`tauri-plugin-opener`);
  - `src-tauri/src/{lib.rs,app_state.rs,window.rs,settings.rs}`, `src-tauri/src/player/{mod.rs,frame.rs}`;
  - `src-tauri/tauri.conf.json`: a `csp` e a `devCsp` ganham `frame-src http://localhost:*`; a janela `main` passa a `"create": false` (o Rust a cria a partir da mesma configuração, para ter `on_new_window`); `bundle.linux.deb.depends`;
  - `scripts/bundle-config.test.ts`, `THIRD_PARTY.md` (`tauri-plugin-opener`).

**Interfaces:**
- **Consumes:** Tasks 1, 3 e 4.
- **Produces:**
  - `player::window`:
    - `pub enum Outside { OpenInBrowser, Deny }` e `pub fn outside_action(url: &str) -> Outside`: `http`/`https` vão para o navegador (`tauri-plugin-opener`); o resto é negado.
    - a `main` é criada no `setup` por `WebviewWindowBuilder::from_config(app, &config.app.windows[0])` com:
      - `on_new_window`: sempre `Deny` na janela, com `outside_action` decidindo se abre no navegador (o gancho vale também para `window.open` vindo de um quadro, nos três webviews);
      - sem `on_navigation` (ver Global Constraints: o sandbox do quadro é que impede a navegação do topo).
  - **Permissões:** nenhum comando novo exige permissão nova. A `main` é local e o app não declara manifesto de ACL (`AppManifest`), e o Tauri só confere a ACL dos comandos do app quando há manifesto ou a origem é remota (`tauri-2.13.0/src/webview/mod.rs`). O `capabilities/default.json` não muda.
    - `pub fn show_main(app: &AppHandle)`: mostra, desminimiza e foca a `main`.
  - **Esconder:** `window::hide_on_close` e o item "Mostrar/Esconder" da bandeja chamam `YouTubePlayer::hide` antes de esconder. O botão de fechar da UI passa a chamar o comando `hide_main` (que faz o mesmo) em vez de `getCurrentWindow().hide()`. O ticker de 4 Hz lê `is_visible()` e `is_minimized()` da `main` e chama `set_window` só quando o par muda em relação à última leitura (`window_transition(prev, now) -> Option<(bool, bool)>`, pura), cobrindo o que o SO fizer por fora. Uma leitura velha de "escondida" não cancela um `Show` recém-pedido porque o ticker só age em transição: para cancelar, ele teria de ter lido "visível" e depois "escondida". O único caso é esconder e reabrir em menos de 250 ms, com o ticker lendo entre os dois; para fechá-lo, `hide_main` e o caminho da bandeja atualizam a última leitura do ticker (`(false, false)`) no mesmo instante em que escondem, e `show_main` a atualiza para `(true, false)` antes de devolver.
  - **`sink` do `YouTubePlayer`:**
    - `Show` é tratado no Rust: só `show_main` (síncrono). Quem escreve `shown` é o `YouTubePlayer`;
    - o resto vai como `app.emit_to("main", "linea://player-command", cmd)`.
  - **`player::store`:**
    - `queue_path()` e ~~`key_path()`~~ (hoje `legacy_key_path()` e `drop_legacy_key`, só para apagar a chave de um build antigo), em `$LINEA_CONFIG_DIR` (mesma regra de `settings_path`);
    - `load_queue(&Path, now_ms: u64) -> Queue` (hoje `load_queue(&Path)`): arquivo corrompido dá fila vazia; ~~aplica `expire` e regrava o arquivo se algo expirou~~ (hoje: regrava o arquivo quando ele tinha itens `data-api` de um build antigo, `Queue::from_json`);
    - `save_queue(&Path, &Queue) -> io::Result<()>`, atômica;
    - ~~`load_key(&Path) -> Option<String>`;~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
    - ~~`save_key(&Path, Option<&str>) -> io::Result<()>`: modo `0600` no Unix; `None` apaga.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - **Comandos Tauri** (todos da janela `main`):
    - `player_mode(open: bool)`: `true` chama `show`; `false` chama `leave`;
    - `hide_main()`;
    - `player_frame_ready(session: u64)` (a estadia do quadro que ficou pronto, ver `frame_ready`);
    - `player_add(result: SearchResult, next: bool, play: bool) -> PlayerState` (a adição; o `player_queue` não adiciona);
    - `player_search(query: String) -> Result<Vec<SearchResult>, String>`. O erro é o kebab de `SearchError`~~, e o buscador é escolhido por `searcher_for` a cada busca, com a chave do disco~~ (hoje a busca é sempre a do YouTube Music);
    - `player_choose(result: SearchResult) -> PlayerState` (2026-12-15): escolher um resultado na janela comum pausa o player do sistema e toca o vídeo no modo YouTube;
    - `player_queue(op: QueueOp) -> PlayerState`;
    - `player_report(report: PlayerReport)`;
    - `player_config() -> PlayerConfig { frame_url: String, frame_origin: String, fake: bool }`. No release, `fake` é sempre `false`;
    - ~~`youtube_key_present() -> bool` e `set_youtube_key(key: Option<String>) -> bool`.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - **Configurações:** `Settings.last_player_size: Option<[u32; 2]>` (o tamanho do modo YouTube, lembrado).
  - **Partida (`lib.rs`):**
    - o builder registra `.plugin(tauri_plugin_opener::init())`;
    - o `AppContext` passa a ser criado no início do `.setup`, com o `AppHandle` (o `sink` precisa dele para `show_main` e `emit_to`);
    - a `main` é criada logo depois (`from_config(...).on_new_window(...).build()?`), **antes** de `install_tray`, `start_ticker` e `control::server::start`, que contam com ela.
  - **`AppContext`:**
    - ganha `player: Arc<YouTubePlayer>`, o `FrameServer` (vivo até o fim do app) e o `InnerTube` com o idioma do sistema;
    - o hub é criado por `with_options`, com `player: Some(...)`;
    - o roteador recebe o player.
  - **Bandeja:** ganha "YouTube" (pt-BR e inglês), que chama `show`.

- [ ] **Step 1: Testes que falham:**
  - `window_transition_reports_only_changes`: a mesma leitura duas vezes não dá nada; visível → escondida dá `(false, false)`; visível → minimizada dá `(true, true)`.
  - `outside_links_open_in_the_browser`: `https://www.youtube.com/watch?v=x` e `https://ads.example/x` vão para o navegador; `file:///etc/passwd` e `javascript:x` são negados.
  - `queue_survives_a_restart`: a gravação e a leitura dão a mesma fila e a mesma posição; um arquivo corrompido dá fila vazia.
  - ~~`loading_rewrites_expired_items`: um `queue.json` com um item `DataApi` de 31 dias, depois de `load_queue`, já não tem o título no disco.~~ (Como foi feito: virou a leitura de um `queue.json` antigo, `app_state.rs`, que mantém o id e o lugar de um item `data-api` e apaga dele o resto no disco.)
  - ~~`the_key_file_is_private` (Unix, modo `0600`) e `clearing_the_key_removes_the_file`.~~ (Como foi feito: virou `an_older_builds_key_is_deleted_at_startup_and_never_logged`.)
  - ~~`the_key_never_reaches_the_state_json`: com chave salva, o JSON do `AppState` não contém o valor.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - `the_frame_refuses_other_parents`: o `frame-ancestors` do `/yt-frame.html` servido pelo `AppContext` é exatamente `parent_origins(cfg!(windows), tauri::is_dev())`.
  - Em `bundle-config.test.ts`:
    - `the_global_csp_only_adds_the_player_frame`: a `csp` e a `devCsp` são as de hoje mais `frame-src http://localhost:*`, e nada mais muda (sem script, imagem ou conexão remota).
    - `the_main_window_is_created_by_the_app`: `create: false` e a configuração da janela igual à de hoje.
    - `deb_declares_the_gstreamer_codecs`.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
  - O `.deb` ganha `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav`.
  - A `main` criada no Rust mantém tudo o que a configuração dava (tamanho, transparência, sem moldura, sempre por cima).
- [ ] **Step 4: Verificar.**
  - Os testes passam. O clippy passa com e sem `control`.
  - O e2e base continua verde.
  - O build de release (`cargo build -p linea --release`) compila.
- [ ] **Step 5:** commit `feat(player): modo YouTube no app, com quadro por localhost, fila salva e comandos`.

### Task 6: A superfície YouTube: vídeo, letra, fila e busca

**Files:**
- **Create:**
  - `src/player/{YouTubeSurface.svelte,PlayerFrame.svelte,frameBridge.ts,frameBridge.test.ts,report.ts,report.test.ts,layout.ts,layout.test.ts}`;
  - `src/player/{SearchPanel.svelte,QueuePanel.svelte,PlayerLyrics.svelte,~~KeySettings.svelte~~}` (o `KeySettings` saiu com a chave em 2026-12-15);
  - `src-tauri/src/player/frame/yt-frame.test.ts`: testes do script do quadro com um `YT` e uma `window` falsos (bun).
- **Modify:**
  - `src-tauri/src/player/frame/yt-frame.js` (o script do quadro da Task 1 ganha o protocolo de mensagens completo);
  - `src/App.svelte`: a superfície `youtube`, o redimensionamento ao entrar e sair, o botão "Ou deixe o Linea tocar: YouTube" no estado `idle` (`data-action="openPlayer"`, spec 4.1), e o botão de fechar chamando `hide_main`;
  - `src/lib/{surface.ts,surface.test.ts,state.ts,state.test.ts,i18n.ts,i18n.test.ts,fixtures.ts}`;
  - a faixa de cima da `YouTubeSurface` tem "voltar à letra" (`data-action="leavePlayer"`) e "esconder" (`data-action="hideWindow"`, que chama `hide_main`); o `WindowControls.svelte` não muda;
  - `scripts/snapshots.ts`: os fixtures novos (pelo `?fixture=` que já existe no `index.html`).

**Interfaces:**
- **Consumes:** os comandos e o evento da Task 5.
- **Produces:**
  - `surfaceFor` ganha `playerShown: boolean` em `SurfaceInput`: com ele, a superfície é `youtube`, antes de qualquer outra regra.
  - **Ramo próprio:** em `App.svelte`, `surface === "youtube"` é um ramo de topo, fora do `<FloatingPanel>` (cuja raiz é `data-tauri-drag-region`) e sem o `WindowControls` de hoje (que só aparece no hover e tem `backdrop-filter`). A `YouTubeSurface` tem a sua faixa de cima, com os botões sempre visíveis e a área de arrastar só nela.
  - **Tamanho:** ao entrar em `youtube`, a UI guarda o tamanho para onde voltar (vindo do mini-player, o `sizeBeforeCompact`, como faz o `dock()`; senão, o tamanho atual), zera `compactApplied` e solta o tamanho fixo do mini-player se houver (antes de o efeito do `wantsCompact` rodar), põe o mínimo de 480 × 520 e vai para `lastPlayerSize ?? 960 × 600`. Ao sair, grava `lastPlayerSize`, volta o mínimo de hoje e o tamanho de antes. A ordem usa o `inWindow` que já existe.
  - **O que não pode quebrar o modo:**
    - o efeito do `wantsCompact` retorna cedo na superfície `youtube` (senão, 350 ms depois, o `unfix()` devolveria o mínimo de 320 × 54);
    - o `onResize` não destrava o `dockLocked` na superfície `youtube` (crescer para 960 × 600 vindo da Barra não pode apagar a Barra travada do disco); ao sair do modo para a Barra, ela continua travada;
    - o `dock()` passa a gravar `{ ...settings, dockLocked: true, lastTallSize }` (hoje grava sem o `...settings`, o que apagaria `lastPlayerSize`).
  - **Fixtures:** `PfbFixture.surface` ganha `"youtube"` e `PfbFixture.synced?: boolean`; o `synced` do `App.svelte` passa a `fixture ? (fixture.synced ?? true) : view.synced`, e a linha ativa de fixture passa a `synced ? fixture.currentLineId : null`, para o `youtube-lyrics-unsynced` mostrar a letra sem tempo e sem linha destacada.
  - `playerLayout(width: number, height: number): { mode: "beside" | "below"; header: Rect; video: Rect; panel: Rect }`, para a área abaixo da faixa de cima (`CHROME_ROW_HEIGHT`):
    - `beside` quando `width >= 800 && width / height >= 1.3`;
    - no `beside`, o painel tem `clamp(round(width * 0.36), 320, 440)` de largura; o vídeo fica com o resto, em 16:9, com a altura limitada pela altura livre (a largura cai para manter 16:9) e centralizado nela;
    - no `below`, o vídeo tem a largura toda e a altura `min(round(width * 9 / 16), altura livre − 200)`; a largura cai para manter 16:9 quando a altura limita;
    - o layout não tem margem em volta do vídeo: o vídeo encosta nas bordas da sua área, para os 480 × 270 caberem no mínimo de 480 × 520;
    - o vídeo nunca fica abaixo de 480 × 270 dentro do mínimo da janela;
    - `Rect = { x, y, width, height }`.
  - `toReport(snap: { videoId: string; state: number; currentTimeS: number; durationS: number; nowMs: number; error: number | null; title: string | null; author: string | null }): PlayerReport`:
    - o `state` numérico vira `ReportedState` (`-1` → `unstarted`, `0` → `ended`, `1` → `playing`, `2` → `paused`, `3` → `buffering`, `5` → `cued`); só `playing` conta como tocando no Rust;
    - a posição é `round(currentTimeS * 1000)`, no instante `nowMs`;
    - `durationMs` é `null` quando `durationS <= 0`.
    - Se a Task 1 mediu que o anúncio aparece de outro jeito, a regra que a medição pedir entra aqui, coberta por `an_ad_keeps_the_content_position`.
  - **Protocolo do quadro** (`postMessage`, objetos com `linea: 1`):
    - pai → quadro: `{ linea: 1, command: PlayerCommand }`;
    - quadro → pai: `{ linea: 1, ready: true }` no `onReady`; `{ linea: 1, snapshot }` a cada `onStateChange`, `onError` e 250 ms.
  - `yt-frame.js`:
    - carrega a API pela tag `<script>` que o servidor escreveu (o `iframe_api` real, ou o `/yt-fake.js` no modo falso); nenhum outro caminho;
    - cria o `YT.Player` com exatamente os `playerVars` das Global Constraints;
    - `Load{play:true}` → `loadVideoById({ videoId, startSeconds })`; `Load{play:false}` → `cueVideoById({ videoId, startSeconds })`; `Play` → `playVideo`; `Pause` → `pauseVideo`; `Seek` → `seekTo(s, true)`; `Stop` → `stopVideo`;
    - aceita mensagens só de `window.parent` e das origens de `data-parent-origins`.
  - `frameAttributes(): { sandbox: string; allow: string }` em `frameBridge.ts`: os atributos do iframe do quadro, numa função só, usada pelo `PlayerFrame` e pelo teste.
  - `frameBridge.ts` (pai): liga `linea://player-command` ao `postMessage` do quadro; aceita só mensagens do `contentWindow` do quadro e da origem `frame_origin`; converte retratos com `toReport` e chama `player_report`; o `ready` chama `player_frame_ready` com a `session` do quadro.
  - **DOM:**
    - `data-surface="youtube"`, `data-player-layout="beside|below"`;
    - `data-yt-player` no iframe do quadro;
    - `data-player-tab="lyrics|queue|search"`;
    - `data-result-index`, `data-queue-index`, `data-queue-current`, `data-unplayable`;
    - `data-search-error`, `data-player-status`.
  - `WireState.player` (com `frameReady`) e `WireNowPlaying.videoId` em `state.ts`; `ViewState.videoId`, e `trackKey(view)` passa a incluir o `videoId` (dois vídeos de mesmo título e canal são faixas diferentes para os `hold` de play e seek).

- [ ] **Step 1: Testes que falham:**
  - `video_never_smaller_than_480x270`: uma grade de tamanhos de 480 × 520 a 1920 × 1200, incluindo 1920 × 520 e 800 × 520.
  - `wide_windows_put_lyrics_beside` (1100 × 600) e `tall_windows_put_lyrics_below` (520 × 700).
  - `the_panel_never_overlaps_the_video`: retângulos disjuntos (vídeo, painel e faixa de cima) na grade toda.
  - `the_youtube_surface_comes_first`: com `playerShown`, `surfaceFor` dá `youtube` mesmo sem faixa, na altura da Barra e sem letra.
  - `entering_youtube_keeps_the_dock_lock_and_the_player_minimum` (teste das funções puras que o `App.svelte` usa: a decisão do `onResize` e a do `wantsCompact` recebem a superfície e não agem em `youtube`).
  - `dock_keeps_the_other_settings`: a função que monta as configurações do `dock()` preserva `lastPlayerSize`.
  - `track_key_includes_the_video_id`.
  - `buffering_is_not_playing`.
  - `an_ad_keeps_the_content_position`: um retrato com o estado e a posição do modelo de anúncio dá a posição do conteúdo e o estado conforme a regra. (A Task 1 não viu anúncio: o retrato é do modelo, Global Constraints, "Anúncios", não de uma medição.)
  - `error_codes_pass_through`.
  - `state_maps_the_player_and_the_video_id`.
  - `frame_messages_from_other_origins_are_ignored` (`frameBridge.test.ts`): uma mensagem de outra origem, ou de outra janela com a origem certa, não chama `player_report`.
  - `the_frame_is_sandboxed_without_top_navigation` (`frameBridge.test.ts`): `frameAttributes()` dá exatamente o `sandbox` e o `allow` das Global Constraints, sem `allow-top-navigation`.
  - `yt-frame.test.ts`:
    - `the_player_vars_are_exactly_the_allowed_ones`: o `YT.Player` falso recebe só `playsinline`, `enablejsapi`, `origin` e `widget_referrer`, com os controles ligados;
    - `commands_from_other_origins_are_ignored`;
    - `load_cues_or_plays_from_the_saved_position`;
    - `ready_and_snapshots_reach_the_parent`.
  - `i18n_has_every_key_in_both_languages` (o teste que já existe, agora com as chaves novas).
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
  - **Faixa de cima:** arrastar a janela, o título do vídeo e os botões (voltar à letra, esconder), fora do retângulo do vídeo. Nada de vidro ou scrim na superfície `youtube`: o fundo é opaco.
  - **Painel:** o que não é vídeo (letra, fila e busca) fica em abas, dentro do retângulo do painel.
  - **Busca:** roda ao apertar Enter ou o botão, nunca a cada tecla.
  - **Resultados:**
    - miniatura de 128 × 72 (CSS fixo, `min-width: 120px; min-height: 70px`) por `artwork_data_url`;
    - título, canal e duração;
    - "Tocar" adiciona como próximo e toca;
    - "Adicionar à fila".
  - **Fila:** item atual marcado, motivo de "indisponível", tocar, remover, subir e descer. Item sem título (~~guarda de 30 dias~~ um item de um build antigo, que voltou só com o id) mostra "Vídeo do YouTube" e o id. A fila mostra a miniatura de cada item, em 128 × 72 (decisão do dono de 2026-12-15, na Task 9: os cartões das telas antigas, com a miniatura do vídeo). Não é a medida `QUEUE_ROW.thumb` de 48 px do painel antigo: o cartão da fila toca o item, e uma miniatura que inicia a reprodução tem ≥ 120 × 70, então vale a mesma de 128 × 72 da busca.
  - **Letra (`PlayerLyrics`):** usa as peças puras de hoje (`activeLineId`, `instrumentalDisplayLines`, `wordHighlight`, as medidas de `design.ts`), com uma linha pequena de status da sincronia.
    - A lente do `PlayingTwoCol` não é extraída: ela é amarrada à capa e ao vidro, que não existem na superfície `youtube`.
  - ~~**`KeySettings`:** "Usar a minha chave da API do YouTube", com campo, salvar, remover e a indicação de chave presente. Nunca mostra o valor salvo.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - **Fixtures do rig:** com `?fixture=youtube-…`, o `PlayerFrame` desenha um bloco vazio no lugar do iframe (sem rede), com as mesmas medidas.
- [ ] **Step 4: Verificar.**
  - Os testes passam; `bun run typecheck` limpo.
  - `scripts/snapshots.ts` gera `youtube-beside`, `youtube-below`, `youtube-search`, `youtube-queue-blocked` e `youtube-lyrics-unsynced` (na Task 9 viraram as seis capturas `youtube-{beside,below}-{lyrics,search,queue}`, mais `youtube-lyrics-unsynced`).
  - Lidos e medidos por mim:
    - nada sobre o vídeo;
    - vídeo ≥ 480 × 270;
    - miniaturas ≥ 120 × 70;
    - espaços iguais entre grupos;
    - nada cortado no meio do glifo.
- [ ] **Step 5:** commit `feat(player): superfície YouTube com vídeo, letra ao lado ou embaixo, fila e busca`.

### Task 7: Prova em background nos três sistemas, com player e busca falsos

**Files:**
- **Create:**
  - `src-tauri/src/player/frame/yt-fake.js`: o `YT.Player` falso, servido em `/yt-fake.js` só no build `control` com `LINEA_YT_FAKE=1`.
  - `tests/media/fixtures/youtube-catalog.json`;
  - `tests/media/youtube-fake.ts`: InnerTube ~~e Data API falsas~~ falsa (hoje o YouTube Music e a busca de vídeos), no formato real, a partir do catálogo e contando os acessos.
  - `tests/e2e/player.e2e.test.ts`;
  - `scripts/run-app.ts`: sobe o app de teste no Mac e no Windows e roda um comando. Recusa rodar sem `LINEA_ALLOW_WINDOWS=1`, para nunca abrir janela na máquina de quem desenvolve.
  - `.github/workflows/player.yml`: `player-linux` (`run-linux.sh`), `player-macos` (`macos-15`) e `player-windows` (`windows-2025`).
- **Modify:**
  - `src-tauri/src/control/{server.rs,mod.rs}`, `src-tauri/src/app_state.rs`, `src-tauri/src/player/frame.rs` (`LINEA_INNERTUBE_URL`, ~~`LINEA_DATA_API_URL`~~ e `LINEA_YT_FAKE`, só no `control`), `src-tauri/src/player/window.rs` (o opener gravado no `control`), `src-tauri/Cargo.toml` (o `webkit2gtk` opcional);
  - `tools/linea-ctl.ts`, `tools/linea-ctl.test.ts`;
  - `tests/media/lrclib-fake.ts`: aceita uma lista de letras, para servir ao mesmo tempo "Linea player one" e as letras dos testes de hoje;
  - `scripts/headless/run-linux.sh`: cria e exporta `LINEA_CONFIG_DIR="$(mktemp -d)"` (apagado no `on_exit`), como já faz com o cache, e passa as variáveis novas;
  - `tests/e2e/sync.e2e.test.ts`: `wordsFile(prefix)` passa a receber o prefixo do arquivo (`"local-"` no teste de hoje, `"lineasyncfx"` no novo), para um teste nunca ler o arquivo do outro no mesmo cache; o teste novo limpa o player (`player clear` e `window --hide`) no `finally`;
  - `.github/workflows/ci.yml`: o `release-guard` ganha `LINEA_INNERTUBE_URL`, ~~`LINEA_DATA_API_URL`~~ (saiu em 2026-12-15), `LINEA_YT_FAKE`, `yt-fake` e `openedUrls` (`gate-record` entrou na Task 1); o `sync-linux` ganha `LINEA_YT_FAKE=1`.
  - `scripts/macos/capture-modes.sh`: exporta `LINEA_YT_FAKE=1` e captura também a superfície `youtube`, `beside` e `below`, com a fila montada por `ctl player add` (sem rede).

**Interfaces:**
- **Rotas de controle:**
  - `POST player/search {query}` → `{results}` ou `{error}`;
  - `POST player/queue {op...}` → `PlayerState`;
  - `POST player/mode {open: bool}`;
  - ~~`POST player/key {key: string | null}`;~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - `POST player/audio {videoId, file}`: o áudio local da sincronia para aquele vídeo, como `GivenAudio`.
  - No build `control` no Linux, a `main` liga `javascript-can-open-windows-automatically` do WebKitGTK (por `with_webview`, com o `webkit2gtk` como dependência opcional do alvo Linux ligada só pela feature `control`). O padrão do WebKitGTK é desligado e o wry não muda (`wry-0.58.2/src/webkitgtk/mod.rs`): sem isso, o `window.open` do teste, que não vem de um gesto, seria barrado antes do `on_new_window`. No release continua desligado (o clique real tem gesto); no WKWebView e no WebView2 o `window.open` chega ao gancho sem mudança.
  - No build `control`, o "abrir no navegador" é gravado (`state.control.openedUrls`) e não executado, para um teste nunca abrir o navegador; `state.control.windows` conta as janelas do app. O `GET state` da CLI passa a embrulhar o `AppState` (`#[serde(flatten)]`) com `control: { openedUrls, windows }`, em `control/server.rs`; nada disso entra no `linea-core` nem no release. O `release-guard` ganha `openedUrls`.
  - `window {hide: true}` passa por `hide_main` (o mesmo caminho do botão). O corpo de `window` vira um enum sem tag (`Resize { width, height }` ou `Hide { hide: true }`), e um corpo parcial como `{"width":420}` continua dando 400 (o teste de `control/mod.rs` segue valendo); `{"hide": false}` também dá 400.
- **`linea-ctl`:**
  - `player search Q`;
  - `player add --id --title --channel --duration [--next]`;
  - `player play N`, `player remove N`, `player move A B`, `player clear`;
  - `player open|leave`;
  - ~~`player key K|--clear`;~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - `player audio ID FILE`;
  - `window --hide`;
  - `wait --player playing|paused|ended|idle|failed`.
- **Catálogo** (ids de 11 caracteres, canal "Linea E2E"):
  - `lineaplay01`: "Linea player one", 20 s;
  - `lineaplay02`: "Linea player two", 20 s;
  - `lineablock1`: "Linea player blocked", erro 150;
  - `lineaadvid1`: "Linea player ad", 5 s de anúncio e depois 30 s. A Task 1 não observou anúncio, então o comportamento é um modelo (estado não-PLAYING com a posição parada), não uma medição;
  - `lineasyncfx`: "Linea sync fixture", 44 s.
- **As buscas falsas:**
  - devolvem os itens cujo título contém a consulta, sem diferenciar maiúsculas;
  - ~~a Data API falsa responde `403 quotaExceeded` para a chave `quota` e `400 keyInvalid` para `bad`.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
- **O `YT.Player` falso:**
  - roda dentro do quadro de verdade (servido pelo `FrameServer`, por `http://localhost`), então o e2e passa pelo mesmo caminho de mensagens, origens e CSP da produção;
  - cria um elemento vazio no lugar do iframe do YouTube, com o mesmo tamanho;
  - o relógio anda com o relógio de parede, só tocando;
  - implementa `loadVideoById`, `cueVideoById`, `playVideo`, `pauseVideo`, `seekTo`, `stopVideo`, `getCurrentTime`, `getDuration`, `getPlayerState`, `getVideoData` e `isMuted`;
  - dispara `onReady`, `onStateChange` e `onError` como a API real, com `onReady` atrasado em 300 ms (para o teste de corrida).

- [ ] **Step 1: Testes que falham.** Instância própria (`LINEA_E2E_PLAYER=1`), com LRCLIB e NetEase falsos que conhecem "Linea player one" / "Linea E2E" e o LRC de `tests/media/fixtures/sync-fixture.lrc`:
  - `the_frame_loads_inside_the_main_window`, o primeiro, porque todos os outros dependem dele: `player open` dá `data-surface="youtube"`, o iframe `[data-yt-player]` aponta para `http://localhost:<porta>/yt-frame.html`, e `player_frame_ready` chega (o `state.player` registra).
  - `search_queue_play_and_the_player_owns_the_clock`:
    - a busca `"linea player"` devolve os 4 itens `lineaplay01`, `lineaplay02`, `lineablock1` e `lineaadvid1`, ~~sem chave e só pela InnerTube falsa~~ (hoje pelo YouTube Music falso);
    - adicionar `lineaplay01` e tocar dá `nowPlaying.source == "linea:youtube"` e `videoId == "lineaplay01"`;
    - a posição anda;
    - a letra fica `found` em < 3 s;
    - a linha ativa aparece;
    - as miniaturas dos resultados medem ≥ 120 × 70 (`getBoundingClientRect`).
  - `the_first_play_after_entering_the_mode_is_not_lost`: com o modo fechado, `player play 0` abre o modo e o vídeo toca, mesmo com o `onReady` atrasado.
  - `the_video_is_never_covered`:
    - em 1100 × 600 (`beside`) e em 520 × 700 (`below`; cabe na tela do Xvfb, de 1280 × 800, e na dos runners), `eval` amostra uma grade de 5 × 5 com `document.elementFromPoint` sobre o retângulo do iframe;
    - os 25 pontos caem no iframe;
    - o retângulo tem ≥ 480 × 270.
  - `ended_advances_and_a_blocked_video_is_skipped`: fila `[lineaplay01, lineablock1, lineaplay02]`; `action seek 19000`; depois o item 1 fica `embed-blocked` e `lineaplay02` toca.
  - `hiding_the_window_stops_the_player_and_frees_the_clock`: `window --hide` deixa `state.player.shown == false` e `nowPlaying == null` (sem fonte do sistema no Xvfb).
  - `leaving_the_mode_pauses_and_coming_back_shows_it_paused`: tocando, `player leave` dá `status: paused` e a superfície deixa de ser `youtube`; `player open` volta com o mesmo vídeo parado, na posição de antes (±500 ms).
  - `playing_from_the_queue_reopens_the_mode`: depois de `window --hide`, `action play` dá 409 e `player play 0` deixa a janela visível, a superfície `youtube` e o player tocando.
  - `an_ad_never_moves_the_active_line`: com `lineaadvid1` no anúncio, `positionMs < 500` e a linha ativa nula durante os 5 s.
  - ~~`quota_error_never_falls_back_to_innertube`: com `player key quota`, a busca dá `data-search-error="quota"`, e os acessos à InnerTube falsa não mudam.~~ (Como foi feito: saiu em 2026-12-15, ver a emenda no início das Global Constraints.)
  - `a_popup_from_the_frame_opens_no_window`: o falso abre `window.open("https://www.youtube.com/watch?v=lineaplay01")` a pedido do teste (mensagem `{ linea: 1, test: "open" }`, só no `yt-fake.js`); o app continua com uma janela só (`state.control.windows == 1`) e a URL aparece em `state.control.openedUrls`.
  - `transport_from_the_lyrics_drives_the_player`: com o player tocando, `player leave`, depois `click [data-action=playPause]` na superfície da letra retoma o player (o modo volta a abrir antes de tocar).
  - **Em `sync.e2e.test.ts`:** `player_video_is_corrected_from_its_own_audio`. Com `player audio lineasyncfx <fixture>`, adicionar e tocar `lineasyncfx` leva `lyrics.sync.status` a `corrected` em ≤ 60 s desde `found`, sem nenhuma busca de faixa equivalente.
  - `linea-ctl.test.ts`: os pedidos de cada subcomando novo.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
  - Com `LINEA_YT_FAKE=1`, o `FrameServer` sobe em `FrameApi::Fake`, e `player_config().fake` dá `true`.
  - O `run-app.ts` faz no Mac e no Windows o que o `run-linux.sh` faz no Linux:
    - cache e configuração novos;
    - `LINEA_SYNC_OFFLINE=1`;
    - espera a CLI responder;
    - roda o comando;
    - mata o app.
- [ ] **Step 4: Verificar.**
  - Na máquina Linux de testes, com o `run-linux.sh`:
    - os e2e de hoje continuam verdes;
    - `player.e2e.test.ts` passa 12/12;
    - `sync.e2e.test.ts` passa 2/2 com `LINEA_E2E_SYNC=1`.
  - No CI: `player-linux`, `player-macos` e `player-windows` verdes; o `release-guard` verde.
  - As capturas da superfície `youtube` no Mac (`ui.yml`) são lidas e medidas como na Task 6.
- [ ] **Step 5:** commit `test(player): busca, fila, relógio, erros e anúncio em background nos três sistemas`.

### Task 8: YouTube real, documentação e entrega ao dono

**Files:**
- **Create:** `tests/e2e/player-youtube.e2e.test.ts` (`LINEA_E2E_YOUTUBE=1`; sem ele, pula; com ele, a falta de rede ou de codec reprova).
- **Modify:**
  - `scripts/headless/run-linux.sh`:
    - `GST_PLUGIN_FEATURE_RANK=pulsesink:NONE,pipewiresink:NONE,alsasink:NONE,osssink:NONE,oss4sink:NONE,openalsink:NONE,jackaudiosink:NONE`, para o `autoaudiosink` do WebKitGTK cair no `fakesink`: o player anda e nenhum som sai (emenda da Task 8, rodada 1: `oss4sink` e `openalsink` entraram na lista, porque o `autoaudiosink` testava os dois antes do `fakesink`; a regra 4 do AGENTS.md vence o valor literal original);
    - `LINEA_SYNC_OFFLINE` passa a aceitar `0` explícito, só para este teste.
  - `.github/workflows/player.yml`: um job manual (`workflow_dispatch`) por SO para o teste real.
  - `AGENTS.md`: a seção do player (modo YouTube na janela flutuante, quadro por localhost, seams, como rodar cada e2e).
  - `docs/heranca.md`: os módulos novos ("novos") e os números medidos.
  - `docs/spikes/sync-gate/results/embed.md`.

- [ ] **Step 1: Teste que falha.** `real_youtube_plays_with_lyrics_and_sync`:
  - a busca real `"Olivia Rodrigo the cure official video"` tem `OA2YUsJyQI0`;
  - adicionar e tocar leva a posição a ≥ 10 s em ≤ 30 s, sem erro (nem 153);
  - a posição anda no ritmo do relógio de parede, com ±10 % de folga. Sem isso, um `fakesink` que não segue o relógio passaria e invalidaria o tempo da sincronia;
  - a letra fica `found`;
  - com `LINEA_SYNC_OFFLINE=0` e `LINEA_E2E_RUNTIME_DIR`, `lyrics.sync.status` chega a `corrected`. O tempo desde `found` é impresso.
- [ ] **Step 2: Rodar no Linux** (WebKitGTK, Xvfb, com os codecs do GStreamer instalados), no PC Linux de testes (IP residencial; o runner do GitHub recebe a tela anti-bot):
  - com `GST_DEBUG=autodetect:4`, o log mostra o `fakesink`;
  - o teste passa.
- [ ] **Step 3: Rodar o mesmo teste pelo `scripts/run-app.ts`** no Mac do dono e na VM Windows, com binários compilados no `macos-15` e no `windows-2025` do GitHub e baixados do artefato (como na Task 1; no Mac, com o `mediaremote-adapter` compilado e `LINEA_MEDIAREMOTE_DIR`, senão a fonte do sistema não existe e a conferência do `OwnIdentity` passaria por vazio).
  - Registrar, por SO:
    - o tempo até tocar;
    - o tempo até `corrected`.
  - Conferir que a sessão do próprio webview não toma o relógio (`OwnIdentity`). Vale tanto no build `control` quanto no app empacotado (`cargo tauri build`), porque o bundle id e o executável mudam entre os dois.
  - Se a tela anti-bot aparecer aqui (e não apareceu na Task 1), o teste reprova e os números vão ao dono, como no portão.
- [ ] **Step 4: Documentar.**
  - `AGENTS.md`, `docs/heranca.md` (números do Step 2 e do Step 3) e `embed.md`.
  - O `AGENTS.md` diz: "o player do YouTube é o modo YouTube da janela flutuante; o vídeo vem de um quadro servido por `http://localhost`; o e2e com YouTube real só roda por `workflow_dispatch`".
- [ ] **Step 5: Mandar ao dono.** As capturas da superfície `youtube` (Mac do CI e Linux, nos layouts `beside` e `below`, com busca e fila), já lidas e medidas por mim. Ele julga a beleza; o merge espera o OK dele (spec 7.4).
- [ ] **Step 6:** commit `test(player): YouTube real nos três webviews; docs`.

---

## Decisões do dono (2026-12-08)

1. **O player é um modo da janela flutuante**, não uma janela própria.
   - Ele viu as duas formas desenhadas e escolheu o modo, sabendo que, no modo YouTube, a janela não pode ser Barra nem mini-player (o vídeo precisa de 480 × 270 e nada pode ficar sobre ele).
   - Consequência técnica: a `main` emoldura um quadro por `http://localhost` (a origem dela continua a do Tauri). Esse encaixe é o portão da Task 1.
2. **Sair, fechar, minimizar e cobrir.**
   - Sair do modo pausa; fechar ou esconder a janela para e devolve o relógio; minimizar pausa; coberta continua tocando.
3. **Onde rodam o portão e o teste com YouTube real:** nas máquinas do GitHub, primeiro.
   - A tela anti-bot já foi vista lá (`RESULTS.md`, item 115). Se aparecer de novo, é resultado do portão: o plano para e os números vão ao dono.
   - Apareceu (2026-12-08, duas rodadas): ver a decisão 8.
4. ~~**Chave da API:** arquivo próprio com modo `0600` na pasta de configuração.~~ (Superada em 2026-12-15: a opção da chave saiu, ver a emenda.)
5. **A fila volta ao reabrir o app**, parada no item e na posição em que estava, sem tocar sozinha.
6. **Busca sem chave: InnerTube próprio.**
   - O dono perguntou por que não o yt-dlp: cada busca abre um processo Python novo (~2 s, medido na busca da faixa equivalente), contra um pedido HTTP direto.
   - Se a InnerTube mudar, a busca mostra "mudou" até a próxima versão do app~~; quem tiver a própria chave segue buscando~~ (a chave saiu em 2026-12-15).
7. **Identidade do cliente para o YouTube:** aceitar o risco.
   - A regra pede Referer `https://<id do app>`; o caminho medido manda `http://localhost:<porta>`, e não há como pôr um Referer https próprio num iframe do WKWebView e do WebKitGTK. O plano manda também `widget_referrer` com o id do app; a regra prevê só "funcionalidade reduzida".
   - O teste real (Task 8) acompanha; se o YouTube reduzir algo, volta ao dono com os números.
8. **YouTube real em máquinas com IP residencial** (2026-12-08, depois do portão).
   - No GitHub, os três webviews deram PARA: 31 dos 32 clipes com erro 150 e `errorCode` `"auth"` (a tela "Sign in to confirm you're not a bot"), nenhum 153. No PC Linux de testes, com IP residencial, o mesmo portão deu 32/32 (`embed.md`).
   - O dono escolheu medir em casa: o Linux no PC de testes, o Mac no Mac dele (uma vez, no horário que ele escolher; a janela abre e toca som) e o Windows numa VM Windows 11 recriada no PC (a anterior não existe mais).
   - O GitHub fica com o e2e do player falso (Task 7) e com a compilação do portão; o portão roda lá só por `workflow_dispatch`.
   - Resultado (2026-12-14, `embed.md`): Linux 32/32 e Mac 32/32, PASSA; VM Windows 26/32, PARA pela regra estrita, com os 6 restantes começando tarde (6,4 a 42,8 s) sob carga do PC, sem erro, anúncio, 153 nem tela anti-bot. O dono aceitou o Windows como aprovado; o plano segue para a Task 2.
