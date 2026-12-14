# Fase 1, plano 6: romanização e tradução da letra

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** sob cada linha da letra aparecem, quando fazem sentido, a romanização (japonês, chinês e coreano) e a tradução para o idioma da pessoa. As duas são locais e sem servidor. A romanização é determinística e igual nas três plataformas. A tradução usa um modelo baixado no primeiro uso. Nenhuma das duas atrasa a letra (< 3 s) nem a sincronia por áudio.

**Architecture:**
- **Língua da letra, um dono só.** O `language_of` de hoje (`crates/linea-sync/src/session/lang.rs:26`, que decide pela escrita e depois pelo `whatlang`) muda para o `linea-core` e passa a servir a sincronia, a romanização e a tradução. Não nasce um segundo detector.
- **Romanização (pura, `linea-core`):** `lang::romanize`.
  - japonês: análise morfológica com dicionário (Lindera + IPADIC), leitura em kana e depois romaji;
  - chinês: pinyin caractere a caractere;
  - coreano: romanização revisada com as regras de som, escrita no próprio repo.

  O romanizador é escolhido pela escrita de cada trecho:
  - Hangul sempre pela romanização revisada;
  - kana sempre pelo tokenizador japonês;
  - só o Han, que é ambíguo, segue a língua do **documento**.

  Trechos latinos ficam como estão. A romanização é calculada junto com a resolução da letra, antes do lock, e chega no mesmo estado que o documento, sob o mesmo epoch.
- **Tradução (com I/O, crate novo `crates/linea-translate`):**
  - uma tabela pura `(origem, destino) → motor ou nenhum` (spec 4.6, decidido pelo dono em 2026-12-06):
    - Opus-MT em CTranslate2 int8 para ES→PT e EN→PT;
    - Qwen3 4B Instruct 2507 Q4_K_M por um `llama-server` residente para o resto;
  - modelos e binários fixados por revisão e sha256, baixados no primeiro uso e nunca no instalador, como o ASR (`crates/linea-sync/src/asr/provision.rs`);
  - uma sessão por faixa:
    - traduz em lotes a partir da linha atual;
    - grava no cache de disco;
    - publica o progresso.
- **Infraestrutura compartilhada com o ASR:** download verificado, início sob demanda (`OnDemand`) e a escolha Vulkan/CPU (`choose_backend` + `backend.json`) hoje são `pub(crate)` dentro do `linea-sync`. Eles mudam para um crate pequeno, `crates/linea-runtime`, de que o `linea-sync` e o `linea-translate` dependem.
  - A escolha de GPU continua uma só: o `llama-server` lê o mesmo `backend.json`. Não há segunda sondagem.
  - Ganha uma trava de prioridade (`Accelerator`): um pedaço do ASR que espera passa na frente do próximo lote de tradução.
- **Estado:** a romanização e a tradução ficam em campos paralelos do `LyricsState`, indexados pelo id da linha. O texto das linhas não muda: a tradução fica fora do `LyricLine`, porque o `sameLines` de `src/lib/state.ts:93` só compara id, texto, tempo e palavras. Os ids sobrevivem aos `Times` da sincronia, porque o `with_times` clona o documento original e só troca os tempos (`crates/linea-core/src/playback/sync.rs:72`).
- **UI:** a linha auxiliar fica sob a original nos modos Coluna e Wide (`src/lib/PlayingTwoCol.svelte:756-759`) e não aparece na Barra.

**Tech Stack:** Rust (tokio, reqwest, serde, `lindera` com IPADIC, `pinyin`, `ct2rs`; versões a fixar no portão), llama.cpp `llama-server` (release fixada), Qwen3 4B Instruct 2507 GGUF, Opus-MT convertido para CTranslate2, Svelte 5, TypeScript e bun para o e2e.

**Spec:** `docs/specs/2026-12-05-linea-revival-design.md`.
- **Escopo:** 2, item 7; 4.6; 7.2, item 6.
- **Também valem:**
  - 2, objetivo 1 (< 3 s);
  - 3 (licenças, Mac de 16 GB);
  - 4.1 (landing: "acrescentar tradução e romanização", que fica para o plano 9);
  - 4.4 (sincronia, que tem prioridade);
  - 4.7 (download por língua, ~1 GB por modelo);
  - 5.1, item 7;
  - 7.3 (uma fonte dona por decisão);
  - 7.4 (teste em background);
  - 8, itens 6 e 17.

**Números do spike:** `docs/spikes/sync-gate/results/translation.md` e `docs/spikes/sync-gate/RESULTS.md`, item 11 e "Próximos passos".
- O Opus-MT só presta para ES→PT e, com ressalvas, EN→PT.
- O Qwen3 4B dá ~85–90 % de linhas aceitáveis em KO, JA e ZH, com 2382 MB, 1,8–3,3 s por 16 linhas na GPU (Vulkan) e 18–93 s só na CPU.
- **Não medidos** (`translation.md`, "Achados"): a romanização e o Qwen3 4B no Metal do Mac.

**Pesquisa anterior** (repo arquivado `lyric-overlay-plus`; lida, não refeita):
- `docs/superpowers/specs/2026-07-20-lyric-translation-romanization-design.md` (plano 089): todo em Apple (Translation.framework, Mecab-Swift, ICU `.toLatin`, actor Swift). A arquitetura **não** é portada, porque fere a spec 4.6 ("igual nas três plataformas") e a 7.3 (nenhuma UI em Swift). Ficam dele os fatos medidos e as políticas de UX:
  - o ICU `.toLatin` em japonês dá lixo ("夜に駆ける" → "yèni qūkeru": o kanji é lido como chinês), então o japonês exige dicionário morfológico;
  - o Mecab + IPADIC romaniza a 0,6 ms por linha a quente e 84 ms a frio, então o tokenizador deve ser guardado;
  - o IPADIC ocupa 51 MB no bundle;
  - a romanização do protótipo saiu "anata no moto **he**": a partícula へ lida como "he", defeito que este plano prende com teste;
  - o ICU em coreano deu "naneun ontong neolo gadeughae", que é transliteração letra a letra e não a romanização revisada com as regras de som ("neoro", "gadeukae");
  - a linha auxiliar herda o tempo da linha dona, é estática (sem karaokê) e some na barra de uma linha;
  - a tradução igual ao original é suprimida (política do LyricFever, MIT);
  - o LyricFever traduz de novo a cada play; aqui a tradução vai para o cache de disco.

  Ficaram em aberto lá, e aqui viram decisões do dono: romanização embaixo ou no lugar da original; romanização e tradução empilhadas.
- `research/concorrentes-features.md` e `research/roadmap.md`: tradução e romanização eram o item 1 do roadmap de 2026-07-18 ("maior ROI/valor visível"). O LyricFever, o AMLL e o Musixmatch têm as duas.

## Conflito na spec: dentro ou fora do beta

- **Dentro:**
  - 2, objetivo 7: "Tradução e romanização da letra, locais e sem servidor. [dono]";
  - 4.1: a landing ganha "acrescentar tradução e romanização";
  - 4.6, marcada [dono], com o híbrido decidido depois do spike;
  - 7.2: a ordem dos planos tem a romanização e a tradução como item 6.
- **Fora:**
  - 8, item 6: "Tradução e romanização fora do beta", uma chamada do autor que o dono ainda não confirmou;
  - 5.1, item 7: a tradução "não é critério de aprovação da retomada".

