# Fase 1, plano 6: romanização e tradução da letra

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

> **A tradução mudou em 2026-12-26.** O dono decidiu que ela é feita pela internet, por um servidor do Linea que chama o Claude Haiku 5.5. O motor local (Qwen3, Opus-MT, `llama-server`, CTranslate2) saiu inteiro do código. Este plano descreve o que vale hoje; o texto das tasks do motor local está no histórico do git deste arquivo, e as medições dele em `docs/spikes/sync-gate/results/translation.md`.

**Goal:** sob cada linha da letra aparecem, quando fazem sentido, a romanização (japonês, chinês e coreano) e a tradução para o português. A romanização é local, determinística e igual nas três plataformas. A tradução vem de um servidor do Linea, que recebe só qual é a letra, nunca um texto. Nenhuma das duas atrasa a letra (< 3 s) nem a sincronia por áudio.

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
- **Tradução, no servidor (`server/translate/`, um Cloudflare Worker em TypeScript):** recebe a fonte da letra, o número dela lá e o idioma; busca a letra ele mesmo; pede a tradução ao Claude Haiku 5.5; guarda e devolve só as traduções, cada uma pela chave do verso. Está em "A tradução pela internet".
- **Tradução, no app (`crates/linea-translate`):** faz esse pedido, casa a resposta com as linhas e guarda no disco. Quem decide quando pedir é o hub (`crates/linea-core/src/playback/translation.rs`).
- **Estado:** a romanização e a tradução ficam em campos paralelos do `LyricsState`, indexados pelo id da linha. O texto das linhas não muda: a tradução fica fora do `LyricLine`, porque o `sameLines` de `src/lib/state.ts:78-87` só compara id, texto, tempo e palavras. Os ids sobrevivem aos `Times` da sincronia, porque o `with_times` clona o documento original e só troca os tempos (`crates/linea-core/src/playback/sync.rs:72`).
- **UI:** a linha auxiliar fica sob a original em uma coluna e em duas, com a capa ou com o clipe ao lado, e não aparece na Barra nem na faixa sobre o vídeo do navegador, que são uma linha só. Uma árvore só desenha as formas (`src/lib/Playing.svelte`), e a lista da letra é o `LyricLines.svelte`, com a prop `aux: Record<string, string[]>` (a romanização e depois a tradução; os números moram no `AUX` de `src/lib/look.ts`). Quem a monta do `state` é o `auxLines` de `src/lib/auxLines.ts`.

**Tech Stack:** Rust (tokio, reqwest, serde, `lindera` com IPADIC, `pinyin`), Cloudflare Workers com Durable Objects, TypeScript com o SDK oficial da Anthropic, Vitest no runtime da Cloudflare, Svelte 5 e bun para o e2e.

**Spec:** `docs/specs/2026-12-05-linea-revival-design.md`.
- **Escopo:** 2, item 7; 4.6; 7.2, item 6.
- **Também valem:**
  - 2, objetivo 1 (< 3 s);
  - 3 (licenças, Mac de 16 GB);
  - 4.1 (landing: "acrescentar tradução e romanização", que fica para o plano 9);
  - 4.4 (sincronia, que tem prioridade);
  - 5.1, item 7;
  - 7.3 (uma fonte dona por decisão);
  - 7.4 (teste em background);
  - 8, itens 6 e 17.

**Números:** `docs/spikes/sync-gate/results/translation.md`. Em 324 versos de KO, JA e ZH, com dois avaliadores às cegas (2026-12-26), a fração de versos certos foi: Claude Haiku 5.5, 97 e 98 %; Gemma E4B, 89 e 92 %; E2B, 82 e 83 %; Qwen, 69 e 72 %; o modelo do macOS, 66 e 66 %. Os três do meio rodariam na máquina da pessoa, com gigabytes de memória.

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

## Andamento (2026-12-26)

