# Fase 1, plano 4: sincronia por áudio (Cohere Transcribe 2 Nano)

> Registro histórico deste plano (texto como executado). O código antigo que ele cita fica no repo privado arquivado `lyric-overlay-plus`.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a letra que aparece em < 3 s com o tempo do LRCLIB passa a ser corrigida pelo áudio da própria música, em todas as línguas e nas três plataformas. A correção começa no ponto onde a música está.

- **Letra com tempo:** recebe um offset na 1ª correção e offsets por trecho depois.
- **Letra sem tempo:** ganha tempo linha a linha.

**Architecture:**
- **Crate novo `crates/linea-sync`:** traduz para Rust o que o spike validou (`spikes/sync-gate/`, no repo arquivado `lyric-overlay-plus`). O `linea-core` continua sem IO de áudio.
  - **Parte pura (`align/`):**
    - tokenização;
    - casamento monotônico por palavra, o mesmo da letra sem tempo;
    - gate antecipado e offsets por trecho (±25 s);
    - plano de pedaços.
  - **IO:**
    - `fetch/`: yt-dlp para busca e download da faixa equivalente;
    - `audio/`: Opus/WebM e AAC/M4A para 16 kHz mono;
    - `asr/`: servidor CrispASR residente e supervisionado;
    - `session/`: orquestra uma faixa.
- **Núcleo (`linea-core`):** ganha só a interface `SyncProvider` e a aplicação dos tempos no hub, com o mesmo epoch da letra.
  - A calibração global do plano 1 (`calibration::calibrate`, Theil-Sen) não entra no caminho do áudio.
  - Motivo: com pedaços a partir do playhead, o spike validou o gate antecipado mais os offsets por trecho, e o ajuste global falhou em clipes com cenas inseridas (fufn: `implausible-slope`).
- **Runtime único:**
  - modelo: Cohere Transcribe 2 Nano, GGUF Q8 (504 MB, Apache-2.0);
  - servidor: CrispASR v0.8.57 (MIT), com Metal no Mac, Vulkan ou CPU no Windows/Linux;
  - áudio: yt-dlp (Unlicense) baixando `-f 251/140`, sem ffmpeg e sem runtime de JS. Medido: 2,3 s por faixa inteira.
    - O formato 251 (Opus/WebM) é o preferido; o 140 (M4A/AAC) é o que sobra quando o vídeo não oferece o 251. É uma regra de capacidade sobre os formatos listados, não uma cadeia de tentativas.
    - **WebM:** decodificado pelo leitor próprio do crate (o leitor Matroska do symphonia 0.5.5 entra em pânico num arquivo truncado) e pelo libopus, via o crate `opus`.
    - **M4A:** `symphonia` (`isomp4`/`aac`).
    - As licenças do libopus, do `opus` e do `opusic-sys` estão no `THIRD_PARTY.md`.

**Tech Stack:** Rust (tokio, reqwest, `symphonia` com `aac`/`isomp4`, `opus` (libopus), `rubato`, `hound`, `whatlang`, `sha2`), CrispASR (servidor HTTP), yt-dlp, bun para e2e.

**Spec:** `docs/specs/2026-12-05-linea-revival-design.md`, seções 4.3 (letra sem tempo) e 4.4 (sincronia, decisão de 2026-12-07).
- **Números:** `docs/spikes/sync-gate/RESULTS.md` e `docs/spikes/sync-gate/results/asr-compare.md`.
- **Seções que importam:** comparação de motores, segurança da 1ª correção, offset pequeno, Metal no Mac e letra sem tempo por palavra.

**Referências (spike, JS, em `spikes/sync-gate/` no repo arquivado `lyric-overlay-plus`), traduzir sem mudar a regra:**
- `word-align.mjs`: `tokenize`, `closeEnough`, `wordAnchors`, `alignUnsyncedWords`, `mergeWordStreams`.
- `calibration.mjs`: `earlyOffsetGate`, `localOffsets` e constantes.
- `chunks.mjs`: `makeChunkPlan`.
- `equivalent.mjs`: `pickEquivalent`.
- `run-quality.mjs`: `runCase`, para o "carregar o offset do trecho confiável mais próximo".
- `zh.mjs`: tradicional → simplificado.

## Global Constraints

- **Modelo:**
  - Arquivo: `cohere-transcribe-2-nano-q8_0.gguf`, de `cstr/cohere-transcribe-2.0-nano-GGUF`, com revisão e sha256 fixados no código.
  - Baixado no primeiro uso para `$LINEA_CACHE_DIR/models`. Nunca vem dentro do instalador.
- **CrispASR v0.8.57, commit `328e046`:**
  - **Linux e Windows:** os assets oficiais da release, com sha256 fixado e baixados no primeiro uso.
    - Linux: `crispasr-linux-x86_64-vulkan.tar.gz` e `crispasr-linux-x86_64.tar.gz`.
    - Windows: `crispasr-windows-x86_64-vulkan.zip` e `crispasr-windows-x86_64-cpu.zip`.
    - O tarball traz bibliotecas ao lado do binário (openblas, gomp): guarda-se a pasta inteira.
  - **Mac:** binário estático compilado por `scripts/macos/build-crispasr.sh` (`BUILD_SHARED_LIBS=OFF`, sem `lame`/`opus`, `GGML_NATIVE=OFF`), apontado por `LINEA_CRISPASR_BIN`. Sem `GGML_NATIVE=OFF` o ggml compila para o chip da máquina do build, e um binário feito num M2 ou mais novo morre com SIGILL num M1 (medido no CI público, M1). O script falha se o `compile_commands.json` tiver `-mcpu=native`, `-march=native` ou `+i8mm`. O empacotamento no app é do plano 8.
  - **Vulkan ou CPU, por uma regra de capacidade** (o AGENTS.md proíbe "tenta A, se falhar B"):
    - o build Vulkan não cai para a CPU sozinho (README do CrispASR);
    - o app escolhe o Vulkan só quando o build Vulkan lista, na partida, ≥ 1 dispositivo (`ggml_vulkan: N = <nome>`) cujo nome não é `llvmpipe`, `lavapipe` nem `SwiftShader`;
    - senão, usa o build de CPU;
    - a escolha fica gravada em `$LINEA_CACHE_DIR/models/backend.json`.
