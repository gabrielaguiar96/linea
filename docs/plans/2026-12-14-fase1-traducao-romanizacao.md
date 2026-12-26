# Fase 1, plano 6: romanização e tradução da letra

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** sob cada linha da letra aparecem, quando fazem sentido, a romanização (japonês, chinês e coreano) e a tradução para o idioma da pessoa. As duas são locais e sem servidor. A romanização é determinística e igual nas três plataformas. A tradução usa um modelo baixado no primeiro uso. Nenhuma das duas atrasa a letra (< 3 s) nem a sincronia por áudio.

**Architecture:**
- **Língua da letra, um dono só.** O `language_of` de hoje (`crates/linea-sync/src/session/lang.rs:26`, que decide pela escrita e depois pelo `whatlang`) muda para o `linea-core` e passa a servir a sincronia, a romanização e a tradução. Não nasce um segundo detector.
- **Romanização (pura, `linea-core`):** `lang::romanize`.
  - japonês: análise morfológica com dicionário (Lindera + IPADIC), leitura em kana e depois romaji;
  - chinês: pinyin, com as leituras de palavra de uma lista de frases;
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
- **Estado:** a romanização e a tradução ficam em campos paralelos do `LyricsState`, indexados pelo id da linha. O texto das linhas não muda: a tradução fica fora do `LyricLine`, porque o `sameLines` de `src/lib/state.ts:78-87` só compara id, texto, tempo e palavras. Os ids sobrevivem aos `Times` da sincronia, porque o `with_times` clona o documento original e só troca os tempos (`crates/linea-core/src/playback/sync.rs:72`).
- **UI:** a linha auxiliar fica sob a original em uma coluna e em duas, com a capa ou com o clipe ao lado, e não aparece na Barra nem na faixa sobre o vídeo do navegador, que são uma linha só. Uma árvore só desenha as formas (`src/lib/Playing.svelte`), e a lista da letra é o `LyricLines.svelte`, com a prop `aux: Record<string, string[]>` (a romanização e depois a tradução; os números moram no `AUX` de `src/lib/look.ts`). Quem a monta do `state` é o `auxLines` de `src/lib/auxLines.ts`.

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
- O Qwen3 4B dava ~85–90 % de linhas aceitáveis em KO, JA e ZH, com 2382 MB, 1,8–3,3 s por 16 linhas na GPU (Vulkan) e 18–93 s só na CPU. **Só naquela amostra:** às cegas, em 2026-12-26, são 35 a 52 % (`translation.md`, "A qualidade, às cegas").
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

  Ficaram em aberto lá; aqui o dono decidiu (decisão 8): romanização e tradução empilhadas sob a original.
- `research/concorrentes-features.md` e `research/roadmap.md`: tradução e romanização eram o item 1 do roadmap de 2026-07-18 ("maior ROI/valor visível"). O LyricFever, o AMLL e o Musixmatch têm as duas.

## Andamento (2026-12-25)

- **Feito na branch `feat/traducao`:** a Task 1 menos o Step 6, as Tasks 2 e 5, e a tradução das Tasks 4, 6, 7 e 8. O e2e com os modelos reais (Task 8, `translate.e2e`) roda pelo `translate-app.yml`. A Task 3, o Step 6 da Task 1 e a parte da romanização das outras são da branch `feat/romanizacao`. Como a ligação ficou está em "A tradução no app, como ficou".
- **O que mudou em relação ao que estava escrito** (os trechos abaixo já estão corrigidos; os números de linha citados são de 2026-12-14 e não valem mais):
  - o `itc-itc` **tem** `>>pob<<` no vocabulário: o ES→PT fica no Opus-MT, em pt-BR;
  - o `CTranslate2` só linka no Windows com o CRT estático, e o ruy ali é lento: ver "CTranslate2 sem Python" (Task 1, Step 1);
  - o Mac usa o build oficial do llama.cpp; não há `LINEA_LLAMA_BIN` nem compilação;
  - o llama.cpp não diz as GPUs no log padrão: a sondagem é `llama-server --list-devices`, que não carrega modelo;
  - o servidor residente (partida, prontidão, reinício com espera, log) também foi para o `linea-runtime` (`server.rs`), porque os dois servidores são iguais nisso;
  - os tipos `Target`, `TranslationRequest`, `TranslationStatus` e `TranslationEvent` são um conjunto só, do `linea-core` (`playback/translation.rs`), e o `linea-translate` os usa: não há um par a adaptar;
  - o `translate` recebe também os lotes já traduzidos da mesma letra (`before: &[Done]`), que vão ao Qwen como a conversa até ali;
  - o cache tem teto de 20 MB, pelo `linea_core::disk` que já existe, no lugar de 2000 arquivos;
  - **`aux` é um nome reservado no Windows, com qualquer extensão**: `aux.rs`, `aux.ts`, `aux.test.ts` e `aux.json` não podem existir ali (nem o `git checkout` os cria). Os arquivos passam a se chamar `auxiliary.rs`, `auxLines.ts`, `auxLines.test.ts`, `aux-lines.e2e.test.ts` e `aux-lines.json`. Rotas, tipos e funções chamados `aux` podem ficar;
  - o `.deb` precisa de `libgomp1`, `libssl3t64` e `libstdc++6` nos `depends` (`tauri.linux.conf.json`): o `llama-server` do Linux carrega as duas primeiras do sistema, e o CTranslate2 a última.

## Conflito na spec: dentro ou fora do beta

- **Dentro:**
  - 2, objetivo 7: "Tradução e romanização da letra, locais e sem servidor. [dono]";
  - 4.1: a landing ganha "acrescentar tradução e romanização";
  - 4.6, marcada [dono], com o híbrido decidido depois do spike;
  - 7.2: a ordem dos planos tem a romanização e a tradução como item 6.
- **Fora:**
  - 8, item 6: "Tradução e romanização fora do beta", uma chamada do autor que o dono ainda não confirmou;
  - 5.1, item 7: a tradução "não é critério de aprovação da retomada".

**Resolvido pelo dono em 2026-12-14 (decisão 1):** a romanização e a tradução entram no beta, sem condição. O item 8.6 da spec fica superado. O portão da Task 1 mede, mas não decide se a tradução entra: um critério reprovado vira trabalho para fazê-lo passar.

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
  - **idioma de destino:** `target_language(locale: Option<&str>) -> Target` no Rust, a mesma regra do `tray_labels` (`src-tauri/src/window.rs:8`) e do `localeFrom` (`src/lib/i18n.ts:67`): qualquer `pt*` dá `Pt`, o resto dá `En`. A preferência `translation_target` (`aux-lines.json`) sobrepõe;
  - **motor de tradução:** `route(source, target) -> Option<Engine>` (Task 5), uma tabela pura com teste exaustivo das 14 línguas de `language_of` contra os dois destinos:
    - origem igual ao destino: `None` (nada a traduzir);
    - destino `Pt`: `es` e `en` vão para o Opus-MT, e `ko`, `ja` e `zh` para o Qwen (spec 4.6, [dono]);
    - decidido pelo dono em 2026-12-14 (decisões 4 e 5): no destino `Pt`, as outras 8 línguas (`ar de el fr it nl pl vi`) também vão para o Qwen; no destino `En`, todas as 13 outras, `pt` incluído. Nenhum desses pares foi medido;
    - o `itc-itc` tem `>>pob<<`, e as amostras ES→PT da Task 1 saem em pt-BR: o `es` com destino `Pt` fica no Opus-MT (decisão 5);
  - **GPU:** a regra de capacidade do ASR (`choose_backend` sobre o log de partida do build Vulkan, `crates/linea-sync/src/asr/mod.rs:80`), lembrada em `<cache>/models/backend.json`. Quem partir primeiro (ASR ou tradutor) decide pelo que o próprio build Vulkan diz (o log do CrispASR, o `--list-devices` do `llama-server`); o outro lê o arquivo. No Mac é sempre Metal;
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
  - **Por trecho:** só Hangul, kana e Han são romanizados, pela regra do romanizador acima. Latim, números e pontuação passam como estão. Uma linha sem trecho a romanizar não ganha linha auxiliar. Linha instrumental e linha vazia também não.
  - **Limite conhecido do chinês:** uma lista de 7364 frases dá a leitura dos caracteres de várias leituras (行, 长, 重, 乐) dentro das palavras dela; fora delas vale a leitura mais comum. Em 89 mil frases do corpus CPP, um caractere ambíguo por frase, acerta 87,8 % (84,2 % sem a lista, numa amostra de 20 mil).
  - **Dicionário japonês embutido no binário** (decisão 3 do dono; é o que mantém a romanização pura, síncrona e sem estado de download), se custar ≤ 25 MB no executável. Acima disso, volta ao dono com o número.
- **Tradução** (spec 4.6):
  - **Modelos** (spec 4.6; as revisões e os sha256 são fixados na Task 1 e escritos na Task 5):
    - `opus-mt-tc-big-en-pt` e `opus-mt-tc-big-itc-itc`, convertidos para CTranslate2 int8. O token de destino é **por motor**, `Engine::target_token()`:
      - `OpusEnPt` e `OpusItcPt`: `>>pob<<` (pt-BR). Sem ele, os dois escrevem português de Portugal. O vocabulário do `itc-itc` tem os dois tokens, `>>por<<` e `>>pob<<` (conferido na Task 1).
    - `Qwen3-4B-Instruct-2507` GGUF Q4_K_M (2382 MB, Apache-2.0).
  - **Onde ficam:** `$LINEA_CACHE_DIR/models`, baixados na primeira letra que precisar deles e só com a tradução ligada. Nunca no instalador, nunca antes da letra aparecer.
    - O GGUF do Qwen é um arquivo só (`download_verified`).
    - Um modelo CTranslate2 é uma pasta (`model.bin`, `config.json`, `source.spm`, `target.spm`, vocabulário), então vai como **um arquivo `.tar.gz` por modelo**, com uma pasta de mesmo nome dentro, pelo `install_archive` (a convenção de `provision.rs:283-305`: a pasta interna tem o nome do asset sem a extensão).
  - **Qwen:**
    - `llama-server` de uma release fixada do llama.cpp, com `--parallel 1`, contexto fixo `-c 4096` (o nativo do Qwen3-4B-2507 é 256K, e sem `-c` o KV cache pode tomar GBs), temperatura 0 e semente fixa;
    - a resposta é forçada por uma gramática (revisto em 2026-12-26; era `json_schema`): um array de exatamente N strings para N linhas, só com a escrita da língua da pessoa;
    - linha sem resposta fica sem tradução, e não há nova tentativa.
  - **Lotes e ordem:**
    - **ordem:** da linha atual até o fim, depois do começo até a linha atual. Letra sem linha atual (sem tempo) vai do começo;
    - **tamanho:** uma função pura `batch_size(engine: Engine, on_gpu: bool) -> usize`, com os valores fixados pelo portão (Qwen 8 na GPU e 1 na CPU; Opus-MT 16, sempre na CPU; o Mac é GPU sem ter `Backend`), de modo que um lote do Qwen leve ≤ 3 s na GPU. Quem a chama é o `Translator::prepare` (Task 5), depois de o backend estar resolvido. Na partida do app o `backend.json` pode não existir ainda, então o tamanho nunca é lido no `AppContext::new`.
  - **Supressão:** a tradução igual à original depois de normalizar (minúsculas, sem pontuação nem espaços nas pontas) não aparece. Isso cobre as linhas em inglês de um K-pop com destino `En`.
  - **Cache:**
    - `$LINEA_CACHE_DIR/translations/<sha256>.json`;
    - a chave é o hash de (id e revisão do modelo, versão do prompt `PROMPT_VERSION`, origem, destino, textos das linhas em ordem);
    - o arquivo guarda o array de traduções por índice;
    - teto de 20 MB (uns 6 mil), pelo `linea_core::disk::keep_under`, que os outros caches do app já usam: ao gravar, saem os que ninguém lê há mais tempo. As letras ficam só na máquina;
    - uma letra com um lote perdido não é gravada: a próxima vez a traduz de novo.
