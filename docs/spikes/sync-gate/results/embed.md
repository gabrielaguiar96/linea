# Task 9: player oficial do YouTube no webview do Tauri

Data: 2026-12-06. Probe em `spikes/sync-gate/embed-probe/`, no repo privado arquivado `lyric-overlay-plus`. A página usa a IFrame Player API, com o vídeo mudo, e toca cada vídeo por 15 s.

O teste roda no WebKitGTK 2.52 (o motor do Tauri no Linux) dentro de Docker (Ubuntu 24.04) com Xvfb, sem tela e sem som. Foram 32 clipes, entre eles VEVO, HYBE e K-pop, J-pop, PT-BR e um upload de fã. O oEmbed confirmou que todos permitem embed.

| Como a página é servida | Tocou ≥10 de 15 s | Erros |
|---|---|---|
| `tauri://localhost` (padrão do Tauri) | 0/32 | 153 em todos ("Erro de configuração do player") |
| `tauri://localhost` com `origin` e `widget_referrer` explícitos | 0/5 | 153 |
| `http://localhost:<porta>` (plugin localhost do Tauri) | **32/32** | nenhum |
| `http://localhost`, repetição com 20 vídeos | 17/20 | nenhum; 3 ficaram carregando (estado 3) por 7–15 s, numa máquina carregada |

## Achados

- **Erro 153:** o YouTube exige um Referer HTTP(S), e o esquema próprio do Tauri não manda nenhum. No Linux, o app precisa servir a janela do player por `http://localhost`, com o plugin oficial `tauri-plugin-localhost`. Os parâmetros `origin` e `widget_referrer` não resolvem.
- **Codecs:** o WebKitGTK sem `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav` decodifica só o vídeo VP9, sem nenhum áudio (nem Opus nem AAC), e o player fica parado em -1. Era o caso da máquina Linux de testes. O pacote Linux do app tem que declarar essas dependências. No contêiner, com os pacotes, tudo funciona.
- **A posição do player** (`getCurrentTime`) muda a cada ~50 ms, que é o limite da amostragem.
- **Anúncios:** nas duas capturas com imagem não havia anúncio, e a terceira saiu preta. A amostra é pequena e não é conclusiva.
- **Não medido:**
  - WKWebView no Mac e WebView2 no Windows. As máquinas do GitHub recebem a tela anti-bot do YouTube, então esse teste precisa de outra máquina (a máquina Windows de testes foi apagada).
  - Se `tauri://localhost` no Mac (WKWebView) manda Referer. Se não mandar, vale a mesma saída por localhost.

# Quadro por localhost nos três webviews (plano 5, Task 1)

Data: 2026-12-08. O encaixe novo: a página pai vem do esquema próprio do Tauri (`tauri://localhost` no Mac e no
Linux, `http://tauri.localhost` no Windows), com a CSP global nova (`frame-src http://localhost:*`), e só emoldura
o quadro `http://localhost:<porta>/yt-frame.html`, servido por `player::frame` com os cabeçalhos de produção. O
quadro carrega a IFrame Player API e cria o player com os `playerVars` de produção.

- **Como roda:** o app de medição é `src-tauri/examples/embed_gate.rs`; o roteiro,
  `src-tauri/src/player/frame/gate.js`; os 32 clipes, `scripts/fixtures/embed-gate-videos.json` (os mesmos do
  spike); o `probe watch` de `linea-media` roda ao lado; tudo por `scripts/embed-gate/run.sh`.
  - No GitHub (`.github/workflows/embed-gate.yml`): `gate-linux` (`ubuntu-24.04`, WebKitGTK, Xvfb, áudio no
    `fakesink`), `gate-macos` (`macos-15`, WKWebView) e `gate-windows` (`windows-2025`, WebView2).
  - Em casa, com IP residencial (decisão do dono 8 do plano 5): o PC Linux de testes (Ubuntu, WebKitGTK, Xvfb,
    áudio no `fakesink`, com `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav`), o Mac do dono e uma VM
    Windows 11. Mac e Windows rodam os binários do artefato `gate-bin-*` do CI (`LINEA_GATE_EXAMPLES`).
- **Por vídeo:** `loadVideoById` sem `mute()` e sem clique, leitura a cada 250 ms por 15 s.
- **Tocou:** ≥ 10 s de conteúdo em 15 s.
- **Tela anti-bot:** `getVideoData().errorCode == "auth"` sem tocar (ou parado em −1 sem erro). As capturas de
  tela dos jobs do GitHub mostram "Sign in to confirm you're not a bot" nesses vídeos.