Este plano não resolve o conflito. Ele é a decisão 1 do dono, no fim. Até a resposta, o plano é escrito como se as duas entrassem, e a Task 1 dá os números que faltam para decidir a tradução.

## Global Constraints

- **Letra nunca vem do modelo** (AGENTS.md, regra 2; spec 8, item 17):
  - a tradução só traduz linhas que já existem;
  - nenhuma tradução pronta das fontes (LRCLIB, NetEase) entra no caminho;
  - o ASR não participa.
- **Uma fonte dona por decisão, com regra testada** (AGENTS.md, regra 1):
  - **língua da letra:** `linea_core::lang::language_of` (movido; o `linea-sync` passa a importá-lo);
  - **romanizador:** a escrita do trecho, e para o Han a língua do documento:
    - Hangul → romanização revisada, em qualquer documento;
    - kana → japonês, em qualquer documento;
    - Han → japonês num documento `ja`, pinyin num `zh`. Num documento de outra língua, o Han fica como está.

    Assim um K-pop com uma palavra em katakana continua com o Hangul romanizado, e num documento `ja` um Han nunca vira pinyin;
  - **idioma de destino:** `target_language(locale: Option<&str>) -> Target` no Rust, a mesma regra do `tray_labels` (`src-tauri/src/window.rs:8`) e do `localeFrom` (`src/lib/i18n.ts:72`): qualquer `pt*` dá `Pt`, o resto dá `En`. A configuração `translationTarget` sobrepõe;
  - **motor de tradução:** `route(source, target) -> Option<Engine>` (Task 5), uma tabela pura com teste exaustivo das 14 línguas de `language_of` contra os dois destinos:
    - origem igual ao destino: `None` (nada a traduzir);
    - destino `Pt`: `es` e `en` vão para o Opus-MT, e `ko`, `ja` e `zh` para o Qwen (spec 4.6, [dono]);
    - **[proposta]**, decisões 4 e 5 do dono: no destino `Pt`, as outras 8 línguas (`ar de el fr it nl pl vi`) também vão para o Qwen; no destino `En`, todas as 13 outras, `pt` incluído. Nenhum desses pares foi medido;
  - **GPU:** a regra de capacidade do ASR (`choose_backend` sobre o log de partida do build Vulkan, `crates/linea-sync/src/asr/mod.rs:80`), lembrada em `<cache>/models/backend.json`. Quem partir primeiro (ASR ou tradutor) decide com o log do próprio build Vulkan; o outro lê o arquivo. No Mac é sempre Metal;
  - **prioridade:** a trava `Accelerator`. Um pedaço do ASR que espera entra antes do próximo lote de tradução. Não há "tente a GPU, se falhar use a CPU".
- **Romanização** (spec 4.6):
  - japonês: Hepburn de letra de música, sem mácron (vogal longa escrita como o kana: "ou", "uu"), com as partículas は→"wa", へ→"e" e を→"o" quando a classe gramatical do IPADIC é 助詞 (decisão 2 do dono);
  - chinês: pinyin com acento de tom, sílabas separadas por espaço; tradicional e simplificado dão o mesmo pinyin;
  - coreano: romanização revisada (Ministério da Cultura, 2000) com:
    - ligação (연음);
    - nasalização (비음화);
    - lateralização (유음화);
    - aspiração (격음화);
    - ㄹ como "r" antes de vogal e "l" no fim da sílaba.

    Sem hífens.
  - **Por trecho:** só Hangul, kana e Han são romanizados, pela regra do romanizador acima. Latim, números e pontuação passam como estão.
  - **Limite conhecido do chinês:** o pinyin caractere a caractere dá a leitura mais comum aos caracteres de várias leituras (了, 行, 长, 重, 得, 地). A Task 1 confere se o crate `pinyin` ou um segmentador por palavra (`jieba-rs`, a verificar) resolve isso sem mais download. Enquanto não, o limite fica declarado (decisão 2). Uma linha sem trecho a romanizar não ganha linha auxiliar. Linha instrumental e linha vazia também não.
- **Tradução** (spec 4.6):
  - **Modelos** (spec 4.6; as revisões e os sha256 são fixados na Task 1 e escritos na Task 5):
    - `opus-mt-tc-big-en-pt` e `opus-mt-tc-big-itc-itc`, convertidos para CTranslate2 int8, com o token de destino `>>pob<<` (pt-BR). Sem ele, o en→pt sai em português de Portugal (`translation.md`, "Achados");
    - `Qwen3-4B-Instruct-2507` GGUF Q4_K_M (2382 MB, Apache-2.0).
  - **Onde ficam:** `$LINEA_CACHE_DIR/models`, baixados na primeira letra que precisar deles e só com a tradução ligada. Nunca no instalador, nunca antes da letra aparecer.
  - **Qwen:**
    - `llama-server` de uma release fixada do llama.cpp, com `--parallel 1`, temperatura 0 e semente fixa;
    - a resposta é forçada por `json_schema`: um array de exatamente N strings para N linhas;
    - linha sem resposta fica sem tradução, e não há nova tentativa.
  - **Lotes e ordem:**
    - **ordem:** da linha atual até o fim, depois do começo até a linha atual. Letra sem linha atual (sem tempo) vai do começo;
    - **tamanho:** `BATCH_GPU` e `BATCH_CPU` linhas, fixados pelo portão (proposta inicial: 8 e 1 no Qwen, 16 no Opus-MT), de modo que um lote do Qwen leve ≤ 3 s na GPU.
  - **Supressão:** a tradução igual à original depois de normalizar (minúsculas, sem pontuação nem espaços nas pontas) não aparece. Isso cobre as linhas em inglês de um K-pop com destino `En`.
  - **Cache:**
    - `$LINEA_CACHE_DIR/translations/<sha256>.json`;
    - a chave é o hash de (id e revisão do modelo, versão do prompt `PROMPT_VERSION`, origem, destino, textos das linhas em ordem);
    - o arquivo guarda o array de traduções por índice;
    - teto de 2000 arquivos: ao gravar, apaga os mais antigos por data de modificação. As letras ficam só na máquina.
- **Prioridade da letra e da sincronia:**
  - a romanização e a tradução nunca seguram o lock do hub enquanto trabalham;
  - a letra aparece sem esperar por elas;
  - a tradução só começa depois de a letra aparecer, e o ASR passa na frente pela trava `Accelerator`.
- **Troca de faixa:** a sessão de tradução e a romanização de uma faixa morrem com o epoch dela, como a sincronia (`land_sync`, `crates/linea-core/src/playback/hub.rs:351`). Um resultado atrasado nunca aparece na faixa seguinte.
- **Configurações** (`Settings`, `src-tauri/src/settings.rs:10`, mesmo arquivo e mesma gravação atômica):
  - `romanize: bool` (padrão `true`);
  - `translate: bool` (padrão `false`, porque ligar autoriza o download de até 2,4 GB);
  - `translationTarget: "pt" | "en" | null` (padrão `null`, o idioma do sistema).

  Os padrões são a decisão 7 do dono.
- **Seams de teste** (só no build `control`; o `release-guard` de `.github/workflows/ci.yml` confere que nenhum aparece no binário de release):
  - `LINEA_TRANSLATE_FAKE=1`: o tradutor falso, que devolve `"[<destino>] <texto>"` sem baixar nada;
  - a rota `POST /__linea_control/aux`, que muda as preferências como a bandeja.