- **Prioridade da letra e da sincronia:**
  - a romanização e a tradução nunca seguram o lock do hub enquanto trabalham;
  - a letra aparece sem esperar por elas;
  - a tradução só começa depois de a letra aparecer, e o ASR passa na frente pela trava `Accelerator`.
- **Troca de faixa:** a sessão de tradução e a romanização de uma faixa morrem com o epoch dela, como a sincronia (`land_sync`, `crates/linea-core/src/playback/hub.rs:351`). Um resultado atrasado nunca aparece na faixa seguinte.
- **Preferências da romanização e da tradução: um arquivo e um dono próprios**, separados das `Settings` da janela.
  - **Por quê:** a UI grava as `Settings` inteiras a partir de uma cópia lida uma vez na abertura. O `dock()` grava sem espalhar o resto (`src/App.svelte`), e o `expand()` e o `onResize` do `onMount` espalham a cópia velha. Se as preferências morassem no `settings.json`, encolher, expandir ou redimensionar a janela depois de ligar a tradução pela bandeja ou pela CLI apagaria a escolha.
  - **Onde:** `AuxSettings` em `src-tauri/src/aux_settings.rs`, gravado em `$LINEA_CONFIG_DIR/aux-lines.json` com a mesma gravação atômica de `settings.rs:31`. Tem `Default` escrito à mão, porque um `#[derive(Default)]` daria `romanize: false`:
    - `romanize: bool` (padrão `true`);
    - `translate: bool` (padrão `false`, porque ligar autoriza o download de até 2,4 GB);
    - `translation_target: Option<Target>` (padrão `None`, o idioma do sistema).
  - **Quem grava:** só o Rust, pela função `set_aux(context: &AppContext, change: AuxChange)`. Ela aplica uma mudança **parcial** sobre o arquivo atual, grava e entrega as preferências ao hub com `set_aux_prefs`. A bandeja, a rota da CLI e o comando Tauri chamam a mesma função. A UI só lê (`get_aux`), e o `App.svelte` nunca grava as preferências.
    - `AuxChange { romanize: Option<bool>, translate: Option<bool>, target: Option<TargetChoice> }`, com `enum TargetChoice { System, Pt, En }` em kebab-case. Campo ausente não muda nada; `"target": "system"` volta ao idioma do sistema (`translation_target = None`). Um `Option<Option<Target>>` não serviria: o serde lê `"target": null` e o campo ausente como o mesmo `None`, e o `--target system` nunca chegaria.
  - **Sem runtime do tokio fora do `tick`:** o `set_aux` roda em threads sem runtime. O servidor de controle é um `std::thread::spawn` com `tiny_http` (`src-tauri/src/control/server.rs:118`), e o menu da bandeja é um callback síncrono (`window.rs:34-38`). Ali um `tokio::spawn` ou `spawn_blocking` entra em pânico. Por isso:
    - o `set_aux_prefs` só **anota** as preferências sob o lock e já limpa o que foi desligado (derrubar o receptor e pôr o campo em `None` não precisa de runtime);
    - quem inicia trabalho (o `spawn_blocking` da romanização, o provedor da tradução) é o `tick`, que já roda dentro do runtime do Tauri a cada 250 ms (`app_state.rs:162-171`). É o mesmo caminho do `start_pending_sync`, que o `tick` já chama para a sincronia pendente (`hub.rs:189`);
    - o custo é até um tick (250 ms) entre o clique e o início da tradução. Entrar no runtime dentro do `set_aux` (`handle().enter()`) também funcionaria, mas deixaria o hub dependente de quem o chama ter um runtime à mão; com o `tick` dono do trabalho, nenhum chamador precisa saber disso.
  - Os padrões são a decisão 7 do dono.
- **Seams de teste** (só no build `control`; o `release-guard` de `.github/workflows/ci.yml` confere que nenhum aparece no binário de release):
  - `LINEA_TRANSLATE_FAKE=1`: o tradutor falso, que devolve `"[<destino>] <texto>"` sem baixar nada;
  - a rota `POST /__linea_control/translate-fake` (`{ "hold": bool }`), que segura o `prepare` do tradutor falso em 50 % até ser solta, para o e2e conseguir ver o aviso de preparo;
  - a rota `POST /__linea_control/aux`, que chama o mesmo `set_aux` da bandeja.
- **Testes:**
  - nenhum toca som nem abre janela na máquina de quem desenvolve;
  - cargo, bun e o e2e rodam na máquina Linux de testes ou no CI, nunca no Mac do dono;
  - o `run-linux.sh` passa a criar um `LINEA_CONFIG_DIR` novo por execução (`mktemp -d`, apagado no `on_exit`), para nenhum e2e mexer nas configurações da máquina;
  - o e2e da romanização e da tradução falsa roda numa instância própria do app, como o `sync.e2e` (os provedores de letra são lidos uma vez na partida, `src-tauri/src/app_state.rs:41-49`);
  - o e2e com o modelo real só roda com `LINEA_E2E_TRANSLATE=1`, na máquina Linux de testes.
- **Fixtures sem letra protegida:** os testes de ouro usam frases inventadas ou de domínio público, nunca versos de música. As amostras de qualidade para o dono ficam fora do git, como em `translation.md:4`.
- **Licenças:** o `THIRD_PARTY.md` reproduz:
  - Lindera (MIT);
  - IPADIC (aviso NAIST e ICOT);
  - o crate `pinyin` (licença a conferir);
  - CTranslate2 e `ct2rs` (MIT);
  - llama.cpp (MIT);
  - Qwen3 (Apache-2.0);
  - Opus-MT (CC-BY-4.0 segundo a memória do autor do plano e a revisão do Neon; a Task 1 confere no card do modelo). A atribuição vai para o `THIRD_PARTY.md` e para o README (plano 9), como a do Phonon na spec 3. O Linea não tem tela "Sobre"; quando ela existir, a atribuição vai junto.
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
3. **Troca de faixa no meio do download do modelo ou de um lote.** Nada da faixa anterior aparece na seguinte. O download continua do `.part` na próxima faixa que precisar (comportamento de `download_verified`, `provision.rs:99`).
   - Testes `a_late_translation_never_lands_on_the_next_track` e `romanization_follows_the_epoch` (Task 4); `a_dropped_session_leaves_the_part_for_the_next` (Task 6).
4. **O tradutor disputa a GPU ou a CPU com o ASR**, e a 1ª correção da sincronia atrasa. Um pedaço do ASR não espera lote nenhum, nem o que já corre.
   - Teste `a_chunk_waits_for_no_batch_and_the_next_batch_waits_for_every_chunk` (Task 2).
   - A espera de um pedido do ASR atrás de um lote do Qwen, os dois residentes no Vulkan, é medida no portão (Task 1, Step 4).
   - No e2e real (Task 8), `sync_is_not_delayed_by_translation` põe o Qwen e o CrispASR na mesma faixa: um fixture falado em espanhol com destino `En`, que a `route` manda ao Qwen. O fixture inglês da sincronia não serve para isso: com destino `Pt` ele vai ao Opus-MT, na CPU, e com destino `En` não há o que traduzir.
5. **O modelo devolve um número errado de linhas, ou lixo.** A gramática força N strings. Uma string vazia ou igual à original deixa a linha sem tradução. Nunca há troca de índice nem nova tentativa.
   - Testes `the_schema_asks_for_exactly_n_lines`, `an_empty_answer_leaves_the_line_untranslated` e `a_short_answer_never_shifts_lines` (Task 5).
6. **Ligar ou desligar no meio da música.** Ligar a tradução começa já pela linha atual. Desligar para a sessão e limpa o campo na hora. Desligar a romanização limpa o campo.
   - Testes `turning_translation_on_mid_track_starts_at_the_current_line`, `turning_it_off_clears_and_stops` e `set_aux_prefs_from_a_plain_thread_never_panics` (Task 4).

---

### Task 1: Portão: runtimes, tempos e amostras da tradução

O spike rodou o Opus-MT por Python (`translation.md:3`), e o app não tem Python. O Qwen nunca rodou pelo `llama-server`, nem no Metal. O destino inglês e a disputa com o ASR também nunca foram medidos. Esta task responde a isso antes de qualquer código de produto. Um critério reprovado vira trabalho para passar, pelo Step 7 (decisão 1).

**Files:**
- **Create:**
  - `crates/linea-translate/{Cargo.toml,src/lib.rs}`: só o esqueleto do crate, para os exemplos compilarem;
  - `crates/linea-translate/examples/translate_gate.rs`: traduz arquivos de linhas pelo caminho do app (`route`, sessão, modelos baixados e conferidos) e imprime o tempo até o 1º lote e o da letra inteira, a memória do servidor e as traduções (`--target pt|en`, `--batch N[,N]`, `--no-context`);
  - `crates/linea-translate/examples/lindera_size.rs`: um binário mínimo com o Lindera e o IPADIC embutido, para medir quanto o dicionário pesa no executável;
  - `.github/workflows/translate-gate.yml`: `workflow_dispatch` e PR com filtro de caminho. Jobs `ubuntu-24.04`, `macos-15` e `windows-2025`. Cada um:
    - compila os dois exemplos em release, com o clippy;
    - lista as bibliotecas que o `translate_gate` carrega (`ldd` no Linux, `otool -L` no Mac, `dumpbin /dependents` no Windows) e grava a lista;
    - no `macos-15`, sobe o `llama-server` Metal com o Qwen e traduz uma letra, conferindo no log que as camadas foram para a GPU (o mesmo tipo de prova do job `asr-macos`, `.github/workflows/asr.yml:69-115`, que já mostra Metal nesse runner);
    - publica os binários, as listas e os tamanhos como artefato.
- **Modify:**
  - `Cargo.toml` (workspace): o membro `crates/linea-translate`;
  - `crates/linea-sync/examples/transcribe.rs`: ganha `--repeat N` (Step 4). Hoje ele sobe o CrispASR, transcreve uma vez e sai (`transcribe.rs:28-40`); com `--repeat`, o servidor fica de pé e recebe N pedidos seguidos, com a latência de cada um impressa. Sem a opção, o comportamento não muda;
  - `docs/spikes/sync-gate/results/translation.md`: uma seção nova, "Runtimes e destino inglês (plano 6, Task 1)".

**Interfaces:**
- **Produces:** os valores fixados que a Task 5 escreve no código:
  - a versão do `ct2rs`;
  - a URL, a revisão e o sha256 de cada modelo;
  - a tag, o sha256 e a estrutura interna dos arquivos do `llama-server` por SO e backend;
  - a tabela de `batch_size(engine, backend)`;
  - o texto do prompt (`PROMPT_VERSION = 1`) e o token de destino de cada `Engine` Opus.

- [ ] **Step 1: CTranslate2 sem Python, ligado ao próprio `linea`.** Ao contrário do CrispASR e do `llama-server` (processos à parte), o `ct2rs` liga o CTranslate2 e o SentencePiece (C++) **dentro** do binário `linea`. Por isso o portão confere mais que a compilação.
  - Fixar o `ct2rs` (bindings Rust do CTranslate2; existência, licença e versão **não verificadas** pelo autor do plano) com `default-features = false` e só as features de SentencePiece e do backend de matemática sem dependência externa (ruy no Linux e no Windows, Accelerate no Mac; os nomes das features a conferir no crate). Nada de MKL, OpenBLAS, vcpkg nem `-mcpu=native` (o Mac do CI é M1 e o binário roda em qualquer Apple Silicon).
  - Compilar o `translate_gate` nos três runners e registrar:
    - o tempo de compilação a mais (o `ci.yml` vai compilar isso a cada PR);
    - o aumento do binário;
    - a lista de bibliotecas carregadas: só bibliotecas do sistema. No Windows, só as DLLs do Visual C++ que o CrispASR já exige (`crates/linea-sync/src/asr/system.rs:10-11`); qualquer DLL a mais reprova.
  - **De onde vêm os modelos CT2 int8:** procurar conversões já publicadas de `opus-mt-tc-big-en-pt` e `opus-mt-tc-big-itc-itc` com revisão fixável. Se não houver, converter (o mesmo comando do spike) e publicar a conversão como asset de uma release do repo, com a atribuição da licença (decisão 5). Em qualquer caso, o modelo chega como um `.tar.gz` com uma pasta interna de mesmo nome (a convenção do `install_archive`, `provision.rs:283-305`).
  - Conferir o token de destino de cada modelo no vocabulário: `>>pob<<` no `en-pt` (medido); no `itc-itc`, se existe `>>pob<<` ou só `>>por<<` (a revisão do Neon diz `>>por<<`). Com `>>por<<`, o dono julga numa amostra de 16 linhas ES→PT se a saída é pt-BR ou pt-PT; se for pt-PT, o ES→PT vai ao Qwen (decisão 5).
  - Conferir a licença dos dois cards.
  - **Se reprovar** (o `ct2rs` não compila em algum dos três runners, ou puxa uma biblioteca que não é do sistema): trabalho para passar, pelo Step 7.