- Runs do GitHub: 48087747019 (commit cdce43f; o Linux travou no `apt-get`) e 48109923068 (commit 3651fe9).
  PC Linux: commit 3651fe9. VM Windows 11: binários do artefato `gate-bin-windows` do run 48133267188 (commit 70e2757),
  rodada de 2026-12-14. Mac do dono: os mesmos exemplos compilados no Mac a partir do commit 70e2757, mesma data.

| Webview (máquina) | Tocou ≥10 de 15 s | Som sem gesto (estado 1, `isMuted() == false`) | 153 | Tela anti-bot | Outros erros |
|---|---|---|---|---|---|
| WebKitGTK (`ubuntu-24.04`, GitHub) | 1/32 | 1/32 | 0 | 31/32 | nenhum |
| WKWebView (`macos-15`, GitHub, 2 rodadas) | 0/32 e 0/32 | 0/32 e 1/32 | 0 | 31/32 nas duas | nenhum |
| WebView2 (`windows-2025`, GitHub, 2 rodadas) | 1/32 e 1/32 | 1/32 e 1/32 | 0 | 31/32 nas duas | nenhum |
| **WebKitGTK (PC Linux, IP residencial)** | **32/32** | **32/32** | 0 | 0 | nenhum |
| **WKWebView (Mac do dono, IP residencial)** | **32/32** | **32/32** | 0 | 0 | nenhum |
| WebView2 (VM Windows 11, IP residencial, PC carregado) | 26/32 | 32/32 | 0 | 0 | nenhum |

- No GitHub, o único clipe liberado foi sempre o `dQw4w9WgXcQ`. Ele tocou no Linux (1º estado 1 em 599 ms) e no
  Windows (750 e 751 ms). No Mac, numa rodada ficou carregando por 45 s; na outra começou só aos 7,2 s e somou
  7,6 s de conteúdo em 15 s, abaixo da regra.
- Nenhum 153 em nenhuma máquina: o YouTube aceita o encaixe nos três webviews.
- O bloqueio é do IP, não do webview: o mesmo binário de Linux que deu 1/32 no GitHub deu 32/32 no PC.
- No PC Linux, o 1º estado 1 veio entre 540 e 1663 ms (mediana 810 ms).
- No Mac do dono, o 1º estado 1 veio entre 750 e 1766 ms (mediana 758 ms).
- Na VM Windows (4 núcleos, sem placa de vídeo nem de som), a rodada coincidiu com dois jobs de outro projeto no
  mesmo PC (carga ~22 em 12 núcleos). Nos 26 que tocaram, o 1º estado 1 veio entre 500 e 4516 ms (mediana 1005 ms).
  Os 6 abaixo da regra começaram todos, sem erro e sem anúncio, só tarde: 4 ficaram carregando 16,4 s, 16,5 s,
  34,7 s e 42,8 s antes do 1º quadro (`jZGpkLElSu8`, `4NRXx6U8ABQ`, `JleoAppaxi0`, `IHNzOHi8sJs`); `9bZkp7q19f0`
  começou aos 6,4 s e somou 8,2 s; `dQw4w9WgXcQ` começou aos 0,7 s e somou 9,7 s, porque a leitura de 250 ms
  chegou a ficar 4,2 s parada (um passo > 2 s não conta como avanço). Nesses vídeos o intervalo entre leituras
  chegou a 8 s: a VM inteira travava, não só o vídeo.

## Relógio

Em reprodução normal: a diferença entre o avanço de `getCurrentTime()` e o de `Date.now()` em janelas de 5 s, e o
passo entre leituras.

| Webview (máquina) | Mediana \|deriva\| (ms), por vídeo | Pior \|deriva\| (ms) | Passo da posição (mediana / máx., ms) |
|---|---|---|---|
| WebKitGTK (PC Linux, 32 vídeos) | 0 a 1 | 89 (clipe 0; os outros, ≤ 42) | 270 / 549 |
| WebKitGTK (GitHub, 1 vídeo) | 1 | 8 | 270 / 295 |
| WKWebView (Mac do dono, 32 vídeos) | 0 a 1 | 2 | 252 / 276 |
| WebView2 (GitHub, 1 vídeo por rodada) | 0 e 1 | 2 | 250 / 252 |
| WebView2 (VM Windows, PC carregado, 28 vídeos com janela medida) | 1 a 2 em 18; 17 a 615 em 10 | 3218 | 251 / 3461 |

- O passo de ~250–270 ms é a própria amostragem de 250 ms: a posição muda a cada leitura.
- O pior caso de 89 ms veio no primeiro vídeo da rodada, com o PC carregado por outros trabalhos (carga ~10 em 12
  núcleos).
