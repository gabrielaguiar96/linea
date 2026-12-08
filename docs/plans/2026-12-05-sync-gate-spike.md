# Spike de sincronia (Fase 0) — plano de implementação

> Registro histórico deste plano (texto como executado). O código antigo que ele cita fica no repo privado arquivado `lyric-overlay-plus`; os relatórios em Markdown do spike estão em `docs/spikes/sync-gate/`.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Objetivo:** medir, com números contra um gabarito, se o Linea consegue sincronizar letra de qualquer música em ~10 s nas três plataformas. O resultado decide se a retomada acontece.

**Arquitetura:** scripts descartáveis em `spikes/sync-gate/`, no repo antigo (`lyric-overlay-plus`), reaproveitando o harness `scripts/asr-benchmark.mjs`, as faixas de `e2e-artifacts/asr-benchmark-audiopipe/` e os adaptadores MOSS existentes. A calibração Theil-Sen é portada para JS com teste de paridade contra os testes Rust. Tudo termina num relatório `spikes/sync-gate/RESULTS.md` com veredito por critério.

**Stack:** bun (testes e scripts), yt-dlp + ffmpeg, MOSS 4bit (MLX no Mac, Vulkan no PC), Phonon-2.5 (CLI `fermion`), Rust só no probe de relógio, um app Tauri v2 mínimo para o probe do player embutido, Python só na amostra de tradução.

**Spec:** `docs/specs/2026-12-05-linea-revival-design.md` (seção 5 é o contrato deste plano).

## Global Constraints

- **Código descartável:** tudo novo vive em `spikes/sync-gate/`. A única mudança fora dele é exportar e estender funções em `scripts/asr-benchmark.mjs` (Task 2). Nada vai para o repo novo sem passar pela Fase 1.
- **Áudio protegido por direito autoral** fica só em `e2e-artifacts/sync-gate/`, que o `.gitignore` já ignora. Nunca commitar áudio, legenda baixada ou letra.
- **Gabarito:**
  - estúdio: letra sincronizada de alta qualidade (YTM ou Apple Music);
  - clipes, introdução longa e ao vivo: legenda **curada** do vídeo;
  - legenda automática (`kind: asr`) **nunca** é gabarito;
  - ao medir o ASR, a calibração por legenda fica **desligada**.
- **Critérios de aprovação (spec 5.3):**
  - ponta a ponta ≤ 10 s (mediana) no Mac Apple Silicon e no PC com GPU; na CPU, correção dentro do primeiro minuto;
  - erro de início de linha ≤ 300 ms (mediana);
  - **zero** correções confiantes erradas;
  - pelo menos 1 modelo aprovado em PT-BR, inglês, espanhol, coreano, japonês e chinês;
  - relógio da fonte com erro ≤ 150 ms depois de interpolar;
  - modelo ≤ ~1 GB.
- **Constantes de calibração** copiadas de `src-tauri/src/lyrics/mod.rs:1757-1764`: `FIT_MIN_ANCHORS=4`, `FIT_MIN_INLIERS=5`, `FIT_MIN_INLIER_RATIO=0.5`, `FIT_MAX_TRUST_RESIDUAL_MS=1500`, `FIT_OUTLIER_ABS_MS=2000`, `FIT_MAD_K=3.0`, `FIT_SLOPE_MIN=0.8`, `FIT_SLOPE_MAX=1.25`.
- **Onde roda:**
  - pesados numa máquina Linux de testes;
  - MLX (MOSS/Phonon no Mac) roda no Mac, com o mínimo de processos abertos;
  - testes JS: `bun test spikes/sync-gate`.
- **Prazo de referência:** ~1 semana. Se apertar, corta nesta ordem, que é a da spec 5.4 de trás para frente: GPU integrada → Task 10 (tradução) → Task 8 (relógio) → CPU da Task 6 → Task 9 (player) → letra sem tempo (Task 3, Steps 3 e 6). As Tasks 1–7 de qualidade e ponta a ponta não são cortáveis.

## Review Focus