- [ ] **Step 2: Qwen pelo `llama-server`.**
  - Fixar uma release do llama.cpp que tenha builds Linux x86_64 (Vulkan e CPU), Windows x86_64 (Vulkan e CPU) e macOS arm64 (Metal). A revisão do Neon diz que as releases oficiais têm o build macOS arm64; não verificado aqui. Sem ele, o Mac compila como o CrispASR (`scripts/macos/build-crispasr.sh`).
  - **Estrutura dos arquivos:** conferir se cada zip ou tar tem uma pasta interna com o nome do asset, que o `install_archive` exige (`provision.rs:300-303`). Se o llama.cpp entregar os arquivos soltos na raiz, a Task 2 ganha uma opção `ArchiveLayout::Flat` no `install_archive` (teste `a_flat_archive_unpacks_into_its_own_folder`).
  - **Partida:** fixar `-c 4096` e `--parallel 1`, e registrar:
    - a linha do log que diz que o servidor está pronto;
    - a linha `ggml_vulkan: N = <nome>` do build Vulkan, que o `choose_backend` lê;
    - as DLLs que o build Windows exige além das do Visual C++ (a lista vira o `check_windows_dlls` do `llama-server`, Task 5).
  - **Resposta estruturada:** conferir em `/v1/chat/completions` que `response_format` com `json_schema` devolve exatamente N strings em 5 letras, com N = 1, 4, 8 e 16.
- [ ] **Step 3: Tempos e amostras na máquina Linux de testes** (Ryzen 5 5600 e RX 6750 XT, a mesma do spike; Xvfb não é necessário, não há janela). Nas 5 letras do spike (KO, JA, ZH, EN, ES) e em 1 letra PT, medir:
  - tempo até o 1º lote e da letra inteira, no Qwen (Vulkan e só CPU) e no Opus-MT (CPU);
  - pico de RSS do `llama-server`;
  - amostras de 16 linhas de cada língua para `Pt` e para `En` (destino nunca medido), gravadas só localmente para o dono julgar, como no spike.
- [ ] **Step 4: Disputa pela GPU, sem rede.** Aqui não entra o `sync_probe`: o download do YouTube varia 2,6–3,9 s entre rodadas (`docs/heranca.md`, seção "Com o id do vídeo"), mais que o limite de 1 s, e a trava `Accelerator` só existe depois da Task 2. A medida isola o que interessa: quanto um pedido de ASR espera atrás de um lote do Qwen.
  - **Áudio:** o `transcribe` lê um WAV de 16 kHz mono. Ele sai do `tests/media/fixtures/sync-fixture.m4a` (gerado por `scripts/fixtures/make-sync-fixture.sh`) pelo mesmo `ffmpeg -t 6 -ac 1 -ar 16000` do `provision-sync-runtime.sh:20`.
  - **Residentes:** o `llama-server` sobe uma vez pelo `translate_gate`, e o CrispASR uma vez pelo `transcribe --repeat 20`, os dois no Vulkan. Assim a medida é a de pedidos a servidores de pé, como no app, e não a de 20 partidas do CrispASR.
  - Duas séries de 20 pedidos do ASR: uma sem tradução e outra com o `translate_gate` mandando lotes do Qwen sem parar, um de cada vez.
  - Registrar a latência de cada pedido do ASR nas duas séries (mediana e pior caso) e o pico de RSS somado dos dois servidores.
  - Sem a trava, o pior caso fica perto de um lote inteiro. Com a trava (Task 2), espera-se no máximo um lote, que é o que o `batch_size` limita.
  - **Tamanhos:** o maior lote do Qwen que leva ≤ 3 s no Vulkan vira o valor da GPU, e o que leva ≤ 6 s na CPU vira o da CPU.
  - Aqui são dois processos, e a trava `Accelerator` vale dentro de um processo só. A conferência com a trava, a sessão real e o Qwen disputando a GPU com o CrispASR dentro do app é o `sync_is_not_delayed_by_translation` da Task 8 (fixture em espanhol, destino `En`).
- [ ] **Step 5: Metal.**
  - **No CI (`macos-15`):** o job do Step 2 prova que o Metal carrega o Qwen e traduz, e registra o pico de RSS (o runner tem GPU por Metal, como o `asr-macos` já prova).
  - **Tempos no Mac do dono, uma rodada** (decisão 9): os tempos de uma VM do GitHub não valem para um Mac de verdade, e o Metal é a única plataforma da tradução sem nenhum tempo (`translation.md`, "Achados"). Usar o binário `translate_gate` do artefato e o `llama-server` Metal, sem cargo no Mac e sem janela nem som. Medir o tempo do 1º lote e da letra inteira de KO e JA e o pico de RSS do `llama-server` com o CrispASR residente, uma vez, no horário que o dono escolher.
- [ ] **Step 6: Tamanho do dicionário japonês.**
  - Aumento do executável com o `lindera_size` nos três runners.
  - Se o crate `pinyin` ou o `jieba-rs` (a verificar) dá a leitura certa de 了, 行 e 长 em frases inventadas, e quanto o dicionário de frases pesa.
  - Tempo de carga do dicionário a frio (o protótipo antigo mediu 84 ms com o Mecab).
- [ ] **Step 7: Critérios e o que fazer quando um reprova.** A tradução e a romanização estão no beta (decisão 1); o portão não as tira. Os critérios:
  - o `ct2rs` compila nos três runners, só com bibliotecas do sistema;
  - os arquivos do `llama-server` cabem no `install_archive` (com ou sem `Flat`);
  - o `json_schema` devolve N strings em todos os casos;
  - no Step 4, o pior caso de espera de um pedido do ASR fica ≤ 3 s (um lote) no Vulkan;
  - no Mac do dono, o 1º lote de KO chega em ≤ 5 s, e o pico de RSS do `llama-server` com o CrispASR residente fica ≤ 5 GB (um terço do Mac de 16 GB da spec 3);
  - o dicionário japonês embutido acrescenta ≤ 25 MB ao executável;
  - o dono aceita as amostras →En e, se o `itc-itc` só tiver `>>por<<`, as amostras ES→PT (pt-PT visível manda o ES→PT ao Qwen, decisão 5).

  **Um critério reprovado vira trabalho para fazê-lo passar**, dentro das regras deste plano (um dono por decisão, regra testada, sem cadeia de tentativa):
  - **motor:** por exemplo, o Marian pelo `candle` (Rust puro) no lugar do `ct2rs`, ou o par passando ao Qwen;
  - **lote:** um `batch_size` menor para caber no tempo ou na espera do ASR;
  - **modelo:** outra quantização ou outro modelo GGUF de licença aberta e download sem login;
  - **contexto:** um `-c` menor para caber na RAM.

  A troca escolhida é medida de novo e registrada em `translation.md`.

  **Voltam ao dono, com os números:**
  - o dicionário japonês acima de 25 MB;
  - um critério para o qual nenhum caminho dentro das regras passa.
- [ ] **Step 8:** commit `spike(traducao): portão de runtimes, tempos e destino inglês`.

### Task 2: `linea-runtime`: download, início sob demanda, GPU e prioridade

**Files:**
- **Create:**
  - `crates/linea-runtime/{Cargo.toml,src/lib.rs,src/download.rs,src/on_demand.rs,src/backend.rs,src/system.rs,src/accelerator.rs,src/tests.rs}`.
- **Modify:**
  - `crates/linea-sync/src/asr/{mod.rs,provision.rs,crisp.rs,system.rs,tests.rs}`: passam a usar o crate novo, e os testes de download, de backend e de DLLs mudam junto;
  - `crates/linea-sync/src/fetch/{mod.rs,ytdlp.rs}`: o `ytdlp.rs` importa hoje `crate::asr::provision::{download_verified, lock_target}` (`ytdlp.rs:12`) e o `FetchError::Provision` embrulha `AsrError` (`fetch/mod.rs:24`); os dois passam a usar `linea_runtime` (`FetchError::Provision(#[from] RuntimeError)`, mesma mensagem);
  - `crates/linea-sync/src/on_demand.rs`: vira um `pub use`;
  - `crates/linea-sync/Cargo.toml` e `Cargo.toml` (workspace);
  - `.github/workflows/ci.yml`: o job `core` (`ci.yml:17-18`) ganha `-p linea-runtime` no `cargo test` e no clippy;
  - `.github/workflows/asr.yml`: os filtros de caminho (`asr.yml:9-20`) ganham `crates/linea-runtime/**`, e os testes do job ganham `-p linea-runtime`.

**Interfaces:**
- **Produces:**
  - `download::{download_verified, install_archive, install_archive_with, lock_target, READ_TIMEOUT}`: as assinaturas de hoje (`provision.rs:99`, `:270`, `:276`), agora `pub`, com `RuntimeError { Io, Download, Checksum, Archive }`.
    - **Uma mudança:** o `install_archive_with` ganha `progress: impl Fn(u8) + Send` e o repassa ao `download_verified`. Hoje ele passa `|_| {}` (`provision.rs:291`), e o `prepare` da tradução não teria como mostrar o download de um Opus-MT de ~230 MB. O `install_archive` do ASR passa `|_| {}`, como hoje.
    - O `AsrError` ganha `#[from] RuntimeError`, e as mensagens não mudam.
    - Se a Task 1 encontrar arquivos soltos na raiz, entra também `ArchiveLayout { Folder, Flat }` no `install_archive_with`.
  - `OnDemand<T, E>`: o mesmo de `on_demand.rs`, agora `pub`.
  - `backend::{Backend, choose_backend, load_or_choose}`: os mesmos de `asr/mod.rs:66-131`, com duas mudanças:
    - `load_or_choose<E, F, Fut>` fica genérico no erro, com `E: From<RuntimeError>` (os erros de leitura e gravação do `backend.json` saem como `RuntimeError::Io`). O `AsrError` já ganha esse `From` acima, e o `TranslateError` o implementa (Task 5). Hoje ele é preso ao `AsrError` (`asr/mod.rs:112-116`); os testes que esperam `AsrError::Start` e `WindowsRuntimeMissing` (`asr/tests.rs:110-111`) continuam no `linea-sync`, chamando-o com `AsrError`;
    - passa a segurar `lock_target(backend.json)` do começo ao fim, porque agora o ASR e o tradutor podem decidir ao mesmo tempo na primeira partida (teste `two_first_starts_decide_once`: duas chamadas juntas rodam a sondagem uma vez só).
  - `system::{vulkan_loader_present, check_windows_dlls(required: &[&str]) -> Result<(), Vec<String>>, missing_dlls}`: o que hoje está em `asr/system.rs`, com a lista de DLLs como parâmetro. O ASR passa a sua lista de hoje (Visual C++ e Media Foundation, `system.rs:10-11`); o `llama-server` passa a dele (Task 5), sem Media Foundation, que é coisa do CrispASR.
  - `accelerator::Accelerator`, um por processo (`Accelerator::global()`):
    - `async fn asr(&self) -> AcceleratorGuard`: espera só o lote de tradução em curso;
    - `async fn batch(&self) -> AcceleratorGuard`: espera enquanto houver guarda do ASR ativa ou pedida.

