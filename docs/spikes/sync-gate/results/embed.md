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

Data: pendente. O encaixe novo: a página pai vem do esquema próprio do Tauri (`tauri://localhost` no Mac e no
Linux, `http://tauri.localhost` no Windows), com a CSP global nova (`frame-src http://localhost:*`), e só emoldura
o quadro `http://localhost:<porta>/yt-frame.html`, servido por `player::frame` com os cabeçalhos de produção. O
quadro carrega a IFrame Player API e cria o player com os `playerVars` de produção.

- **Como roda:** `.github/workflows/embed-gate.yml`, nos jobs `gate-linux` (`ubuntu-24.04`, WebKitGTK, Xvfb,
  áudio no `fakesink`), `gate-macos` (`macos-15`, WKWebView) e `gate-windows` (`windows-2025`, WebView2). O app de
  medição é `src-tauri/examples/embed_gate.rs`; o roteiro, `src-tauri/src/player/frame/gate.js`; os 32 clipes,
  `scripts/fixtures/embed-gate-videos.json` (os mesmos do spike); o `probe watch` de `linea-media` roda ao lado.
- **Por vídeo:** `loadVideoById` sem `mute()` e sem clique, leitura a cada 250 ms por 15 s.
- **Tocou:** ≥ 10 s de conteúdo em 15 s.
- Run do GitHub: pendente.

| Webview | Tocou ≥10 de 15 s | Som sem gesto (estado 1, `isMuted() == false`) | 153 | Tela anti-bot | Outros erros |
|---|---|---|---|---|---|
| WebKitGTK (`ubuntu-24.04`) | pendente | pendente | pendente | pendente | pendente |
| WKWebView (`macos-15`) | pendente | pendente | pendente | pendente | pendente |
| WebView2 (`windows-2025`) | pendente | pendente | pendente | pendente | pendente |

## Relógio

Em reprodução normal: a diferença entre o avanço de `getCurrentTime()` e o de `Date.now()` em janelas de 5 s, e o
passo entre leituras.

| Webview | Mediana \|deriva\| (ms) | Pior \|deriva\| (ms) | Passo da posição (mediana / máx., ms) |
|---|---|---|---|
| WebKitGTK | pendente | pendente | pendente |
| WKWebView | pendente | pendente | pendente |
| WebView2 | pendente | pendente | pendente |

## Anúncio

Pendente: os vídeos com anúncio e a sequência de estado, posição, duração e id durante ele (ou "não observado").
Decide o modo de anúncio do player falso (Task 7).

## Sessão de mídia do próprio webview

O `source` e o título que a fonte do sistema vê enquanto o quadro toca, e como cada SO deriva o id da sessão de um
app (bundle id, nome do executável ou AUMID, nome no barramento MPRIS ou pid). A Task 3 calcula o id do próprio
Linea com essa regra.

| SO | `source` visto | Título visto | Regra do id |
|---|---|---|---|
| Linux (MPRIS) | pendente | pendente | pendente |
| macOS (MediaRemote) | pendente | pendente | pendente |
| Windows (GSMTC) | pendente | pendente | pendente |

## Decisão

Pendente. Se o encaixe tocar nos três webviews, com som sem gesto e sem 153, o plano segue. Se algum webview não
tocar, se o som exigir gesto ou se a tela anti-bot aparecer, o plano para e os números vão ao dono (spec 5.1,
item 6).