1. **Letra em japonês/chinês sem espaços:** o casamento por token (`similarity` separa por espaço) nunca casa uma linha CJK, que vira um único token. Esperado: casar por bigramas de caractere. Teste na Task 2.
2. **Primeiro pedaço só com refrão repetido:** poucas âncoras, todas do mesmo refrão, podem passar no trust gate com o offset de outra repetição. Esperado: não confiar até haver âncoras de pelo menos 2 linhas distintas não repetidas. Teste na Task 3.
3. **Pedaço inicial instrumental** (introdução sem voz): zero âncoras. Esperado: nenhuma correção e o relógio de latência só começa a contar a partir da primeira linha cantada. Teste nas Tasks 4 e 7.
4. **Faixa equivalente errada para fonte Spotify** (ao vivo, remix, sped-up, "8D"): esperado escolher a de estúdio pela duração ±2 s, preferindo canal "Topic" e penalizando títulos com live/remix/sped up/slowed/8d/karaoke. Teste na Task 7.
5. **Clipe com embed bloqueado** (erros 101/150/152/153): esperado registrar a taxa de bloqueio numa amostra de clipes populares, não só "funcionou em 1 vídeo". Medição na Task 9.

---

### Task 1: Conjunto de faixas, gabarito e download

**Files:**
- Create: `spikes/sync-gate/tracks.json`, `spikes/sync-gate/truth.mjs`, `spikes/sync-gate/fetch-assets.mjs`
- Test: `spikes/sync-gate/truth.test.mjs` (fixtures em `spikes/sync-gate/fixtures/`, texto curto escrito à mão, sem letra real)

**Interfaces:**
- Produces:
  - `loadTracks(path?: string) -> Track[]`, onde `Track = { id, lang: "pt"|"en"|"es"|"ko"|"ja"|"zh"|"multi", kind: "studio"|"clip"|"live"|"spotify-equivalent", youtubeId?, title, artist, durationMs, lrcPath, truthSource: "ytm-synced"|"apple-ttml"|"curated-captions", truthPath, audioPath }`
  - `parseTruth(text: string, format: "lrc"|"ttml"|"vtt") -> TruthLine[]`, com `TruthLine = { text: string, startMs: number }`
  - `assertCuratedCaption(captionMeta: { kind?: string }) -> void`, que lança erro se `kind === "asr"`

- [ ] **Step 1: Write the failing tests.** `parseTruth` com VTT de 3 cues retorna 3 linhas com `startMs` 1000/4500/9000. TTML com `begin="00:00:01.250"` retorna 1250. LRC delega para `parseLrcLines`. `assertCuratedCaption({kind:"asr"})` lança `/auto-caption/`. `loadTracks` rejeita uma faixa `curated-captions` sem `youtubeId`.
- [ ] **Step 2:** `bun test spikes/sync-gate/truth.test.mjs` → FAIL (módulo inexistente).
- [ ] **Step 3: Implement `truth.mjs`.** Para LRC, reaproveitar `parseLrcLines` de `scripts/asr-benchmark.mjs`. Ignorar cues vazios e tags de estilo do VTT.
- [ ] **Step 4:** testes → PASS.
- [ ] **Step 5: Montar `tracks.json`** com ~14 faixas:
  - as 4 do harness atual (olivia-the-cure, dai-dai, fufn, la-fama-es, reaproveitando os WAV de `e2e-artifacts/asr-benchmark-audiopipe/audio/`) mais oceano;
  - 2 PT-BR, 2 K-pop, 1 J-pop, 1 mandarim, 1 ao vivo, 1 clipe com introdução longa e 1 `spotify-equivalent`.
  - Para `clip`/`live`, escolher só vídeos cuja lista de legendas tenha uma faixa **não** `asr`. Conferir com `yt-dlp --list-subs <id>`.
- [ ] **Step 6: Implement `fetch-assets.mjs`.** Para cada faixa, em `e2e-artifacts/sync-gate/`:
  - áudio: `yt-dlp -x --audio-format wav --postprocessor-args "-ar 16000 -ac 1"`;
  - legenda curada: `--write-subs --no-write-auto-subs --sub-format vtt`;
  - letra da app: LRCLIB `GET https://lrclib.net/api/get?artist_name=&track_name=&duration=`, gravada como `.lrc`;
  - gabarito de estúdio: para YTM synced ou TTML da Apple, reaproveitar os parsers do app quando possível (`src-tauri/src/lyrics/ttml.rs` como referência de formato). Se não houver fonte de gabarito para a faixa, trocar a faixa.