- **Testes:**
  - nenhum toca som nem abre janela na máquina de quem desenvolve;
  - cargo, bun e o e2e rodam na máquina Linux de testes ou no CI, nunca no Mac do dono;
  - o e2e usa o tradutor falso e a romanização real;
  - o e2e com o modelo real só roda com `LINEA_E2E_TRANSLATE=1`, na máquina Linux de testes.
- **Fixtures sem letra protegida:** os testes de ouro usam frases inventadas ou de domínio público, nunca versos de música. As amostras de qualidade para o dono ficam fora do git, como em `translation.md:4`.
- **Licenças:** o `THIRD_PARTY.md` reproduz:
  - Lindera (MIT);
  - IPADIC (aviso NAIST e ICOT);
  - o crate `pinyin` (licença a conferir);
  - CTranslate2 e `ct2rs` (MIT);
  - llama.cpp (MIT);
  - Qwen3 (Apache-2.0);
  - Opus-MT (CC-BY-4.0 segundo a memória do autor do plano, **não verificado**; a Task 1 confere no card do modelo e, se for CC-BY, a atribuição vai para o "Sobre" e para o `THIRD_PARTY.md`, como a do Phonon na spec 3).
- **Textos de tela:** pt-BR e inglês, na tabela de `src/lib/i18n.ts`.
- **Toolchain:** Rust 1.100.1 (`rust-toolchain.toml`).
- **Fora deste plano, com motivo:**
  - a landing: plano 9 (spec 4.1);
  - a letra no vídeo da extensão: plano 7 (spec 7.2). A linha auxiliar ali entra com ele;
  - conversão de escrita do chinês (OpenCC simplificado↔tradicional) para exibição: fora da spec 4.6.

## Review Focus

1. **Japonês com kanji lido como chinês**, ou uma linha só de kanji num documento japonês. Ela sai em romaji, nunca em pinyin. E o contrário: um K-pop com uma palavra em katakana (que faz o `language_of` dizer `ja`) continua com o Hangul em romanização revisada.
   - Testes `han_in_a_japanese_document_is_never_pinyin`, `kanji_only_line_in_japanese_lyrics_reads_as_japanese` e `hangul_in_a_japanese_document_still_gets_rr` (Task 3).
2. **Linha misturada** (K-pop com inglês, J-pop com palavra em latim). Só o trecho na escrita da língua é romanizado. Uma linha toda em latim não ganha linha auxiliar. A tradução igual à original some.
   - Testes `latin_segments_pass_through`, `a_latin_only_line_has_no_romanization` (Task 3); `a_translation_equal_to_the_line_is_dropped` (Task 6).
3. **Troca de faixa no meio do download do modelo ou de um lote.** Nada da faixa anterior aparece na seguinte. O download continua do `.part` na próxima faixa que precisar (comportamento de `download_verified`, `provision.rs:115`).
   - Testes `a_late_translation_never_lands_on_the_next_track` e `romanization_follows_the_epoch` (Task 4); `a_dropped_session_leaves_the_part_for_the_next` (Task 6).
4. **O tradutor disputa a GPU ou a CPU com o ASR**, e a 1ª correção da sincronia atrasa. Um pedaço do ASR esperando passa antes do próximo lote.
   - Teste `a_waiting_asr_chunk_goes_before_the_next_batch` (Task 2).
   - Medida do atraso no portão (Task 1, Step 4) e de novo no e2e real (Task 8).
5. **O modelo devolve um número errado de linhas, ou lixo.** O `json_schema` força N strings. Uma string vazia ou igual à original deixa a linha sem tradução. Nunca há troca de índice nem nova tentativa.
   - Testes `the_schema_asks_for_exactly_n_lines`, `an_empty_answer_leaves_the_line_untranslated` e `a_short_answer_never_shifts_lines` (Task 5).
6. **Ligar ou desligar no meio da música.** Ligar a tradução começa já pela linha atual. Desligar para a sessão e limpa o campo na hora. Desligar a romanização limpa o campo.
   - Testes `turning_translation_on_mid_track_starts_at_the_current_line` e `turning_it_off_clears_and_stops` (Task 4).

---

### Task 1: Portão: runtimes, tempos e amostras da tradução

O spike rodou o Opus-MT por Python (`translation.md:3`), e o app não tem Python. O Qwen nunca rodou pelo `llama-server`, nem no Metal. O destino inglês e a disputa com o ASR também nunca foram medidos. Esta task responde a isso antes de qualquer código de produto. Se uma resposta reprovar, o plano para e os números vão ao dono.

**Files:**
- **Create:**
  - `crates/linea-translate/{Cargo.toml,src/lib.rs}`: só o esqueleto do crate, para os exemplos compilarem;
  - `crates/linea-translate/examples/translate_gate.rs`: mede um motor sobre um arquivo de linhas (`--engine opus|qwen`, `--model`, `--server-bin`, `--lines FILE`, `--target pt|en`, `--batch N`) e grava um JSONL com tempo por lote, tempo até o 1º lote, pico de RSS do servidor e as traduções;
  - `crates/linea-translate/examples/lindera_size.rs`: um binário mínimo com o Lindera e o IPADIC embutido, para medir quanto o dicionário pesa no executável;
  - `.github/workflows/translate-gate.yml`: `workflow_dispatch` e PR com filtro de caminho. Jobs `ubuntu-24.04`, `macos-15` e `windows-2025`. Cada um:
    - compila os dois exemplos em release, com o clippy;
    - publica os binários e o tamanho deles como artefato.
- **Modify:**
  - `Cargo.toml` (workspace): o membro `crates/linea-translate`;
  - `docs/spikes/sync-gate/results/translation.md`: uma seção nova, "Runtimes e destino inglês (plano 6, Task 1)".

**Interfaces:**
- **Produces:** os valores fixados que a Task 5 escreve no código:
  - a versão do `ct2rs`;
  - a URL, a revisão e o sha256 de cada modelo;
  - a tag e os sha256 dos zips do `llama-server` por SO e backend;
  - `BATCH_GPU` e `BATCH_CPU`;
  - o texto do prompt (`PROMPT_VERSION = 1`).

- [ ] **Step 1: CTranslate2 sem Python.**
  - Fixar o `ct2rs` (bindings Rust do CTranslate2; existência, licença e versão **não verificadas** pelo autor do plano) e compilar o `translate_gate` nos três runners do GitHub.
  - Registrar o tempo de compilação e o aumento do binário.
  - **De onde vêm os modelos CT2 int8:** procurar conversões já publicadas de `opus-mt-tc-big-en-pt` e `opus-mt-tc-big-itc-itc` com revisão fixável. Se não houver, registrar o comando de conversão (o mesmo do spike) e o tamanho, para a decisão 5 do dono (publicar a conversão como asset de release do repo).
  - Conferir o token de destino do `itc-itc` para pt-BR (o spec diz `>>pob<<` para os dois).
  - Conferir a licença dos dois cards.
  - **Reprova:** o `ct2rs` não compila em algum dos três runners. A alternativa conhecida (Marian pelo `candle`, Rust puro, sem medida de tempo) só entra com decisão do dono.
- [ ] **Step 2: Qwen pelo `llama-server`.**
  - Fixar uma release do llama.cpp que tenha builds Linux x86_64 (Vulkan e CPU), Windows x86_64 (Vulkan e CPU) e macOS arm64 (Metal). A existência do build oficial macOS arm64 **não foi verificada**; sem ele, o Mac compila como o CrispASR (`scripts/macos/build-crispasr.sh`).
  - Conferir que o log de partida do build Vulkan tem a linha `ggml_vulkan: N = <nome>` que o `choose_backend` lê.
  - Conferir que o servidor aceita `json_schema` no pedido e devolve exatamente N strings em 5 letras, com N = 1, 4, 8 e 16.
