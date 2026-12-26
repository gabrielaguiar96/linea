# Spike de sincronia — resultado (Tasks 1–10)

Data: 2026-12-05 a 2026-12-06. Spec: `docs/specs/2026-12-05-linea-revival-design.md` (seção 5). O código do spike (`spikes/sync-gate/`) fica no repo privado arquivado `lyric-overlay-plus`.
Números detalhados: `results/quality.md`, `results/e2e.md`, `results/compare-matchers.md`, `results/moss-quantized-table.md`, `results/clock.md`, `results/embed.md` e `results/translation.md`.

## Veredito: aprovado, com três condições

A retomada se sustenta. A letra sincronizada para qualquer música, em qualquer lugar, é alcançável no Mac, no Windows e no Linux.

**No Mac, a sincronia por áudio funciona dentro da meta.**
- **Ponta a ponta:** mediana de ~3,6 s (máximo 4,8 s), da troca de faixa até a correção confiável.
- **Qualidade:** onde o LRCLIB estava muito errado (5 s a 4 min), o MOSS corrigiu 6 de 7 faixas, com erro de linha de 60–360 ms. Isso inclui coreano, japonês e as três versões ao vivo.

**Windows/Linux:** o MOSS quantizado (GGUF Q8, 942 MB, via moss-transcribe.cpp) acerta tanto quanto o MOSS do Mac, em todas as línguas.
- Com GPU (Vulkan), a primeira correção sai em 2,5–5,5 s de processamento na maioria das faixas.
- Só com CPU, sai em 10–20 s.

**Relógio e player:**
- O relógio do sistema fica dentro de 150 ms no Linux e no Windows. No Mac, fica no limite.
- O player oficial do YouTube toca no WebKitGTK quando a página é servida por `http://localhost`.

**Condições para a Fase 1:**
1. **Só CPU:** a meta de 10 s não fecha sem GPU (10–20 s). O critério do 1º minuto passa.
   - **Decidido pelo dono (2026-12-06):**
     - com GPU, ou no Mac: MOSS para tudo;
     - Windows/Linux só com CPU: Phonon para EN/ES/PT e MOSS para KO/JA/ZH;
     - a letra aparece antes, e a correção chega depois (spec 4.4).
2. **Mac:** o app reconfere a posição do MediaRemote depois de cada seek, porque um pulo ficou ~1,6 s errado até o evento seguinte.
3. **Player oficial:**
   - O Tauri serve a janela do player por `http://localhost`.
   - O pacote Linux declara os codecs do GStreamer.
   - O WKWebView e o WebView2 ainda não foram medidos.

**Fica em aberto:**
- clipes com várias cenas inseridas (Telephone);
- uma faixa PT-BR com LRCLIB errado;
- o Spotify, que exige login;
- o player do YouTube no Mac e no Windows.

## Critérios (spec 5.3)

| Critério | Resultado | Situação |
|---|---|---|
| Ponta a ponta ≤ 10 s (Mac) | mediana ~3,6 s; download ~2,5 s domina; 11/15 faixas confiaram dentro dos 45 s baixados (2 precisavam de mais áudio, 2 já estavam certas no LRCLIB) | ✅ |
| Ponta a ponta ≤ 10 s (PC com GPU) | estimado, não medido ponta a ponta: MOSS Q8 Vulkan (RX 6750 XT) com 1ª correção em 2,5–5,5 s de processamento em 12 de 14 faixas partindo do 1º verso (super-shy 9,3 s, velha-infância 15,8 s); + download ~2,5 s | ✅ estimado |
| Só CPU: correção no 1º minuto | MOSS Q8 na CPU (Ryzen 5 5600, máquina carregada): 1ª correção em 10–20 s partindo do 1º verso e 12–58 s partindo do meio (light-years 84 s), em todas as línguas. Phonon na CPU: 0,4–1,5 s, só EN/ES/PT e partindo do 1º verso | ✅ (MOSS) |
| Erro de linha ≤ 300 ms (mediana) | MOSS por trecho: 59–369 ms nas faixas corrigidas; Telephone (clipe com várias cenas inseridas) falha | ✅ com exceção |
| Zero correções confiantes erradas | nenhuma correção com mediana > 1 s nos 30 s seguintes; mas no Telephone 65% das linhas ficam > 1 s por trecho | ⚠️ |
| Línguas | MOSS aprovado em EN, ES, KO, JA, ZH. PT-BR: o LRCLIB já estava certo nas 2 faixas; o MOSS não piorou o-sol e piorou um pouco velha-infância (165 → 330 ms no início). Falta uma faixa PT-BR com LRCLIB errado | ⚠️ |
| Relógio da fonte ≤ 150 ms | Linux MPRIS 45 ms (p95 70); Windows GSMTC 73 ms (p95 76); Mac MediaRemote 146 ms (p95 169), e um pulo ficou ~1,6 s errado até o próximo evento. Spotify não medido (exige login) | ✅ Linux/Windows · ⚠️ Mac |
| Modelo ≤ ~1 GB | MOSS 4bit MLX ~960 MB no Mac; MOSS GGUF Q8 942 MB no Windows/Linux (Q4 511 MB como opção mais leve) | ✅ |