- [ ] **Step 7:** `bun spikes/sync-gate/fetch-assets.mjs` baixa tudo. Conferir que cada faixa tem áudio, `.lrc` e gabarito.
- [ ] **Step 8: Commit** de `spikes/sync-gate/{tracks.json,truth.mjs,truth.test.mjs,fetch-assets.mjs,fixtures/}`, com a mensagem `spike(sync-gate): faixas, gabarito e download`.

### Task 2: Casamento de texto que funciona em CJK

**Files:**
- Modify: `scripts/asr-benchmark.mjs`. Exportar `findLyricAnchorCandidates`, `selectTopAnchors`, `normalizeText`, `similarity` (linhas ~242-500) e estender `similarity`.
- Test: `scripts/asr-benchmark.test.mjs` (já existe; acrescentar casos)

**Interfaces:**
- Produces:
  - `similarity(left: string, right: string) -> number` (0..1);
  - `findLyricAnchorCandidates({ audioStartMs, lyrics, minimumScore, segments }) -> Candidate[]`, com `Candidate = { lyricId, lyricPositionMs, videoPositionMs, offsetMs, score, segmentIndex }`;
  - `selectTopAnchors(candidates) -> Candidate[]`.

- [ ] **Step 1: Write the failing tests.**
  - `similarity("きみのなまえをよんだ", "君の名前を呼んだ")` não é o alvo, porque kanji e kana diferem. Em vez disso, `similarity("きみのなまえを よんだ", "きみのなまえをよんだ") >= 0.9`.
  - `similarity("我爱你一万年", "我爱你一万年啊") >= 0.8`.
  - `similarity("사랑해 너를", "사랑해 너를 정말") >= 0.62`.
  - Casos em inglês existentes continuam iguais.
- [ ] **Step 2:** `bun test scripts/asr-benchmark.test.mjs` → FAIL nos casos CJK.
- [ ] **Step 3: Implement.** Se um dos textos contém Han/Hiragana/Katakana (`/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u`), comparar por Dice de bigramas de caractere depois de remover espaços. Caso contrário, manter o algoritmo por token. Hangul segue por token (tem espaços).
- [ ] **Step 4:** testes → PASS, inclusive os antigos.
- [ ] **Step 5: Commit** com a mensagem `spike(sync-gate): casamento de texto em CJK no harness`.

### Task 3: Calibração em JS (paridade com o Rust) e letra sem tempo

**Files:**
- Create: `spikes/sync-gate/calibration.mjs`, `spikes/sync-gate/unsynced-align.mjs`
- Test: `spikes/sync-gate/calibration.test.mjs`, `spikes/sync-gate/unsynced-align.test.mjs`

**Interfaces:**
- Consumes: `Candidate` (Task 2)
- Produces:
  - `fitGlobalTransform(anchors: Candidate[]) -> { a, b, medianAbsResidualMs, inlierCount, total, inlierRatio } | null`
  - `globalFitTrusted(fit, anchors) -> { trusted: boolean, reason: string }`
  - `applyTransform(lrcLines: {timestampMs}[], fit) -> number[]` (monotônico)
  - `alignUnsynced(lyricLines: string[], segments: {startMs,endMs,text}[]) -> (number|null)[]`

- [ ] **Step 1: Write the failing tests (paridade).** Portar as fixtures de `src-tauri/src/lyrics/tests.rs:3219-3310`:
  - `clean_anchor_set`: 12 inliers `x=10000+i*10000`, `y=x-144`, mais 5 outliers `(59000,120000)`, `(102000,40960)`, `(130000,5000)`, `(45000,150000)`, `(88000,9000)`, todos com score 0.9. Esperado: `|a-1|<0.02`, `|b+144|<200`, `medianAbsResidualMs<500`, `inlierCount>=12`, `trusted===true`.
  - O caso garbage do Rust, com as mesmas entradas e asserções de `fit_garbage_track_rejects`.
  - O caso de menos de 4 pontos distintos → `null`.
  - A deduplicação por `lyricId` mantém o maior score, como em `dedup_anchor_points`.
