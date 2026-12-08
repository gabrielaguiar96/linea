# Task 8: precisão do relógio das fontes do sistema

Data: 2026-12-06. Script de leitura: `clock/`. Análise: `clock-analyze.mjs` e `clock-report.mjs`. Os scripts ficam em `spikes/sync-gate/`, no repo privado arquivado `lyric-overlay-plus`.

**Método:**
- O Chrome toca a mídia, e um probe lê a fonte do sistema como o app leria.
- A referência é `currentTime` do elemento de mídia, lido pelo CDP a cada 100 ms.
- Durante a medição, o script pausa por 5 s e pula +30 s.
- O erro é a posição interpolada do probe contra a referência, fora dos 3 s seguintes a cada pausa, retomada ou pulo.

**Tudo rodou sem tela e sem som:**
- **Linux:** numa máquina Linux de testes, com Xvfb, barramento D-Bus privado e Chrome sem saída de áudio.
- **Mac e Windows:** nas máquinas do GitHub Actions (branch `spike/ci-media-probe`, no repo arquivado `lyric-overlay-plus`).

| Fonte | Mídia | Mediana | p95 | Atualização da fonte | Depois de pausa, retomada e pulo |
|---|---|---|---|---|---|
| Linux, MPRIS (Chrome 156) | YouTube | 45 ms | 70 ms | a cada ~100 ms | na hora |
| Windows, GSMTC (windows-2025) | tom local | 73 ms | 76 ms | só nos eventos; interpola por `LastUpdatedTime` | na hora |
| Mac, MediaRemote via mediaremote-adapter (macOS 15.8) | tom local | 146 ms | 169 ms | só nos eventos; interpola por `timestamp` | pausa e retomada na hora; **um dos dois pulos ficou ~1,6 s errado por mais de 10 s** |

## Achados

- **Linux e Windows:** dentro da meta de 150 ms com folga.
  - No Windows, o erro é quase constante (~75 ms, p95 76 ms), ou seja, um atraso fixo. Dá para descontar.
- **Mac:**
  - A mediana fica no limite (146 ms, p95 169 ms), mas também é quase constante e dá para descontar.
  - O problema real é o pulo: depois de um seek, o MediaRemote informou uma posição ~1,6 s errada e não corrigiu até o próximo evento.
  - O app precisa reconferir a posição depois de um seek, com `get` do adapter ou pela própria sincronia por áudio.
- **O YouTube bloqueia as máquinas do GitHub** com "Sign in to confirm you're not a bot". Por isso Mac e Windows mediram um tom local com metadados de Media Session. O caminho do Chrome até a API do sistema é o mesmo.
- **Medido nas máquinas do GitHub:**
  - O mediaremote-adapter passa no autoteste e lê o Chrome no macOS 15.8.
  - O probe do Windows roda na sessão interativa (sessão 2), não na sessão 0 de serviços.
  - Os dois servem para teste em background.
- **Não medido:** Spotify (exige login de uma conta), Safari e macOS 26.