## Modelos

- **Cohere Transcribe 2 Nano** (2026-12-07, `results/asr-compare.md`), Apache-2.0, 450M:
  - **Qualidade:** empata com o MOSS em todas as línguas, KO/JA/ZH incluídos.
  - **Velocidade:** ~5× mais rápido que o MOSS, com os dois residentes no mesmo servidor. No Vulkan a mediana até a 1ª correção é 0,56 s, contra 2,8 s. Na CPU, 0,9–9,9 s.
  - **Formato:** GGUF Q8 de 504 MB pelo CrispASR (MIT), com tempo por palavra nativo.
  - **Fora do páreo:**
    - Qwen3-ASR 0.6B: erra mais e é lento na CPU.
    - Qwen3-ASR 1.7B, Cohere 2B e Nemotron 3.5: acima do teto de ~1 GB.
  - **Mac:** MLX 8 bit (565 MB), com a mesma qualidade do desktop Linux e 1ª correção em 0,12–2 s, contra 0,5–4,5 s do MOSS MLX.
    - O CrispASR compilado com Metal empata com o MLX e corrige um caso onde o MLX falha (telephone partindo do meio).
    - Com isso, um runtime só, sem Python, serve as três plataformas.
- **MOSS 4bit:**
  - o melhor em qualidade e o único que corrige fora do inglês;
  - ~0,5 s por pedaço de 15 s no Mac, no caminho Python, que o ledger diz ser ~2× mais lento que o Swift;
  - primeira correção com 0,7–5 s de processamento (pior caso 8,8 s).
- **Phonon-2.5, revisto com o casamento por palavra escrito do zero** (`results/compare-matchers.md`):
  - **A primeira rodada era viés do código antigo.** O casamento por linha do harness de junho rendia ao Phonon 2–4× menos âncoras por segmento que ao MOSS.
  - **Partindo do primeiro verso:** com o casamento novo, o Phonon empata com o MOSS em EN/ES (diferença de até ~30 ms no erro por trecho, mesma % ≤300 ms) e é 3–8× mais rápido:
    - tqg: 10 s → 125 ms;
    - super-shy (KO+EN): 571 → 290 ms.
  - **Na CPU do desktop Linux:** a mesma qualidade, com primeira correção em 0,4–1,5 s de processamento.
  - **Partindo do meio da música**, continua mais fraco: nunca corrigiu olivia e vampire-live, que o MOSS corrige.
    - O fufn também falhava, mas era um bug do harness: o primeiro pedaço perdia o 1º segundo de palavras, achado na revisão.
    - Corrigido o bug, o Phonon na CPU corrige o fufn partindo do meio com 130 ms já no primeiro pedaço.
  - **KO/JA/ZH:** fora das línguas dele (limite do modelo).
  - **Encaixe:** caminho rápido e leve (CPU, 156 MB) para EN/ES/PT. O MOSS segue necessário para as asiáticas e para o caso "pulou para o meio".
- **MOSS quantizado no Windows/Linux** (`results/moss-quantized-table.md`):
  - moss-transcribe.cpp, MIT, com GGUFs prontos (`mudler/moss-transcribe.cpp-gguf`). Medido com Q8_0 (942 MB) na CPU e no Vulkan.
  - **Qualidade:** igual ou melhor que o MOSS 4bit do Mac, faixa a faixa, incluindo KO/JA/ZH e o caso "pulou para o meio". Exemplos:
    - fufn 50 s → 120 ms partindo do meio;
    - love-wins-all 32,8 s → 74 ms;
    - usseewa 28,6 s → 139 ms.
  - **Velocidade:** o Vulkan é ~3,8× mais rápido que a CPU, com o mesmo resultado. Os números incluem recarregar o modelo a cada pedaço (o CLI não fica residente); num app residente deve ser menos.
  - **Pedaço sem voz** (introdução instrumental): com Q8, gasta ~7 s e termina em erro ("transcription failed"); foram 10 pedaços por rodada. Com Q4 não aconteceu. O app precisa detectar voz antes de mandar ao modelo.
  - Em julho, o Q5 foi reprovado (ES −39%) pelo casamento por linha antigo. Com o casamento por palavra, a reprovação não se repete.
  - **Q4_K (511 MB) na CPU:**
    - partindo do 1º verso, empata com o Q8 (diferença de até ~35 ms);
    - é ~10% mais rápido, porque a decodificação é limitada por banda de memória;
    - partindo do meio, perde 3 casos que o Q8 corrige: telephone (834 ms → 28 s), vampire-live e light-years (nunca corrigem).
    - **Escolha:** Q8 como padrão; Q4 só se o tamanho apertar.
