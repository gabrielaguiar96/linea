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
não há sequência medida a reproduzir.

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
título e o canal do item atual, não só o `source`.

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
  Com `GST_DEBUG=autodetect:5,GST_ELEMENT_FACTORY:4`, o `autoaudiosink` testa `oss4sink` e `openalsink`, termina
  ("done trying") e cria um `fakesink`: o vídeo toca e nada sai em dispositivo nenhum.
- **Carga:** o PC é compartilhado com o CI de outro projeto; a carga (em 12 núcleos) vai em cada linha.

| SO (rodada, carga) | Busca | `playing` | 10 s de posição | Ritmo | `found` | `corrected` (desde `found`) |
|---|---|---|---|---|---|---|
| Linux (1, ~9) | 1198 ms | 2220 ms | 12253 ms | 1,0000 | (medido tarde nesta rodada) | (medido tarde nesta rodada) |
| Linux (2, ~10) | 1541 ms | 2470 ms | 12377 ms | 1,0000 | 3219 ms | 10924 ms |
| Linux (3, ~36) | 1137 ms | 2569 ms | 12527 ms | 1,0000 | 4599 ms | 16494 ms |
| Windows (A, ~10) | 1296 ms | 1861 ms | 11980 ms | 1,0000 | 2884 ms | (não chegou: a rodada parou antes, ver "Identidade") |
| Windows (B, 50–66) | 1226 ms | 4953 ms | 15119 ms | 0,9842 | 6120 ms | não: `unavailable(asr)` 195 s depois |
| Windows (C, ~14) | 1627 ms | 2686 ms | 12657 ms | 0,9996 | 4575 ms | 68738 ms |
| Mac | pendente | | | | | |

Tempos contados do comando de tocar, menos a busca e o `corrected`. Em todas as rodadas, a origem da letra foi
`lrclib` e o `nowPlaying` foi `linea:youtube` com o título do vídeo.

- **Windows, rodada B:** a sincronia começou a ouvir 41 s depois de `found` e desistiu com `unavailable(asr)` 155 s
  depois, no CPU (a VM não tem placa de vídeo), com o PC sob carga de 50 a 66 e a VM travando (intervalo máximo
  entre leituras do quadro de 34 s). Cada pedido ao CrispASR tem 60 s de limite (`asr/crisp.rs`).
- **Windows, rodada C** (os mesmos binários, o PC de volta a carga ~14): passou inteira. Dos 68,7 s até
  `corrected`, 39,8 s foram achando o áudio (`finding-audio`) e 28,9 s ouvindo, no CPU.

## Sessão de mídia do próprio webview, no app (medição 1)

- **Linux:** no build de controle, o barramento tem
  `org.mpris.MediaPlayer2.org.webkit.app-<sha256>.Sandboxed.instance-<n>`, e `<sha256>` é o SHA-256 do caminho
  do executável (`/proc/<pid>/exe`), o mesmo que `OwnIdentity` calcula. Nenhum nome de GApplication aparece no
  barramento: o Tauri só passa um app id ao GTK com `app.enableGTKAppId`, que o `tauri.conf.json` não liga. Por
  isso o app empacotado segue a mesma regra, com o hash do caminho onde ele estiver instalado (não medido ao vivo:
  o build de release não tem controle).
- **O filtro não é vazio no Linux:** com a janela escondida, a fonte do sistema ainda vê a sessão do webview
  (`…|OliviaRodrigoVEVO`) e o relógio do app fica em `null`: o app não toma a própria sessão como relógio.
- **Windows:** tocando, a fonte do sistema vê `gsmtc:msedgewebview2.exe|OliviaRodrigoVEVO` e o relógio do app é
  `linea:youtube`. Com a janela escondida, na rodada C a sessão continuou visível e o relógio do app ficou em
  `null`, como no Linux. Na rodada B, com a VM travando, a sessão sumiu (`none`) e o filtro não foi exercitado.

## Minimizar e voltar (medição 2)

- **Linux:** não medido. Sob Xvfb não há gerenciador de janelas, e a janela nunca lê `minimized`.
- **Windows (rodada C):** minimizar pausou o vídeo (estado 2 em 29,72 s). Depois de `action play` (o tocar da
  letra, que mostra a janela e retoma), a janela leu visível e não minimizada em 133 ms e o player voltou a
  `playing` em 386 ms, de 29,80 s, sem voltar ao zero; não pausou de novo.
- **Windows (rodada B):** 141 e 549 ms, mas com `player play 0`, que recomeça o item do zero (é o contrato da
  fila); por isso o teste passou a usar `action play`.
- **Mac:** pendente.

## Granularidade de `getCurrentTime` (medição 3)

Paradas falsas = leituras seguidas em `PLAYING`, a ≥ 100 ms uma da outra, com a mesma posição (a regra de
`STALL_GAP_MS`).

| SO (rodada) | Pares ≥ 100 ms | Mesma posição | Isoladas | Intervalo entre leituras (mediana / máx.) |
|---|---|---|---|---|
| Linux (1) | 122 | 0 | 0 | 270 / 291 ms |
| Linux (2) | 121 | 0 | 0 | 270 / 290 ms |
| Linux (3, ~36) | 107 | 0 | 0 | 270 / 4241 ms |
| Windows (B, 50–66) | 339 | 30 | 2 | 251 / 34078 ms |
| Windows (C, ~14) | 284 | 0 | 0 | 252 / 266 ms |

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
| Windows | `http://tauri.localhost` | `http://localhost:<porta>` | `http://tauri.localhost/` | o do quadro | `http://tauri.localhost/` | `http://tauri.localhost/` |

- No Linux, o `widget_referrer` que o quadro pede (`https://app.linea.desktop`) chega como está.
- No Windows, a página `http://tauri.localhost` manda Referer ao quadro (é http para http), e a IFrame API troca o
  `widget_referrer` pedido pelo `document.referrer` e acrescenta `gporigin`. Candidata a correção, para o dono
  decidir: `referrerpolicy="no-referrer"` no iframe do quadro (`src/player/PlayerFrame.svelte`).
- Nenhum sinal de "funcionalidade reduzida": tocou com som, sem 153, sem tela anti-bot, título e canal lidos.