- Na VM Windows, as medianas acima de 2 ms e os piores casos de segundos vêm das mesmas travadas da VM sob carga
  (passo máximo de 3,5 s entre leituras); não é deriva do player.

## Anúncio

Não observado em 32 vídeos (PC Linux, IP residencial), em 32 vídeos (Mac do dono), em 32 vídeos (VM Windows) nem nos liberados do GitHub: nenhum vídeo mudou de duração ou
de id durante a reprodução, e nenhum teve a posição voltando (`timeResets` 0). Para o modo de anúncio do player falso (Task 7),
não há sequência medida a reproduzir. Os modos de anúncio do player falso são um modelo, não uma medição.

## Sessão de mídia do próprio webview

O `source` e o título que a fonte do sistema vê enquanto o quadro toca, e como cada SO deriva o id da sessão de um
app (bundle id, nome do executável ou AUMID, nome no barramento MPRIS ou pid). A Task 3 calcula o id do próprio
Linea com essa regra.

| SO | `source` visto | Título visto | Regra do id |
|---|---|---|---|
| Linux (MPRIS) | `mpris:org.webkit.app-<sha256>.Sandboxed.instance-<n>` | o título do vídeo; artista = canal | `<sha256>` é o SHA-256 do caminho absoluto do executável (conferido no GitHub e no PC: caminhos diferentes, hashes diferentes, os dois batem) |
| macOS (MediaRemote) | `mediaremote:com.apple.WebKit.GPU` | o título do vídeo; artista = canal | o processo de GPU do WebKit, igual para qualquer app com WKWebView, não o bundle id do app |
| Windows (GSMTC) | `gsmtc:msedgewebview2.exe` | o título do vídeo; artista = canal | o executável do WebView2, igual para qualquer app com WebView2, não o AUMID do app |

No Mac e no Windows o `source` não distingue o Linea de outro app com webview: a Task 3 precisa casar também o
canal do item atual, não só o `source`. (Como foi feito: só o canal, contra o artista da sessão, na `OwnCell`; o
título não entra na regra. Entre dois vídeos a célula aceita o canal do item que está carregando e o último
relatado, porque o webview pode publicar a sessão nova antes do primeiro relatório; teste
`between_videos_both_sessions_are_own`.)

## Decisão

**Passa (2026-12-14), com o Windows aceito pelo dono.**

- Nas máquinas do GitHub, o portão dá PARA nos três webviews pela tela anti-bot, com o encaixe aceito (nenhum 153).
  O dono decidiu medir em máquinas com IP residencial (decisão 8 do plano 5).
- PC Linux (WebKitGTK) e Mac do dono (WKWebView): PASSA pela regra estrita, 32/32 com som sem gesto, sem 153 e sem
  tela anti-bot.
- VM Windows 11 (WebView2): PARA pela regra estrita, 26/32. Os 6 abaixo da regra começaram todos, sem erro, sem
  anúncio e sem tela anti-bot, só tarde, com a VM travando sob carga do PC (ver "Achados"). Som sem gesto 32/32,
  nenhum 153. O dono decidiu, em 2026-12-14, aceitar o Windows como aprovado em vez de repetir a rodada.
- O plano segue para a Task 2.

# YouTube real no app (plano 5, Task 8)

Data: 2026-12-14. O app inteiro, não o portão: a busca real (InnerTube), a fila, o quadro de `http://localhost`, a
letra real (LRCLIB) e a sincronia real (CrispASR com o nano Q8). O teste é `tests/e2e/player-youtube.e2e.test.ts`
(`real_youtube_plays_with_lyrics_and_sync`, só com `LINEA_E2E_YOUTUBE=1`); no CI, só por `workflow_dispatch`.

- **Roteiro:** busca `"Olivia Rodrigo the cure official video"`; a resposta tem que trazer `OA2YUsJyQI0` (a
  "performance video", 2º ou mais abaixo na lista, conforme a rodada); põe na fila e toca; exige 10 s de posição
  em até 30 s, sem erro (153 incluso); compara 10 s de posição com 10 s de relógio (±10 %); exige a letra em
  `found` e a sincronia em `corrected`.
- **Onde rodou:** o PC Linux de testes (WebKitGTK sob Xvfb, áudio no `fakesink`) e uma VM Windows 11 (WebView2, 4
  núcleos, sem placa de vídeo nem de som), ambos com IP residencial; a VM roda os binários do artefato
  `youtube-bin-windows` do CI por `scripts/youtube-real.ts`. O Mac do dono roda o mesmo roteiro com o artefato
  `youtube-bin-macos`.