- [ ] **Step 1: Testes que falham** (`linea-runtime/src/tests.rs`):
  - os testes de download e de `choose_backend`/`load_or_choose` de `asr/tests.rs`, movidos sem mudar as asserções;
  - `install_archive_reports_progress`: um arquivo servido por um servidor local chama o `progress` até 100;
  - `a_waiting_asr_chunk_goes_before_the_next_batch`: um lote em curso; o ASR pede; um 2º lote pede depois. A ordem de entrada é lote 1, ASR, lote 2;
  - `batches_run_freely_without_asr`;
  - `the_llama_vulkan_log_chooses_vulkan`: a linha do log do `llama-server` registrada na Task 1 dá `Backend::Vulkan`, e um `llvmpipe` dá `Cpu`;
  - `two_first_starts_decide_once`;
  - `the_asr_lock_is_not_held_during_the_restart_backoff` (em `asr/tests.rs`): com o servidor caído e um backoff de 4 s, um lote pedido durante a espera entra antes do pedido do ASR, que só pega a trava depois da espera.
- [ ] **Step 2:** `cargo test -p linea-runtime` falha; `cargo test -p linea-sync` continua verde.
- [ ] **Step 3: Implementar.**
  - Mover o código e deixar os `// Origem:` que houver.
  - O `CrispServer::transcribe` (`crisp.rs:241-272`) pega `Accelerator::global().asr()` **depois** da espera do backoff (`crisp.rs:249-250`) e logo antes do `launch` ou do `request`, e a solta ao terminar. Segurar a trava durante 1–30 s de backoff pararia a tradução à toa.
- [ ] **Step 4: Verificar.**
  - `cargo test -p linea-runtime -p linea-sync` passa.
  - O clippy do workspace passa.
  - Os jobs `asr.yml` e `ci.yml` ficam verdes.
- [ ] **Step 5:** commit `refactor(runtime): download verificado, backend e início sob demanda num crate só, com prioridade do ASR`.

### Task 3: Língua da letra no core e romanização

**Files:**
- **Create:**
  - `crates/linea-core/src/lang/{mod.rs,detect.rs,romanize/mod.rs,romanize/ja.rs,romanize/kana.rs,romanize/zh.rs,romanize/ko.rs,tests.rs}`;
  - `crates/linea-core/examples/romanize.rs`: lê um arquivo de linhas, decide a língua pelo `language_of` e imprime cada linha com a romanização embaixo (a amostra do Step 4).
- **Modify:**
  - `crates/linea-core/{Cargo.toml,src/lib.rs}`: `whatlang = "0.16"`, `lindera` com o IPADIC embutido (decisão 3 do dono), `pinyin`;
  - `crates/linea-sync/src/session/lang.rs`: a regra e as funções de escrita saem; fica só um adaptador fino, `pub fn language_of(lines: &[LyricLine]) -> Option<&'static str>`, que chama `linea_core::lang::language_of` com os textos. Assim os quatro pontos que chamam a função de hoje não mudam: `session/mod.rs:222`, `session/tests.rs:587` e `:595`, `examples/sync_probe.rs:112` e `examples/lang_check.rs:36`. A regra continua com um dono só, no core;
  - `crates/linea-sync/Cargo.toml`: sai o `whatlang` e entra `linea-core = { path = "../linea-core" }` (hoje o `linea-sync` não depende do core, `crates/linea-sync/Cargo.toml:8-29`).

**Interfaces:**
- **Produces:**
  - `lang::language_of(lines: &[&str]) -> Option<&'static str>`: a regra de `lang.rs:26` sem mudança, sobre textos.
  - `lang::romanize::romanize_line(language: &str, text: &str) -> Option<String>`: segue só a regra por trecho das Global Constraints. O `language` é a língua do documento e só decide o Han. Não há atalho "língua fora de `ja`/`zh`/`ko` dá `None`": Hangul e kana são romanizados em qualquer documento. `None` só quando a linha não tem trecho a romanizar.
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
  - **Fora das três línguas:**
    - `other_languages_have_no_romanization`: linhas em `en`, `es` e `pt`, sem Hangul, kana nem Han, dão `None`;
    - `hangul_in_an_english_document_still_gets_rr`: `romanize_line("en", "I said 사랑")` dá "I said sarang".
- [ ] **Step 2:** `cargo test -p linea-core lang` falha.
- [ ] **Step 3: Implementar.**
  - **Japonês:** a leitura (campo de leitura do IPADIC, em katakana) por token, kana → romaji por tabela própria, e a regra das partículas pela classe 助詞. Token sem leitura (palavra fora do dicionário) passa como está.
  - **Chinês:** o crate `pinyin` com tom, Han por Han.
  - **Coreano:** decompor cada sílaba em inicial, vogal e final; aplicar as regras de som entre sílabas vizinhas; escrever pela tabela da romanização revisada.
- [ ] **Step 4: Verificar.**
  - `cargo test -p linea-core -p linea-sync` passa, e o clippy do workspace também (`--all-targets`, que compila os exemplos do `linea-sync`).
  - **Amostra para o dono:** 16 linhas de cada uma das letras KO, JA e ZH do spike, romanizadas pelo exemplo `cargo run -p linea-core --example romanize -- FILE` na máquina Linux de testes. Ficam fora do git. O dono julga (decisão 2).
- [ ] **Step 5:** commit `feat(lang): língua da letra no core e romanização de japonês, chinês e coreano`.

### Task 4: Hub, estado e preferências

**Files:**
- **Create:** `crates/linea-core/src/playback/auxiliary.rs`, `src-tauri/src/aux_settings.rs`.
- **Modify:**
  - `crates/linea-core/src/playback/{hub.rs,mod.rs,tests.rs}`;
  - `src-tauri/src/{window.rs,app_state.rs,lib.rs}`. O `settings.rs` não muda: as preferências moram no `aux-lines.json` (Global Constraints).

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
  - `struct TranslationRequest { language: Option<&'static str>, target: Target, lines: Vec<(String, String)>, playhead_line: Option<usize> }`:
    - as linhas instrumentais e vazias já saem aqui;
    - `playhead_line` é um índice em `lines` (a lista filtrada), não no documento. O hub converte com `fn playhead_in_kept(doc_active: Option<usize>, kept_doc_indices: &[usize]) -> Option<usize>`: o primeiro índice guardado cujo índice no documento é `>=` a linha ativa; `None` se não houver linha ativa ou se ela estiver depois da última guardada (aí a sessão começa do topo).
  - `enum TranslationEvent { Status(TranslationStatus), Lines(HashMap<String, String>) }`:
    - `Lines` é cumulativo: o conjunto inteiro até agora;
    - **ordem:** toda sessão manda um `Status` antes do primeiro `Lines`. Um `Lines` que chega sem `TranslationState` (o que não deve acontecer) é ignorado, com `tracing::warn!`. No cache cheio, a sessão manda `Status(Done)` e depois `Lines`.
  - `trait TranslationProvider: Send + Sync`, no espelho do `SyncProvider` (`sync.rs:57`):
    - `fn start(&self, request: TranslationRequest) -> mpsc::Receiver<TranslationEvent>`;
    - a sessão para quando o receptor cai.
  - `PlaybackHub::with_translation(...)`, um parâmetro a mais no construtor `build`.
  - `PlaybackHub::set_aux_prefs(&self, prefs: AuxPrefs)`: síncrona, sem runtime e sem iniciar tarefa nenhuma (Global Constraints, "Sem runtime do tokio fora do `tick`"). Ela:
    - guarda `prefs` sob o lock, com uma marca de "aplicar no próximo tick";
    - o que foi desligado sai na hora: derruba o receptor da tradução (o `Drop` só aborta a tarefa, o que não exige runtime) e põe `translation = None` ou `romanization = None`;
    - mudar o destino derruba a sessão em curso na hora, e o tick inicia a nova.
  - `PlaybackHub::tick(now_ms)` aplica as preferências pendentes, já dentro do runtime, logo depois do `start_pending_sync` (`hub.rs:189`): inicia a romanização (`spawn_blocking`) e o provedor da tradução que faltam. O `now_ms` do tick decide a linha ativa de quando a tradução é ligada, como o `state(now_ms)` faz (`hub.rs:210-227`); os testes passam o relógio sintético deles ao `tick`.
  - **Regras do hub:**
    - **Letra encontrada:** com `romanize`, o `resolve_with_retry` (`hub.rs:235`) calcula `romanize_lines` num `spawn_blocking` **antes** de pegar o lock. A romanização entra no mesmo `LyricsState` que o documento `found`, nunca depois. Com `translate`, o hub inicia o provedor com a linha atual de agora (o `resolve_with_retry` já roda numa tarefa do runtime).
    - **Romanização ligada depois:** com a letra já na tela, o tick seguinte inicia um `spawn_blocking` que calcula e grava pelo epoch.
    - **Preferências mudam:** desligar limpa na hora, no próprio `set_aux_prefs`. Ligar a tradução, ligar a romanização ou trocar o destino começam no tick seguinte (até 250 ms).
    - **Troca de faixa:** a romanização e a tradução da faixa anterior caem junto com o `epoch`.
- **Preferências (`src-tauri/src/aux_settings.rs`):**
  - `AuxSettings { romanize: bool, translate: bool, translation_target: Option<Target> }`, com `impl Default` escrito à mão (`romanize: true`, `translate: false`, `translation_target: None`) e `#[serde(default)]` no struct;
  - `aux_settings_path()`: `$LINEA_CONFIG_DIR/aux-lines.json`, pela mesma regra de pasta de `settings_path()` (`settings.rs:16-23`);
  - `enum TargetChoice { System, Pt, En }` (kebab-case) e `AuxChange { romanize: Option<bool>, translate: Option<bool>, target: Option<TargetChoice> }`, com `#[serde(default)]`;
  - `fn apply(settings: &AuxSettings, change: &AuxChange) -> AuxSettings`, pura: `target` ausente mantém o destino, `System` grava `translation_target = None`, `Pt` e `En` gravam `Some(...)`;
  - `fn set_aux(context: &AppContext, change: AuxChange) -> AuxSettings`: lê o arquivo, aplica, grava atomicamente e chama `set_aux_prefs(prefs)`. É a única função que grava, e pode ser chamada de qualquer thread, com ou sem runtime. O comando Tauri `set_aux(context: tauri::State<'_, AppContext>, change: AuxChange)`, a bandeja e a rota da CLI a chamam;
  - comando `get_aux() -> AuxSettings`, só leitura;
  - `fn prefs_of(settings: &AuxSettings, locale: Option<&str>) -> AuxPrefs`: o `translation_target`, ou `target_language(locale)` quando ele é `None`;
  - na partida, o `AppContext::new` lê o `aux-lines.json` e aplica no hub.