- [ ] **Step 3: Tempos e amostras na máquina Linux de testes** (Ryzen 5 5600 e RX 6750 XT, a mesma do spike; Xvfb não é necessário, não há janela). Nas 5 letras do spike (KO, JA, ZH, EN, ES) e em 1 letra PT, medir:
  - tempo até o 1º lote e da letra inteira, no Qwen (Vulkan e só CPU) e no Opus-MT (CPU);
  - pico de RSS do `llama-server`;
  - amostras de 16 linhas de cada língua para `Pt` e para `En` (destino nunca medido), gravadas só localmente para o dono julgar, como no spike.
- [ ] **Step 4: Disputa com o ASR.**
  - Com o CrispASR residente e o `llama-server` traduzindo sem parar, rodar o `sync_probe` nas 3 faixas da seção "Sincronia: números medidos" do `docs/heranca.md`, no Vulkan.
  - Registrar o atraso até a 1ª correção contra a mesma medida sem tradução, e o pico de RSS somado.
  - O lote que cabe em ≤ 3 s vira `BATCH_GPU`; o de ≤ 6 s na CPU vira `BATCH_CPU`.
- [ ] **Step 5: Mac, uma rodada** (o Metal é a única plataforma da tradução sem nenhum número, `translation.md`, "Achados"; decisão 9 do dono).
  - O binário `translate_gate` do artefato do `macos-15` e o `llama-server` Metal, sem cargo no Mac e sem janela nem som.
  - Medir o tempo do 1º lote e da letra inteira de KO e JA, e o pico de RSS, uma vez, no horário que o dono escolher.
- [ ] **Step 6: Tamanho do dicionário japonês.**
  - Aumento do executável com o `lindera_size` nos três runners.
  - Se o crate `pinyin` ou o `jieba-rs` (a verificar) dá a leitura certa de 了, 行 e 长 em frases inventadas, e quanto o dicionário de frases pesa.
  - Tempo de carga do dicionário a frio (o protótipo antigo mediu 84 ms com o Mecab).
- [ ] **Step 7: Decidir.**
  - **Segue** se:
    - o `ct2rs` compila nos três;
    - o `json_schema` devolve N strings em todos os casos;
    - o atraso da 1ª correção do ASR com tradução rodando é ≤ 1 s na mediana (Vulkan);
    - o dono aceita as amostras →En.
  - **Senão, para** e leva os números ao dono.
  - As decisões 3, 5, 6 e 9 do fim deste plano usam estes números.
- [ ] **Step 8:** commit `spike(traducao): portão de runtimes, tempos e destino inglês`.

### Task 2: `linea-runtime`: download, início sob demanda, GPU e prioridade

**Files:**
- **Create:**
  - `crates/linea-runtime/{Cargo.toml,src/lib.rs,src/download.rs,src/on_demand.rs,src/backend.rs,src/accelerator.rs,src/tests.rs}`.
- **Modify:**
  - `crates/linea-sync/src/asr/{mod.rs,provision.rs,crisp.rs,tests.rs}`: passam a usar o crate novo, e os testes de download e de backend mudam junto;
  - `crates/linea-sync/src/on_demand.rs`: vira um `pub use`;
  - `crates/linea-sync/Cargo.toml` e `Cargo.toml` (workspace).

**Interfaces:**
- **Produces:**
  - `download::{download_verified, install_archive, install_archive_with, lock_target, READ_TIMEOUT}`: as mesmas assinaturas de hoje (`provision.rs:115`, `:270`, `:276`), agora `pub`, com `RuntimeError { Io, Download, Checksum, Archive }`.
    - O `AsrError` ganha `#[from] RuntimeError`, e as mensagens não mudam.
  - `OnDemand<T, E>`: o mesmo de `on_demand.rs`, agora `pub`.
  - `backend::{Backend, choose_backend, load_or_choose}`: os mesmos de `asr/mod.rs:66-131`. O `load_or_choose` passa a segurar `lock_target(backend.json)` do começo ao fim, porque agora o ASR e o tradutor podem decidir ao mesmo tempo na primeira partida (teste `two_first_starts_decide_once`: duas chamadas juntas rodam a sondagem uma vez só).
  - `accelerator::Accelerator`, um por processo (`Accelerator::global()`):
    - `async fn asr(&self) -> AcceleratorGuard`: espera só o lote de tradução em curso;
    - `async fn batch(&self) -> AcceleratorGuard`: espera enquanto houver guarda do ASR ativa ou pedida.

- [ ] **Step 1: Testes que falham** (`linea-runtime/src/tests.rs`):
  - os testes de download e de `choose_backend`/`load_or_choose` de `asr/tests.rs`, movidos sem mudar as asserções;
  - `a_waiting_asr_chunk_goes_before_the_next_batch`: um lote em curso; o ASR pede; um 2º lote pede depois. A ordem de entrada é lote 1, ASR, lote 2;
  - `batches_run_freely_without_asr`;
  - `the_llama_vulkan_log_chooses_vulkan`: a linha do log do `llama-server` registrada na Task 1 dá `Backend::Vulkan`, e um `llvmpipe` dá `Cpu`.
- [ ] **Step 2:** `cargo test -p linea-runtime` falha; `cargo test -p linea-sync` continua verde.
- [ ] **Step 3: Implementar.**
  - Mover o código e deixar os `// Origem:` que houver.
  - O `CrispServer::transcribe` (`crisp.rs:241`) segura `Accelerator::global().asr()` durante o pedido.
- [ ] **Step 4: Verificar.**
  - `cargo test -p linea-runtime -p linea-sync` passa.
  - O clippy do workspace passa.
  - Os jobs `asr.yml` e `ci.yml` ficam verdes.
- [ ] **Step 5:** commit `refactor(runtime): download verificado, backend e início sob demanda num crate só, com prioridade do ASR`.

### Task 3: Língua da letra no core e romanização

**Files:**
- **Create:**
  - `crates/linea-core/src/lang/{mod.rs,detect.rs,script.rs,romanize/mod.rs,romanize/ja.rs,romanize/zh.rs,romanize/ko.rs,tests.rs}`.
- **Modify:**
  - `crates/linea-core/{Cargo.toml,src/lib.rs}`: `whatlang = "0.16"`, `lindera` com o IPADIC (embutido ou baixado, decisão 3 do dono), `pinyin`;
  - `crates/linea-sync/src/session/{mod.rs,lang.rs}`: o `lang.rs` sai, e o `session` importa `linea_core::lang::language_of`. O teste `language_from_lyrics` (`session/tests.rs:595`) passa a chamar a função do core;
  - `crates/linea-sync/Cargo.toml`: sai o `whatlang`.

**Interfaces:**
- **Produces:**
  - `lang::language_of(lines: &[&str]) -> Option<&'static str>`: a regra de `lang.rs:26` sem mudança, sobre textos e não mais sobre o `LyricLine` do `linea-sync`.
  - `lang::script::{is_kana, is_hangul, is_han}`.
  - `lang::romanize::romanize_line(language: &str, text: &str) -> Option<String>`: `None` quando a língua não é `ja`/`zh`/`ko` ou a linha não tem trecho a romanizar.
  - `lang::romanize::romanize_lines(language: &str, lines: &[(String, String)]) -> HashMap<String, String>`: recebe pares (id, texto) e devolve id → romanização, só para as linhas com romanização.
  - O tokenizador japonês é criado uma vez por processo (`OnceLock`).