- **Som no Linux:** `run-linux.sh` tira de cena os sinks de verdade (`GST_PLUGIN_FEATURE_RANK=pulsesink:NONE,…`).
  Na 1ª rodada, com `GST_DEBUG=autodetect:5,GST_ELEMENT_FACTORY:4`, o `autoaudiosink` ainda testava `oss4sink` e
  `openalsink`, que não estavam na lista. Na rodada 1 da revisão eles entraram (também no `embed-gate.yml` e no
  plano), e o teste passou a exigir `GST_DEBUG` com `autodetect:5` no Linux e a checar o log: nenhuma linha
  `Testing` e um `fakesink` criado. Medido no PC Linux: o `autoaudiosink` termina ("done trying") sem testar sink
  nenhum e cria o `fakesink`; o vídeo toca e nada sai em dispositivo nenhum.
- **Carga:** o PC é compartilhado com o CI de outro projeto; a carga (em 12 núcleos) vai em cada linha.

| SO (rodada, carga) | Busca | `playing` | 10 s de posição | Ritmo | `found` | `corrected` (desde `found`) |
|---|---|---|---|---|---|---|
| Linux (1, ~9) | 1198 ms | 2220 ms | 12253 ms | 1,0000 | (medido tarde nesta rodada) | (medido tarde nesta rodada) |
| Linux (2, ~10) | 1541 ms | 2470 ms | 12377 ms | 1,0000 | 3219 ms | 10924 ms |
| Linux (3, ~36) | 1137 ms | 2569 ms | 12527 ms | 1,0000 | 4599 ms | 16494 ms |
| Linux (4, ~8, revisão 1) | 1238 ms | 2860 ms | 12817 ms | 1,0000 | 3216 ms | 12294 ms |
| Linux `.deb` extraído (release, ~10) | 1167 ms | 2862 ms | 12833 ms | 1,0001 | 3617 ms | não: `unavailable(download)`, o 403 abaixo |
| Linux AppImage (release, build local com `bundleMediaFramework`, ~10) | 1071 ms | 6270 ms | 16166 ms | 1,0000 | 7219 ms | 4902 ms |
| Windows (A, ~10) | 1296 ms | 1861 ms | 11980 ms | 1,0000 | 2884 ms | (não chegou: a rodada parou antes, ver "Identidade") |
| Windows (B, 50–66) | 1226 ms | 4953 ms | 15119 ms | 0,9842 | 6120 ms | não: `unavailable(asr)` 195 s depois |
| Windows (C, ~14) | 1627 ms | 2686 ms | 12657 ms | 0,9996 | 4575 ms | 68738 ms |
| Windows (D1, ~3, revisão 1) | 1087 ms | 2470 ms | 12464 ms | 1,0000 | 5253 ms | 20355 ms |
| Windows (D2, ~3, revisão 1) | 1136 ms | 2652 ms | 12575 ms | 0,9999 | 3630 ms | 24193 ms |
| Mac (1, Mac do dono, 3ed0d3c) | 1167 ms | 3209 ms | 13095 ms | 1,0000 | 6269 ms | não: `unavailable(download)` 18,0 s depois |
| Mac (2, Mac do dono, 65f0735) | 919 ms | 1846 ms | 11824 ms | 1,0000 | 3848 ms | 14808 ms |

Tempos contados do comando de tocar, menos a busca e o `corrected`. Em todas as rodadas, a origem da letra foi
`lrclib` e o `nowPlaying` foi `linea:youtube` com o título do vídeo.

- **Windows, rodada B:** a sincronia começou a ouvir 41 s depois de `found` e desistiu com `unavailable(asr)` 155 s
  depois, no CPU (a VM não tem placa de vídeo), com o PC sob carga de 50 a 66 e a VM travando (intervalo máximo
  entre leituras do quadro de 34 s). Cada pedido ao CrispASR tem 60 s de limite (`asr/crisp.rs`).
- **Windows, rodada C** (os mesmos binários, o PC de volta a carga ~14): passou inteira. Dos 68,7 s até
  `corrected`, 39,8 s foram achando o áudio (`finding-audio`) e 28,9 s ouvindo, no CPU.
- **Windows, rodadas D1 e D2** (binários de 7c848f1, PC quieto: carga de 2,6 a 3,7 durante a rodada e nenhum CI
  de outro projeto rodando): `corrected` 20,4 e 24,2 s depois de `found`. Tudo passou menos uma checagem nova da
  revisão: a sessão do webview depois de esconder a janela (ver medição 1). Por partes em "Sincronia por partes".