- [ ] **Step 1: Testes que falham:**
  - `playback/tests.rs`:
    - `romanization_lands_with_the_lyrics`: o primeiro `state()` com a letra `ja` `found` já traz `romanization` com as linhas em kana;
    - `romanization_follows_the_epoch`: trocar de faixa antes do `spawn_blocking` terminar não grava nada na faixa nova;
    - `netease_translation_never_reaches_the_lines`: uma resposta do NetEase com `tlyric` (hoje desserializado e não usado, `crates/linea-core/src/lyrics/netease.rs:142`) dá linhas só com o `lrc`, e nada do `tlyric` entra na `translation` (spec 8, item 17);
    - `a_late_translation_never_lands_on_the_next_track`, com um `TranslationProvider` falso controlado pelo teste;
    - `translation_ids_survive_sync_times`: um `Times` da sincronia mantém o `translation.lines` e a `romanization` (mesmos ids);
    - `turning_translation_on_mid_track_starts_at_the_current_line`: `set_aux_prefs` e depois `tick` com o relógio sintético dos testes; o pedido leva `playhead_line` igual à linha ativa daquele `now_ms`;
    - `set_aux_prefs_from_a_plain_thread_never_panics`: com a letra na tela, um `std::thread::spawn` sem runtime liga a romanização e a tradução pelo `set_aux_prefs`; nada entra em pânico e nada começa ainda;
    - `prefs_apply_on_the_next_tick`: depois daquele `set_aux_prefs`, o `tick` seguinte inicia o provedor uma vez e a romanização aparece; um segundo `tick` não inicia de novo;
    - `turning_it_off_needs_no_tick`: desligar a tradução por um `std::thread` sem runtime põe `translation = None` no `state()` seguinte, sem tick no meio;
    - `the_playhead_skips_filtered_lines`: com uma linha instrumental e uma vazia antes da linha ativa (documento 0–7, ativa 5, guardadas 0, 1, 2, 5, 6, 7), o `playhead_line` é 3 (a posição da linha 5 em `lines`); com a ativa depois da última guardada (documento 0–5, guardadas 0–3, ativa 4, uma instrumental), é `None`;
    - `a_lines_event_without_status_is_ignored`;
    - `turning_it_off_clears_and_stops`: o receptor cai e `translation` é `None` no mesmo `state()`;
    - `instrumental_lines_are_not_sent`;
    - `the_lyrics_never_wait_for_aux`: com um provedor que nunca responde, `status` é `found` no mesmo tick de hoje.
  - `aux_settings.rs`:
    - `a_missing_file_gives_romanization_on`: sem arquivo, e com `{}`, dá `romanize: true`, `translate: false`;
    - `a_partial_change_keeps_the_rest`: `AuxChange { translate: Some(true), .. }` mantém `romanize` e o destino;
    - `aux_change_reads_its_json`: `{}` não muda nada; `{"target":"system"}` volta `translation_target` a `None` a partir de `Some(Pt)`; `{"target":"pt"}` dá `Some(Pt)`; `{"target":"en"}` dá `Some(En)`; `{"target":null}` não muda nada, como o campo ausente;
    - `window_settings_never_touch_aux`: gravar as `Settings` da janela (o que o `App.svelte` faz ao encolher, expandir e redimensionar) não muda o `aux-lines.json`.
  - `window.rs`: `target_follows_the_tray_rule` (`pt`, `pt-PT`, `pt_BR` dão `Pt`; `en-US`, `ja` e `None` dão `En`).
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O `Current` do hub ganha `translation: TrackTranslation`, com `None`, `Running` e o mesmo `Drop` que aborta a tarefa (`hub.rs:115`), e `aux_pending: bool`, que o `set_aux_prefs` liga e o `tick` desliga ao aplicar. O `land_translation` cria o `TranslationState` no primeiro `Status` e só atualiza as `lines` depois dele. Até a Task 6, o `AppContext` passa `None` como provedor.
- [ ] **Step 4:** `cargo test -p linea-core` e `cargo test -p linea --features control` passam, com o clippy.
- [ ] **Step 5:** commit `feat(playback): romanização e tradução no estado, com preferências e epoch`.

### Task 5: Motores de tradução e provisão

**Files:**
- **Create:**
  - `crates/linea-translate/src/{route.rs,provision.rs,llama.rs,opus.rs,prompt.rs,tests.rs}`;
  - o exemplo é o `translate_gate.rs` da Task 1, que já traduz arquivos pela `route`, pela sessão e pelos modelos do app; não há um segundo.
- **Modify:**
  - `crates/linea-translate/{Cargo.toml,src/lib.rs}`;
  - `.github/workflows/ci.yml`: o job `core` ganha `-p linea-translate` no `cargo test` e no clippy.

**Interfaces:**
- **Produces:**
  - `enum Engine { OpusEnPt, OpusItcPt, Qwen }`, com `fn target_token(self) -> Option<&'static str>`: `OpusEnPt` e `OpusItcPt` → `">>pob<<"`; `Qwen` → `None`.
  - `fn route(source: &str, target: Target) -> Option<Engine>`: a tabela das Global Constraints.
  - `fn batch_size(engine: Engine, on_gpu: bool) -> usize`: a tabela da Task 1.
  - `type Progress = Box<dyn Fn(u8) + Send + Sync>`.
  - `trait Translator: Send + Sync`:
    - `async fn prepare(&self, engine: Engine, progress: Progress) -> Result<usize, TranslateError>`: garante o modelo (e, no Qwen, o `llama-server` de pé, com o backend resolvido), chamando `progress(0..=100)` durante o download, e devolve o `batch_size` desta máquina. No Opus-MT o backend é sempre a CPU. É o espelho do `prepare` da sessão de sincronia (`crates/linea-sync/src/session/mod.rs:102-136`);
    - `async fn translate(&self, engine: Engine, source: &str, target: Target, lines: &[String], before: &[Done]) -> Result<Vec<Option<String>>, TranslateError>`: sempre devolve um item por linha pedida. `before` são os lotes já feitos da mesma letra, que o Qwen lê como contexto e o Opus-MT ignora.
  - `enum TranslateError { Model(RuntimeError), Runtime(RuntimeError), Start(String), Unsupported(String), WindowsRuntimeMissing(Vec<String>), Batch(String) }`:
    - `Model`: o download ou a verificação de um modelo (Qwen ou Opus-MT) falhou;
    - `Runtime`: o download do `llama-server`, ou o `backend.json`, falhou. É o que o `impl From<RuntimeError> for TranslateError` devolve, e é por ele que o `load_or_choose` (`E: From<RuntimeError>`, Task 2) compila com o `TranslateError`;
    - `TranslateError::reason(&self) -> &'static str` dá o motivo do `Unavailable`: `Model` → `model`; `Runtime` e `Start` → `runtime`; `WindowsRuntimeMissing` → `windows-runtime`; `Unsupported` → `unsupported`. `Batch` só nasce no `translate` e nunca vira `Unavailable`: o lote fica sem tradução.
  - `provision::{ensure_model(cache, engine, progress) -> Result<PathBuf, TranslateError>, ensure_llama(cache, backend) -> Result<PathBuf, TranslateError>}`: URLs, revisões e sha256 da Task 1. O `ensure_model` embrulha os erros em `Model` (`.map_err(TranslateError::Model)`), e o `ensure_llama` em `Runtime`, para a sessão saber qual dos dois faltou.
    - O Qwen é um arquivo só, pelo `download_verified`, com o `progress`.
    - Cada modelo Opus-MT é um `.tar.gz` com a pasta do modelo, pelo `install_archive_with` com o `progress` (Task 2), em `$LINEA_CACHE_DIR/models/<nome do asset>/`.
    - O `llama-server` vai pelo `install_archive_with`: `ArchiveLayout::Folder("llama-b13368")` nos `.tar.gz` e `Flat` nos `.zip`, que vêm sem pasta.
    - O Mac usa o build oficial arm64 (Metal).
  - `LlamaServer`:
    - residente, iniciado pelo `OnDemand` na primeira tradução Qwen, com `-c 4096 --parallel 1`;
    - supervisionado e morto com o app pelo `linea-proc`;
    - backend por `load_or_choose` com o `--list-devices` do próprio build Vulkan;
    - no Windows, antes de baixar qualquer coisa, `check_windows_dlls` com a lista do `llama-server` registrada na Task 1 (sem Media Foundation). DLL faltando dá `WindowsRuntimeMissing`.

    Cada lote segura `Accelerator::global().batch()`.
  - `Opus`: o `ct2rs` com o modelo do par. Cada lote segura `batch()` e roda a chamada do C++ dentro de `tokio::task::spawn_blocking`, para não travar as threads do tokio.
  - `prompt::{PROMPT_VERSION, qwen_request(source, target, lines, before) -> serde_json::Value}`: o corpo do `/v1/chat/completions`, com `response_format` `json_schema` de N strings, temperatura 0 e semente fixa.
  - `fn parse_answer(n: usize, body: &str) -> Vec<Option<String>>`: o índice i vai para a linha i. String vazia vira `None`. Uma resposta curta deixa o resto `None`.

- [ ] **Step 1: Testes que falham** (`tests.rs`, sem rede, com um `llama-server` falso por `tiny_http` local):
  - `route_covers_every_language`: as 14 línguas de `language_of` contra `Pt` e `En` dão exatamente a tabela, e a origem igual ao destino dá `None`;
  - `the_schema_asks_for_exactly_n_lines`: o `qwen_request` com N = 1, 8 e 16 tem `minItems = maxItems = N`;
  - `an_empty_answer_leaves_the_line_untranslated`;
  - `a_short_answer_never_shifts_lines`: 3 strings para 4 linhas dão a 4ª `None`, e as 3 primeiras no lugar;
  - `each_opus_engine_gets_its_own_token`: o texto enviado pelo `OpusEnPt` começa com `>>pob<<`, e o do `OpusItcPt` também;
  - `batch_size_follows_engine_and_backend`: a tabela da Task 1, incluindo o Opus-MT igual em todo backend;
  - `prepare_reports_the_download_and_the_batch`: com um modelo servido por um servidor local, `prepare` chama o `progress` até 100 e devolve o `batch_size` do backend do `backend.json` de teste; vale para o GGUF do Qwen e para o `.tar.gz` de um Opus-MT;
  - `prepare_errors_carry_their_reason`: um modelo com sha256 errado dá `Model` e o motivo `model`; um `llama-server` com sha256 errado (modelo certo) dá `Runtime` e o motivo `runtime`;
  - `an_opus_model_unpacks_into_its_folder`: o `.tar.gz` de teste vira `models/<asset>/model.bin` e os `.spm`;
  - `every_pinned_asset_has_a_sha256`, `llama_asset_by_platform`: o espelho do `crispasr_asset` (`provision.rs:63`), com `None` fora das plataformas;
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
  - `src-tauri/Cargo.toml` e `src-tauri/src/app_state.rs`;
  - `src-tauri/src/control/{mod.rs,server.rs}`: as rotas `aux` e `translate-fake` e o tradutor falso;
  - `.github/workflows/ci.yml`: o `release-guard` ganha `LINEA_TRANSLATE_FAKE` (as rotas `__linea_control/aux` e `__linea_control/translate-fake` já são cobertas pelo `grep` do prefixo, `ci.yml:46`).

**Interfaces:**
- **Consumes:**
  - `TranslationRequest`, `TranslationEvent` e `TranslationProvider` (Task 4);
  - `route`, `Translator` e `ensure_model` (Task 5).
- **Produces:**
  - `session::run(request, translator: Arc<dyn Translator>, cache: TranslationCache) -> mpsc::Receiver<TranslationEvent>` (sem tamanho de lote: ele vem do `prepare`). A ordem dos eventos é fixa, e sempre começa com um `Status`:
    - sem língua: `Status(Unavailable("language"))`, e fim;
    - `route` `None`: `Status(Unavailable("same-language"))`, e fim;
    - cache cheio: `Status(Done)` e depois `Lines` com tudo, sem chamar `prepare` nem tocar no modelo;
    - senão: `Status(Preparing { percent: 0 })`, o `prepare` (com um `Preparing` a cada mudança de porcentagem), depois `Status(Translating { done: 0, total })` e, a cada lote, `Lines` e `Status(Translating { done, total })`, na ordem das Global Constraints;
    - no fim, `Status(Done)`, com o cache gravado;
    - um erro do `prepare` dá `Status(Unavailable(...))` com o `TranslateError::reason` (`model`, `runtime`, `windows-runtime`, `unsupported`; Task 5), e fim.
  - `TranslationCache::{new(dir), key(engine, source, target, lines) -> String, get(&key) -> Option<Lines>, put(&key, &Lines)}`: teto de 20 MB e gravação atômica.
  - `AudioSync` ganha um irmão, `AuxTranslation`, que implementa `TranslationProvider` sobre a `session` com um tradutor por processo.
  - `LINEA_TRANSLATE_FAKE=1` (só no build `control`): o `FakeTranslator`. Ele passa pela mesma `session`, então a ordem dos eventos é a de produção.
    - O `prepare` chama `progress(0)` e `progress(50)`, espera enquanto a trava de teste estiver presa, e então chama `progress(100)` e devolve lote 4. Sem a trava, os três saem em microssegundos, antes de o ticker de 250 ms (`app_state.rs:23`) publicar o `Preparing`, e o aviso nunca chegaria à tela.
    - A trava é um `tokio::sync::watch<bool>` do próprio `FakeTranslator`, solta por padrão, presa e solta pela rota `POST translate-fake` com `{ "hold": bool }`. Existe só no build `control`, como o resto do tradutor falso.
    - O `translate` devolve `"[pt] <linha>"` ou `"[en] <linha>"`.
  - A rota `POST aux`, com corpo `{ "romanize"?: bool, "translate"?: bool, "target"?: "system" | "pt" | "en" }`, vira um `AuxChange` e chama o mesmo `set_aux` da Task 4 (grava o `aux-lines.json` e anota no hub, que aplica no tick seguinte). A rota roda na thread do servidor de controle, sem runtime do tokio, e é para isso que o `set_aux_prefs` não inicia tarefa nenhuma.