- [ ] **Step 2: Write the failing test (Review Focus 2).** 6 âncoras vindas de só 2 linhas de refrão (`lyricId` repetidos com o mesmo texto) dão `trusted===false` com `reason==="repeated-lines-only"`. Regra nova do spike: exigir âncoras de ≥ 2 textos de linha distintos que aparecem uma única vez na letra.
- [ ] **Step 3: Write the failing test (letra sem tempo).** 5 linhas e 7 segmentos (1 ruído e 1 linha sem segmento) dão tempos monotônicos. A linha sem segmento fica com tempo interpolado entre as vizinhas; o ruído não vira linha.
- [ ] **Step 4:** `bun test spikes/sync-gate/calibration.test.mjs spikes/sync-gate/unsynced-align.test.mjs` → FAIL.
- [ ] **Step 5: Implement `calibration.mjs`.** Tradução direta de `fit_global_transform`, `global_fit_trusted` e `apply_global_transform` (`mod.rs:1838-1960`), com x = `lyricPositionMs` e y = `videoPositionMs`, mais o sub-gate `repeated-lines-only`.
- [ ] **Step 6: Implement `alignUnsynced`.** Alinhamento monotônico por programação dinâmica que maximiza a soma de `similarity` (Task 2) entre linhas e segmentos, permitindo pular dos dois lados. Linhas sem par recebem interpolação linear entre os vizinhos casados.
- [ ] **Step 7:** testes → PASS.
- [ ] **Step 8: Commit** com a mensagem `spike(sync-gate): calibração portada com paridade e alinhamento de letra sem tempo`.

### Task 4: Pedaços a partir do ponto atual

**Files:**
- Create: `spikes/sync-gate/chunks.mjs`
- Test: `spikes/sync-gate/chunks.test.mjs`

**Interfaces:**
- Produces:
  - `makeChunkPlan({ durationMs, startAtMs, chunkMs, overlapMs }) -> { startMs, endMs }[]`
  - `sliceWav(srcPath, startMs, endMs, outPath) -> Promise<void>` (ffmpeg `-ss`/`-t`, 16 kHz mono)
  - `shiftSegments(segments, chunkStartMs) -> segments`
  - `mergeOverlapSegments(segments) -> segments`: dentro da sobreposição, fica o segmento com mais texto e duplicatas de texto quase idêntico (similarity ≥ 0.9) são descartadas.

- [ ] **Step 1: Write the failing tests.**
  - `makeChunkPlan({durationMs:200000,startAtMs:45000,chunkMs:15000,overlapMs:2000})` começa em `[45000,60000]`, depois `[58000,73000]`, e termina com `endMs===200000`.
  - `startAtMs >= durationMs` → `[]`.
  - `shiftSegments` soma o offset.
  - `mergeOverlapSegments` remove a duplicata da emenda.
- [ ] **Step 2:** testes → FAIL.
- [ ] **Step 3: Implement** (`sliceWav` via `node:child_process` chamando `ffmpeg`).
- [ ] **Step 4:** testes → PASS.
- [ ] **Step 5: Commit** com a mensagem `spike(sync-gate): plano de pedaços e emenda`.

### Task 5: Adaptador do Phonon-2.5 e modo residente

**Files:**
- Create: `scripts/asr-engines/phonon.mjs`
- Test: `scripts/asr-engines/phonon.test.mjs` (fixture JSON escrita à mão no formato `--json` documentado)

**Interfaces:**
- Produces:
  - `normalizePhononJson(json) -> { segments: {startMs,endMs,text}[] }`: agrupa palavras em segmentos quando a pausa entre palavras passa de 400 ms ou quando há pontuação final.
  - CLI `node scripts/asr-engines/phonon.mjs <wav>`: escreve `{segments}` em stdout, compatível com `parseTranscriptJson` do harness.
  - `PhononServer`: `{ start(): Promise<void>, transcribe(wavPath): Promise<{segments}>, stop() }`, sobre `fermion serve`, usando o endpoint OpenAI-compatível `verbose_json` com `timestamp_granularities=word`. Mantém o modelo carregado entre pedaços.