## Sessão de mídia do próprio webview, no app (medição 1)

- **Linux:** no build de controle, o barramento tem
  `org.mpris.MediaPlayer2.org.webkit.app-<sha256>.Sandboxed.instance-<n>`, e `<sha256>` é o SHA-256 do caminho
  do executável (`/proc/<pid>/exe`), o mesmo que `OwnIdentity` calcula. Nenhum nome de GApplication aparece no
  barramento: o Tauri só passa um app id ao GTK com `app.enableGTKAppId`, que o `tauri.conf.json` não liga. Por
  isso o app empacotado segue a mesma regra, com o hash do caminho onde ele estiver instalado.
- **App empacotado (Linux, rodada 1 da revisão):** `bun tauri build --features control` no PC Linux, e o mesmo e2e
  com `LINEA_APP_BIN` apontando para o pacote:
  - `.deb` extraído (`dpkg-deb -x`): executável `<pasta>/usr/bin/linea`; a fonte do sistema viu
    `org.webkit.app-<sha256 desse caminho>.Sandboxed.instance-57`, o nome que `OwnIdentity` calculou.
  - AppImage, montado pelo FUSE (um build local com `bundleMediaFramework: true`, ver abaixo): executável
    `/tmp/.mount_Linea_<aleatório>/usr/bin/linea` (muda a cada abertura); a fonte do sistema viu o hash desse
    caminho, o mesmo de `OwnIdentity` na mesma abertura. Passou inteiro: tocar em 6,3 s (carga ~10), letra, `corrected` 4,9 s depois de `found`, sessão própria vista e
    nunca tomada como relógio.
  - Sem `bundleMediaFramework`, o AppImage não toca: sem o GStreamer dentro do pacote, o WebKitGTK não achou o
    `appsink` e o player caiu no erro 5 em 1,7 s. Com `bundle.linux.appimage.bundleMediaFramework: true`, num
    build local (a chave não está no repositório), o mesmo e2e passou inteiro. O plugin gstreamer do
    linuxdeploy precisa de `patchelf` na máquina que empacota. O `.deb` segue declarando as dependências.
  - Dono da chave: o plano 8, Task 1 (`docs/plans/2026-12-14-fase1-empacotamento.md`), no
    `tauri.linux.conf.json`, com a máquina de build fixada (e o `patchelf` nela) e a prova num `ubuntu:24.04`
    vazio.
- **O filtro não é vazio no Linux:** com a janela escondida, a fonte do sistema ainda vê a sessão do webview
  (`…|OliviaRodrigoVEVO`) e o relógio do app fica em `null`: o app não toma a própria sessão como relógio.
- **Mac (rodadas 1 e 2):** tocando, a fonte do sistema vê `mediaremote:com.apple.WebKit.GPU|OliviaRodrigoVEVO` e
  o relógio do app é `linea:youtube`; com a janela escondida, a sessão continua visível e o relógio fica em `null`.
- **Windows:** tocando, a fonte do sistema vê `gsmtc:msedgewebview2.exe|OliviaRodrigoVEVO` e o relógio do app é
  `linea:youtube` (todas as rodadas). Com a janela escondida (o player para), a sessão continuou visível só na
  rodada C (carga ~14); nas rodadas B (os mesmos binários de C, mas com a VM travando), D1 e D2 (PC quieto,
  binários novos) ela some (`none`) já na 1ª leitura. O bloco do teste que esconde e lê não mudou de C para D, e
  o código do produto entre os dois binários (0da9672 → 7c848f1) não mexe na janela nem no esconder. Duas
  leituras cabem nos dados: o WebView2 desfaz a sessão ao acaso, ou ela dura mais sob carga; só uma rodada A/B
  seguida, com o PC quieto (binários de C contra os novos), separa as duas. A 1ª versão da revisão exigia ver a
  sessão depois de esconder, e no Windows essa checagem falhou em D1 e D2; a regra abaixo a substituiu. Em todas
  as rodadas o relógio do app ficou em `null`.
- **Regra do teste depois de esconder (decisão do coordenador, 2026-12-15):** o que importa é o relógio do app
  em `null` depois de esconder (nem a sessão própria nem outra), e isso é sempre exigido. Se a fonte do sistema ainda vê a sessão, o filtro foi
  exercitado (`exercised`); se ela sumiu, nada pode tomar o relógio, e o teste passa dizendo `not exercised
  (session gone)` na linha `MEASURE checks`. A prova ao vivo de que o filtro funciona no Windows é a rodada C:
  a sessão visível depois de esconder e o relógio do app em `null`.