- [ ] **Step 1: Testes que falham:**
  - `session`:
    - `batches_start_at_the_current_line`: com `playhead_line = 5` em 12 linhas e o `prepare` devolvendo lote 4, os lotes saem em 5–8, 9–11, 0–3 e 4;
    - `unsynced_lyrics_start_at_the_top`;
    - `a_translation_equal_to_the_line_is_dropped`;
    - `every_session_starts_with_a_status`: nos cinco caminhos (sem língua, mesma língua, cache cheio, tradução, erro do `prepare`), o primeiro evento é um `Status`;
    - `a_cached_lyric_never_touches_the_model`: o `prepare` e o `translate` do tradutor falso nunca são chamados, e os eventos são `Status(Done)` e `Lines`;
    - `a_prepare_error_is_unavailable_with_its_reason`;
    - `changing_one_line_misses_the_cache`;
    - `a_dropped_session_leaves_the_part_for_the_next`: derrubar o receptor no meio do `Preparing` e abrir outra sessão continua do `.part`, e o download termina uma vez só;
    - `same_language_is_unavailable_without_download`.
  - `cache`: `a_lost_batch_leaves_its_lines_out_and_is_made_again_the_next_time`. O teto é do `linea_core::disk`, que tem os seus testes.
  - `control`:
    - `aux_route_sets_the_prefs`: `{"translate":true,"target":"system"}` vira `AuxChange { translate: Some(true), target: Some(TargetChoice::System), .. }`;
    - `translate_fake_route_holds_prepare`: com `{"hold":true}`, o `prepare` do `FakeTranslator` para depois do 50 e só chega a 100 depois de `{"hold":false}`.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O `AppContext::new` passa o `AuxTranslation` ao hub (o real, ou o `FakeTranslator` com `LINEA_TRANSLATE_FAKE=1` no build `control`) e aplica o `aux-lines.json` na partida. O tamanho do lote nunca é decidido aqui: vem do `prepare`, depois de o backend estar resolvido.
- [ ] **Step 4:** `cargo test -p linea-translate` e `cargo test -p linea --features control` passam. O clippy passa com e sem `control`.
- [ ] **Step 5:** commit `feat(translate): sessão por faixa a partir da linha atual, cache em disco e ligação no app`.

### Task 7: A linha auxiliar na janela e os controles

**Files:**
- **Create:** `src/lib/auxLines.ts`, `src/lib/auxLines.test.ts` (já existem, da romanização).
- **Modify:**
  - `src/lib/{state.ts,state.test.ts,i18n.ts,i18n.test.ts,PlayingTwoCol.svelte,LyricLines.svelte,SyncPill.svelte}`: o `PlayingTwoCol` ganha a prop `notice: string | null` e a repassa ao `LyricLines`, que a passa ao `SyncPill` (o `LyricLines` é quem renderiza o `<SyncPill>`, ao lado do `pill`, e ganha a mesma prop `notice`, separada do `pill` para não misturar o selo da sincronia, que o e2e lê por `data-sync-status`, com o aviso); o `SyncPill` desenha a segunda pílula. A linha auxiliar e a prop `aux` do `LyricLines` já existem e não mudam;
  - `src/lib/fixtures.ts`: o `PfbFixture` já tem o `aux?` (o redesenho o trouxe; o plano 6 só o preenche) e ganha `approximateTiming?` e `notice?`, e entra a fixture `playing2col-notice-approx`, com as capas de `COVERS`, o selo de tempo aproximado e o aviso de preparo ao mesmo tempo, e romanização e tradução em duas linhas;
  - `scripts/snapshots/{check.ts,measure.ts}` e `scripts/snapshots.ts`: a fixture nova entra na lista e ganha uma conferência de geometria: marcas `data-optic` (que o `measure.ts` lê no navegador) julgadas pelo `check.ts`, que falha o script se a segunda pílula do `SyncPill` (o aviso) cruzar a primeira (o selo), se as duas não ficarem uma após a outra na faixa, ou se algum `[data-aux]` não ficar abaixo do texto da linha dona;
  - `src/App.svelte`: é ele que tem o `view` e monta o `<PlayingTwoCol>`. Passa a prop `aux` (hoje só a da fixture, `fixture?.aux ?? null`; o plano 6 passa a montá-la do `state`) e a nova `notice`, e, só sob `?fixture=`, o `approximateTiming` da fixture (o `App.svelte` não passa `approximateTiming` ao `PlayingTwoCol` no app ao vivo, e o padrão dele é `false`; este plano não liga o selo). Não ganha nenhuma gravação: as preferências não passam pela UI (Global Constraints), e o `saveSettings` de hoje continua só com `dockLocked` e `lastTallSize`;
  - `src-tauri/src/window.rs`: os dois itens com marca e o submenu "Traduzir para" na bandeja (decisão 8). Cada clique chama o `set_aux` da Task 4, e a marca segue o `aux-lines.json`.

**Interfaces:**
- **Consumes:** `lyrics.romanization` e `lyrics.translation` do `linea://state` (Task 4).
- **Produces:**
  - `WireState.lyrics` ganha `romanization?: Record<string, string> | null` e `translation?: { status: TranslationStatus; target: "pt" | "en"; lines: Record<string, string> } | null`.
  - `ViewState` ganha `aux: { romanization: Record<string, string>; translation: Record<string, string>; translationStatus: TranslationStatus | null }`. A identidade dos objetos se mantém quando nada mudou, como o `sameLines` faz com as linhas.
  - `auxLinesFor(view, lineId): { romanization: string | null; translation: string | null }` (`auxLines.ts`).
  - `translationNotice(status, loc): string | null`, o texto do aviso:
    - `preparing` → `t("translationPreparing")` seguido de `` ` ${percent}%` `` ("Baixando o tradutor… 40%"). A tabela do `i18n.ts` é plana, sem interpolação (`i18n.ts:5-35`), então a chave guarda só o prefixo;
    - `unavailable` com `model`, `runtime`, `windows-runtime` ou `unsupported` → `t("translationUnavailable")`;
    - `same-language`, `language`, `done` e `translating` → `null`.
- **Onde o aviso aparece:** a única pílula sobreposta à letra é o `SyncPill`, na faixa que o `LyricLines` reserva sempre que há linhas (`SYNC_PILL_BAND`, 42 px), sob a barra do topo de 48 px. O aviso é uma segunda pílula do `SyncPill`, com o mesmo estilo (`aria-live="polite"`) e na mesma faixa:
  - sozinho, no lugar do selo;
  - com o selo visível, depois dele (os dois aparecem na mesma faixa, um após o outro). Como a faixa fica sob a barra do topo, o aviso nunca cobre um controle da janela. Hoje o selo nunca aparece no app ao vivo (o `App.svelte` não passa `approximateTiming` ao `PlayingTwoCol`, cujo padrão é `false`), então esse caso é conferido no rig (`playing2col-notice-approx`), e o app ao vivo confere o aviso sozinho;
  - fora do fluxo de altura, como o selo (não reflui a letra);
  - na Barra não aparece.
- **Na tela** (decisão 8 do dono):
  - em Coluna e Wide, sob a linha original vêm a romanização e depois a tradução, cada uma num `<span class="line__aux" data-aux>` que o `LyricLines` já desenha dentro da mesma linha, com `display: block` (um `<span>` em linha ficaria ao lado da original, não embaixo);
  - a fonte é 0,72× da linha e a opacidade segue a da linha dona × 0,75 (a decisão 8 do dono). Os valores já moram no `AUX` de `src/lib/look.ts` (`sizeRatio: 0.72`, `opacityRatio: 0.75`); o plano 6 aponta para lá e não os redefine no componente;
  - sem karaokê na linha auxiliar;
  - o `<span>` herda a regra do `data-tauri-drag-region` da linha, a que o `LyricLines.svelte` já aplica (o `dragRegion(seekable)`, com o comentário ao lado);
  - na Barra (`DockBar.svelte`) não há linha auxiliar.
- **Textos novos em `i18n.ts`:**
  - `translationPreparing` ("Baixando o tradutor…" / "Downloading the translator…") e `translationUnavailable`;
  - os dois rótulos da bandeja, se for o caso, em `tray_labels`.

- [ ] **Step 1: Testes que falham:**
  - `state.test.ts`:
    - `aux_is_kept_when_unchanged`: o mesmo `WireState` duas vezes dá o mesmo objeto `aux`;
    - `aux_clears_when_the_track_changes`.
  - `auxLines.test.ts`:
    - `a_line_gets_its_romanization_and_translation`;
    - `an_instrumental_line_gets_nothing`;
    - `notices_follow_the_status`: `preparing` 40 dá "Baixando o tradutor… 40%" em pt-BR.
  - `i18n.test.ts`: as chaves novas existem nos dois idiomas.
  - A posição real na tela é testada em dois lugares:
    - no app, pelo `eval` da CLI, em `aux-lines.e2e.test.ts` (Task 8): o `[data-aux]` embaixo da linha e o aviso sozinho longe dos controles da janela;
    - no rig, pelas marcas `data-optic` medidas pelo `scripts/snapshots/check.ts` (rodado por `scripts/snapshots.ts`): o aviso depois do selo, o único caso que o app ao vivo não alcança. Os dois ficam na mesma faixa sob a barra do topo, então a folga até os controles, provada no app, vale também com o selo; o rig prova a ordem e a separação entre as duas pílulas.
  - `window.rs`: `tray_aux_labels_speak_the_system_language`.
- [ ] **Step 2:** `bun test` falha.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4: Verificar.**
  - `bun test` e `cargo test -p linea --features control` passam.
  - `bun run build && bun scripts/snapshots.ts <pasta>` na máquina Linux de testes (Chrome headless, sem janela) passa a conferência de geometria (`check.ts`) da fixture `playing2col-notice-approx`, e eu leio o PNG dela.
  - **Capturas sob Xvfb** (`LINEA_SHOT`, com a fonte falsa e o tradutor falso), nos modos Coluna, Wide e Barra, com uma letra `ko` e uma `ja`. Eu as leio e meço antes de mandar: linha auxiliar sob a dona, sem sobrepor a próxima, e nenhuma na Barra.
- [ ] **Step 5:** commit `feat(ui): romanização e tradução sob a linha, fora da Barra`.

### Task 8: CLI, e2e em background, modelo real e documentação

**Files:**
- **Create:**
  - `tests/e2e/aux-lines.e2e.test.ts`: tradutor falso, romanização real. Só roda com `LINEA_TRANSLATE_FAKE=1`; sem a variável, pula. Roda numa instância própria do app, como o `sync.e2e` (`tests/e2e/sync.e2e.test.ts:5-10`), porque precisa do LRCLIB falso, que o app lê uma vez na partida (`app_state.rs:41-49`); a instância do job `app-linux` usa os provedores reais e nunca liga o tradutor falso;
  - `tests/e2e/translate.e2e.test.ts`: modelo real, só com `LINEA_E2E_TRANSLATE=1`; sem a variável, pula; com ela, falta de modelo ou de runtime reprova;
  - `tests/media/fixtures/sync-fixture-es.{m4a,lrc}`: o fixture da sincronia falado em espanhol, gerado pelo `make-sync-fixture.sh es` e versionado como o inglês. Com destino `En`, a `route` manda o `es` ao Qwen, e é o único jeito de pôr o Qwen e o CrispASR na mesma faixa (Review Focus 4);
  - `scripts/headless/provision-translate-runtime.sh`: o espelho do `provision-sync-runtime.sh`. Baixa o Qwen, os dois Opus-MT e o `llama-server` para `LINEA_E2E_RUNTIME_DIR` com o exemplo `translate` da Task 5, antes de o app subir e cronometrado à parte, para o download não entrar no prazo do teste.
