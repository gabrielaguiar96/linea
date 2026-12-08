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
  PC Linux: commit 3651fe9.

| Webview (máquina) | Tocou ≥10 de 15 s | Som sem gesto (estado 1, `isMuted() == false`) | 153 | Tela anti-bot | Outros erros |
|---|---|---|---|---|---|
| WebKitGTK (`ubuntu-24.04`, GitHub) | 1/32 | 1/32 | 0 | 31/32 | nenhum |
| WKWebView (`macos-15`, GitHub, 2 rodadas) | 0/32 e 0/32 | 0/32 e 1/32 | 0 | 31/32 nas duas | nenhum |
| WebView2 (`windows-2025`, GitHub, 2 rodadas) | 1/32 e 1/32 | 1/32 e 1/32 | 0 | 31/32 nas duas | nenhum |
| **WebKitGTK (PC Linux, IP residencial)** | **32/32** | **32/32** | 0 | 0 | nenhum |
| WKWebView (Mac do dono, IP residencial) | pendente | pendente | pendente | pendente | pendente |
| WebView2 (VM Windows 11, IP residencial) | pendente | pendente | pendente | pendente | pendente |

- No GitHub, o único clipe liberado foi sempre o `dQw4w9WgXcQ`. Ele tocou no Linux (1º estado 1 em 599 ms) e no
  Windows (750 e 751 ms). No Mac, numa rodada ficou carregando por 45 s; na outra começou só aos 7,2 s e somou
  7,6 s de conteúdo em 15 s, abaixo da regra.
- Nenhum 153 em nenhuma máquina: o YouTube aceita o encaixe nos três webviews.
- O bloqueio é do IP, não do webview: o mesmo binário de Linux que deu 1/32 no GitHub deu 32/32 no PC.
- No PC Linux, o 1º estado 1 veio entre 540 e 1663 ms (mediana 810 ms).

## Relógio

Em reprodução normal: a diferença entre o avanço de `getCurrentTime()` e o de `Date.now()` em janelas de 5 s, e o
passo entre leituras.

| Webview (máquina) | Mediana \|deriva\| (ms), por vídeo | Pior \|deriva\| (ms) | Passo da posição (mediana / máx., ms) |
|---|---|---|---|
| WebKitGTK (PC Linux, 32 vídeos) | 0 a 1 | 89 (clipe 0; os outros, ≤ 42) | 270 / 549 |
| WebKitGTK (GitHub, 1 vídeo) | 1 | 8 | 270 / 295 |
| WKWebView | não medido (nenhum vídeo tocou ≥ 10 s) | | |
| WebView2 (GitHub, 1 vídeo por rodada) | 0 e 1 | 2 | 250 / 252 |

- O passo de ~250–270 ms é a própria amostragem de 250 ms: a posição muda a cada leitura.
- O pior caso de 89 ms veio no primeiro vídeo da rodada, com o PC carregado por outros trabalhos (carga ~10 em 12
  núcleos).

## Anúncio

Não observado em 32 vídeos (PC Linux, IP residencial) nem nos liberados do GitHub: nenhum vídeo mudou de duração ou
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

Parcial (2026-12-08). Nas máquinas do GitHub, o portão dá PARA nos três webviews pela tela anti-bot, com o encaixe
aceito (nenhum 153). O dono decidiu medir em máquinas com IP residencial (decisão 8 do plano 5). No PC Linux, o
portão passou (32/32, som sem gesto em todos). Faltam o Mac do dono e a VM Windows; se algum não tocar, se o som
exigir gesto ou se a tela anti-bot aparecer lá, o plano para e os números vão ao dono (spec 5.1, item 6).