- **Linux também:** em 1 das 9 rodadas com a regra nova (bf1c6ce, debug 6), a sessão MPRIS do webview já tinha
  sumido na 1ª leitura depois de esconder (`not exercised (session gone)`); nas outras 8, e em todas as
  anteriores, continuou visível. Então sumir não é só do WebView2.

## Minimizar e voltar (medição 2)

- **Linux:** não medido. Sob Xvfb não há gerenciador de janelas, e a janela nunca lê `minimized`.
- **Windows (rodadas D1 e D2):** depois de `action play`, visível e não minimizada em 13 e 12 ms, `playing` em 286
  e 277 ms.
- **Windows (rodada C):** minimizar pausou o vídeo (estado 2 em 29,72 s). Depois de `action play` (o tocar da
  letra, que mostra a janela e retoma), a janela leu visível e não minimizada em 133 ms e o player voltou a
  `playing` em 386 ms, de 29,80 s, sem voltar ao zero; não pausou de novo.
- **Windows (rodada B):** 141 e 549 ms, mas com `player play 0`, que recomeça o item do zero (é o contrato da
  fila); por isso o teste passou a usar `action play`.
- **Mac (rodadas 1 e 2):** minimizar pausou o vídeo; depois de `action play`, a janela leu visível e não
  minimizada em 464 e 382 ms e o player voltou a `playing` em 485 e 628 ms.
- O que não é medido fica explícito e fixo por SO no teste (`KNOWN_GAPS`): hoje só o Linux, pelo Xvfb sem
  gerenciador de janelas; no Mac e no Windows minimizar é exigido.

## Granularidade de `getCurrentTime` (medição 3)

Paradas falsas = leituras seguidas em `PLAYING`, a ≥ 100 ms uma da outra, com a mesma posição (a regra de
`STALL_GAP_MS`).

| SO (rodada) | Pares ≥ 100 ms | Mesma posição | Isoladas | Intervalo entre leituras (mediana / máx.) |
|---|---|---|---|---|
| Linux (1) | 122 | 0 | 0 | 270 / 291 ms |
| Linux (2) | 121 | 0 | 0 | 270 / 290 ms |
| Linux (3, ~36) | 107 | 0 | 0 | 270 / 4241 ms |
| Linux (4, ~8) | 103 | 0 | 0 | 270 / 612 ms |
| Linux `.deb` (~10) | 104 | 0 | 0 | 270 / 308 ms |
| Linux AppImage (build local com `bundleMediaFramework`, ~10) | 103 | 0 | 0 | 270 / 299 ms |
| Mac (1) | 113 | 0 | 0 | 270 / 320 ms |
| Mac (2) | 111 | 0 | 0 | 270 / 274 ms |
| Windows (B, 50–66) | 339 | 30 | 2 | 251 / 34078 ms |
| Windows (C, ~14) | 284 | 0 | 0 | 252 / 266 ms |
| Windows (D1, ~3) | 125 | 0 | 0 | 251 / 264 ms |
| Windows (D2, ~3) | 121 | 0 | 0 | 251 / 265 ms |

No Windows B, as 30 repetições caem nas travadas da VM (as 2 isoladas com 520 e 540 ms entre leituras); com a VM
sem travar (rodada C), nenhuma. A posição muda a cada leitura, e a regra fica como está.

## Anúncio (medição 4)

Nenhum anúncio em nenhuma rodada: o `video_id` não mudou, a duração ficou em 296,6 s desde o 1º estado 1, nenhum
estado fora de −1, 1, 2 e 3 apareceu, e a posição só voltou a zero
no Windows B, pelo `player play 0` (que recomeça de propósito). Nada a mudar na letra por anúncio.

## Identidade (medição 5, decisão 7 do dono)

O que o quadro do YouTube recebe, lido do próprio `src` do iframe que a IFrame API cria:

| SO | Página | Quadro | `document.referrer` do quadro | `origin` | `widget_referrer` | `gporigin` |
|---|---|---|---|---|---|---|
| Linux | `tauri://localhost` | `http://localhost:<porta>` | vazio | o do quadro | `https://app.linea.desktop` | ausente |
| Mac | `tauri://localhost` | `http://localhost:<porta>` | vazio | o do quadro | `https://app.linea.desktop` | ausente |
| Windows (antes) | `http://tauri.localhost` | `http://localhost:<porta>` | `http://tauri.localhost/` | o do quadro | `http://tauri.localhost/` | `http://tauri.localhost/` |
| Windows (com `referrerpolicy="no-referrer"`, D1 e D2) | `http://tauri.localhost` | `http://localhost:<porta>` | vazio | o do quadro | `https://app.linea.desktop` | ausente |