- **Modify:**
  - `tools/{linea-ctl.ts,linea-ctl.test.ts}`: os subcomandos `aux --romanize on|off --translate on|off --target pt|en|system` (o `system` vai como `"target":"system"`) e `translate-fake --hold on|off`;
  - `scripts/fixtures/make-sync-fixture.sh`: ganha um argumento de língua, `en` (padrão, o de hoje, sem mudar os arquivos) ou `es`. O `es` usa `espeak-ng -v es` e 8 frases inventadas em espanhol, com os mesmos tempos e o mesmo limite de 3,5 s por frase (`MAX_CLIP_MS`), e grava `sync-fixture-es.{m4a,lrc}`;
  - `scripts/headless/run-linux.sh`:
    - cria um `LINEA_CONFIG_DIR` novo (`mktemp -d`) e o apaga no `on_exit`, como já faz com o `LINEA_CACHE_DIR` (`run-linux.sh:27-41`). Hoje ele não isola a configuração, e a rota `aux` gravaria o `aux-lines.json` de verdade da máquina;
    - repassa `LINEA_TRANSLATE_FAKE` e `LINEA_E2E_TRANSLATE`;
    - hoje o `LINEA_E2E_RUNTIME_DIR` sempre dispara o `provision-sync-runtime.sh` (`run-linux.sh:42-47`). Passa a dispará-lo só com `LINEA_E2E_SYNC=1`, e o `provision-translate-runtime.sh` só com `LINEA_E2E_TRANSLATE=1`; os links de `models/` e `bin/` continuam para os dois;
  - `tests/media/lrclib-fake.ts`: passa a aceitar uma lista de faixas (`startLrclibFake(port, tracks: FakeLyrics[])`), porque hoje conhece uma só (`lrclib-fake.ts:14-44`). O `sync.e2e` passa a lista de uma faixa;
  - `tests/e2e/sync.e2e.test.ts`: lê `LINEA_SYNC_FIXTURE` (`en`, o padrão, ou `es`) para escolher o par `sync-fixture[-es].{m4a,lrc}`. Hoje o caminho está fixo em dois lugares: em `AUDIO` e `LRC` (`sync.e2e.test.ts:27-28`) e no `countAnchors` (`sync.e2e.test.ts:68`), que passa `sync-fixture.lrc` ao exemplo `anchors`. Os dois passam a vir de uma constante só, `LRC_FILE` (e `AUDIO` ao lado dela), escolhida pela variável; os tempos e as asserções não mudam, porque o fixture espanhol tem os mesmos tempos. O `run-linux.sh` repassa a variável;
  - `.github/workflows/ci.yml`: no job `app-linux`, um passo a mais depois do e2e de hoje, com o LRCLIB falso na porta 17910: `LINEA_E2E=1 LINEA_TRANSLATE_FAKE=1 LINEA_LRCLIB_URL=http://127.0.0.1:17910 LINEA_NETEASE_URL=http://127.0.0.1:17910 sh scripts/headless/run-linux.sh "bun test tests/e2e/aux-lines.e2e.test.ts"`;
  - `AGENTS.md`: uma seção "Translation runtime", no espelho de "Speech runtime" (modelos, revisões, runtime por plataforma, regra de rota, como rodar cada e2e);
  - `docs/heranca.md`: os módulos novos e os números;
  - `THIRD_PARTY.md`: as licenças das Global Constraints;
  - `docs/spikes/sync-gate/results/translation.md`: os números do e2e real.

- [ ] **Step 1: Testes que falham:**
  - `aux-lines.e2e.test.ts`, com a fonte falsa, `LINEA_TRANSLATE_FAKE=1` e três faixas do LRCLIB falso (uma `ko`, uma `ja` e uma `zh`, com frases inventadas). Todo teste que liga a tradução passa `--target` explícito, para o resultado não depender do idioma da máquina:
    - `romanization_appears_with_the_lyrics`: depois do `wait --state found` (o `wait` do `linea-ctl` só olha o `lyrics.status`, `tools/linea-ctl.ts:113-129`), o primeiro `state` já traz `romanization`;
    - `translation_arrives_from_the_current_line`: `fake` na posição da linha 6; o primeiro `Lines` contém a linha 6;
    - `turning_translation_off_clears_it`;
    - `the_dom_shows_aux_under_the_line_and_none_in_the_bar`: pelo `eval`, o `getBoundingClientRect` de cada `[data-aux]` fica abaixo do texto da linha dona; na Barra não há `[data-aux]`;
    - `the_notice_never_covers_the_window_controls`: usa só a faixa `zh`, que nenhum outro teste traduz. Os testes dividem uma instância e um `LINEA_CACHE_DIR`, e um par (letra, destino) já traduzido responde do cache com `Status(Done)` sem chamar o `prepare`, então a trava nunca seria alcançada. `translate-fake --hold on`, depois `aux --translate on --target pt`; o teste consulta o `state()` em laço, a cada 250 ms e com prazo de 10 s, até ver `translation.status` `preparing` com `percent` 50, como o `sync.e2e` faz com o `lyrics.sync` (`sync.e2e.test.ts:111-118`); o `wait` do `linea-ctl` não serve, porque só olha o `lyrics.status`. Então, pelo `eval`, a segunda pílula do `SyncPill` (o aviso) existe e o retângulo dela não cruza o do `[data-regular-chrome]`, a barra do topo com os controles da janela. Depois `translate-fake --hold off`, e o mesmo laço espera o status sair de `preparing`; aí o aviso não está mais no DOM. A trava é solta também num `finally`, para uma falha não deixar os testes seguintes presos em `preparing`. O caso com o selo de tempo aproximado fica no rig (Task 7), porque o app ao vivo nunca mostra o selo;
    - `the_aux_prefs_live_in_the_test_config_dir`: depois do `aux`, o `aux-lines.json` existe no `LINEA_CONFIG_DIR` do teste;
    - `the_next_track_never_shows_the_previous_translation`: troca da faixa `ko` para a `ja`.
  - `translate.e2e.test.ts`, na máquina Linux de testes, com `LINEA_E2E_RUNTIME_DIR` e o LRCLIB falso com três faixas (a do fixture inglês da sincronia, a do fixture espanhol e uma `ko` inventada), numa instância própria, como o `sync.e2e`. Cada teste passa `--target` explícito:
    - `real_translation_reaches_done`: com `aux --translate on --target pt`, as três letras chegam a `done`, com o tempo do 1º `Lines` impresso. Cobre os três motores: `en` no `OpusEnPt`, `es` no `OpusItcPt` (ou no Qwen, se a Task 1 tiver mandado o ES→PT para lá, decisão 5) e `ko` no Qwen;
    - `sync_is_not_delayed_by_translation`: com `LINEA_E2E_SYNC=1` também, `aux --translate on --target en` e a faixa espanhola com `fake --audio sync-fixture-es.m4a`. O `es` com destino `En` vai ao Qwen, então o `llama-server` e o CrispASR disputam a GPU na mesma faixa. O laço de `state()` que o `sync.e2e` já usa para o `corrected` (`sync.e2e.test.ts:111-118`) também anota o `translation.status`, e o teste confere que ele passou por `translating` antes do `corrected` (a disputa aconteceu) e que o `corrected` chega dentro dos 60 s do `sync.e2e`. O tempo de `found` a `corrected` vai para o `translation.md`, ao lado do da mesma faixa sem tradução (Step 4).
  - `linea-ctl.test.ts`: o pedido do `aux`.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4: Verificar.**
  - Na máquina Linux de testes, com o `run-linux.sh`:
    - os e2e de hoje continuam verdes, o `sync.e2e` incluído (com a lista de uma faixa);
    - `aux-lines.e2e.test.ts` passa 7/7;
    - antes do `translate.e2e`, a faixa espanhola sozinha, sem tradução, chega a `corrected` dentro dos 60 s (o `sync.e2e` com `LINEA_SYNC_FIXTURE=es`, uma variável só de teste que troca o par de arquivos), e o tempo é registrado;
    - `translate.e2e.test.ts` passa 2/2.
  - No CI: o `app-linux` (com o passo novo) e o `release-guard` verdes.
- [ ] **Step 5: Mandar ao dono:**
  - as capturas da Task 7, já lidas e medidas;
  - as amostras de romanização (Task 3) e de tradução (Task 1), fora do git.

  Ele julga a beleza e a qualidade; o merge espera o OK dele (spec 7.4).
- [ ] **Step 6:** commit `test(aux): romanização e tradução em background; modelo real; docs`.

---

## A romanização, como ficou (2026-12-25)

Feita antes da tradução, em um PR só dela: a Task 1 no Step 6, a Task 3, e das Tasks 4, 7 e 8 a parte da romanização. O texto acima foi corrigido onde o código de hoje o contradiz; os números de linha e os nomes `PlayingTwoCol`, `DockBar` e `PlayerLyrics` são de antes do redesenho (hoje `src/lib/Playing.svelte`, para todas as formas).

- **Nomes:** nenhum arquivo se chama `aux.*`. O Windows reserva `aux` com qualquer extensão, e um checkout ou uma gravação com esse nome falha lá. Por isso `aux-lines.json`, `auxLines.ts`, `playback/auxiliary.rs`. `aux_settings.rs`, a rota `aux` e o subcomando `aux` podem.
- **Dicionário japonês (Step 6):** o IPADIC embutido pelo Lindera como ele vem pesa 47,5 MB e reprovaria. Só com o que a leitura usa (a classe e a leitura de cada palavra), e comprimido, são 7,3 MB. Com a romanização inteira, o app de release passa de 17,4 para 25,4 MB (+8,0 MB, Linux), e usa ~23 MB de RAM a mais depois da primeira letra japonesa. `scripts/dictionaries/make-ipadic.sh` o refaz.
- **Chinês (Step 6):** o crate `pinyin` por caractere e a lista `phrases.txt` (188 KB, de `scripts/dictionaries/make-pinyin.ts`; só em simplificado, porque a linha é simplificada antes da busca), pelo maior casamento. O `jieba-rs` não entrou: com ele o acerto sobe 0,1 a 0,2 ponto. A lista grande do mesmo projeto subiria 1,5 ponto, mas junta dados de licenças que não cabem aqui (CC-CEDICT e zdic).
- **Tempo:** 25 linhas japonesas, 52 ms na primeira letra e 0,2 ms depois; 20 chinesas, 2,2 ms e 0,04 ms; 15 coreanas, 0,05 ms (release, Linux).
- **Estado:** `LyricsState.romanization`, por id da linha, calculada antes do lock nos dois caminhos que põem a letra (o laço e o "Tentar de novo"). Ligada no meio da faixa, o `tick` lê a letra que ainda não foi lida: ele olha o estado (`Reading::Unread`), e não há marca de "pendente". A tradução entra ao lado, em `AuxPrefs`, `AuxChange`, `LyricsState` e `auxLines`.
- **Preferência:** `AuxStore` guarda e grava; `set_aux` é o único caminho (bandeja e CLI). Não há `get_aux` nem `set_aux` para a página: ela só recebe o estado.
- **Fonte:** a Inter do app não tinha as vogais com tom do pinyin; `public/fonts/inter-variable-pinyin.woff2` (3,6 KB) tem as 18 que faltavam, da mesma versão. `scripts/fonts/make-inter-pinyin.sh` a refaz, byte a byte.
- **Limites:** o ㄴ que o coreano insere em palavras compostas só entra nas de 잎 (꽃잎); 得 no sentido de "ter de" (děi) sai "de"; um nome próprio japonês sai pela leitura mais comum do dicionário.

## A tradução no app, como ficou (2026-12-25)