- [ ] **Step 1: Testes que falham** (`lang/tests.rs`; frases inventadas ou de domínio público):
  - `language_of_keeps_its_rule`: os casos de hoje (kana → `ja`, Hangul → `ko`, Han → `zh`, `whatlang` no resto, `None` fora das 14).
  - **Japonês:**
    - `japanese_reads_with_the_dictionary`: "今日は雨です" → "kyou wa ame desu";
    - `particles_read_as_spoken`: は, へ e を partículas dão "wa", "e" e "o"; は dentro de palavra (はな) dá "ha";
    - `han_in_a_japanese_document_is_never_pinyin`: `romanize_line("ja", "夜に走る")` não contém "yè" nem "zǒu" (a regressão do protótipo antigo, com frase inventada);
    - `hangul_in_a_japanese_document_still_gets_rr`: `romanize_line("ja", "サラン 사랑")` dá "saran sarang";
    - `han_outside_ja_and_zh_stays`: `romanize_line("ko", "愛 사랑")` mantém "愛";
    - `kanji_only_line_in_japanese_lyrics_reads_as_japanese`;
    - `long_vowels_follow_the_kana`: "東京" → "toukyou".
  - **Chinês:**
    - `chinese_gets_toned_pinyin`: "你好世界" → "nǐ hǎo shì jiè";
    - `traditional_and_simplified_read_the_same`: "愛" e "爱" dão "ài";
    - `a_polyphone_takes_its_most_common_reading`: documenta o limite declarado ("了" sozinho dá "le"). Se a Task 1 adotar a segmentação por palavra, o teste passa a exigir a leitura certa numa frase inventada.
  - **Coreano:**
    - `korean_applies_the_sound_rules`, uma tabela de ouro com os exemplos das regras oficiais: "한국어" → "hangugeo" (ligação), "종로" → "jongno" (nasalização), "신라" → "silla" (lateralização), "좋고" → "joko" (aspiração), "너로" → "neoro" (ㄹ antes de vogal);
    - `korean_is_not_letter_by_letter`: "가득해" → "gadeukae", nunca "gadeughae".
  - **Trechos e linhas:**
    - `latin_segments_pass_through`: "사랑 love 해" mantém "love";
    - `a_latin_only_line_has_no_romanization`: dá `None`;
    - `instrumental_and_empty_lines_are_skipped` (por `romanize_lines`, que recebe só o texto; o hub já tira as instrumentais, Task 4).
  - **Fora das três línguas:** `other_languages_have_no_romanization`: linhas em `en`, `es` e `pt`, sem Hangul, kana nem Han, dão `None`.
- [ ] **Step 2:** `cargo test -p linea-core lang` falha.
- [ ] **Step 3: Implementar.**
  - **Japonês:** a leitura (campo de leitura do IPADIC, em katakana) por token, kana → romaji por tabela própria, e a regra das partículas pela classe 助詞. Token sem leitura (palavra fora do dicionário) passa como está.
  - **Chinês:** o crate `pinyin` com tom, Han por Han.
  - **Coreano:** decompor cada sílaba em inicial, vogal e final; aplicar as regras de som entre sílabas vizinhas; escrever pela tabela da romanização revisada.
- [ ] **Step 4: Verificar.**
  - `cargo test -p linea-core -p linea-sync` passa, com o clippy.
  - **Amostra para o dono:** 16 linhas de cada uma das letras KO, JA e ZH do spike, romanizadas pelo exemplo `cargo run -p linea-core --example romanize -- FILE` na máquina Linux de testes. Ficam fora do git. O dono julga (decisão 2).
- [ ] **Step 5:** commit `feat(lang): língua da letra no core e romanização de japonês, chinês e coreano`.

### Task 4: Hub, estado e preferências

**Files:**
- **Create:** `crates/linea-core/src/playback/aux.rs`.
- **Modify:**
  - `crates/linea-core/src/playback/{hub.rs,mod.rs,tests.rs}`;
  - `src-tauri/src/{settings.rs,window.rs,app_state.rs,lib.rs}`.

**Interfaces:**
- **Produces** (JSON em camelCase; enums em kebab-case):
  - `enum Target { Pt, En }` e `fn target_language(locale: Option<&str>) -> Target`. O `tray_labels` passa a usar o mesmo `is_portuguese(locale)`.
  - `struct AuxPrefs { romanize: bool, translate: bool, target: Target }`.
  - `enum TranslationStatus`, com `#[serde(tag = "status")]`:
    - `Preparing { percent: u8 }`;
    - `Translating { done: usize, total: usize }`;
    - `Done`;
    - `Unavailable { reason: String }`. Os motivos são `same-language`, `language`, `model`, `runtime`, `windows-runtime` e `unsupported`.
  - `struct TranslationState { status: TranslationStatus, target: Target, lines: HashMap<String, String> }`.
  - `LyricsState` ganha:
    - `romanization: Option<HashMap<String, String>>`: `None` desligada, sem letra ou sem nada a romanizar;
    - `translation: Option<TranslationState>`: `None` desligada ou sem letra.
  - `struct TranslationRequest { language: Option<&'static str>, target: Target, lines: Vec<(String, String)>, playhead_line: Option<usize> }`: as linhas instrumentais e vazias já saem aqui.
  - `enum TranslationEvent { Status(TranslationStatus), Lines(HashMap<String, String>) }`. `Lines` é cumulativo: o conjunto inteiro até agora.
  - `trait TranslationProvider: Send + Sync`, no espelho do `SyncProvider` (`sync.rs:57`):
    - `fn start(&self, request: TranslationRequest) -> mpsc::Receiver<TranslationEvent>`;
    - a sessão para quando o receptor cai.
  - `PlaybackHub::with_translation(...)`, um parâmetro a mais no construtor `build`.
  - `PlaybackHub::set_aux_prefs(&self, prefs: AuxPrefs)`.
  - **Regras do hub:**
    - **Letra encontrada:** com `romanize`, o `resolve_with_retry` (`hub.rs:235`) calcula `romanize_lines` num `spawn_blocking` **antes** de pegar o lock. A romanização entra no mesmo `LyricsState` que o documento `found`, nunca depois. Com `translate`, o hub inicia o provedor com a linha atual de agora.
    - **Romanização ligada depois:** com a letra já na tela, um `spawn_blocking` calcula e grava pelo epoch.
    - **Preferências mudam:** ligar a tradução inicia a sessão já; desligar derruba o receptor e põe `translation = None` na hora; o mesmo vale para a romanização. Mudar o destino reinicia a sessão.
    - **Troca de faixa:** a romanização e a tradução da faixa anterior caem junto com o `epoch`.
- **Settings:**
  - `Settings` ganha `romanize` (padrão `true`), `translate` (padrão `false`) e `translation_target: Option<Target>`, com `#[serde(default)]` em cada campo novo, para o arquivo de hoje continuar valendo;
  - o `set_settings` aplica as preferências no hub.