- No Linux, o `widget_referrer` que o quadro pede (`https://app.linea.desktop`) chega como está.
- No Windows, a página `http://tauri.localhost` manda Referer ao quadro (é http para http), e a IFrame API troca o
  `widget_referrer` pedido pelo `document.referrer` e acrescenta `gporigin`. O dono decidiu (2026-12-14) pôr
  `referrerpolicy="no-referrer"` no iframe do quadro (`src/player/PlayerFrame.svelte`, fixado em
  `frameBridge.test.ts`). Medido depois, na VM Windows (D1 e D2): o quadro não recebe Referer, o
  `widget_referrer` chega como pedido (`https://app.linea.desktop`), sem `gporigin`, e o vídeo toca igual.
- Nenhum sinal de "funcionalidade reduzida": tocou com som, sem 153, sem tela anti-bot, título e canal lidos.

## Sincronia por partes (rodada 1 da revisão)

No build de controle, o log do app (`app.log`) recebe os passos da sessão de sincronia (`linea_sync` em INFO,
`src-tauri/src/control/log.rs`): o yt-dlp pronto, o download (ms e bytes), a decodificação, o servidor de fala
pronto, cada pedaço transcrito (ms) e o total de pedaços. O teste imprime isso em `MEASURE sync split`, e a
falha de um passo chega à linha `MEASURE sync` com o texto do erro (o fim do stderr do yt-dlp incluso).

| Rodada (build, carga) | yt-dlp pronto | Download | Decodificação | Servidor pronto | Pedaços | 1º pedaço | Demais (mediana, faixa) | `corrected` desde `found` |
|---|---|---|---|---|---|---|---|---|
| Linux 4 (debug, ~8) | 0 ms (no cache) | 3580 ms (5,2 MB) | 7218 ms | 421 ms | 23 (0 em silêncio) | 912 ms | 203 ms (88–273) | 12294 ms |
| Linux AppImage (release, build local com `bundleMediaFramework`, ~10) | 0 ms (no cache) | 3081 ms (5,2 MB) | 720 ms | 408 ms | 24 (0 em silêncio) | 565 ms | 172 ms (62–242) | 4902 ms |
| Windows D1 (debug, ~3) | 1902 ms (1º download) | 7088 ms (5,2 MB) | 10776 ms | 527 ms | 8 até o fim do teste | 1636 ms | 1461 ms (993–1802) | 20355 ms |
| Windows D2 (debug, ~3) | 0 ms (no cache) | 10580 ms (5,2 MB) | 10528 ms | 1027 ms | 6 até o fim do teste | 1900 ms | 1144 ms (1104–1283) | 24193 ms |
| Mac 2 (debug, Metal) | 0 ms (no cache) | 8507 ms (5,2 MB) | 5553 ms | 285 ms | 23 (0 em silêncio) | 432 ms | 106 ms (50–144) | 14808 ms |

- Pedaços: no Linux, o total da sessão (a faixa inteira); no Windows, os enviados até o teste esconder a janela
  (a sessão ainda não tinha terminado, por isso sem total).
- No Linux, o áudio (download e decodificação) é a maior parte. A decodificação no build debug leva 10 vezes a do
  release. O CrispASR em Vulkan (`{"backend":"vulkan"}` no `backend.json`, impresso pelo teste em
  `MEASURE speech backend`) transcreve a faixa inteira em 4 a 5 s.
- No Windows (VM sem placa de vídeo: `{"backend":"cpu"}`; os binários do CI são debug), de `found` a `corrected`
  (20,4 e 24,2 s): de `finding-audio` a `transcribing`, 18,3 e 21,1 s, quase tudo download (7,1 e 10,6 s) e
  decodificação (10,8 e 10,5 s); de `transcribing` a `corrected`, 2,0 e 3,1 s (o servidor e os primeiros
  pedaços, de 1,0 a 1,9 s cada no CPU). A rodada C (68,7 s) tinha o PC sob carga ~14.

## Download do áudio: 403 do YouTube

Na rodada do Mac (3ed0d3c), a sincronia terminou em `unavailable(download)` sem texto de erro no log. Com o log
desta rodada, a mesma falha apareceu no `.deb` extraído no PC Linux, com o texto:
`yt-dlp failed: ERROR: unable to download video data: HTTP Error 403: Forbidden`.