- **PT-BR (os dois modelos):** quando o LRCLIB já está certo, a correção às vezes piora um pouco (velha-infância 165 → 265–411 ms). Ideia para a Fase 1: não aplicar offset pequeno.

## O que o spike descobriu (e entra na Fase 1)

1. **Download, não captura:** com a faixa baixada, a transcrição roda à frente de onde a música está. O gargalo é o download (~2,5 s), não o modelo.
2. **Gate antecipado:** a regra de produção (5 âncoras) exige ~30 s de voz. Uma regra só de offset (3 âncoras concordantes em ±500 ms, de 2 ou mais linhas únicas) corrige com 1–3 pedaços, sem nenhuma correção confiante com mediana errada.
3. **Calibração por trecho:** clipes inserem pausas e cenas (fufn: +3,4 s aos 60 s e +32 s aos 110 s), e um offset único não serve. Usar offset local, com as âncoras em ±25 s de cada linha.
4. **Refrão repetido:** escolher a repetição mais próxima do offset das linhas únicas. Sem isso, olivia casou um refrão a 80 s de distância.
5. **CJK sem espaço:** o casamento por token nunca casava japonês/chinês; passou a usar bigramas de caractere.
6. **Chinês tradicional × simplificado:** o LRCLIB vem em tradicional e o NetEase/ASR em simplificado. Normalizar casou 11/41 → 41/41.
7. **Legendas curadas** têm cues que não são letra e quebram linhas em dois. O primeiro verso cantado ≠ o primeiro cue.

8. **Relógio do sistema** (`results/clock.md`):
   - Linux e Windows ficam dentro de 150 ms com folga.
   - No Mac, o MediaRemote tem um atraso quase fixo de ~146 ms, que dá para descontar.
   - O MediaRemote pode errar a posição depois de um seek, então o app reconfere a posição depois de cada pulo.
9. **Player oficial** (`results/embed.md`):
   - Com `tauri://localhost`, os 32 vídeos dão erro 153, porque o YouTube exige Referer. Servindo por `http://localhost` (plugin localhost do Tauri), os 32 tocam.
   - No Linux, o pacote precisa de `gstreamer1.0-plugins-bad` e `gstreamer1.0-libav`; sem eles não há áudio e o player não começa.
10. **Teste em background:**
   - Linux (Xvfb + Docker) e as máquinas Mac/Windows do GitHub leem a mídia do sistema sem tela e sem som.
   - O YouTube mostra a tela anti-bot nas máquinas do GitHub. Lá, o player do YouTube não é testável; a leitura da mídia é.

11. **Tradução local** (`results/translation.md`):
   - O Opus-MT, previsto no plano, só serve para ES→PT (e, com ressalvas, EN→PT). Em KO e JA fica fraco.
   - O Qwen3 4B Instruct (2,4 GB, Apache-2.0) traduz bem as cinco línguas (só nesta amostra: às cegas, em 2026-12-26, acerta 35 a 52 % dos versos em KO, JA e ZH; `results/translation.md`). Na GPU leva 1,8–3,3 s por 16 linhas; só na CPU, 18–93 s.

## Próximos passos

- **Tradução, decidido pelo dono (2026-12-26):** pela internet, por um servidor do Linea com o Claude Haiku 5.5 (spec 4.6). Antes (2026-12-06), híbrido local: Opus-MT para ES/EN→PT e Qwen3 4B para KO/JA/ZH→PT.
- **Player oficial no WKWebView (Mac) e no WebView2 (Windows):** precisa de uma máquina que o YouTube não bloqueie, porque a máquina Windows de testes foi apagada.
- **Lacunas:**
  - uma faixa PT-BR com LRCLIB errado;
  - MOSS quantizado no Windows de verdade (só o Linux foi medido);
  - modo residente do moss-transcribe.cpp (biblioteca em vez de CLI).