- [ ] **Step 1: Testes que falham:**
  - `playback/tests.rs`:
    - `romanization_lands_with_the_lyrics`: o primeiro `state()` com a letra `ja` `found` já traz `romanization` com as linhas em kana;
    - `romanization_follows_the_epoch`: trocar de faixa antes do `spawn_blocking` terminar não grava nada na faixa nova;
    - `netease_translation_never_reaches_the_lines`: uma resposta do NetEase com `tlyric` (hoje desserializado e não usado, `crates/linea-core/src/lyrics/netease.rs:142`) dá linhas só com o `lrc`, e nada do `tlyric` entra na `translation` (spec 8, item 17);
    - `a_late_translation_never_lands_on_the_next_track`, com um `TranslationProvider` falso controlado pelo teste;
    - `translation_ids_survive_sync_times`: um `Times` da sincronia mantém o `translation.lines` e a `romanization` (mesmos ids);
    - `turning_translation_on_mid_track_starts_at_the_current_line`: o pedido leva `playhead_line` igual à linha ativa;
    - `turning_it_off_clears_and_stops`: o receptor cai e `translation` é `None` no mesmo `state()`;
    - `instrumental_lines_are_not_sent`;
    - `the_lyrics_never_wait_for_aux`: com um provedor que nunca responde, `status` é `found` no mesmo tick de hoje.
  - `settings.rs`: `old_settings_files_keep_working` (o JSON de hoje, sem os campos novos, dá os padrões).
  - `window.rs`: `target_follows_the_tray_rule` (`pt`, `pt-PT`, `pt_BR` dão `Pt`; `en-US`, `ja` e `None` dão `En`).
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O `Current` do hub ganha `translation: TrackTranslation`, com `None`, `Running` e o mesmo `Drop` que aborta a tarefa (`hub.rs:115`). Até a Task 6, o `AppContext` passa `None` como provedor.
- [ ] **Step 4:** `cargo test -p linea-core` e `cargo test -p linea --features control` passam, com o clippy.
- [ ] **Step 5:** commit `feat(playback): romanização e tradução no estado, com preferências e epoch`.

### Task 5: Motores de tradução e provisão

**Files:**
- **Create:**
  - `crates/linea-translate/src/{route.rs,provision.rs,llama.rs,opus.rs,prompt.rs,tests.rs}`;
  - `crates/linea-translate/examples/translate.rs`: traduz um arquivo de linhas com o motor que a `route` escolher, para a verificação e para o e2e real.
- **Modify:** `crates/linea-translate/{Cargo.toml,src/lib.rs}`.

**Interfaces:**
- **Produces:**
  - `enum Engine { OpusEnPt, OpusItcPt, Qwen }`.
  - `fn route(source: &str, target: Target) -> Option<Engine>`: a tabela das Global Constraints.
  - `trait Translator: Send + Sync`:
    - `async fn translate(&self, engine: Engine, source: &str, target: Target, lines: Vec<String>) -> Result<Vec<Option<String>>, TranslateError>`;
    - sempre devolve um item por linha pedida.
  - `enum TranslateError { Runtime(RuntimeError), Start(String), Unsupported(String), WindowsRuntimeMissing(Vec<String>), Batch(String) }`.
  - `provision::{ensure_model(cache, engine, progress) -> Result<PathBuf, _>, ensure_llama(cache, backend) -> Result<PathBuf, _>}`: URLs, revisões e sha256 da Task 1, pelo `download_verified`. O Mac segue o que a Task 1 decidiu (build oficial ou `LINEA_LLAMA_BIN`).
  - `LlamaServer`:
    - residente, iniciado pelo `OnDemand` na primeira tradução Qwen;
    - supervisionado e morto com o app pelo `linea-proc`;
    - backend por `load_or_choose` com o log do próprio build Vulkan.

    Cada lote segura `Accelerator::global().batch()`.
  - `OpusTranslator`: o `ct2rs` com o modelo do par; cada lote também segura `batch()`.
  - `prompt::{PROMPT_VERSION, qwen_request(source, target, lines) -> serde_json::Value}`: o corpo do pedido, com o `json_schema` de N strings, temperatura 0 e semente fixa.
  - `fn parse_answer(n: usize, body: &str) -> Vec<Option<String>>`: o índice i vai para a linha i. String vazia vira `None`. Uma resposta curta deixa o resto `None`.

- [ ] **Step 1: Testes que falham** (`tests.rs`, sem rede, com um `llama-server` falso por `tiny_http` local):
  - `route_covers_every_language`: as 14 línguas de `language_of` contra `Pt` e `En` dão exatamente a tabela, e a origem igual ao destino dá `None`;
  - `the_schema_asks_for_exactly_n_lines`: o `qwen_request` com N = 1, 8 e 16 tem `minItems = maxItems = N`;
  - `an_empty_answer_leaves_the_line_untranslated`;
  - `a_short_answer_never_shifts_lines`: 3 strings para 4 linhas dão a 4ª `None`, e as 3 primeiras no lugar;
  - `opus_gets_the_pt_br_token`: o texto enviado ao Opus-MT começa com `>>pob<<`;
  - `every_pinned_asset_has_a_sha256`, `llama_asset_by_platform`: o espelho do `crispasr_asset` (`provision.rs:68`), com `None` fora das plataformas;
  - `a_batch_waits_for_the_asr`: um lote do `LlamaServer` falso só sai depois de soltar uma guarda `asr()` em curso.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4: Verificar.**
  - `cargo test -p linea-translate` passa, com o clippy.
  - Na máquina Linux de testes, o exemplo `translate` sobre as 5 letras do spike baixa os modelos fixados, confere o sha256 e traduz com os tempos da Task 1 (±20 %).
- [ ] **Step 5:** commit `feat(translate): Opus-MT e Qwen fixados, baixados no primeiro uso, com a tabela de rota`.

### Task 6: Sessão de tradução, cache e ligação no app

**Files:**
- **Create:** `crates/linea-translate/src/{session.rs,cache.rs}`.
- **Modify:**
  - `crates/linea-translate/src/{lib.rs,tests.rs}`;
  - `src-tauri/src/{app_state.rs,Cargo.toml}`;
  - `src-tauri/src/control/{mod.rs,server.rs}`: a rota `aux` e o tradutor falso;
  - `.github/workflows/ci.yml`: o `release-guard` ganha `LINEA_TRANSLATE_FAKE` e `__linea_control/aux` (este já é coberto pelo prefixo).

**Interfaces:**
- **Consumes:**
  - `TranslationRequest`, `TranslationEvent` e `TranslationProvider` (Task 4);
  - `route`, `Translator` e `ensure_model` (Task 5).
- **Produces:**
  - `session::run(request, translator: Arc<dyn Translator>, cache: TranslationCache, batch: usize) -> mpsc::Receiver<TranslationEvent>`:
    - sem língua: `Unavailable("language")`;
    - `route` `None`: `Unavailable("same-language")`;
    - cache cheio: `Lines` com tudo e `Done`, sem tocar no modelo;
    - modelo faltando: `Preparing { percent }`;
    - depois, `Translating { done, total }` e `Lines` a cada lote, na ordem das Global Constraints;
    - no fim, `Done`, com o cache gravado.
  - `TranslationCache::{open(dir), key(engine, source, target, lines) -> String, get(&key) -> Option<Vec<Option<String>>>, put(&key, &[Option<String>])}`: teto de 2000 arquivos e gravação atômica.
  - `AudioSync` ganha um irmão, `AuxTranslation`, que implementa `TranslationProvider` sobre a `session` com um tradutor por processo.
  - `LINEA_TRANSLATE_FAKE=1` (só no build `control`): o tradutor falso devolve `"[pt] <linha>"` ou `"[en] <linha>"` e simula `Preparing` 0 → 100 em 3 passos.
  - A rota `POST aux`, com corpo `{ "romanize"?: bool, "translate"?: bool, "target"?: "pt" | "en" | null }`, chama `set_aux_prefs` e grava as `Settings`.