- **Medido fora do app** (PC Linux, sem app nenhum tocando, o comando exato do app: `-f 251/140
  --no-js-runtimes`, mesmo vídeo): 403 em 2 de 6 e 1 de 8 com o yt-dlp do cache (2026.12.06), 2 de 10 com o mais
  novo (2026.12.12), e, intercalados, 4 de 20 sem runtime de JS e 2 de 20 com `--js-runtimes node`. Todas as
  rodadas, com e sem 403, usaram o mesmo cliente do YouTube (`c=VISIONOS`). O 403 vem na URL do áudio, depois
  da extração: a falha leva 2,4 a 2,7 s, o sucesso 2,8 a 3,2 s.
- **Não é nosso nem de concorrência:** acontece sem o player tocar, com o yt-dlp atualizado e com runtime de JS.
  O `-U` não roda, porque a linha não é `ERROR: [youtube]` (não é extrator desatualizado).
- **Mac, rodada 1:** a 1ª ocorrência vista desta classe de falha, provável e não provada (o log da rodada não
  tinha o texto do erro). O yt-dlp da rodada viveu ~2,7 s (log unificado do macOS: início do Python às 20:01:44,3, três nomes
  resolvidos, saída às 20:01:47,0), coerente com um 403, sem prova: o log da rodada não tinha o texto. O binário
  baixado na hora, rodado de novo do mesmo jeito, baixou o áudio em 11 s.
- **Efeito, sem regra:** em cerca de 1 rodada em 6, a sincronia de uma faixa termina em `unavailable(download)`.
- **Regra (decisão do dono, 2026-12-15):** um download que o YouTube recusa (uma linha `ERROR:` com
  `HTTP Error 403`) roda de novo, o mesmo comando, uma vez só, depois de apagar os arquivos da tentativa
  recusada; nunca em outro erro, e nunca numa busca. Um 403 não é erro de extrator e não roda `-U`, mesmo com
  `[youtube]` na linha. Cada motivo dá no máximo uma nova tentativa por chamada, em qualquer ordem: no máximo 3
  execuções do yt-dlp e um `-U`. Dono único: `run_updating` em `crates/linea-sync/src/fetch/ytdlp.rs`
  (`REFUSAL`), com os testes em `fetch/tests.rs`. Se a 2ª também for recusada, a sessão termina em
  `unavailable(download)` com o texto do erro no log; a nova tentativa deixa um `WARN` "yt-dlp was refused:
  one more try".
- **Medido com a regra** (bf1c6ce, PC Linux, carga de 3 a 22): 6 rodadas do e2e real no build de controle e 3 no
  `.deb` extraído, todas passaram. 2 dos 9 downloads foram recusados (um em cada build), e a nova tentativa
  baixou nos dois: `corrected` 13,6 e 6,6 s depois de `found`, contra 8,6 a 10,0 s (debug) e 4,0 a 4,1 s
  (`.deb`) nas rodadas sem recusa. O `downloadMs` do log soma as duas tentativas (5,3 e 5,0 s).

## Janelas novas sem gesto (revisão final)

O `on_new_window` do wry 0.58.2 recebe só a URL e as `NewWindowFeatures`, sem dizer se houve gesto. A pergunta:
um `window.open` sem gesto, vindo do quadro, chega a esse gancho (e abriria o navegador do sistema)?

- **WebView2, VM Windows 11 (2026-12-15)**, binário `youtube-bin-windows` do run 49487049339 (commit fa6b1f2),
  WebView2 do sistema, `LINEA_YT_FAKE=1`, o app na sessão interativa. O teste
  `a_popup_from_the_frame_opens_no_window` passou (1 pass). Um roteiro de medição chamou `window.open` 3 vezes
  seguidas, sem gesto, de dentro do quadro: as **3 chegaram ao `on_new_window`** e as janelas do app ficaram em 1.
- No CI do mesmo commit (`player-windows`) o teste do popup passou, com a mesma leitura.

Conclusão: no WebView2, uma página dentro do quadro pode abrir o navegador do sistema sem gesto, uma vez por
chamada. A regra (`player::window::PopupGate`, `POPUP_GAP_MS` = 5 s): no máximo uma abertura a cada 5 s; uma
recusada não move a janela de tempo e fica no log (warn). Teste `the_browser_opens_at_most_once_per_gap`.

Com a regra, na mesma VM (2026-12-15 11:49 UTC, `youtube-bin-windows` do run 49530556882, commit 4bd7106): as 3
chamadas sem gesto, 400 ms uma da outra, abriram o navegador **1** vez; as janelas do app ficaram em 1, e
`a_popup_from_the_frame_opens_no_window` passou.