- [ ] **Step 1: Instalar** `pip install "fermion-research[mlx]"` no Mac e a variante CPU na máquina Linux de testes. Registrar no topo de `phonon.mjs` o comando exato confirmado por `fermion --help`.
- [ ] **Step 2: Write the failing test.** Fixture com palavras `[{w:"hello",s:1.0,e:1.3},{w:"world",s:1.35,e:1.7},{w:"again",s:2.5,e:2.9}]` vira 2 segmentos: `{1000,1700,"hello world"}` e `{2500,2900,"again"}`.
- [ ] **Step 3:** teste → FAIL. **Step 4: Implement.** **Step 5:** teste → PASS.
- [ ] **Step 6: Smoke** com `node scripts/asr-engines/phonon.mjs e2e-artifacts/asr-benchmark-audiopipe/audio/olivia-the-cure.wav` → JSON com mais de 20 segmentos.
- [ ] **Step 7: Commit** com a mensagem `spike(sync-gate): adaptador Phonon-2.5`.

### Task 6: Qualidade e tempo por modelo, em pedaços, contra o gabarito

**Files:**
- Create: `spikes/sync-gate/score.mjs`, `spikes/sync-gate/run-quality.mjs`
- Test: `spikes/sync-gate/score.test.mjs`

**Interfaces:**
- Consumes: Tasks 1–5
- Produces:
  - `scoreAgainstTruth(predictedLines: {text,startMs}[], truth: TruthLine[]) -> { medianAbsErrorMs, within300Pct, matchedLines, wrongConfident: boolean }`. Casamento monotônico por texto (`similarity` ≥ 0.62). `wrongConfident` é verdadeiro quando o fit era confiável e `medianAbsErrorMs > 1000`.
  - `run-quality.mjs --engine <moss-mlx|moss-vulkan|phonon-mlx|phonon-cpu> --chunk <8000|15000|30000> --overlap 2000 --start <firstVocal|mid>` → grava `e2e-artifacts/sync-gate/quality-<engine>-<chunk>.json`.
  - Por faixa: `firstVocalMs` (do gabarito), tempo de modelo por pedaço (frio e quente), número do pedaço em que o fit ficou confiável, erro final, `wrongConfident` e pico de RSS.

- [ ] **Step 1: Write the failing tests.**
  - Linhas previstas iguais ao gabarito + 200 ms dão `medianAbsErrorMs===200` e `within300Pct===100`.
  - Gabarito com uma linha a mais não quebra o casamento.
  - Fit confiável com erro de 5 s dá `wrongConfident===true`.
- [ ] **Step 2:** testes → FAIL. **Step 3: Implement `score.mjs`.** **Step 4:** testes → PASS.
- [ ] **Step 5: Implement `run-quality.mjs`.** Para cada faixa e pedaço do plano (Task 4), começando em `firstVocalMs - 3000` e em `durationMs/2`:
  - transcrever o pedaço e deslocar os segmentos;
  - acumular as âncoras (Task 2) e rodar `fitGlobalTransform` / `globalFitTrusted` (Task 3) a cada pedaço;
  - parar no primeiro fit confiável e continuar até 4 pedaços para medir estabilidade;
  - com fit confiável, aplicar `applyTransform` às linhas do `.lrc` e pontuar contra o gabarito;
  - **letra sem tempo:** repetir com o `.lrc` sem timestamps usando `alignUnsynced`.

  O MOSS reaproveita os adaptadores `scripts/asr-engines/moss-swift.mjs` (Mac) e `moss-transcribe-vulkan.mjs` (Linux), com recursos preparados por `bun run asr:build-moss-swift` / `asr:build-moss-vulkan`. O tempo de carga do modelo é medido à parte e registrado (produção manteria o processo residente). O Phonon usa o `PhononServer` quente.