- [ ] **Step 1: Testes que falham:**
  - `session`:
    - `batches_start_at_the_current_line`: com `playhead_line = 5` em 12 linhas e lote 4, os lotes saem em 5–8, 9–11, 0–3 e 4;
    - `unsynced_lyrics_start_at_the_top`;
    - `a_translation_equal_to_the_line_is_dropped`;
    - `a_cached_lyric_never_touches_the_model`;
    - `changing_one_line_misses_the_cache`;
    - `a_dropped_session_leaves_the_part_for_the_next`: derrubar o receptor no meio do `Preparing` e abrir outra sessão continua do `.part`, e o download termina uma vez só;
    - `same_language_is_unavailable_without_download`.
  - `cache`: `the_cache_keeps_at_most_2000_files`.
  - `control`: `aux_route_sets_the_prefs`.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O `AppContext::new` passa o `AuxTranslation` ao hub e lê as `Settings` na partida. O tamanho do lote vem do backend: `BATCH_GPU` no Vulkan e no Metal, `BATCH_CPU` na CPU.
- [ ] **Step 4:** `cargo test -p linea-translate` e `cargo test -p linea --features control` passam. O clippy passa com e sem `control`.
- [ ] **Step 5:** commit `feat(translate): sessão por faixa a partir da linha atual, cache em disco e ligação no app`.

### Task 7: A linha auxiliar na janela e os controles

**Files:**
- **Create:** `src/lib/aux.ts`, `src/lib/aux.test.ts`.
- **Modify:**
  - `src/lib/{state.ts,state.test.ts,i18n.ts,i18n.test.ts,PlayingTwoCol.svelte,fixtures.ts}`;
  - `src-tauri/src/window.rs`: os dois itens com marca na bandeja, se o dono escolher a bandeja (decisão 8).

**Interfaces:**
- **Consumes:** `lyrics.romanization` e `lyrics.translation` do `linea://state` (Task 4).
- **Produces:**
  - `WireState.lyrics` ganha `romanization?: Record<string, string> | null` e `translation?: { status: TranslationStatus; target: "pt" | "en"; lines: Record<string, string> } | null`.
  - `ViewState` ganha `aux: { romanization: Record<string, string>; translation: Record<string, string>; translationStatus: TranslationStatus | null }`. A identidade dos objetos se mantém quando nada mudou, como o `sameLines` faz com as linhas.
  - `auxLinesFor(view, lineId): { romanization: string | null; translation: string | null }` (`aux.ts`).
  - `translationNotice(status, loc): string | null`, o aviso discreto na faixa de status:
    - `preparing` → "Baixando o tradutor… 40%";
    - `unavailable` com `model`, `runtime` ou `windows-runtime` → "Tradução indisponível";
    - `same-language`, `language`, `done` e `translating` → `null`.
- **Na tela** (decisão 8 do dono; esta é a recomendação):
  - em Coluna e Wide, sob a linha original vêm a romanização e depois a tradução, cada uma num `<span class="ptc__aux">` dentro do mesmo `<p>`;
  - a fonte é 0,72× da linha e a opacidade segue a da linha dona × 0,75;
  - sem karaokê na linha auxiliar;
  - o `<span>` herda a regra do `data-tauri-drag-region` da linha (comentário em `PlayingTwoCol.svelte:740-750`);
  - na Barra (`DockBar.svelte`) não há linha auxiliar.
- **Textos novos em `i18n.ts`:**
  - `romanization`, `translation`, `translationPreparing`, `translationUnavailable`;
  - os dois rótulos da bandeja, se for o caso, em `tray_labels`.

- [ ] **Step 1: Testes que falham:**
  - `state.test.ts`:
    - `aux_is_kept_when_unchanged`: o mesmo `WireState` duas vezes dá o mesmo objeto `aux`;
    - `aux_clears_when_the_track_changes`.
  - `aux.test.ts`:
    - `a_line_gets_its_romanization_and_translation`;
    - `an_instrumental_line_gets_nothing`;
    - `notices_follow_the_status`.
  - `i18n.test.ts`: as chaves novas existem nos dois idiomas.
  - `window.rs`: `tray_aux_labels_speak_the_system_language`.
- [ ] **Step 2:** `bun test` falha.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4: Verificar.**
  - `bun test` e `cargo test -p linea --features control` passam.
  - **Capturas sob Xvfb** (`LINEA_SHOT`, com a fonte falsa e o tradutor falso), nos modos Coluna, Wide e Barra, com uma letra `ko` e uma `ja`. Eu as leio e meço antes de mandar: linha auxiliar sob a dona, sem sobrepor a próxima, e nenhuma na Barra.
- [ ] **Step 5:** commit `feat(ui): romanização e tradução sob a linha, fora da Barra`.

### Task 8: CLI, e2e em background, modelo real e documentação

**Files:**
- **Create:**
  - `tests/e2e/aux.e2e.test.ts`: tradutor falso, romanização real;
  - `tests/e2e/translate.e2e.test.ts`: modelo real, só com `LINEA_E2E_TRANSLATE=1`; sem a variável, pula; com ela, falta de modelo ou de runtime reprova.
- **Modify:**
  - `tools/{linea-ctl.ts,linea-ctl.test.ts}`: o subcomando `aux --romanize on|off --translate on|off --target pt|en|system`;
  - `scripts/headless/run-linux.sh`: repassa `LINEA_TRANSLATE_FAKE` e `LINEA_E2E_TRANSLATE`;
  - `AGENTS.md`: uma seção "Translation runtime", no espelho de "Speech runtime" (modelos, revisões, runtime por plataforma, regra de rota, como rodar cada e2e);
  - `docs/heranca.md`: os módulos novos e os números;
  - `THIRD_PARTY.md`: as licenças das Global Constraints;
  - `docs/spikes/sync-gate/results/translation.md`: os números do e2e real.

- [ ] **Step 1: Testes que falham:**
  - `aux.e2e.test.ts`, com a fonte falsa, `LINEA_TRANSLATE_FAKE=1` e uma letra `ko` do servidor LRCLIB falso (`tests/media/lrclib-fake.ts`):
    - `romanization_appears_with_the_lyrics`: `state` traz `romanization` no mesmo `wait` da letra `found`;
    - `translation_arrives_from_the_current_line`: `fake` na posição da linha 6; o primeiro `Lines` contém a linha 6;
    - `turning_translation_off_clears_it`;
    - `the_dom_shows_aux_under_the_line_and_none_in_the_bar`: pelo `dom`;
    - `the_next_track_never_shows_the_previous_translation`.
  - `translate.e2e.test.ts`, na máquina Linux de testes, com `LINEA_E2E_RUNTIME_DIR`, como o `sync.e2e`:
    - `real_translation_reaches_done`: uma letra `es` e uma `ko` chegam a `done`, com o tempo do 1º `Lines` impresso;
    - `sync_is_not_delayed_by_translation`: com `LINEA_E2E_SYNC=1` também, o `corrected` chega dentro dos 60 s do `sync.e2e` com a tradução ligada.
  - `linea-ctl.test.ts`: o pedido do `aux`.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4: Verificar.**
  - Na máquina Linux de testes, com o `run-linux.sh`:
    - os e2e de hoje continuam verdes;
    - `aux.e2e.test.ts` passa 5/5;
    - `translate.e2e.test.ts` passa 2/2.
  - No CI: o `release-guard` verde.