- **Romanização:** feita e na `main` ("A romanização, como ficou").
- **Tradução:** feita na branch `feat/traducao` (PR #29), que entra depois da 0.1.0. Falta publicar o servidor (`docs/servidor-da-traducao.md`), pôr o endereço dele no app e medir o que só se mede com a chave ("O que falta medir").
- O número da letra no catálogo, de que a tradução precisa, entrou antes, num PR só dele (#42), para o cache da 0.1.0 já nascer com ele.
- **`aux` é um nome reservado no Windows, com qualquer extensão**: nenhum arquivo pode se chamar `aux.*`. Rotas, tipos e funções podem.

## Conflito na spec: dentro ou fora do beta

- **Dentro:**
  - 2, objetivo 7: tradução e romanização da letra. [dono];
  - 4.1: a landing ganha "acrescentar tradução e romanização";
  - 4.6, marcada [dono];
  - 7.2: a ordem dos planos tem a romanização e a tradução como item 6.
- **Fora:**
  - 8, item 6: "Tradução e romanização fora do beta", uma chamada do autor que o dono ainda não confirmou;
  - 5.1, item 7: a tradução "não é critério de aprovação da retomada".

**Resolvido pelo dono em 2026-12-14 (decisão 1):** a romanização e a tradução entram no beta, sem condição. O item 8.6 da spec fica superado. Em 2026-12-25 ele decidiu que a 0.1.0 sai sem a tradução, que entra na versão seguinte.

## Global Constraints

- **Letra nunca vem do modelo** (AGENTS.md, regra 2; spec 8, item 17):
  - a tradução só traduz linhas que já existem;
  - nenhuma tradução pronta das fontes (LRCLIB, NetEase) entra no caminho;
  - o ASR não participa.
- **Uma fonte dona por decisão, com regra testada** (AGENTS.md, regra 1):
  - **língua da letra:** `linea_core::lang::language_of`;
  - **romanizador:** a escrita do trecho, e para o Han a língua do documento:
    - Hangul → romanização revisada, em qualquer documento;
    - kana → japonês, em qualquer documento;
    - Han → japonês num documento `ja`, pinyin num `zh`. Num documento de outra língua, o Han fica como está.

    Assim um K-pop com uma palavra em katakana continua com o Hangul romanizado, e num documento `ja` um Han nunca vira pinyin;
  - **línguas traduzidas:** uma tabela só, `server/translate/languages.json`, que o servidor e o app leem. Hoje são as sete medidas (`ko ja zh en es fr vi`), para o português;
  - **qual verso:** a chave do verso (`keyOf` e `key_of`), com um arquivo de casos que prende os dois lados.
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
- **Tradução** (spec 4.6): as condições do dono e como cada uma é garantida estão em "A tradução pela internet".
- **Prioridade da letra e da sincronia:**
  - a romanização e a tradução nunca seguram o lock do hub enquanto trabalham;
  - a letra aparece sem esperar por elas;
  - a tradução só começa depois de a letra aparecer, e nada dela roda na máquina da pessoa.
- **Troca de faixa:** a sessão de tradução e a romanização de uma faixa morrem com o epoch dela, como a sincronia (`land_sync`, `crates/linea-core/src/playback/hub.rs:351`). Um resultado atrasado nunca aparece na faixa seguinte.
- **Preferências da romanização e da tradução: um arquivo e um dono próprios**, separados das `Settings` da janela.
  - **Por quê:** a UI grava as `Settings` inteiras a partir de uma cópia lida uma vez na abertura. O `dock()` grava sem espalhar o resto (`src/App.svelte`), e o `expand()` e o `onResize` do `onMount` espalham a cópia velha. Se as preferências morassem no `settings.json`, encolher, expandir ou redimensionar a janela depois de ligar a tradução pela bandeja ou pela CLI apagaria a escolha.
  - **Onde:** `AuxSettings` em `src-tauri/src/aux_settings.rs`, gravado em `$LINEA_CONFIG_DIR/aux-lines.json` com a mesma gravação atômica de `settings.rs:31`. Tem `Default` escrito à mão, porque um `#[derive(Default)]` daria `romanize: false`:
    - `romanize: bool` (padrão `true`);
    - `translate: bool` (padrão `false`: ligar é o que autoriza o pedido ao servidor).
  - **Quem grava:** só o Rust, pela função `set_aux(context: &AppContext, change: AuxChange)`. Ela aplica uma mudança **parcial** sobre o arquivo atual, grava e entrega as preferências ao hub com `set_aux_prefs`. A bandeja e a rota da CLI chamam a mesma função. A UI só lê o estado, e o `App.svelte` nunca grava as preferências.
    - `AuxChange { romanize: Option<bool>, translate: Option<bool> }`. Campo ausente não muda nada.
  - **Sem runtime do tokio fora do `tick`:** o `set_aux` roda em threads sem runtime. O servidor de controle é um `std::thread::spawn` com `tiny_http` (`src-tauri/src/control/server.rs:118`), e o menu da bandeja é um callback síncrono (`window.rs:34-38`). Ali um `tokio::spawn` ou `spawn_blocking` entra em pânico. Por isso:
    - o `set_aux_prefs` só **anota** as preferências sob o lock e já limpa o que foi desligado (derrubar o receptor e pôr o campo em `None` não precisa de runtime);
    - quem inicia trabalho (o `spawn_blocking` da romanização, o provedor da tradução) é o `tick`, que já roda dentro do runtime do Tauri a cada 250 ms (`app_state.rs:162-171`). É o mesmo caminho do `start_pending_sync`, que o `tick` já chama para a sincronia pendente (`hub.rs:189`);
    - o custo é até um tick (250 ms) entre o clique e o início da tradução. Entrar no runtime dentro do `set_aux` (`handle().enter()`) também funcionaria, mas deixaria o hub dependente de quem o chama ter um runtime à mão; com o `tick` dono do trabalho, nenhum chamador precisa saber disso.
  - Os padrões são a decisão 7 do dono.
- **Seams de teste** (só no build `control`; o `release-guard` confere que nenhum aparece no binário de release):
  - `LINEA_TRANSLATE_URL`: onde está o servidor da tradução. Um build `control` nunca pergunta ao de verdade: sem ela, não há tradução;
  - a rota `POST /__linea_control/aux`, que chama o mesmo `set_aux` da bandeja.
- **Testes:**
  - nenhum toca som nem abre janela na máquina de quem desenvolve;
  - cargo, bun e o e2e rodam na máquina Linux de testes ou no CI, nunca no Mac do dono;
  - o `run-linux.sh` passa a criar um `LINEA_CONFIG_DIR` novo por execução (`mktemp -d`, apagado no `on_exit`), para nenhum e2e mexer nas configurações da máquina;
  - o e2e da tradução usa um servidor falso local (`tests/media/translate-fake.ts`), que confere que o pedido traz só a fonte, o número e o idioma;
  - o servidor tem os testes dele, no runtime da própria Cloudflare, com a Anthropic, a LRCLIB e o NetEase falsos (`server/translate/tests/`).
- **Fixtures sem letra protegida:** os testes de ouro usam frases inventadas ou de domínio público, nunca versos de música. As amostras de qualidade para o dono ficam fora do git, como em `translation.md:4`.
- **Licenças:** o `THIRD_PARTY.md` reproduz as do Lindera (MIT), do IPADIC (aviso NAIST e ICOT) e do crate `pinyin` (MIT). A tradução não põe nada de terceiros no app.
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
   - Testes `latin_segments_pass_through`, `a_latin_only_line_has_no_romanization` (Task 3); no servidor, a tradução igual ao verso não é guardada.
3. **Troca de faixa no meio do pedido.** Nada da faixa anterior aparece na seguinte.
4. **Um verso no lugar do vizinho.** O app e o servidor cortam a letra cada um do seu jeito. A resposta vem pela chave do verso; o que não casa fica sem tradução.
5. **Uma letra que dá ordens à IA.** Qualquer pessoa cadastra letra na LRCLIB. A resposta só vale com todos os versos e nenhum a mais, cada um com tamanho, escrita e conteúdo de verso.
6. **O teto furado por pedidos simultâneos**, ou por uma chamada que caiu no meio. O pior custo é reservado antes, num objeto só, e só volta o que se sabe que não foi gasto.
7. **Ligar ou desligar no meio da música.** Ligar pede a tradução da letra que está na tela. Desligar limpa o campo na hora.

---

> As Tasks 1, 2, 5 e 6 (portão, `linea-runtime`, motores e sessão em lotes) eram do motor local e saíram com ele. As Tasks 4, 7 e 8 (hub, tela, controles e e2e) foram feitas; como ficaram está em "A romanização, como ficou" e "A tradução pela internet".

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
    - `a_polyphone_takes_its_most_common_reading`: documenta o limite declarado ("了" sozinho dá "le"). Com a lista de frases, a leitura certa é exigida nas palavras dela.
  - **Coreano:**
    - `korean_applies_the_sound_rules`, uma tabela de ouro com os exemplos das regras oficiais: "한국어" → "hangugeo" (ligação), "종로" → "jongno" (nasalização), "신라" → "silla" (lateralização), "좋고" → "joko" (aspiração), "너로" → "neoro" (ㄹ antes de vogal);
    - `korean_is_not_letter_by_letter`: "가득해" → "gadeukae", nunca "gadeughae".
  - **Trechos e linhas:**
    - `latin_segments_pass_through`: "사랑 love 해" mantém "love";
    - `a_latin_only_line_has_no_romanization`: dá `None`;
    - `instrumental_and_empty_lines_are_skipped` (por `romanize_lines`, que recebe só o texto; o hub já tira as instrumentais).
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

---

## A romanização, como ficou (2026-12-25)

Feita antes da tradução, em um PR só dela. O texto acima foi corrigido onde o código de hoje o contradiz; os números de linha e os nomes `PlayingTwoCol`, `DockBar` e `PlayerLyrics` são de antes do redesenho (hoje `src/lib/Playing.svelte`, para todas as formas).

- **Nomes:** nenhum arquivo se chama `aux.*`. O Windows reserva `aux` com qualquer extensão, e um checkout ou uma gravação com esse nome falha lá. Por isso `aux-lines.json`, `auxLines.ts`, `playback/auxiliary.rs`. `aux_settings.rs`, a rota `aux` e o subcomando `aux` podem.
- **Dicionário japonês:** o IPADIC embutido pelo Lindera como ele vem pesa 47,5 MB e reprovaria. Só com o que a leitura usa (a classe e a leitura de cada palavra), e comprimido, são 7,3 MB. Com a romanização inteira, o app de release passa de 17,4 para 25,4 MB (+8,0 MB, Linux), e usa ~23 MB de RAM a mais depois da primeira letra japonesa. `scripts/dictionaries/make-ipadic.sh` o refaz.
- **Chinês:** o crate `pinyin` por caractere e a lista `phrases.txt` (188 KB, de `scripts/dictionaries/make-pinyin.ts`; só em simplificado, porque a linha é simplificada antes da busca), pelo maior casamento. O `jieba-rs` não entrou: com ele o acerto sobe 0,1 a 0,2 ponto. A lista grande do mesmo projeto subiria 1,5 ponto, mas junta dados de licenças que não cabem aqui (CC-CEDICT e zdic).
- **Tempo:** 25 linhas japonesas, 52 ms na primeira letra e 0,2 ms depois; 20 chinesas, 2,2 ms e 0,04 ms; 15 coreanas, 0,05 ms (release, Linux).
- **Estado:** `LyricsState.romanization`, por id da linha, calculada antes do lock nos dois caminhos que põem a letra (o laço e o "Tentar de novo"). Ligada no meio da faixa, o `tick` lê a letra que ainda não foi lida: ele olha o estado (`Reading::Unread`), e não há marca de "pendente". A tradução entra ao lado, em `AuxPrefs`, `AuxChange`, `LyricsState` e `auxLines`.
- **Preferência:** `AuxStore` guarda e grava; `set_aux` é o único caminho (bandeja e CLI). Não há `get_aux` nem `set_aux` para a página: ela só recebe o estado.
- **Fonte:** a Inter do app não tinha as vogais com tom do pinyin; `public/fonts/inter-variable-pinyin.woff2` (3,6 KB) tem as 18 que faltavam, da mesma versão. `scripts/fonts/make-inter-pinyin.sh` a refaz, byte a byte.
- **Limites:** o ㄴ que o coreano insere em palavras compostas só entra nas de 잎 (꽃잎); 得 no sentido de "ter de" (děi) sai "de"; um nome próprio japonês sai pela leitura mais comum do dicionário.

## A tradução pela internet (2026-12-26)

**O caminho.** O app manda `{"source":"lrclib","id":123,"target":"pt"}`. O servidor busca a letra 123 na LRCLIB, corta em versos distintos, pede a tradução numa chamada só e devolve `{"lines":{"<chave do verso>":"<tradução>"}}`. A chave são 16 dígitos do sha256 das letras e números do verso. O app põe cada tradução sob todas as linhas com aquela chave.

**As condições do dono, e o que garante cada uma:**

| Condição | Como | Teste |
|---|---|---|
| O app nunca manda texto | O pedido só tem três campos. O servidor recusa qualquer outro, e os valores: duas fontes, um inteiro, um idioma da tabela | `contract.check.ts`; `linea-translate` `tests.rs`; `translation.e2e.test.ts` lê os corpos que o app mandou |
| O servidor busca a letra | Só pelo número (`/api/get/{id}`; no NetEase, o mesmo pedido do app). Nunca pela busca. Um 429 deixa a fonte em paz pelo tempo que ela pediu | `server.check.ts` |
| A chave só no servidor | Segredo do Worker. O app só conhece um endereço | Sem teste automático: o app não tem onde guardá-la nem código que a leia |
| Limite por conexão | 60 pedidos por minuto, e 40 músicas por dia que o servidor ainda não tem (`NEW_SONGS_A_DAY`, configuração do servidor). Só conta o que custou: ver "O que conta como música nova". Em IPv6, a conexão é a rede /56, a que um provedor dá a uma casa | `gate.check.ts`, `server.check.ts` |
| Teto de US$ 10 por mês | Um objeto só (`Gate`) reserva o pior custo antes da chamada e acerta depois pelo `usage`. O pior custo conta um token por byte enviado e o `max_tokens` inteiro. O que pode ter sido cobrado fica como gasto: a chamada que cai no meio e o erro 5xx que não seja 529. Uma chamada a menos de 5 minutos da virada do mês é reservada nos dois meses, e fica nos dois se terminar no novo | `gate.check.ts`, `server.check.ts` (12 músicas ao mesmo tempo com dinheiro para 2: duas saem, dez esperam), `model.check.ts` |
| Estourou, o resto segue | O que está guardado é servido antes de olhar o teto. No app, a letra fica sem tradução, sem aviso | `server.check.ts`, `translation.e2e.test.ts` |
| Uma vez para todos | Um objeto por letra (`Lyrics`): dois pedidos juntos esperam a mesma chamada, e quem sai no meio não a cancela | `server.check.ts` |
| Nada de quem pede | Sem log, sem rastreio, `Cache-Control: no-store`. O limite diário vive só na memória, por um hash com sal que se perde com ela. A letra guardada não sabe quem a pediu | `server.check.ts`; `wrangler.jsonc` |

**A letra é dado, não instrução.** Ela vai como JSON numerado, e a resposta só pode ser uma lista de números e textos (saída estruturada). O servidor só a aceita com exatamente os números pedidos. Um verso longo demais para o original, com letra de outra escrita ou com um link que a música não tem fica sem tradução; se são mais de um em quatro, ou se a soma passa do que a letra poderia dizer, nada é aceito nem guardado. Uma resposta recusada foi paga, e a letra descansa um dia antes de ser pedida de novo. Duas recusas na mesma versão do pedido, e ela fica com a tradução da versão anterior, se houver, ou sem nenhuma, para ninguém pagar por ela de novo. No máximo 250 versos distintos e 8.000 caracteres.

**O tamanho da tradução** saiu de 30 trechos de música de 18 versos (540 versos nas sete línguas), traduzidos pelo Haiku 5.5. A soma da tradução ficou entre 0,93 e 1,14 vez o original em inglês, espanhol e francês, até 1,41 em vietnamita, 3,3 em coreano e japonês e 5,5 em chinês; o verso mais longo teve 73 caracteres. Os limites:
- **por verso:** 45 caracteres, mais 4 por caractere chinês, japonês ou coreano e 2 por qualquer outro, até 300;
- **pela soma da letra:** 200, mais 7 e 2, até 10.000.

Nenhum dos 540 versos nem dos 30 trechos é recusado, e o verso mais apertado ainda tem 24 % de folga. A soma não depende dos 200 fixos, que pesam menos numa letra inteira do que num trecho de 18 versos: sem eles, a folga do trecho mais apertado ainda é de 24 %. Antes, uma letra falsa do tamanho máximo podia render 63 mil caracteres.

**O corte dos versos é o do app:** os créditos não são versos (a lista é uma só, `crates/linea-core/src/lyrics/credits.json`), a letra com tempo que só tem créditos cai para a simples, e a segunda linha no mesmo tempo em outra escrita é descartada. `contract/lyrics.json` prende os dois lados aos mesmos versos, nem a mais nem a menos.

**O que conta como música nova.** Cada conexão tem 40 por dia. O lugar é tomado só por quem manda fazer a letra, antes da chamada, e devolvido se nada foi pago à IA: catálogo sem resposta, IA fora do ar, recusa antes de cobrar, letra grande demais ou mês gasto. Também não conta a letra que já está sendo feita para outro pedido, nem a que está guardada, mesmo que uma versão nova do pedido a refaça: ali só o teto do mês vale. Conta a chamada que custou, ainda que a resposta tenha sido recusada, a que caiu no meio ou deu erro 5xx, porque ninguém sabe se foi cobrada, e o número que não tem letra, para ninguém percorrer os catálogos. Com a IA fora do ar, o servidor inteiro espera o que ela pediu (um minuto, se nada disser) antes de procurar outra letra nova. Uma letra que a IA não aceita descansa uma hora, sem custo. Uma cuja chamada caiu descansa uma hora, depois um dia, depois uma semana; na quarta falha da mesma versão, fica com o que tinha, para não gastar para sempre.

**Custo.** Haiku 5.5 a US$ 0,10 por milhão de tokens de entrada e US$ 0,50 de saída, sem raciocínio. Uma letra comum (50 versos distintos, uns 1.800 tokens de entrada e 1.300 de saída) sai por volta de US$ 0,0008: os US$ 10 dão umas 12 mil letras novas por mês. A reserva é maior, até meio centavo nessa letra e no máximo 2 centavos na maior aceita, mas só vale durante a chamada.

**No app:**
- **Quem pede:** só o `tick` do hub, com a letra já na tela, e uma vez por letra. Um "agora não", ou a falta de internet, é tentado de novo só com a música tocando, nunca antes do que o servidor pediu e no máximo 12 vezes, em dez minutos: se a internet volta durante a música, a tradução vem em até um minuto. A próxima da fila do Linea é pedida depois de tudo o mais dela, e vai para o cache.
- **Cada sessão tem número**, e a resposta só pousa na letra que a pediu.
- **No disco:** 20 MB, por fonte, número e idioma. Com mais de 7 dias a cópia aparece na hora e a letra é pedida de novo por trás; a do servidor toma o lugar dela, ou a cópia fica, se ele não puder: é assim que uma letra apagada lá some aqui, e que uma versão melhor chega.
- **A pílula** diz "Traduzindo" enquanto a resposta não vem, e some. Falta de internet, teto e língua desligada não dizem nada.
- **Na bandeja** há "Romanização" e "Traduzir para português". Um idioma de destino só, porque só ele foi medido. O item só aparece num app que tem o endereço do servidor.
- **Sem tradução:** letra do YouTube Music (não tem número num catálogo), línguas fora da tabela e letra já em português.

**O que falta medir, e só dá com a chave:** quanto uma letra demora na primeira vez, o custo real, quantas respostas a regra acima recusa, a qualidade deste pedido (os 97 e 98 % são do modelo, medidos com outro) e as línguas que ainda estão desligadas.

**Limites conhecidos:** uma letra enorme de verdade (mais de uns 1.800 caracteres chineses em versos distintos) pode passar dos 10.000 na tradução: é paga, recusada e fica sem ela. A primeira tentativa sai mesmo com a música pausada; só as seguintes esperam que ela toque. Numa faixa de mais de dez minutos sem internet, a tradução só volta a ser pedida na próxima vez que ela tocar. O limite por conexão protege pouco. Ele se perde quando a Cloudflare recicla o objeto, e 40 letras comuns por dia são uns US$ 1 por mês; com letras do tamanho máximo, uma conexão só esgota o mês em duas a três semanas. Quem segura o dinheiro é o teto. E uma letra maliciosa a que a IA obedeça sem fugir do número, do tamanho e da escrita dos versos passa pela conferência e fica guardada: o estrago são versos errados sob aquela letra, no máximo do tamanho de uma tradução dela, até ela ser apagada.

## Decisões do dono

As de 2026-12-14, com o que mudou depois.

1. **Beta.** A romanização e a tradução entram, sem condição. Em 2026-12-25: a 0.1.0 sai sem a tradução, que vem na versão seguinte.
2. **Romanização: línguas e estilo.** Decidida pelo dono em 2026-12-14.
   - Só `ja`, `zh` e `ko` (spec 4.6), pela regra por escrita do trecho das Global Constraints.
   - Japonês: Hepburn sem mácron, com as partículas faladas ("kyou wa").
   - Chinês: pinyin com tom. O segmentador por palavra (`jieba-rs` ou o próprio `pinyin`) entra se custar ≤ ~10 MB; acima disso, fica o pinyin caractere a caractere, com o limite declarado nas Global Constraints.
   - Coreano: romanização revisada com as regras de som.
3. **Dicionário japonês.** Decidida pelo dono em 2026-12-14.
   - O IPADIC vai embutido no binário (`lindera`), e a romanização fica pura e síncrona no `linea-core`, chegando junto com a letra.
   - **Volta ao dono:** se custar mais de 25 MB no executável. Custou 7,3 MB.
4. **Tradução pela internet.** Decidida pelo dono em 2026-12-26, no lugar dos modelos locais. As condições são as da tabela de "A tradução pela internet", com teto de US$ 10 por mês.
5. **Destino da tradução.** Por enquanto só o português; os outros entram quando forem medidos.
6. **Nenhum ajuste manual.** Se não há tradução, a letra segue como está, sem erro nem botão.
7. **Padrões.** Decidida pelo dono em 2026-12-14.
   - Romanização ligada.
   - Tradução desligada até a pessoa ligar; nenhum pedido sai antes.
8. **Controles e aparência.** Decidida pelo dono em 2026-12-14.
   - Na bandeja: dois itens com marca. Sem tela nova no beta.
   - Romanização e tradução empilhadas sob a original, em 0,72× da fonte.
   - Nada na Barra.