- [ ] **Step 6: Rodar a matriz:**
  - Mac: `moss-mlx` e `phonon-mlx`;
  - PC GPU: `moss-vulkan`;
  - PC só CPU (Linux, sem GPU visível ao processo): `phonon-cpu`, e o MOSS em CPU se houver adaptador.
  - GPU integrada, se houver uma máquina disponível: o melhor modelo de cada família.
  - Chunks 8/15/30 s, todas as faixas.
- [ ] **Step 7: Commit** de `score.*`, `run-quality.mjs` e um resumo `spikes/sync-gate/results/quality.md` (só números, sem letra), com a mensagem `spike(sync-gate): qualidade por modelo em pedaços`.

### Task 7: Tempo de ponta a ponta e busca da faixa equivalente

**Files:**
- Create: `spikes/sync-gate/equivalent.mjs`, `spikes/sync-gate/run-e2e.mjs`
- Test: `spikes/sync-gate/equivalent.test.mjs`

**Interfaces:**
- Consumes: Tasks 3, 4, 6
- Produces:
  - `pickEquivalent(target: {title, artist, durationMs}, results: {id, title, channel, durationMs}[]) -> {id} | null`: aceita só `|durationMs - alvo| <= 2000`, prefere canal que termina em " - Topic", penaliza `/live|ao vivo|en vivo|remix|sped ?up|slowed|8d|karaoke|cover|instrumental/i` e devolve `null` se nada passar.
  - `run-e2e.mjs`: por faixa, grava estágios em ms a partir de t0 (troca de faixa):
    - `search` (só `spotify-equivalent`, via `yt-dlp "ytsearch5:<artist> <title>" --dump-json --flat-playlist`);
    - `download` em duas variantes: completo vs `--download-sections "*<start>-<start+chunk>"`;
    - `ytdlpCold` (primeira execução com cache limpo);
    - `transcribeFirstChunk` (modelo quente);
    - `fitTrusted`;
    - `total`.
    - Também registra `firstVocalMs` e `totalAfterFirstVocal = max(0, total - firstVocalMs)`.

- [ ] **Step 1: Write the failing tests (Review Focus 4).**
  - Entre "Song (Live)" com duração certa, "Song - Topic" com +1,5 s e "Song (Sped Up)", escolhe o Topic.
  - Todos fora de ±2 s → `null`.
  - Só "Song (Remix)" com duração certa → `null`.
- [ ] **Step 2:** testes → FAIL. **Step 3: Implement `pickEquivalent`.** **Step 4:** testes → PASS.
- [ ] **Step 5: Implement `run-e2e.mjs`.** Usar o melhor modelo por língua da Task 6 e o menor chunk que deu fit confiável. Medir no Mac e no PC GPU, 3 execuções por faixa, e registrar a mediana.
- [ ] **Step 6: Commit** com `results/e2e.md` e a mensagem `spike(sync-gate): ponta a ponta e faixa equivalente`.

### Task 8: Precisão do relógio das fontes do sistema

**Files:**
- Create: `spikes/sync-gate/clock-probe/` (crate Rust bin: `windows` crate/GSMTC no Windows, `zbus`/MPRIS no Linux; no macOS executa `mediaremote-adapter` e repassa o stream), `spikes/sync-gate/clock-analyze.mjs`
- Test: `spikes/sync-gate/clock-analyze.test.mjs`

**Interfaces:**
- Produces:
  - JSONL do probe: `{ wallMs, positionMs, lastUpdatedMs?, playing, title, source }`
  - JSONL de referência: `{ wallMs, positionMs }`, de `video.currentTime` via CDP no Chrome (`--remote-debugging-port`) ou da posição AppleScript do app Spotify no Mac.
  - `analyzeClock(probe[], reference[]) -> { updateIntervalMedianMs, interpolatedErrorMedianMs, interpolatedErrorP95Ms }`. Interpola o probe por `positionMs + (wallMs - lastUpdatedMs)` enquanto `playing`.

- [ ] **Step 1: Write the failing tests.**
  - Probe atualizando a cada 1000 ms, com referência perfeita e deslocada 80 ms, dá `interpolatedErrorMedianMs≈80` (±10).
  - Probe com pausa não acumula erro durante a pausa.