- **Processos filhos morrem com o app**, mesmo num crash. Vale para o CrispASR, que fica residente com GB de RAM, e para o yt-dlp.
  - **Unix:** o guarda `sh` com fd3 do plano 2 (`crates/linea-media/src/mediaremote/stream.rs`, `spawn_guarded`), movido para o crate `linea-proc`.
  - **Windows:** Job Object com `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
- **Servidor:**
  - Ouve só em `127.0.0.1`, numa porta livre escolhida pelo app.
  - Formato `verbose_json`. O app manda `language` em todo pedido.
  - Processo lançado por `linea_proc::spawn_guarded`: morre no drop e junto com o app. Se cair, o app o reinicia com backoff de 1, 2, 4, 8 s e depois a cada 30 s.
  - Um pedido que falha é um `ChunkFailed`: o pedaço é visitado na sessão (sem laço de nova tentativa), mas não é guardado como ouvido, nem entra no cache como coberto. Não derruba a sessão, e uma sessão posterior tenta o pedaço de novo.
- **yt-dlp:**
  - Binário oficial da release, com versão e sha256 fixados, em `$LINEA_CACHE_DIR/bin`.
  - Sempre roda com `--no-js-runtimes --no-warnings`; o download usa `-f 251/140`.
  - Todo processo é lançado por `linea_proc::spawn_guarded` (morre no drop e junto com o app). O teto é de 20 s para busca e 60 s para download.
  - Num erro de extração, roda `-U` no máximo 1 vez a cada 24 h e tenta de novo uma vez.
  - O áudio baixado é apagado assim que é decodificado. Não existe cache de áudio. As pastas temporárias de sessão (`<cache>/sync/tmp`) com mais de 1 h são varridas no início de cada sessão. O código antigo já teve um vazamento de 48 GB do yt-dlp.
- **Faixa equivalente:** busca `ytsearch5:{artist} {title}` e só aceita duração a ±2 s. A regra de escolha depende da fonte (medido em `docs/spikes/sync-gate/results/asr-compare.md`, seção "Faixa equivalente").
  - **Fonte de app** (Spotify etc.):
    - nunca aceita uma versão alternativa (`live|ao vivo|en vivo|remix|sped ?up|slowed|8d|karaoke|cover|instrumental|nightcore|acoustic`);
    - prefere canal "- Topic".
  - **Fonte de navegador:** o vídeo na tela é o próprio áudio.
    - Prefere o título idêntico; desempata pela duração mais próxima.
    - Sem título idêntico, cai no filtro de versão alternativa, sem preferir Topic.
    - Navegadores reconhecidos pelo id da fonte: `chrome`, `chromium`, `msedge`, `edge`, `firefox`, `brave`, `opera`, `vivaldi`, `com.google.Chrome`, `com.microsoft.edgemac`, `org.mozilla.firefox`, `com.apple.Safari`, `com.brave.Browser`, `company.thebrowser.Browser`, `com.operasoftware.Opera`, `com.vivaldi.Vivaldi`, sem diferenciar maiúsculas.
    - Medido nos 12 clipes do spike: 12/12 com essa regra, contra 10/12 com a regra de app, que descartava as versões ao vivo.
  - Sem candidato, o status vira `unavailable("no-equivalent")` e a letra fica com o tempo do LRCLIB (spec 4.4).
- **Pedaços:**
  - 15 s, com 2 s de sobreposição.
  - O 1º começa em `max(0, playhead − 2 s)` e a sessão segue à frente até o fim. Depois cobre `[0, início)`.
  - Num seek para fora do que já foi coberto, o próximo pedaço começa no novo playhead.
- **Gate antecipado** (`calibration.mjs`, valores exatos):
  - `EARLY_MIN_INLIERS = 3`, `EARLY_INLIER_WINDOW_MS = 500`, `EARLY_MIN_INLIER_RATIO = 0.6`;
  - ≥ 2 linhas únicas, onde "única" é a linha cujo texto normalizado aparece uma vez só na letra.
  - **Offset pequeno sempre se aplica**, sem limiar mínimo (medido: `docs/spikes/sync-gate/results/asr-compare.md`, T = 0).
- **Offsets por trecho:**
  - `LOCAL_RADIUS_MS = 25000`;
  - cada linha usa o gate sobre as âncoras dentro do raio;
  - a linha sem trecho confiável usa o offset da linha confiável mais próxima (por índice);
  - sem nenhuma confiável, vale o offset global da 1ª correção.
- **Casamento por palavra** (`word-align.mjs`, valores exatos):
  - `MIN_LINE_FRACTION = 0.4`, `MIN_LINE_WORDS = 2`;
  - a âncora só conta se começa na 1ª ou 2ª palavra da linha;
  - desempate de 0,001 por minuto de distância;
  - `closeEnough`: igual, ou distância de edição ≤ 1 com as duas palavras de ≥ 4 letras.
- **Tokenização:**
  - NFKD, minúsculas, sem diacríticos, de volta a NFC;
  - apóstrofo removido; o resto que não é letra nem número vira espaço;
  - Han, Hiragana e Katakana viram um token por caractere;
  - chinês tradicional passa para simplificado, caractere a caractere, pela tabela `TSCharacters.txt` do OpenCC (Apache-2.0, embutida e listada no `THIRD_PARTY.md`).
- **Letra sem tempo:** `alignUnsyncedWords`. As linhas sem âncora são interpoladas entre as vizinhas ancoradas e ficam sem tempo fora delas.
- **Língua:** vem do texto da letra, mapeada para um dos 14 códigos do modelo: `ar de el en es fr it ja ko nl pl pt vi zh`.
  - **Primeiro, a escrita:**
    - qualquer kana dá `ja`;
    - Hangul dá `ko`;
    - só Han dá `zh`.
  - **Depois, o `whatlang`.** Japonês com muito kanji vira mandarim no `whatlang`, por isso a regra de escrita vem antes.
  - Fora dos 14, o status vira `unavailable("language")`.
- **Duração máxima:** faixa com mais de 20 min vira `unavailable("too-long")` (uma faixa de 1 h chegaria a ~0,9 GB de PCM).
- **Contrato de status da sessão:** `FindingAudio` → `Preparing{percent}` → `Transcribing` → `Corrected`.
  - Depois de `Corrected`, só chegam `Times`.
  - `Unavailable` só sai se nenhum `Times` foi enviado.
  - **Letra sem tempo:** `Times` e `Corrected` só saem quando ≥ 50 % das linhas têm tempo. A regra mora no `linea-sync` (`session::shown_synced`); o núcleo só aplica, sem limiar próprio.
  - Uma faixa sem tempo que nunca chega a 50 % termina em `unavailable("no-match")`, ou `asr` se pedaços foram perdidos.
- **Windows:** antes de qualquer download, a sessão confere a presença do runtime do VC++ (`MSVCP140`, `VCRUNTIME140`, `VCRUNTIME140_1`, `VCOMP140`) e do Media Foundation (`MFPlat`, `MFReadWrite`), só em System32. Faltando, o status é `unavailable("windows-runtime")`, sem diálogo. Instalar o redistributable é do plano 8 (empacotamento).
- **Toolchain:** Rust fixado em 1.100.1 pelo `rust-toolchain.toml` e em todos os workflows.
- **A letra nunca espera a sincronia.** A sincronia só reescreve tempos de uma letra já mostrada, e só enquanto a faixa e o epoch são os mesmos.
- **Relógio do Mac:** já corrigido pela data de reprodução (PR #6); o código do relógio não muda. O teste muda (decisão do dono, 2026-12-08): na partida o Chrome publica "posição 0 na data do play" antes de o relógio dele andar e não republica (0–524 ms no Mac virtual do CI público); depois de um seek ou pausa, 23–45 ms. O teste do Mac exige a leitura igual à âncora publicada (até 5 ms) e ≤ 200 ms depois de um seek; o atraso da partida é medido, impresso e registrado no `docs/heranca.md`.
- **Testes:**
  - Nenhum toca som nem abre janela na máquina de quem desenvolve.
  - Rust e e2e rodam numa máquina Linux de testes, fora da máquina de desenvolvimento.
  - O CI roda o e2e de sincronia no Linux e o exemplo `transcribe` com o CrispASR real no Windows (CPU) e no Mac (Metal), para as três plataformas terem prova.
  - A rede do GitHub não alcança o YouTube (tela anti-bot). Por isso o caminho do YouTube é verificado na máquina Linux de testes, com o exemplo `sync_probe`.
- **Licenças novas no `THIRD_PARTY.md`:** CrispASR e ggml (MIT), Cohere Transcribe 2 Nano (Apache-2.0), yt-dlp (Unlicense), symphonia (MPL-2.0), rubato (MIT), hound (Apache-2.0), libopus (BSD-3-Clause), `opus` (MIT ou Apache-2.0), `opusic-sys` (BSD-3-Clause), whatlang (MIT), OpenCC `TSCharacters.txt` (Apache-2.0).

## Review Focus

1. **Seek durante a transcrição.** O próximo pedaço começa no novo ponto, e a correção do trecho novo chega sem esperar o resto da música. Teste `seek_moves_the_next_chunk_to_the_playhead` (Task 5).
2. **Troca de faixa com a sessão no meio.** Nenhum tempo da faixa anterior chega à letra nova. A sessão anterior é cancelada, e o seu processo do yt-dlp morre junto. Testes `sync_never_rewrites_another_tracks_lyrics` (Task 6) e `dropping_the_session_kills_ytdlp` (Task 4).
3. **Primeiro uso sem modelo** (download de 504 MB). A letra aparece normal, o status mostra `preparing`, e a correção chega quando o modelo termina. Uma queda de rede no meio não deixa arquivo corrompido. Teste `model_download_is_atomic_and_verified` (Task 3).
4. **Servidor do CrispASR cai no meio** (visto 1 vez no Vulkan). O pedaço é um `ChunkFailed` (visitado, não guardado como ouvido), o servidor volta e a sessão continua. Teste `crispasr_restarts_after_a_crash` (Task 3).
5. **Faixa sem equivalente no YouTube, ou em língua fora das 14.** A letra fica com o tempo do LRCLIB, com status `unavailable` e um motivo. Nada trava e nada repete sem fim. Testes `no_equivalent_leaves_lrclib_timing` e `unsupported_language_is_unavailable` (Task 5).

---

### Task 1: Alinhamento puro (`linea-sync::align`)

**Files:**
- **Create:**
  - `crates/linea-sync/{Cargo.toml,src/lib.rs}`;
  - `src/align/{mod.rs,tokenize.rs,anchors.rs,gate.rs,chunks.rs,zh.rs,tests.rs}`;
  - `src/align/TSCharacters.txt`.
- **Modify:** `Cargo.toml` (workspace members), `THIRD_PARTY.md` (OpenCC).

**Interfaces:**
- **Produces:**
  - `pub struct Word { pub text: String, pub start_ms: u64, pub end_ms: u64 }`
  - `pub struct LyricLine { pub id: String, pub text: String, pub timestamp_ms: Option<u64> }`
  - `pub struct Anchor { pub line: usize, pub audio_ms: u64, pub lyric_ms: u64, pub score: f64 }`
  - `pub fn tokenize(text: &str) -> Vec<String>`
  - `pub fn word_anchors(lines: &[LyricLine], words: &[Word]) -> Vec<Anchor>`: só linhas com tempo.
  - `pub fn align_unsynced(lines: &[LyricLine], words: &[Word]) -> Vec<Option<u64>>`
  - `pub struct Gate { pub trusted: bool, pub offset_ms: Option<i64>, pub inliers: usize, pub reason: &'static str }`
  - `pub fn early_offset_gate(anchors: &[Anchor], lines: &[LyricLine]) -> Gate`
  - `pub fn line_times(lines: &[LyricLine], anchors: &[Anchor]) -> Option<Vec<Option<u64>>>`:
    - **Os trechos mandam.** Cada linha recebe o seu tempo mais o offset do gate sobre as âncoras a ±25 s.
    - Uma linha sem trecho confiável recebe o offset da linha confiável mais próxima, por índice.
    - **O gate da música inteira é só o recuo**, para quando nenhum trecho confia. Um clipe com cenas inseridas nunca passa nele como um todo (fufn: `low-inlier-ratio`).
    - `None` só quando nem trecho nem gate global confiam.
    - Os tempos ficam não decrescentes.
  - `pub fn chunk_plan(duration_ms: u64, start_ms: u64) -> Vec<(u64, u64)>`: 15 s com 2 s de sobreposição.
  - `pub fn merge_words(existing: &[Word], incoming: &[Word], cut_ms: u64) -> Vec<Word>`

- [ ] **Step 1: Testes que falham, com textos sintéticos (nunca letra real):**
  - `tokenize_strips_accents_and_splits_cjk`:
    - `tokenize("Coração, don't")` dá `["coracao","dont"]`;
    - `tokenize("小さな空")` dá `["小","さ","な","空"]` (o exemplo usa `空`, e não `頃`, porque a tabela do OpenCC troca `頃` por `顷` dos dois lados);
    - `tokenize("が")` dá `["が"]`, sem virar espaço.
  - `traditional_matches_simplified`: `tokenize("愛")` é igual a `tokenize("爱")`.
  - `close_enough_allows_one_edit_on_long_words`: `("dreaming","dreamin")` passa; `("dog","dig")` não passa.
  - `anchor_starts_at_first_or_second_word`: uma linha de 5 palavras ouvida a partir da 3ª não vira âncora; ouvida a partir da 2ª, vira âncora com `audio_ms` extrapolado pelo passo mediano.
  - `repeated_chorus_picks_the_nearest_repetition`: duas linhas idênticas a 60 s uma da outra, palavras ouvidas perto da 2ª; a âncora cai na 2ª.
  - `early_gate_needs_three_inliers_and_two_unique_lines`:
    - 3 âncoras concordantes em ±500 ms, de 2 linhas únicas: `trusted`;
    - as mesmas âncoras vindo só de linhas repetidas: `reason == "repeated-lines-only"`.
  - `small_offset_is_applied`: âncoras concordando em −120 ms dão `offset_ms == Some(-120)` e `trusted`.
  - `line_times_carry_the_nearest_trusted_section`: duas seções com offsets +3.400 e +32.000 ms (o caso fufn); as linhas de cada seção recebem o seu offset, e uma linha sem âncora no meio recebe o da linha confiável mais próxima.
  - `unsynced_lines_are_interpolated_between_anchors`: linhas 0 e 4 ancoradas em 10 s e 18 s; as linhas 1 a 3 recebem 12, 14 e 16 s; a linha 5, depois da última âncora, recebe `None`.
  - `chunk_plan_starts_at_the_playhead`: `chunk_plan(60_000, 20_000)` dá `[(20000,35000),(33000,48000),(46000,60000)]`.
  - `merge_words_keeps_existing_before_the_cut`.
- [ ] **Step 2:** `cargo test -p linea-sync` falha.
- [ ] **Step 3: Implementar.** Tradução direta dos `.mjs` citados: a DP de `wordAnchors` com as mesmas regras de volta (backtrack).
- [ ] **Step 4: Verificar.**
  - Os testes passam; clippy sem avisos.
  - **Paridade com o spike:**
    - `examples/parity.rs` lê um JSON `{lines, words, expected}`, calcula âncoras, gate, `line_times` e `align_unsynced` e compara com o `expected`.
    - **Entrada:** `spikes/sync-gate/parity.mjs` (no repo arquivado `lyric-overlay-plus`) transcreve com o nano Metal e grava `{lines, words, expected}`, com o `expected` calculado pelo JS. Os arquivos ficam em `.superpowers/sdd/<plano>/parity/` (fora do git, porque contêm letra).
    - **Comparação:** o `examples/parity.rs` compara âncoras, gate, `line_times` e `align_unsynced` com o `expected`.
    - **Faixas:** olivia-the-cure, fufn e love-wins-all. Nenhuma chinesa: o JS usa o OpenCC `tw→cn` por frase e o Rust usa caractere a caractere.
    - Âncoras e offset têm de ser idênticos. Os JSONs com letra ficam fora do git.
- [ ] **Step 5:** commit `feat(sync): alinhamento por palavra, gate antecipado e offsets por trecho em Rust`.

### Task 2: Áudio (`linea-sync::audio`)

**Files:**
- **Create:** `crates/linea-sync/src/audio/{mod.rs,webm.rs,tests.rs}`, os tons de 2 s em `tests/fixtures/` (`tone-440.m4a`, `tone-440-mono.m4a`, `tone-440-48k.m4a`, `tone-440-noelst.m4a`, `tone-440.webm`, `tone-440-mono.webm`) e os scripts que os geram (`scripts/fixtures/make-tone-m4a.sh`, `make-tone-webm.sh`).

**Interfaces:**
- **Produces:**
  - `pub struct Pcm16k(pub Vec<f32>)`
  - `pub fn decode(path: &Path) -> Result<Pcm16k, AudioError>`: Opus/WebM (leitor WebM próprio e libopus) ou AAC-LC/M4A (`symphonia`), de qualquer taxa, para 16 kHz mono (`rubato`).
  - `pub fn wav_bytes(pcm: &Pcm16k, start_ms: u64, end_ms: u64) -> Vec<u8>`: WAV PCM16 em memória (`hound`).
  - `pub fn is_silent(pcm: &Pcm16k, start_ms: u64, end_ms: u64) -> bool`: RMS do trecho abaixo de −50 dBFS. Atende à spec 4.4: detecta a voz antes de mandar o pedaço ao modelo.

- [ ] **Step 1: Testes que falham:**
  - `decodes_aac_to_16k_mono`: o tom de 440 Hz de 2 s vira 32.000 ± 160 amostras, com pico do espectro em 440 ± 10 Hz.
  - `silence_is_detected_and_tone_is_not`.
  - `wav_slice_has_the_requested_length`.
  - `garbage_is_an_error_not_a_panic`, inclusive um WebM truncado.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O fixture sai de `scripts/fixtures/make-tone-m4a.sh` (ffmpeg só no script de fixture, nunca no app).
- [ ] **Step 4:** passam.
- [ ] **Step 5:** commit `feat(sync): Opus e AAC para 16 kHz mono e WAV em memória`.

### Task 3: Motor de ASR (`linea-sync::asr`)

**Files:**
- **Create:**
  - `crates/linea-sync/src/asr/{mod.rs,crisp.rs,provision.rs,system.rs,tests.rs}` e `crates/linea-sync/src/on_demand.rs` (o servidor de fala e o yt-dlp sobem no 1º uso, nunca junto com o app);
  - `crates/linea-proc/{Cargo.toml,src/lib.rs,src/unix.rs,src/windows.rs,src/tests.rs}`: o guarda que mata o filho junto com o pai;
  - `scripts/macos/build-crispasr.sh` (commit `328e046`, `-DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF`, alvo `crispasr-cli`, sem `lame`/`opus`).
  - `.github/workflows/asr.yml`: jobs `asr-windows` (CPU) e `asr-macos` (Metal, com `build-crispasr.sh` em cache) rodam o exemplo `transcribe` num WAV de fala gerado no próprio job (`say` no Mac, `System.Speech` no Windows).
- **Modify:**
  - `crates/linea-media/src/mediaremote/{stream.rs,adapter_io.rs}`: passam a usar `linea_proc::spawn_guarded`. O guarda sai do `linea-media` para o crate pequeno `linea-proc`, do qual dependem o `linea-media` e o `linea-sync`.
  - `THIRD_PARTY.md` (CrispASR, ggml, Cohere nano).

**Interfaces:**
- **Produces:**
  - `#[async_trait] pub trait Transcriber: Send + Sync { async fn transcribe(&self, wav: Vec<u8>, language: &str) -> Result<Vec<Word>, AsrError>; }`
  - `pub struct CrispServer`:
    - `async fn CrispServer::start(bin: PathBuf, model: PathBuf) -> Result<Self, AsrError>`
    - implementa `Transcriber`;
    - as palavras saem de `segments[].words[]` (`word`, `start`, `end` em segundos) para ms;
    - um pedido que falha reinicia o processo e é sinalizado como falha (`ChunkFailed` na sessão), não como pedaço vazio;
    - `crashes(&self) -> u32`.
  - `pub async fn ensure_model(cache: &Path, progress: impl Fn(u8)) -> Result<PathBuf, AsrError>`:
    - baixa para `.part`, confere o sha256 e renomeia;
    - um arquivo com hash errado é descartado.
  - `pub async fn ensure_crispasr(cache: &Path, backend: Backend) -> Result<PathBuf, AsrError>`:
    - `Backend` é `Vulkan` ou `Cpu`;
    - Linux/Windows: a pasta inteira do asset da release;
    - Mac: `LINEA_CRISPASR_BIN`, sempre Metal.
  - `pub fn choose_backend(vulkan_startup_log: &str) -> Backend`: função pura da regra de capacidade das Global Constraints.
  - `pub async fn start_for_machine(cache: &Path, model: PathBuf) -> Result<CrispServer, AsrError>`:
    - lê `backend.json`;
    - sem ele, sobe o build Vulkan só para ler o log de partida, aplica o `choose_backend`, grava a escolha e sobe o servidor escolhido.
  - Em `crates/linea-proc`: `pub fn spawn_guarded(cmd: &mut std::process::Command, stdout: Stdio, stderr: Stdio) -> io::Result<Guarded>`. O filho morre no drop do `Guarded` e quando o pai some, inclusive num crash.

- [ ] **Step 1: Testes que falham, com um servidor falso em Rust que imita o formato do CrispASR:**
  - `words_come_from_segment_words_in_ms`.
  - `language_is_sent_with_every_request`.
  - `crispasr_restarts_after_a_crash`: o falso fecha a conexão no 2º pedido; o 2º devolve `Err(AsrError::ChunkFailed(_))`, o 3º devolve palavras, e `crashes() == 1`.
  - `model_download_is_atomic_and_verified`: servidor local serve bytes errados; não fica arquivo final e o `.part` é descartado. Com os bytes certos, renomeia.
  - `backend_rule_ignores_software_rasterizers`:
    - um log real de GPU discreta (`ggml_vulkan: 0 = <nome da GPU> (RADV ...)`) dá `Vulkan`;
    - um log só com `llvmpipe` dá `Cpu`;
    - um log sem dispositivo dá `Cpu`.
  - `backend_choice_is_remembered`: a 2ª chamada não sobe o build Vulkan para ler o log.
  - `guarded_child_dies_with_its_parent`: um processo auxiliar inicia um filho guardado e é morto com SIGKILL (no Windows, `TerminateProcess`); o filho some em < 2 s. Os testes do `linea-media` continuam verdes.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
  - A porta é escolhida fazendo bind em `127.0.0.1:0` e soltando; o processo recebe `--port`.
  - A saúde é `GET /health` até 90 s; o modelo carrega em ~3–12 s, mas a 1ª execução do Metal numa VM do CI compila shaders por mais tempo.
- [ ] **Step 4: Verificar.**
  - Os testes passam.
  - Na máquina Linux de testes, com o binário real: `cargo run -p linea-sync --example transcribe -- <wav de teste>` imprime palavras com tempo, primeiro pelo Vulkan e depois forçando a CPU.
  - Os jobs `asr-windows` e `asr-macos` do CI ficam verdes, cada um com ≥ 5 palavras reconhecidas da frase falada.
- [ ] **Step 5:** commit `feat(sync): servidor CrispASR residente e supervisionado; modelo e binário verificados`.

### Task 4: Áudio da faixa (`linea-sync::fetch`)

**Files:**
- **Create:** `crates/linea-sync/src/fetch/{mod.rs,ytdlp.rs,equivalent.rs,tests.rs}`.
- **Modify:** `THIRD_PARTY.md` (yt-dlp).

**Interfaces:**
- **Produces:**
  - `pub struct Candidate { pub id: String, pub title: String, pub channel: String, pub duration_ms: u64 }`
  - `pub enum SourceKind { Browser, App }` e `pub fn source_kind(source: &str) -> SourceKind`, com a lista das Global Constraints.
  - `pub fn pick_equivalent(kind: SourceKind, title: &str, duration_ms: u64, results: &[Candidate]) -> Option<String>`
  - `#[async_trait] pub trait AudioFetcher: Send + Sync`:
    - `async fn find(&self, kind: SourceKind, title: &str, artist: &str, duration_ms: u64) -> Result<Option<String>, FetchError>`
    - `async fn download(&self, video_id: &str, dir: &Path) -> Result<PathBuf, FetchError>`
  - `pub struct YtDlp` implementa `AudioFetcher`:
    - binário via `ensure_ytdlp(cache)`, com sha256 fixado;
    - `-U` 1 vez a cada 24 h depois de um erro de extração.

- [ ] **Step 1: Testes que falham:**
  - `app_pick_prefers_topic_within_two_seconds`.
  - `app_pick_rejects_live_and_remix`.
  - `browser_pick_prefers_the_same_title_even_when_live`: o clipe ao vivo de título idêntico ganha de um Topic de estúdio com a mesma duração.
  - `source_kind_recognizes_browsers`: `mediaremote:com.google.Chrome` e `gsmtc:msedge.exe` dão `Browser`; `mediaremote:com.spotify.client` dá `App`.
  - `pick_none_when_no_duration_matches`.
  - `ytdlp_args_are_fixed`: a busca é `--flat-playlist --dump-json --no-js-runtimes --no-warnings "ytsearch5:{artist} {title}"`; o download é `-f 251/140 --no-js-runtimes --no-warnings -o {dir}/{id}.%(ext)s`.
  - `dropping_the_session_kills_ytdlp`: um script falso que dorme 60 s no lugar do yt-dlp; ao dropar o future, o PID some em < 1 s.
  - `extraction_error_triggers_one_update_per_day`: o falso falha com `ERROR: [youtube]`; o `-U` roda uma vez, e um 2º erro no mesmo dia não roda de novo.
- [ ] **Step 2:** falham.
- [ ] **Step 3:** implementar.
- [ ] **Step 4: Verificar.**
  - Os testes passam.
  - Na máquina Linux de testes: `cargo run -p linea-sync --example fetch -- app "the cure" "Olivia Rodrigo" 214000` acha a faixa, baixa um arquivo de áudio (`.webm` ou `.m4a`) em < 5 s e o arquivo decodifica pela Task 2.
  - O mesmo exemplo em modo `browser`, sobre os 12 clipes do `spikes/sync-gate/tracks.json` do repo arquivado `lyric-overlay-plus` (título e canal do próprio vídeo), devolve o `youtubeId` esperado em 12/12.
- [ ] **Step 5:** commit `feat(sync): busca da faixa equivalente e download do áudio pelo yt-dlp`.

### Task 5: Sessão por faixa (`linea-sync::session`)

**Files:**
- **Create:** `crates/linea-sync/src/session/{mod.rs,cache.rs,coverage.rs,lang.rs,tests.rs}`, `examples/sync_probe.rs` e `examples/lang_check.rs`.

**Interfaces:**
- **Consumes:** Tasks 1–4.
- **Produces:**
  - `pub struct SyncRequest { pub source: String, pub title: String, pub artist: String, pub duration_ms: u64, pub lines: Vec<LyricLine> }`
  - `pub enum SyncStatus { FindingAudio, Preparing { percent: u8 }, Transcribing, Corrected, Unavailable { reason: String } }`: no JSON, `{status: "finding-audio" | "preparing" | "transcribing" | "corrected" | "unavailable", percent?, reason?}`.
  - `pub enum SyncUpdate { Status(SyncStatus), Times(Vec<Option<u64>>) }`. `Times` tem o mesmo tamanho e ordem de `lines`.
  - `pub fn language_of(lines: &[LyricLine]) -> Option<&'static str>`
  - `pub fn run(request: SyncRequest, playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>, fetcher: Arc<dyn AudioFetcher>, asr: Arc<dyn Transcriber>, cache: PathBuf) -> mpsc::Receiver<SyncUpdate>`:
    - a tarefa termina quando o receptor cai;
    - **Cache de palavras:**
      - as palavras transcritas e os intervalos cobertos são gravados depois de cada pedaço (atomicamente) em `$cache/sync/words/{video_id}.json`;
      - uma sessão posterior retoma do cache e só transcreve o que falta; totalmente coberto, nem baixa;
      - um pedaço que falhou (`ChunkFailed`) não entra como coberto;
      - a chave é o id do vídeo baixado, não a faixa: o clipe e o estúdio com o mesmo título têm áudios diferentes;
      - uma 2ª sessão que acha o mesmo id não baixa nem transcreve o que já está coberto.

- [ ] **Step 1: Testes que falham, com `AudioFetcher` e `Transcriber` falsos (palavras sintéticas deslocadas +3.000 ms da letra):**
  - `first_correction_comes_from_the_playhead_chunk`: playhead em 60 s; o 1º pedido ao transcritor começa em 58 s; o 1º `Times` desloca todas as linhas em −3.000 ± 1 ms.
  - `seek_moves_the_next_chunk_to_the_playhead`: depois do 1º pedaço, o playhead pula para 150 s; o pedido seguinte começa em 148 s.
  - `unsynced_lyrics_get_line_times`.
  - `no_equivalent_leaves_lrclib_timing`: `find` devolve `None`; sai só `Status(Unavailable{reason:"no-equivalent"})`, sem `Times`.
  - `unsupported_language_is_unavailable`: letra em húngaro dá `reason: "language"`.
  - `unsynced_lyrics_are_corrected_only_once_half_of_their_lines_have_a_time` e `unsynced_lyrics_with_under_half_of_their_lines_heard_end_in_no_match`: a regra dos 50 % do contrato de status.
  - `a_track_over_20_minutes_is_not_synced`: faixa de mais de 20 min dá `reason: "too-long"`.
  - `without_the_windows_runtime_nothing_is_downloaded`: sem o runtime, só `Unavailable{reason:"windows-runtime"}`, antes de qualquer download.
  - `language_from_lyrics`: ko, ja, zh, pt, es, en de frases sintéticas, incluindo uma frase japonesa com mais kanji que kana.
  - `words_are_cached_per_video_id`: a 2ª sessão com o mesmo id, com tudo coberto, não chama `download` nem o transcritor; um pedaço que falhou é tentado de novo; uma sessão com outro id chama os dois.
  - `dropping_the_receiver_stops_the_session`.
  - `silent_chunks_skip_the_model`: o pedaço silencioso não chega ao transcritor.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O `sync_probe` imprime, por pedaço:
  - o tempo desde o início;
  - o status;
  - o offset da 1ª correção.

  Ele recebe título, artista, duração, um `.lrc` e o playhead.
- [ ] **Step 4: Verificar.**
  - Os testes passam.
  - **Língua:** `language_of` sobre os 15 LRCs do spike bate com o `lang` do `tracks.json` em 15/15. A conferência é o exemplo `examples/lang_check.rs`, que lê os arquivos locais do spike (fora do git).
  - **Na máquina Linux de testes, com YouTube real** (3 faixas do spike: olivia-the-cure, love-wins-all, light-years, partindo do 1º verso):
    - a 1ª correção, contada desde o início da sessão e com busca e download, sai em ≤ 10 s com Vulkan e em ≤ 60 s só na CPU (o "1º minuto" da spec 5.3);
    - **Gate de verdade (não de paridade com o spike):** o erro nos 30 s depois do 1º verso é ≤ 300 ms e no máximo 50 ms pior que o LRCLIB cru, medido contra legendas de referência curadas (`spikes/sync-gate/offset-truth.mjs`, no repo arquivado `lyric-overlay-plus`). Uma única corrida do spike varia entre backends, por isso não serve de régua.
  - **No Mac** (mesmo `sync_probe`, Metal): ≤ 10 s. Não medido: no Mac, o CI prova só a transcrição com Metal (`asr-macos`), não a sessão real.
  - Os números vão para `docs/heranca.md`, seção "Sincronia: números medidos".
- [ ] **Step 5:** commit `feat(sync): sessão por faixa a partir do playhead, com seek, letra sem tempo e cache de palavras`.

### Task 6: Hub e app

**Files:**
- **Create:** `crates/linea-core/src/playback/sync.rs`.
- **Modify:**
  - `crates/linea-core/src/playback/{hub.rs,mod.rs,tests.rs}`;
  - `src-tauri/src/app_state.rs`, `src-tauri/Cargo.toml`, `src/lib/state.ts`.

**Interfaces:**
- **Produces:**
  - Em `linea-core`, sem depender do `linea-sync`:
    - `pub trait SyncProvider: Send + Sync { fn start(&self, request: SyncRequestCore, playhead: Arc<dyn Fn() -> Option<u64> + Send + Sync>) -> mpsc::Receiver<SyncEvent>; }`
    - `SyncRequestCore` e `SyncEvent` espelham `SyncRequest` e `SyncUpdate`; o adaptador fica no `src-tauri`.
  - `PlaybackHub::with_sync(...)`.
  - `AppState.lyrics.sync: Option<SyncStatus>`, em JSON camelCase.
  - Quando chega `Times`:
    - a letra mostrada recebe esses tempos, com `calibration_offset_ms = 0` e `timing_quality = Calibrated`;
    - todo `Times` aplicado deixa a letra com `synced = true`: o limiar de 50 % das linhas é do `linea-sync`, o núcleo só aplica;
    - o documento original fica guardado para recalcular cada atualização sobre ele.

- [ ] **Step 1: Testes que falham:**
  - `sync_starts_when_lyrics_are_found`.
  - `times_rewrite_the_shown_lyrics`: com offset −3.000, a linha ativa em 63 s é a que o LRCLIB punha em 66 s.
  - `sync_never_rewrites_another_tracks_lyrics`: com `Times` atrasado, chegando depois da troca de faixa, a letra nova fica intacta.
  - `sync_status_is_in_the_state_json`.
  - `lyrics_never_wait_for_sync`: o provedor nunca responde, e a letra está `found` em < 3 s.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
  - O hub inicia a sessão no mesmo lugar e com o mesmo epoch da letra.
  - O playhead é `state(now).position_ms`.
  - Na troca de faixa, o receptor é dropado.
- [ ] **Step 4:** passam; e2e base e mídia continuam verdes.
- [ ] **Step 5:** commit `feat(sync): o hub aplica os tempos do áudio na letra mostrada`.

### Task 7: E2E de sincronia em background e documentação

**Files:**
- **Create:**
  - `tests/e2e/sync.e2e.test.ts`;
  - `scripts/fixtures/make-sync-fixture.sh`: `espeak-ng` lendo 8 frases sintéticas em inglês, para `.m4a`; LRC com os tempos reais +3.000 ms.
  - `tests/media/lrclib-fake.ts`: serve o LRC.
  - `src-tauri/src/control/local_audio.rs`: o `AudioFetcher` local do build `control`.
  - `scripts/headless/provision-sync-runtime.sh`: baixa e confere o modelo e o CrispASR antes do app, cronometrado à parte.
  - `crates/linea-sync/examples/anchors.rs`: conta as âncoras do fixture.
- **Modify:**
  - `src-tauri/src/control/server.rs`, só no build `control`: `fake --audio PATH` faz o `AudioFetcher` devolver esse arquivo no lugar do yt-dlp.
  - `src-tauri/src/app_state.rs`: `LINEA_LRCLIB_URL` e `LINEA_NETEASE_URL`, só no build `control`, apontam o LRCLIB e o NetEase para o falso.
  - `LINEA_SYNC_OFFLINE=1`, só no build `control` e posto pelos scripts do e2e: o `AudioFetcher` vira local (serve o arquivo do `fake --audio`; sem ele, não acha equivalente).
  - `tools/linea-ctl.ts`.
  - `scripts/headless/run-linux.sh`: roda o provisionamento antes do app quando `LINEA_E2E_RUNTIME_DIR` existe.
  - `.github/workflows/ci.yml`:
    - job `sync-linux` com cache de `$LINEA_CACHE_DIR/models` e da pasta desempacotada do CrispASR (`bin/crispasr-linux-x86_64*`);
    - o job `release-guard` confere que `__linea_control`, `LINEA_LRCLIB_URL`, `LINEA_NETEASE_URL` e `LINEA_SYNC_OFFLINE` não aparecem nos binários de release.
  - `AGENTS.md`: o modelo e o runtime únicos, com a nota "decisão do dono 2026-12-07".
  - `docs/heranca.md`: origem de cada módulo do `linea-sync`.

- [ ] **Step 1: Teste que falha.** `app_corrects_a_shifted_lrc_from_audio`:
  - track falsa com o fixture e o LRC deslocado;
  - `wait --state found` em < 3 s;
  - depois, `state().lyrics.sync.status == "corrected"` em ≤ 60 s, contados de `found` até `corrected` (o provisionamento fica de fora, ver o Step 3);
  - com o playhead em 10 s, a linha ativa é a do áudio, não a do LRC.
- [ ] **Step 2:** falha.
- [ ] **Step 3: Implementar.** O fixture tem de render ≥ 5 âncoras com o nano; o teste confere isso antes do resto.
  - **Provisionamento** (modelo, builds do CrispASR e `backend.json`): passo próprio e cronometrado, com o número registrado à parte. No CI roda na falta de cache; localmente, o `run-linux.sh` o roda antes do e2e.
  - **Rede:** NetEase e LRCLIB são falsos (`LINEA_NETEASE_URL`, `LINEA_LRCLIB_URL`, só no `control`).
  - **`LINEA_E2E_SYNC=1`** escolhe a suíte de sincronia e falha, em vez de pular, quando falta o que ela precisa.
- [ ] **Step 4: Verificar.**
  - Na máquina Linux de testes, com `run-linux.sh`: e2e 11/11 (base 5, media 1, ui 5) e 1/1 no `sync.e2e.test.ts` (`LINEA_E2E_SYNC=1`).
  - CI verde nos 3 sistemas.
  - `docs/heranca.md` tem os números da Task 5.
- [ ] **Step 5:** commit `test(sync): e2e da correção pelo áudio em background; docs`.