- [ ] **Step 5: Mandar ao dono:**
  - as capturas da Task 7, já lidas e medidas;
  - as amostras de romanização (Task 3) e de tradução (Task 1), fora do git.

  Ele julga a beleza e a qualidade; o merge espera o OK dele (spec 7.4).
- [ ] **Step 6:** commit `test(aux): romanização e tradução em background; modelo real; docs`.

---

## Decisões para o dono

1. **Tradução e romanização entram no beta?** A spec se contradiz (seção "Conflito na spec", acima).
   - **Recomendação:** as duas entram.
     - A romanização entra sem condição: é pequena, determinística, não baixa modelo e atende o público KO/JA/ZH que o objetivo 4 tornou obrigatório.
     - A tradução entra se o portão da Task 1 passar, desligada por padrão.
   - **Troca:** o beta ganha o "uau" que o 4.1 promete e fecha a lacuna da matriz de concorrentes (`research/concorrentes-features.md`). Custa os 8 tasks deste plano antes da extensão (plano 7). Deixar a tradução de fora economiza as Tasks 1, 2, 5, 6 e parte da 8.
2. **Quais línguas têm romanização, e em que estilo.**
   - **Recomendação:** só `ja`, `zh` e `ko` (spec 4.6), com Hepburn sem mácron e partículas faladas ("kyou wa"), pinyin com tom e romanização revisada com as regras de som.
   - **Troca:** o Hepburn sem mácron é o estilo das letras de fã, mas é ambíguo para vogal longa ("ou" pode ser お+う). Com mácron ("kyō") é o padrão acadêmico do LyricFever. Cirílico, grego, árabe e tailandês ficam fora: nenhuma está no objetivo 4.
   - **Limite do pinyin:** caractere a caractere, os de várias leituras (了, 行, 长, 得) saem com a leitura mais comum, às vezes errada. Corrigir pede segmentação por palavra, com mais um dicionário; a Task 1 mede o custo. Recomendação: aceitar o limite no beta se o segmentador pesar mais que ~10 MB.
3. **Dicionário do japonês embutido ou baixado.**
   - **Recomendação:** embutir se a Task 1 medir ≤ 25 MB a mais no instalador; senão, baixar no primeiro uso como os modelos.
   - **Troca:** embutido funciona sem rede e sem mais um caminho de download; baixado mantém o instalador pequeno. O IPADIC do protótipo antigo tinha 51 MB sem compressão.
4. **Destino da tradução.**
   - **Recomendação:** o idioma do sistema pela regra que já existe (`pt*` → português, o resto → inglês), com troca nas configurações. Para inglês, o Qwen traduz todas as línguas.
   - **Troca:** só os pares →PT foram medidos. O →EN pelo Qwen é lento na CPU para ES e PT, onde um Opus-MT de ~240 MB seria mais rápido, mas outro par Opus é mais um download e mais um modelo. Sistemas em outras línguas recebem inglês, não a própria língua.
   - **As línguas fora das seis do objetivo 4** (`ar de el fr it nl pl vi`): a proposta é mandá-las ao Qwen também no destino PT.
     - O `itc-itc` cobre francês e italiano, e seria rápido na CPU, mas esse caminho nunca foi medido.
     - Pelo Qwen, quem ouve francês baixa 2,4 GB e espera 1–5 min por letra só na CPU.
     - A outra opção é "sem tradução" para essas 8, até haver medida.
     - Recomendação: o Qwen, porque é o motor que o spike mostrou mais uniforme entre línguas.
5. **Modelos, tamanhos e origem dos arquivos.**
   - Os modelos da spec 4.6:
     - Opus-MT en-pt e itc-itc, ~220–240 MB cada, baixados só se a pessoa ouvir EN ou ES com destino PT;
     - Qwen3 4B Q4_K_M, 2,4 GB, para KO, JA e ZH (e o resto).
   - O Qwen passa do "~1 GB por modelo" da spec 4.7, que foi escrito para os modelos de ASR; a spec 4.6 já o aceitou, e o conflito fica registrado aqui.
   - **Recomendação:** manter. Se não houver conversão CT2 do Opus-MT publicada e fixável, publicar a conversão como asset de uma release do próprio repo, com a atribuição exigida pela licença.
   - **Troca:** é o único jeito de ter o Opus-MT sem Python na máquina da pessoa. A alternativa, um só motor (só o Qwen), simplifica o runtime mas faz todo mundo baixar 2,4 GB e deixa EN/ES lentos na CPU.
6. **Máquina só com CPU, e RAM.**
   - **Recomendação:** traduzir mesmo assim, lote a lote a partir da linha atual (o Opus-MT leva ~1 s por 16 linhas; o Qwen, 1 linha por lote), com o aviso de progresso e o cache tornando o segundo play instantâneo. O `llama-server` fica residente como o servidor de ASR.
   - **Troca:** no KO/JA/ZH só na CPU a letra inteira leva 1–5 min (`translation.md`), e as linhas à frente chegam antes de serem cantadas só se cada lote for mais rápido que a música. A outra opção é "indisponível sem GPU", mais honesta e mais pobre. O pico de RAM com o ASR junto vem da Task 1; no Mac de 16 GB espera-se ~4 GB somados (não medido).
7. **Padrões.**
   - **Recomendação:** romanização ligada; tradução desligada até a pessoa ligar, e só então o download pode começar.
   - **Troca:** quem lê a escrita original vê uma linha a mais até desligar. A tradução ligada por padrão baixaria até 2,4 GB sem pedir.
8. **Onde ficam os controles e como aparece.**
   - **Recomendação:**
     - dois itens com marca na bandeja ("Romanização" e "Tradução"), a troca de destino nas configurações, sem tela nova no beta;
     - romanização e tradução empilhadas sob a original, em 0,72× da fonte;
     - nada na Barra.
   - **Troca:** a bandeja não ocupa espaço na janela, mas é menos descobrível que um botão no painel. Um botão "文A" nos controles da janela (`WindowControls.svelte`) seria a alternativa. Substituir a original pela romanização (o que o LyricFever faz) mataria o karaokê por palavra do CJK.
9. **Uma rodada do portão no Mac do dono.**
   - **Recomendação:** sim, uma vez, com binários do CI, sem cargo no Mac, sem janela e sem som, porque o Metal é a única plataforma sem nenhum número de tradução. Os runners macOS do GitHub não servem: não foi verificado se expõem a GPU por Metal.
   - **Troca:** ocupa ~3 GB de RAM do Mac por alguns minutos, no horário que o dono escolher.

## Não verificado pelo autor do plano

- **Crates:**
  - o `ct2rs` (existência, licença, versão e se compila nos três SOs);
  - a API do Lindera para ler o campo de leitura do IPADIC, e o tamanho dele embutido;
  - o crate `pinyin` (licença e cobertura dos Han tradicionais).
- **llama.cpp:**
  - se há build oficial macOS arm64 numa release;
  - o formato do log Vulkan do `llama-server`;
  - o suporte a `json_schema` por pedido.
- **Opus-MT:**
  - a licença (CC-BY-4.0, de memória);
  - o token de destino do `itc-itc`;
  - conversões CT2 publicadas.
- **Runners do GitHub:** se os macOS expõem Metal.

A Task 1 confere todos esses pontos antes de qualquer código de produto.
