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