- [ ] **Step 2:** testes → FAIL. **Step 3: Implement o analisador.** **Step 4:** testes → PASS.
- [ ] **Step 5: Implement o probe** (um `main.rs` com `#[cfg(target_os)]` por fonte).
- [ ] **Step 6: Medir 3 min por combinação:**
  - Mac (MediaRemote): app Spotify, YouTube no Chrome, YouTube no Safari (Safari sem referência CDP: só cadência);
  - Windows (GSMTC, no desktop de testes): Spotify e Chrome;
  - Linux (MPRIS, no desktop de testes): Spotify e Chrome.
- [ ] **Step 7: Commit** com `results/clock.md` e a mensagem `spike(sync-gate): precisão do relógio por fonte`.

### Task 9: Player oficial do YouTube nos três webviews

**Files:**
- Create: `spikes/sync-gate/embed-probe/` (app Tauri v2 mínimo, frontend HTML puro com a IFrame Player API), `spikes/sync-gate/embed-probe/videos.json` (30 clipes musicais populares de gravadoras variadas, incluindo VEVO e K-pop)

**Interfaces:**
- Produces: `results/embed-<os>.json` por vídeo, com `{ id, ready: bool, errorCode?: number, playedSec, currentTimeCadenceMs }`, gravado por um comando Tauri `save_result`.

- [ ] **Step 1: Implement.**
  - A página carrega `https://www.youtube.com/iframe_api` e toca cada vídeo por 15 s.
  - Registra `onError` (2, 5, 100, 101, 150, 152, 153) e a cadência de `getCurrentTime()` a cada 250 ms.
  - Antes de trocar de vídeo, salva o resultado.
  - Testar a origem padrão do Tauri (`tauri://localhost` no Mac/Linux, `http://tauri.localhost` no Windows) e, se houver erro 152/153, uma variante com `origin`/`widget_referrer` explícitos.
- [ ] **Step 2: Rodar** no Mac (WKWebView), no Windows (WebView2, no desktop de testes) e no Linux (WebKitGTK, no desktop de testes, registrando os pacotes GStreamer instalados).
- [ ] **Step 3: Resumir** em `results/embed.md`: taxa de reprodução por SO, códigos de erro e se os anúncios aparecem (observação manual em 3 vídeos).
- [ ] **Step 4: Commit** com a mensagem `spike(sync-gate): player oficial nos três webviews`.

### Task 10: Amostra de tradução local

**Files:**
- Create: `spikes/sync-gate/translate-sample.py`, `results/translation.md`

- [ ] **Step 1: Implement.** Com CTranslate2 ou ONNX, traduzir 3 letras (coreano, japonês e inglês) para português com Opus-MT.
  - Se não houver par direto `ko→pt`/`ja→pt`, pivotar por `→en→pt` e registrar isso.
  - Registrar o tamanho em disco por par e o tempo por letra no Mac e no PC só CPU.
- [ ] **Step 2: Gravar** em `results/translation.md` as linhas traduzidas, sem a letra original, para o dono avaliar a qualidade. Esse documento é só local e não deve ser commitado.
- [ ] **Step 3: Commit** só do script e da tabela de tamanho e tempo, com a mensagem `spike(sync-gate): amostra de tradução local`.

### Task 11: Relatório e veredito

**Files:**
- Create: `spikes/sync-gate/RESULTS.md`

- [ ] **Step 1: Montar a tabela** com cada critério da spec 5.3 → valor medido → aprovado/reprovado, por hardware e por língua, mais o modelo recomendado por língua e o tamanho de cada um.
- [ ] **Step 2: Escrever as consequências.**
  - **Aprovou:** o que a Fase 1 herda (modelos, tamanho de pedaço, variante de download, fonte de relógio por SO e se o player oficial é viável).
  - **Reprovação parcial:** as opções numeradas para o dono decidir. Ninguém decide sozinho.
- [ ] **Step 3: Commit** com a mensagem `spike(sync-gate): resultado e veredito`. Apresentar ao dono.