- **Quem inicia:** só o `tick` do hub, com a letra já no estado. O `set_aux_prefs` anota a escolha e derruba a sessão que não serve mais. Cada sessão tem número, e um evento só pousa se for da atual; por isso a tradução de uma faixa nunca aparece em outra.
- **Preferência:** `aux-lines.json` guarda `romanize`, `translate` e `translationTarget` (`null` = idioma do sistema). A bandeja tem "Romanização", "Tradução" e o submenu "Traduzir para", que só fica ativo com a tradução ligada.
- **O aviso** é uma segunda pílula ao lado da da sincronia (`Pills.svelte`, o antigo `SyncPill.svelte`), pela regra do dono de 2026-12-17 para a da sincronia: o texto é curto ("Preparando tradução", "Traduzindo"), e o passo e a porcentagem ficam no rótulo e no anel. Um motor que não pôde ser preparado é dito uma vez, por 4 s, com o motivo no rótulo. Letra já no idioma da pessoa, ou em língua que nenhum motor conhece, não diz nada.
- **`LINEA_TRANSLATE_FAKE`** aceita também um arquivo JSON com o que dizer para cada linha, para as capturas terem frases de verdade (`tests/media/fixtures/translations-pt.json`).
- **O e2e** é `tests/e2e/translation.e2e.test.ts`, na mesma instância do app e no mesmo passo do CI que os outros: desligada por padrão, a tradução não muda nada neles.
- **Tamanho:** com o tradutor, o executável do Linux passa de 19,3 para 22,4 MB (sem LTO), e a única biblioteca a mais é a `libstdc++`.
- **O que o `llama-server` lê do sistema no Linux** (`libgomp`, `libssl` e `libcrypto`): o `.deb` as pede, e o AppImage as leva em `usr/lib/Linea/translator/`, com os avisos (`stage-linux.sh`). Ficam numa pasta só delas, dada só a esse processo: ele também carrega o driver de vídeo do sistema, que não pode receber as outras bibliotecas do AppImage. O CrispASR traz as suas. O contêiner limpo do `packages.yml` liga a tradução em cada pacote, com o `llama-server` de verdade e um modelo de 1 MB no lugar do Qwen, e confere de onde vieram as três (`tests/e2e/translator-ends.e2e.test.ts`).
- **Memória, uma regra só** (`linea_runtime::WhileUsed`; revê a decisão 6, que deixava o `llama-server` residente até o app fechar): um motor, seja o `llama-server` ou um Opus-MT, está na memória só enquanto alguma letra precisa dele.
  - Desligar a tradução o encerra na hora.
  - Sem nenhum lote por **5 minutos**, ele encerra sozinho. A partida custa de 2 a 10 s, e uma letra inteira fica pronta no primeiro minuto da música; quem ouve uma música atrás da outra só pede o motor de novo no fim da que está tocando. Os 5 minutos são mais do que o resto de quase qualquer música, então nesse uso ele parte uma vez só. Com um tempo menor do que uma música (1 ou 2 minutos), partiria de novo a cada faixa, e a primeira linha de cada uma esperaria a partida.
  - Sair do app, ou o app cair, leva o processo junto (`linea-proc`).
  - Testes: `while_used.rs`, `the_server_ends_as_the_translation_is_turned_off_or_after_a_while_with_nothing_to_say` e, com o app inteiro, `tests/e2e/translator-ends.e2e.test.ts` (desligar, sair e matar o app).
- **A sincronia não espera nem o lote que já corre** (`linea_runtime::Accelerator`). Um trecho de áudio é atendido na hora, e nenhum lote começa enquanto há um trecho correndo. O que o tradutor já estava fazendo depende de a pessoa ainda esperar os primeiros tempos da faixa:
  - **Até eles chegarem**, o `llama-server` fica suspenso enquanto o trecho corre, na partida ou no meio de um lote (`linea_proc::Pause`: `SIGSTOP` e `SIGCONT` no Unix; no Windows, `NtSuspendProcess` e `NtResumeProcess`, porque o teto de processador do job, a via documentada, deixava o processo andar). A partida é o caso que importa: sem a pausa, a correção levava 10 s ao lado dela; com a pausa leva 1,3 s, o mesmo que sem tradução.
  - **Vale para os 3 primeiros trechos**, no máximo. Quase sempre o primeiro já corrige; numa faixa que o áudio nunca corrige, ou numa letra sem tempos, que precisa de metade das linhas ouvidas, a tradução não pode esperar a música inteira ser ouvida (uns 16 trechos).
  - **Depois**, o lote segue ao lado do trecho com prioridade baixa (`nice` 19 no Unix, `BELOW_NORMAL` no Windows).
  - **O Opus-MT**, dentro do processo, não tem como ser suspenso, nem precisa: a sincronia não atrasa ao lado dele (medido).
- **Windows sem o Visual C++:** o app abre e mostra as letras, como antes da tradução. O `linea.exe` só carrega a `VCOMP140.dll` quando um Opus-MT é usado (`/DELAYLOAD`), depois de conferir que ela existe; sem ela, a pílula diz `windows-runtime` antes de qualquer download. O mesmo vale para quem recebe a tradução por atualização automática, que não instala o `vc_redist` (não pede administrador). O `verify-windows.ps1` lê a tabela de imports e, com a DLL retirada, atualiza o app como o updater faz (`/P /UPDATE`) e o abre.
- **Resposta que não vale:** cortada (`finish_reason` diferente de `stop`), sem JSON ou com outro número de linhas é erro do lote inteiro: nada dela aparece, entra na conversa ou vai para o cache, e a letra é traduzida de novo na próxima vez. Uma linha comprida demais para a original (repetição) perde só ela, também sem cache. A resposta tem lugar reservado no contexto de 4096 antes da conversa anterior.
- **Qual linha vai primeiro:** a sessão sabe a cada lote qual é a linha cantada, e o próximo lote começa nela. Com 1 linha por lote (o Qwen só na CPU), ele mira a linha que virá logo depois de a tradução ficar pronta: à frente da cantada, tantas linhas quantas passaram durante o último lote, e mais uma. Mirando a cantada, uma máquina mais lenta do que a música entregaria todas atrasadas; assim, ela pula algumas e entrega as outras na hora. As puladas vêm depois.
- **Pular a música:** o próximo lote é o de lá. O original e a romanização aparecem na hora; a tradução, quando o lote de lá volta.

## Decisões do dono

Todas decididas pelo dono em 2026-12-14. Duas situações voltam a ele, com os números: o dicionário japonês acima de 25 MB (decisão 3) e um critério do portão sem nenhum caminho que passe dentro das regras do plano (Task 1, Step 7).

1. **Beta.** Decidida pelo dono em 2026-12-14.
   - A romanização e a tradução entram no beta, sem condição. O item 8.6 da spec fica superado.
   - O portão da Task 1 continua medindo. Um critério reprovado (tempo, RAM, Metal, tamanho) não tira a tradução do beta: vira trabalho para fazê-lo passar, trocando o motor, o lote ou o modelo dentro das regras do plano (Task 1, Step 7).
   - Se não houver caminho, o problema volta ao dono com os números.
2. **Romanização: línguas e estilo.** Decidida pelo dono em 2026-12-14.
   - Só `ja`, `zh` e `ko` (spec 4.6), pela regra por escrita do trecho das Global Constraints.
   - Japonês: Hepburn sem mácron, com as partículas faladas ("kyou wa").
   - Chinês: pinyin com tom. O segmentador por palavra (`jieba-rs` ou o próprio `pinyin`, Task 1, Step 6) entra se custar ≤ ~10 MB; acima disso, fica o pinyin caractere a caractere, com o limite declarado nas Global Constraints.
   - Coreano: romanização revisada com as regras de som.
3. **Dicionário japonês.** Decidida pelo dono em 2026-12-14.
   - O IPADIC vai embutido no binário (`lindera`), e a romanização fica pura e síncrona no `linea-core`, chegando junto com a letra.
   - **Volta ao dono:** se a Task 1 medir mais de 25 MB a mais no executável, com o número.
4. **Destino da tradução.** Decidida pelo dono em 2026-12-14.
   - O idioma do sistema pela regra que já existe (`pt*` → português, o resto → inglês), trocável pelo submenu "Traduzir para" da bandeja (sistema, português, inglês), que grava a preferência `translation_target` do `aux-lines.json`.
   - Para inglês, o Qwen traduz todas as línguas.
   - As 8 línguas fora do objetivo 4 (`ar de el fr it nl pl vi`) vão ao Qwen também no destino PT.
5. **Modelos.** Decidida pelo dono em 2026-12-14.
   - Opus-MT en-pt e itc-itc (~220–240 MB cada, baixados só para EN ou ES com destino PT) e Qwen3 4B Q4_K_M (2,4 GB, para o resto). O Qwen passa do "~1 GB por modelo" da spec 4.7, escrito para o ASR; a spec 4.6 já o aceitou.
   - Sem conversão CT2 publicada e fixável, a conversão sai como asset de uma release do repo (um `.tar.gz` por modelo), com a atribuição da licença.
   - Se a amostra ES→PT da Task 1 sair em pt-PT (caso o `itc-itc` só tenha `>>por<<`), o ES→PT vai ao Qwen.
6. **Só CPU e RAM.** Decidida pelo dono em 2026-12-14.
   - A máquina só com CPU traduz mesmo assim, lote a lote a partir da linha atual, com o aviso de progresso e o cache em disco.
   - O `llama-server` fica residente como o servidor de ASR (revisto em 2026-12-25: só enquanto uma letra precisa dele; ver "A tradução no app, como ficou"), com teto de 5 GB de pico junto com o CrispASR (`-c 4096`; Task 1, Step 7).
7. **Padrões.** Decidida pelo dono em 2026-12-14.
   - Romanização ligada.
   - Tradução desligada até a pessoa ligar; o download só começa aí.
8. **Controles e aparência.** Decidida pelo dono em 2026-12-14.
   - Na bandeja: dois itens com marca ("Romanização" e "Tradução") e o submenu "Traduzir para". Sem tela nova no beta.
   - Romanização e tradução empilhadas sob a original, em 0,72× da fonte.
   - Nada na Barra.
9. **Mac do dono.** Decidida pelo dono em 2026-12-14.
   - O Metal e o pico de RSS são provados no CI (`macos-15`, Task 1, Steps 2 e 5).
   - Uma rodada no Mac do dono, só para os tempos do 1º lote e da letra inteira e o pico de RSS com o CrispASR junto, com binários do CI, sem cargo no Mac, sem janela e sem som, no horário que ele escolher.

## Não verificado pelo autor do plano

- **Crates:**
  - o `ct2rs` (existência, licença, versão, nomes das features e se compila nos três SOs só com bibliotecas do sistema);
  - a API do Lindera para ler o campo de leitura do IPADIC e o tamanho dele embutido;
  - o crate `pinyin` (licença e cobertura dos Han tradicionais) e o `jieba-rs`.
- **llama.cpp:**
  - se há build oficial macOS arm64 numa release (a revisão do Neon diz que sim);
  - a estrutura interna dos arquivos da release;
  - o formato do log Vulkan e da linha de "pronto" do `llama-server`, e as DLLs do build Windows;
  - o `response_format` com `json_schema` em `/v1/chat/completions`.
- **Fixture espanhol:** se a voz `es` do `espeak-ng` é transcrita bem o bastante para a sincronia chegar a `corrected` (o fixture inglês chega; o espanhol nunca rodou). A Task 8, Step 4, confere antes do `translate.e2e`. Se não chegar, a medida escolhe uma vez outra voz não inglesa do `espeak-ng` que também vá ao Qwen com destino `En` (francês ou alemão), e a escolha fica registrada no `translation.md`. É uma escolha de fixture, não uma cadeia de tentativa no app.
- **Opus-MT:**
  - a licença (CC-BY-4.0, de memória e pela revisão do Neon);
  - o token de destino do `itc-itc` (`>>por<<`, pela revisão do Neon);
  - conversões CT2 publicadas.

A Task 1 confere todos esses pontos antes de qualquer código de produto. (A dúvida sobre o Metal nos runners macOS saiu desta lista: o `asr.yml` já o prova.)
