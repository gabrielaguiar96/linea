# Redesenho visual: todas as telas na régua do Apple Music

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Execução:** subagent-driven-development, já escolhido pelo dono. Cada task tem um implementador novo e um revisor novo. O revisor de toda task visual **lê as capturas** que ela produziu e o `report.json` da medição antes de aprovar.

**Goal:** redesenhar a camada visual de todas as telas da janela flutuante e do modo YouTube na linguagem aprovada nos lotes 1 e 2: um fundo só por janela, letra grande à esquerda, barra do topo de 48 px, bloco de baixo sempre visível e listas soltas. A legibilidade é medida nas capturas, não avaliada a olho.

**Architecture:**
- **Peças comuns novas em `src/lib/`, usadas por todas as superfícies:**
  - `Backdrop` (capa borrada com véu);
  - `LyricLines` (a lista da letra, com a faixa reservada do selo e a linha auxiliar);
  - `NowPlayingBlock`, `ProgressBar` e `Transport`;
  - `StateMessage` e `StrokeIcon`.
- **Números e regras puras:**
  - os números do design ficam em `src/lib/look.ts`;
  - a geometria da coluna e do lado a lado, em `src/lib/playingLayout.ts`;
  - o véu por luminância, em `src/lib/veil.ts`.
- **O que muda de comportamento:** só as quatro exceções dos não-objetivos da spec (seção 2):
  - "nada tocando" entra no formato compacto, e a barra travada continua barra sem música (`surface.ts`, Tasks 5 e 6);
  - a barra mostra o transporte o tempo todo (Task 5);
  - a fila separa as já tocadas (Task 8);
  - "Tentar de novo" pede a letra de novo ao núcleo, pelo comando `retry_lyrics` (Task 6).
- **O que não muda:** a sincronia, a busca e o player. O ponto da troca entre coluna e lado a lado continua em 750 px.
- **Verificação:**
  - o `scripts/snapshots.ts` renderiza cada tela num Chrome headless, em pt-BR, com as capas CC BY reais, uma escura e uma clara;
  - ele mede o contraste contra o pior pixel de fundo e a geometria óptica, e falha quando uma tela marcada como conferida não passa.

**Tech Stack:** Svelte 5, TypeScript, bun (testes e scripts), Chrome headless pelo CDP (o mesmo do `snapshots.ts` de hoje), Tauri 2 (só nos e2e e nas capturas da janela real). O Rust muda só no "Tentar de novo" (Task 6): um comando que refaz agora a busca da letra que falhou.

**Spec:** `docs/specs/2026-12-16-redesenho-visual-design.md`.
- Desenhos aprovados: `docs/specs/assets/2026-12-16-redesenho/lote1.png` e `lote2.png`.
- Onde o texto da spec e o desenho divergem, vale o texto; a seção 8 lista os desvios de propósito.

**Base de código:** a branch nova `feat/redesenho-visual`, empilhada sobre `feat/fase1-player-youtube` (PR #10). A Task 1 faz o merge de `docs/redesenho-visual`, que traz a spec, os desenhos, este plano e o plano 6 de `main`.

## Global Constraints

- **Regras do `AGENTS.md`:**
  - sem cliques sintéticos: o app é dirigido pela CLI de controle (`bun tools/linea-ctl.ts`);
  - testes do app só sob Xvfb, sem abrir janela no Mac do dono;
  - a CLI de controle só existe com a feature `control`;
  - todo arquivo transplantado mantém o `// Origem:` (`<!-- Origem: -->` nos `.svelte`). Código tirado de um arquivo transplantado leva o cabeçalho dele para o arquivo novo;
  - nada de infraestrutura pessoal no repositório: nenhum host, IP, caminho de máquina ou nome de máquina, nem neste plano nem nos scripts.
- **Onde rodam os comandos:** teste, typecheck, build, cargo, e2e e capturas rodam na máquina Linux de testes ou no CI, nunca no Mac do dono. Os comandos abaixo são os do repositório, rodados da raiz dele. Receitas usadas pelos passos de verificação:
  - **unidade:** `bun test` e `bun run typecheck`;
  - **Rust:** `cargo test -p linea-core` e `cargo clippy --workspace --all-targets -- -D warnings`;
  - **capturas** (`SHOTS <pasta> [--only grupo,…]`):
    ```sh
    bun install --frozen-lockfile && bun run build \
      && bun scripts/snapshots.ts shots/<pasta> [--only grupo,…] \
      && jq -e '[.[] | select(.check and ((.boxes | any(.pass | not)) or (.optics | length > 0) or (.margins | length > 0) or (.english | length > 0)))] | length == 0' shots/<pasta>/report.json
    ```
    - O `snapshots.ts` sai com 1 se alguma captura com `check` falhou. O `jq` confere de novo pelo `report.json`. "Esperado: status 0" nos passos quer dizer que a linha inteira saiu com 0.
    - O revisor da task lê os PNGs e o `report.json` de `shots/<pasta>/`;
  - **e2e da janela (`E2E_UI`):**
    ```sh
    bun install --frozen-lockfile && bun run build \
      && cargo build -p linea --features control,tauri/custom-protocol \
      && LINEA_E2E=1 LINEA_LRCLIB_URL=http://127.0.0.1:17912 LINEA_NETEASE_URL=http://127.0.0.1:17912 \
         sh scripts/headless/run-linux.sh "bun test tests/e2e"
    ```
  - **e2e do player (`E2E_PLAYER`):** a mesma preparação, com o comando do player do `AGENTS.md` (`LINEA_E2E_PLAYER=1 LINEA_YT_FAKE=1`, portas 17913 e 17914, `tests/e2e/player.e2e.test.ts`).
- **Nunca adiar** (regra do dono): todo requisito da spec tem uma task neste plano. Nada fica "para depois".
- **Comportamento:** os testes de comportamento de hoje continuam passando. As únicas expectativas que mudam são as da seção "Expectativas que mudam de propósito", e cada task que mexe numa delas diz qual.
- **Valores da spec** (o "~" da spec vira o número exato abaixo):
  - **Fundo:**
    - um só por janela: a capa (no YouTube, a miniatura do vídeo) borrada em 60 px, com `saturate(1.6)`, `brightness(0.58)` e ampliada em 1,25×;
    - por cima, um véu em gradiente, de preto 10% no topo a preto 30% embaixo, mais o véu extra do `veilFor` (capas claras).
  - **Letra:**
    - alinhada ao início (`text-align: start`, `dir="auto"` em cada linha: à esquerda em LTR);
    - Inter peso 750, `letter-spacing: -0.01em`, `line-height: 1.18`, intervalo de 0,55 em entre linhas;
    - opacidades: atual 1; anterior imediata 0,30; próxima imediata 0,40; a duas ou mais de distância, 0,28 com `blur(1.2px)`;
    - letra sem tempo: todas em 0,85;
    - sem sombra de texto, sem `mix-blend-mode` e sem escala na linha atual.
  - **Tamanho da letra, na escala 1:**
    - 30 px na coluna de 380, 32 no lado a lado de 820, 28 no YouTube ao lado (painel de 396) e 24 no YouTube embaixo (janela de 520);
    - proporcional à largura de referência, com piso de 24 e teto de 40, aplicados antes da escala;
    - `LYRIC_TEXT_SCALE` relativo à escala padrão 1.
  - **Linha auxiliar** (decisão 8 do dono, no plano 6): 0,72× a fonte da linha, opacidade da linha dona × 0,75, peso 500, sem karaokê, nunca na barra.
  - **Barra do topo** (48 px):
    - ✕ e – à esquerda;
    - à direita, as ações de hoje: na janela normal, "encolher para barra" e "busca"; no modo YouTube, "sair", "letra", "fila" e "busca";
    - ícones de traço de 16 px, traço de 1,6, branco 75%, sem círculo nem borda;
    - a ação ativa ganha fundo branco 16% com cantos de 7 px;
    - todo ícone mantém o seu `aria-label` e o seu `title`.
  - **Bloco de baixo:**
    - margens de 20 px dos lados e 18 px embaixo;
    - miniatura de 40×40 com cantos de 6 px;
    - título de 14 px, peso 650; artista de 13 px, branco 62%;
    - progresso de 4 px, trilho branco 22%, parte tocada branco 85%;
    - tempos de 10,5 px com números tabulares, e o restante como "−2:23", com o sinal de menos U+2212;
    - transporte em glifos cheios brancos, sem círculo, 32 px entre eles;
    - gradiente escuro de 190 px atrás do bloco.
  - **Listas:**
    - linhas soltas, sem borda nem cartão;
    - miniaturas de 128×72 (`src/player/thumb.ts`);
    - linha destacada com fundo branco 10% e cantos de 10 px;
    - títulos de seção em maiúsculas, 11 px, peso 700, espaçamento 0,06 em, branco 50%;
    - ↑ ↓ ✕ em branco 55%, e em 30% quando não se aplicam.
  - **Selo:**
    - pílula de 26 px de altura, fundo branco 14%, texto de 12 px com peso 550;
    - indicador girando enquanto trabalha e ✓ ao terminar;
    - faixa reservada acima da letra (`SYNC_PILL_BAND`), sempre que há linhas.
  - **Busca:**
    - campo de 36 px, cantos de 10 px, fundo branco 12%;
    - "+" num círculo de 28 px com fundo branco 14%;
    - detalhe "Música · Artista · 3:47" ou "Vídeo · Canal · 12:40", na ordem do YouTube Music, sem seções.
  - **Janela:** cantos de 18 px (`--panel-radius`) e a sombra de hoje. A fonte continua a Inter (`Linea Sans`). Nada exclusivo do macOS.
  - **YouTube:**
    - vídeo 16:9, no mínimo 480×270, com nada por cima dele;
    - o `iframe` continua montado e visível nos estados do player.
- **Contraste medido** (spec 6), contra o pior pixel de fundo atrás de cada caixa marcada:
  - `current` ≥ 4,5:1: a linha atual da letra;
  - `meta` ≥ 3:1: todo texto que informa, com opacidade efetiva ≥ 0,45. Entram título, artista e tempos (0,62), a próxima linha da barra (0,5), os títulos de seção (0,5), a linha "Sem letra para esta música" (0,45), a letra sem tempo (0,85), o título das linhas da fila e da busca (também na seção "Já tocadas", 0,6), as mensagens de estado, o texto do selo (0,9) e o texto do campo de busca;
  - `control` ≥ 3:1: todo controle habilitado, com opacidade efetiva ≥ 0,45. Entram os ícones da barra do topo (0,75), o transporte (1), ↑ ↓ ✕ (0,55) e o "+" da busca;
  - `inactive` ≥ 1,6:1: todo o resto que é desenhado em menos de 0,45. Entram as linhas da letra fora da atual (0,28 a 0,40), a linha auxiliar (0,21 a 0,30: a opacidade da linha dona × 0,75, decisão do dono), o artista e os controles das linhas "Já tocadas" (0,62 × 0,6 e 0,55 × 0,6) e os controles desabilitados (0,30).
  - **A regra que fecha as duas pontas:** nenhum elemento marcado `meta` ou `control` usa opacidade efetiva abaixo de 0,45, e nenhum `inactive` usa abaixo de 0,21. O `veilFor` (Task 2) garante branco 0,45 ≥ 3:1 e branco 0,21 ≥ 1,6:1 sobre a célula mais clara da capa, além de branco 1 ≥ 4,5:1. Numa capa toda branca, isso pede 0,39 de preto extra (é o piso de 0,45 que manda; o de 0,21 sozinho pediria 0,26), abaixo do teto de 0,6. Com 0,39, o branco 0,21 mede 1,73:1.
- **Medição óptica:**
  - nenhuma caixa de texto marcada fica sob a barra do topo, exceto os botões da própria barra;
  - nenhuma caixa cruza um canto arredondado de 18 px;
  - grupos iguais têm margens iguais: o bloco de baixo, 20/20/18; a barra do topo, 10 dos dois lados.
- **Atributos que os e2e leem e que ficam como estão:**
  - `data-surface`, `data-action=*`, `data-player-tab`, `data-regular-chrome` e `data-regular-panel`;
  - `.ptc__body`, `[data-lyrics-scroller]` (com o selo como irmão dentro do mesmo pai), `[data-sync-status]` e `[data-line]`;
  - `.yt__top` (a barra do topo do modo YouTube, que o `GRID` do `player-youtube.e2e` lê), `.yt__strip`, `.yt__panel`, `[data-player-band]`, `data-player-layout`, `data-player-size`, `data-player-status`, `data-player-reason`, `data-player-tinted` e `data-player-backdrop`;
  - `[data-queue-index]`, `data-queue-current`, `[data-queue-header]`, `[data-result-index]`, `[data-thumb]`, `[data-title]`, `[data-kind]`, `[data-channel]`, `[data-duration]` (texto "· m:ss"), `[data-square]`, `[data-song-backdrop]`, `[data-search-input]` e `[data-search-error]`;
  - `data-playing` no tocar/pausar, que o `Transport` desenha sempre (o e2e lê o do `.yt__strip`);
  - as regiões `data-tauri-drag-region` continuam nas áreas sem controle.
- **Medição marcada no DOM:**
  - `data-contrast="current|meta|control|inactive"` em toda caixa que a medição confere;
  - `data-optic="<grupo>"` nos grupos ópticos (`bottom-block`, `top-bar`).
- **Mensagens de commit** em pt-BR, no formato conventional (`feat(ui): …`, `test(ui): …`, `docs(plano 6): …`).

## Review Focus

1. **Capa sem nada claro na borda e com uma parte clara no meio** (lua branca num vermelho, um terço branco sob a letra): o véu é calculado pela célula mais clara da capa, não pela média nem pela borda, e a linha atual continua ≥ 4,5:1. Teste `the_brightest_cell_decides_the_veil` (Task 2), mais a medição das capturas claras.
2. **Sem capa** (fonte sem capa, download que falhou, capa ainda carregando): o fundo nunca fica preto chapado nem herda o da faixa anterior, e os contrastes passam. Teste `a_veil_read_for_another_cover_is_never_shown` (Task 2) e fixture medida `playing-nocover` (Task 3).
3. **Título, artista e linha muito longos, e palavra sem espaço:**
   - reticências na barra, no bloco de baixo e na linha de informação do YouTube;
   - a letra quebra (`overflow-wrap: anywhere`) e nada passa sob a barra do topo.
   - Fixtures medidas `playing-long` (Task 3) e `dock-long` (Task 5).
4. **Redimensionar de um lado para o outro do limite de 750 px durante a troca:** um só conjunto de controles existe e responde. Teste e2e `crossing_the_switch_back_and_forth_leaves_one_transport` (Task 4).
5. **Troca rápida de faixa passando por "nada tocando"** (um player que solta a faixa por um instante): a janela não bombeia entre o compacto e o tamanho dela. Teste e2e `a_track_change_through_nothing_never_resizes_the_window` (Task 6).
6. **Letra da direita para a esquerda:** a linha alinha ao início dela (`dir="auto"`, `text-align: start`). Fixture `playing-rtl` (Task 3), conferida no PNG.

## Expectativas que mudam de propósito

| Teste | Muda para | Task |
|---|---|---|
| `design.test.ts`: "o default da preferência é large (1.2), não 1" e `dock.test.ts`: `DEFAULT_LYRIC_TEXT_SCALE` 1.2 | a escala padrão é 1: `lyricsFontSize(720, 400)` dá 34 e `lyricsFontSize(360, 250)` ≈ 22,923 | 2 |
| `design.test.ts`: `lyricsFontSize` e as constantes da letra; constantes da fila e do cromo | saem com o último chamador: as da letra na Task 7 (o `PlayerLyrics` usa até lá), as da fila e do cromo na Task 8; entram `look.test.ts` (`lyricFontPx`, `lineLook`). `lineRole` e os testes dele ficam, porque o `wordPieces` usa o papel | 7, 8 |
| `transport.test.ts`: `formatRemaining` | "−2:23" com U+2212 | 2 |
| `i18n.test.ts` | `openPlayer` e `playSomething` novos; chaves `nowPlayingSection` e `playedSection` | 2 |
| `syncPill.test.ts`: "the band the pill takes is below its box" | `SYNC_PILL_BAND` = 42 ≥ 8 + 26 + 8. O `SYNC_PILL_CLEARANCE` continua exportado até a Task 3 tirar os importadores dele | 2, 3 |
| `lyricLens.test.ts`, `panelContrast.test.ts`, `src/player/backdrop.test.ts` e os dois testes da lente em `src/lib/lyrics.test.ts` | os três testes de WCAG vão para `contrast.test.ts` já na Task 1 (movidos, não copiados); o resto sai com os módulos na Task 7, e o véu é testado em `veil.test.ts`; o `playhead_resyncs_after_hidden` fica | 1, 7 |
| `twoColumn.test.ts`: `columnSplit`, `lyricsRect`, `coverWidth`, `panelWidth`, `preferredPanelWidth`, `liveTwoColumnProgress`, `snappedTallSurface`, `searchOwnsColumn` | saem (o morph vira troca); ficam `smoothstep` e `twoColumnProgress` | 4 |
| `ui.e2e.test.ts` e `player.e2e.test.ts`: `gone.scrollerTop` / `scrollerTop` `toBe(0)` depois do aviso | `toBe(SYNC_PILL_BAND)` (a faixa fica reservada nas duas janelas desde a Task 3) | 3 |
| `ui.e2e.test.ts` (os dois `pill`) e `sync.e2e.test.ts` (`pill`): o texto do selo pela regex do HTML | o `textContent` do `[data-sync-status]` pelo `ctl eval`, como o `PILL_PROBE`: o selo ganha um ícone antes do texto | 3 |
| `dock.test.ts`: "visibilidade do transporte", "largura do cluster", `dockLineFitScale`, "a cadeia largura → fonte", `dockThumbSize` | transporte sempre visível, linha com reticências e capa fixa de 48 | 5 |
| `surface.test.ts` | `idle` com `dockLocked` dá `bar`; `compactFor("idle", …)` é `true` | 5, 6 |
| `player.e2e.test.ts`: `reset()` termina em 600×600 (`WINDOW_DEFAULT`) | destrava a barra se estiver travada e termina no mini-player 320×528 de "nada tocando"; os testes que esperam uma superfície (entre eles os que esperam `column`) definem o tamanho depois de a faixa tocar | 6 |
| `layout.test.ts` | barra de 48, vídeo encostado no topo, faixa de 72 (`STRIP_HEIGHT`), mínimo 480×536, sem `backdrop` no layout | 7 |
| `surface.test.ts`: `the_player_size_kept_is_never_below_its_minimum` | `[480, 536]`, `[900, 536]` e `{ width: 480, height: 536 }` | 7 |
| `player-youtube.e2e.test.ts`: o `GRID` exige `.yt__backdrop` e compara `rule.backdrop` | o `GRID` não exige mais o `.yt__backdrop` e confere que o `Backdrop` cobre a janela inteira | 7 |
| `player.e2e.test.ts`: bandas `[50, 50]` em 1100×600 | `[102, 450, 450]` | 7 |
| `player.e2e.test.ts` (o teste do cartão estreito), `capture-modes.sh` (as duas capturas do YouTube) e `snapshots.ts`: 810×520 e 480×520 | 810×536 e 480×536 (o mínimo novo). As duas capturas da janela comum em 810×520 do `capture-modes.sh` (`wide-search`, `wide-syncing`) não mudam | 7 |
| `searchFit.test.ts`: as bordas 480×520 e 799×520 | 480×536 e 799×536 | 7 |
| `searchFit.test.ts`: o campo | 36 nas duas fileiras | 8 |
| `capture-modes.test.ts`: a recusa | a mesma frase; entram os casos do `LINEA_HEADLESS` | 9 |

## Mapa de arquivos

- **Novos em `src/lib/`:**
  - `look.ts`: os números do design, `lyricFontPx`, `lineLook` e `auxLook`;
  - `contrast.ts`: `RGB`, `relativeLuminance`, `contrastRatio` e `over`;
  - `veil.ts`: `readCells` e `veilFor`;
  - `playingLayout.ts`: `columnLayout` e `wideLayout`;
  - `retry.ts`: `retryLyrics`, o botão "Tentar de novo" chamando o `retry_lyrics`;
  - `strokeIcons.ts`;
  - os componentes `Backdrop`, `LyricLines`, `NowPlayingBlock`, `ProgressBar`, `Transport`, `StateMessage`, `StrokeIcon`, `NoLyricsScreen` e `YouTubeMark` (`.svelte`);
  - os testes de cada módulo puro.
- **Reescritos por dentro, com o mesmo nome:** `PlayingTwoCol.svelte` (coluna e lado a lado), `DockBar.svelte`, `IdleScreen.svelte`, `LyricsStates.svelte`, `SyncPill.svelte`, `src/player/{PlayerChrome,YouTubeSurface,PlayerStrip,PlayerLyrics,QueuePanel,QueueRow,SearchPanel,SearchResultRow}.svelte` e `src/player/layout.ts`.
- **Apagados quando o último chamador sai:** `src/lib/lyricLens.ts`, `src/lib/panelContrast.ts` e `src/player/backdrop.ts`, todos na Task 7 (o `panelContrast` usa o `lyricLens` e serve à `YouTubeSurface` até lá), com os testes deles. O `src/lib/lyrics.test.ts` perde os dois testes da lente e mantém o `playhead_resyncs_after_hidden`.
- **Medição:**
  - `scripts/snapshots.ts` (o executor);
  - `scripts/snapshots/{shots.ts,measure.ts,check.ts,check.test.ts}`;
  - `scripts/gallery-page.ts` e `.test.ts`.
- **Capas:** `tests/fixtures/covers/*.jpg` e `tests/fixtures/covers/ATTRIBUTION.md`. Ficam fora de `public/`, para não irem no instalador.

---

### Task 1: Base: branch, capas CC BY, galeria em pt-BR e a medição

**Files:**
- **Create:**
  - `tests/fixtures/covers/{dirty-wings,ashes,the-beautiful-machine,per-aspera,addressed-to-the-stars,standard-deviations}.jpg` e `tests/fixtures/covers/ATTRIBUTION.md`;
  - `scripts/snapshots/{shots.ts,measure.ts,check.ts,check.test.ts}`;
  - `src/lib/contrast.ts` e `src/lib/contrast.test.ts` (R1: nascem aqui, porque o `check.ts` precisa deles);
  - `src/lib/fixtures.test.ts`.
- **Modify:**
  - `src/lib/lyricLens.ts` (reexporta `RGB`, `relativeLuminance` e `contrastRatio` de `contrast.ts` até sair, na Task 7) e `src/lib/lyricLens.test.ts` (perde os três testes de WCAG, que vão para `contrast.test.ts`);
  - `scripts/snapshots.ts`;
  - `src/lib/fixtures.ts`;
  - `src/lib/artwork.ts` e `src/lib/reviewFixes.test.ts`;
  - `src/App.svelte` (o parâmetro `tone`);
  - `src/lib/PlayingTwoCol.svelte` (só as marcas `data-contrast` nas linhas e no título, e `data-content` no conteúdo, para a medição ter o que medir antes do redesenho);
  - `.gitignore` (`shots/`).

**Interfaces:**
- **Produces:**
  - `contrast.ts`: `type RGB = { r: number; g: number; b: number }` (de 0 a 1), `relativeLuminance(c: RGB)`, `contrastRatio(l1, l2)` e `over(color: RGB, alpha: number, bg: RGB): RGB`. O `check.ts` importa só de `src/lib/contrast.ts` (nunca do `lyricLens`, para a Task 7 poder apagá-lo sem mexer na medição) e converte na borda os canais de 0 a 255 dos pixels para 0 a 1;
  - `type Role = "current" | "meta" | "control" | "inactive"` e `ROLE_MIN: Record<Role, number> = { current: 4.5, meta: 3, control: 3, inactive: 1.6 }` (`check.ts`);
  - `type Box = { label: string; role: Role; x: number; y: number; width: number; height: number; color: { r: number; g: number; b: number; a: number } }`, em pixels CSS;
  - `contrastOf(color: Box["color"], background: RGB[]): number`: compõe a cor sobre cada pixel (alfa normal, em sRGB) e devolve a menor razão;
  - `opticFailures(boxes: Box[], size: { width: number; height: number }, rules: { topBar: number; radius: number; exempt?: string[] }): string[]`. O `topBar` é a altura medida do `[data-optic=top-bar]` da captura, ou 0 quando a tela não tem barra do topo (a barra encolhida). O `[data-optic=top-bar]` é **uma só marca**: um invólucro de 48 px de altura dentro da barra, com `margin: 0 10px`, que contém todos os ícones (R6). Os descendentes dele estão isentos da regra da barra;
  - `marginFailures(groups: { name: string; x: number; y: number; width: number; height: number }[], size): string[]`, com `MARGIN_RULES = { "bottom-block": { left: 20, right: 20, bottom: 18 }, "top-bar": { left: 10, right: 10 } }` e tolerância de 1 px;
  - `englishLeaks(texts: string[], strings = STRINGS): string[]`: os textos que vazam inglês. Um texto vaza quando ele inteiro, ou um pedaço dele separado por " · " ou ": ", é igual a um `strings.en[k]` que difere de `strings["pt-BR"][k]` (sem as reticências do fim). Também vaza quando começa com esse valor seguido de um delimitador (espaço, " · ", ": " ou "…"). Um começo sem delimitador não conta, para que palavras curtas como "of" ou "Play" não acusem "office" ou "Playlist";
  - `type Shot = { fixture: string; width: number; height: number; group: string; tones: ("dark" | "light")[]; check: boolean; name?: string }` e `SHOTS: Shot[]` (`shots.ts`). O `check` liga a medição como portão daquela captura;
  - `PfbFixture.cover` passa a `string | null` (a `playing-nocover` da Task 3); o `fixtureFor` deixa `null` como está;
  - `data-content`: a marca do conteúdo que não é da interface (as linhas da letra, `[data-title]` e `[data-channel]` das listas, título e artista da faixa). O `englishLeaks` não olha esses textos (R22); o `aria-label` e o `title` continuam sendo olhados;
  - `fixtureFor(name: string, tone: "dark" | "light"): PfbFixture | null` (`fixtures.ts`). O `App.svelte` lê `?fixture=<nome>&tone=<tom>` por ela, com `dark` como padrão;
  - `COVERS = { dark: "/fixture-covers/dirty-wings.jpg", light: "/fixture-covers/the-beautiful-machine.jpg" }`, com as outras quatro capas para as miniaturas das listas.

- [x] **Step 1: Branch e documentos.** Feito: a `feat/redesenho-visual` saiu da branch do PR #10 e recebeu o merge da `docs/redesenho-visual` (`d193103`), sem conflito.

- [ ] **Step 2: As capas.**
  - Copiar as seis de `landing/assets/covers/` do repositório antigo (`lyric-overlay-plus`), reduzidas a 600 px no lado maior, em JPEG de qualidade ~82.
  - No Mac, isso é leve: `sips -Z 600 -s format jpeg -s formatOptions 82 <origem> --out tests/fixtures/covers/<nome>.jpg`.
  - O `ATTRIBUTION.md` diz:
    - a obra: capas de *Dirty Wings*, *Ashes*, *The Beautiful Machine*, *Per Aspera*, *Addressed to the Stars* e *Standard Deviations*, de Josh Woodward (joshwoodward.com);
    - a licença: CC BY 4.0 (`https://creativecommons.org/licenses/by/4.0/`), e que as capas foram recortadas e reduzidas;
    - de onde vieram: `lyric-overlay-plus`, `landing/assets/covers/`.
  - Os títulos das fixtures ("Gravity", "Let It In", "Saboteurs", "Space Camp", "The Key") são músicas do mesmo crédito. As linhas de letra das fixtures são o texto dos desenhos (`lote1.png`), usado como texto de teste.

- [ ] **Step 3: Testes que falham.**
  - **`check.test.ts`:**
    ```ts
    test("white_over_its_worst_background_pixel", () => {
      expect(contrastOf({ r: 255, g: 255, b: 255, a: 1 }, [{ r: 0, g: 0, b: 0 }])).toBeCloseTo(21, 1);
      // 30% white: the light pixel decides, not the dark one.
      const ratio = contrastOf({ r: 255, g: 255, b: 255, a: 0.3 }, [{ r: 60, g: 60, b: 60 }, { r: 150, g: 150, b: 150 }]);
      expect(ratio).toBeLessThan(1.6);
    });
    test("each_role_has_its_floor", () => expect(ROLE_MIN).toEqual({ current: 4.5, meta: 3, control: 3, inactive: 1.6 }));
    ```
    - `a_box_under_the_top_bar_fails`: uma caixa `meta` em y=20, numa janela de 380×600 com `topBar: 48`, dá uma falha; a mesma caixa em `exempt` não dá.
    - `a_box_in_a_rounded_corner_fails`: (2, 2, 10, 10) falha com `radius: 18`; (20, 20, 10, 10) passa.
    - `the_bottom_block_has_its_margins`: um grupo `bottom-block` em x=20, largura 340, base em 582 (380×600) passa; com x=24, falha.
    - `english_on_a_portuguese_system_leaks`: com `const table = { en: { a: "Now playing", b: "Up next", c: "Gravity" }, "pt-BR": { a: "Tocando agora", b: "A seguir", c: "Gravity" } }`, `englishLeaks(["A seguir · 3", "Up next · 3", "Now playing: Gravity", "Gravity", "Now playingX"], table)` dá `["Up next · 3", "Now playing: Gravity"]` (o último não tem delimitador depois do valor);
    - `no_top_bar_means_no_top_bar_rule`: a mesma caixa em y=20, com `topBar: 0`, não dá falha.
  - **`contrast.test.ts`:** os três testes de WCAG **movidos** de `lyricLens.test.ts` ("branco sobre preto é 21:1", ordem dos argumentos, `#101216`), mais `over_is_alpha_in_srgb`: `over({r:1,g:1,b:1}, 0.3, {r:0.2,g:0.2,b:0.2})` dá 0,44 por canal.
  - **`fixtures.test.ts`:**
    - `every_fixture_wears_both_tones`: para cada nome de `PFB_FIXTURES` que tem capa, a capa de `fixtureFor(nome, "dark")` difere da de `"light"`, e a de `light` é `COVERS.light`;
    - `every_shot_names_a_fixture`: todo `SHOTS[i].fixture` existe.
  - **`reviewFixes.test.ts`:** `F11: the rig's covers are their own image URL`.
    - `artworkDataUrl("/fixture-covers/ashes.jpg")` resolve para o mesmo texto, sem chamar o `invoke`;
    - `artworkDataUrl("/Users/x/cover.jpg")` ainda passa pelo `invoke`: só o prefixo exato do rig é aceito.

- [ ] **Step 4: Rodar e ver falhar.** `bun test scripts/snapshots src/lib/contrast.test.ts src/lib/fixtures.test.ts src/lib/reviewFixes.test.ts`. Esperado: FAIL nos testes novos.

- [ ] **Step 5: Implementar.**
  - **`artwork.ts`:** só um caminho que começa com o prefixo exato `/fixture-covers/` devolve a si mesmo, como o `data:` de hoje. Qualquer outro caminho continua passando pelo `artwork_data_url`, para que uma capa do disco nunca vire uma `<img>` quebrada.
  - **`fixtures.ts`:**
    - as capas passam a vir de `COVERS`, e as miniaturas da fila e da busca também;
    - saem os SVGs `DARK_COVER`, `BRIGHT_COVER`, `FIXTURE_THUMB`, `videoThumb` e `songArt`;
    - a `BASE` vira "Gravity" de "Josh Woodward", com as cinco linhas do `lote1.png`;
    - os itens do YouTube viram "Saboteurs", "Gravity", "Let It In", "Space Camp" e "The Key", do canal "Josh Woodward";
    - **o remapeamento (R23):** `playing1col-dark`, `playing1col-bright` e `playing1col-tall-dark` viram uma só, `playing1col-tall` (a coluna base até a Task 3 trocar os nomes); `playing2col-bright` e `playing2col-tinted` saem (o vidro tingido acaba na Task 3); `playing2col-dark` fica até a Task 4; os outros `*-bright` saem. A lista do `shots.ts` segue o mesmo remapeamento, e a regra vale para todas as tasks: **cada task apaga as fixtures e as capturas que substitui**. Sai também a `playing1col-tall-erro`. Esta última existe só no `fixtures.ts`: nenhum componente desenha `commandError`, então não há o que capturar.
  - **`fixtureFor`:** troca a capa da fixture e a miniatura do item atual do YouTube pela capa do tom.
  - **`measure.ts`** (expressões em texto para o `Runtime.evaluate`):
    - `MARKED_BOXES`: as caixas de cada `[data-contrast]`.
      - O retângulo é a união dos `Range.getClientRects()` dos nós de texto do elemento; num `svg`, é o `getBoundingClientRect()`.
      - A cor é o `color` computado. Num `svg`, é o `fill` quando ele não é `none`; senão, o `stroke`; e `currentColor` vira o `color`. Os ícones de traço têm `fill="none"`, então valem pelo `stroke`.
      - O alfa é multiplicado pelo `opacity` de cada ancestral.
    - `HIDE_MARKED`: um `<style>` que deixa `[data-contrast]` e os filhos com `color: transparent !important`, `fill`/`stroke: transparent !important` e `text-shadow: none !important`. O `!important` vence o `style:color` em linha das palavras do karaokê. Não usa `visibility`, que apagaria também o fundo de um botão.
    - `VISIBLE_TEXTS`: os textos visíveis fora de `[data-content]`, mais todos os `aria-label` e `title`.
    - `OPTIC_GROUPS`: os retângulos de `[data-optic]`.
    - `WORST_PIXELS(pngBase64, boxes, dpr)`: roda num segundo alvo `about:blank` do mesmo Chrome. Decodifica o PNG num `canvas` e devolve, para cada caixa, o pixel mais claro e o mais escuro dentro dela, considerando o `dpr`.
  - **`snapshots.ts`:**
    - o Chrome sobe com `--lang=pt-BR --accept-lang=pt-BR`;
    - o servidor responde `/fixture-covers/<arquivo>` a partir de `tests/fixtures/covers/`;
    - para cada captura e cada tom:
      1. navega e espera;
      2. **falha** se `navigator.languages[0]` não começa com `pt`;
      3. tira o PNG normal;
      4. lê `MARKED_BOXES`, `VISIBLE_TEXTS` e `OPTIC_GROUPS`;
      5. injeta o `HIDE_MARKED` e tira o PNG só do fundo;
      6. tira o estilo de novo;
      7. calcula `contrastOf` com os dois pixels extremos, `opticFailures` (a barra do topo e a medição isentam os próprios botões da barra, `[data-optic=top-bar] *`), `marginFailures` e `englishLeaks`;
    - grava `<nome>-<tom>.png` e um `report.json` (`{ shot, tone, check, boxes: [{ label, role, ratio, min, pass }], optics, margins, english }`);
    - aceita `--only <grupo,…>`;
    - sai com 1 se alguma captura com `check: true` falhou, e escreve no stderr um resumo de uma linha por falha;
    - a lista atual de capturas vai para `shots.ts`, com `check: false` em todas. Cada task visual liga as dela.
  - **`PlayingTwoCol.svelte`:** `data-contrast` nas linhas (`current` na atual, `inactive` nas outras) e `meta` no título. É provisório: a Task 3 reescreve o componente com as marcas definitivas.

- [ ] **Step 6: Rodar e ver passar.** `bun test` e `bun run typecheck`. Esperado: PASS.

- [ ] **Step 7: A galeria de antes.** `SHOTS t1`. Esperado:
  - status 0, porque nenhuma captura tem `check`;
  - cada PNG em pt-BR, com as capas reais;
  - o `report.json` traz razões medidas nas linhas e no título de hoje.
  - O revisor lê `playing1col-tall-dark.png` e `playing1col-tall-light.png` e confere no relatório que o tom claro mede menos que o escuro. É a prova de que a medição enxerga a capa.

- [ ] **Step 8: Commit.**
  ```sh
  git add tests/fixtures/covers scripts/snapshots scripts/snapshots.ts src/lib/fixtures.ts src/lib/fixtures.test.ts src/lib/artwork.ts src/lib/reviewFixes.test.ts src/App.svelte src/lib/PlayingTwoCol.svelte .gitignore
  git commit -m "test(ui): galeria em pt-BR com capas CC BY e medição de contraste e de geometria nas capturas"
  ```

### Task 2: Fundamentos: números, véu, contraste, ícones e textos

**Files:**
- **Create:** `src/lib/{look.ts,look.test.ts,veil.ts,veil.test.ts,strokeIcons.ts}`. O `contrast.ts` já existe (Task 1).
- **Modify:**
  - `src/lib/icons.ts` (glifos cheios `backward`, `forward` e `equalizer`, à mão, com comentário como o do `plus`);
  - `src/lib/{i18n.ts,i18n.test.ts,syncPill.ts,syncPill.test.ts,transport.ts,transport.test.ts}`;
  - `src/player/{queue.ts,queue.test.ts,backdrop.ts}` (o `backdrop.ts` passa a importar de `contrast.ts`);
  - `src/lib/design.ts` (`LYRIC_TEXT_SCALE` relativo a 1), `src/lib/design.test.ts` e `src/lib/dock.test.ts` (as asserções da escala padrão; tabela de expectativas).

**Interfaces:**
- **Depois da onda 2 (2026-12-17), o `look.ts` é a fonte; estes valores são os da primeira versão.** Mudaram: `TRANSPORT` (pulos de 30, pausa de barras finas), `BOTTOM_BLOCK` (`timeGap` 7, `transportGap` 9, `transportRow` 32; na coluna sem `thumb` nem `scrim`, porque o fundo é a capa quase nítida, decisão do dono), `LYRICS` (sem `distantBlurPx`; `unsyncedScale` 0,85 e `columnIndent` 10) e o texto do `PILL` ("Sincronizando" / "Sincronizada", decisão do dono).
- **Produces (`look.ts`):**
  - `TOP_BAR = { height: 48, button: 30, icon: 16, stroke: 1.6, padX: 10, gap: 4, color: "rgba(255,255,255,0.75)", activeFill: "rgba(255,255,255,0.16)", activeRadius: 7 }`;
  - `BOTTOM_BLOCK = { marginX: 20, marginBottom: 18, thumb: 40, thumbRadius: 6, titlePx: 14, titleWeight: 650, artistPx: 13, artistAlpha: 0.62, scrim: 190, row: 40, rowGap: 12, timeGap: 4, timeRow: 13, transportGap: 8, transportRow: 36 }`;
  - `bottomBlockHeight(): number`: 40 + 12 + 4 + 4 + 13 + 8 + 36 = 117;
  - `PROGRESS = { height: 4, track: "rgba(255,255,255,0.22)", fill: "rgba(255,255,255,0.85)", timePx: 10.5, timeAlpha: 0.62, hit: 16 }`;
  - `TRANSPORT = { regular: { play: 30, skip: 22, gap: 32 }, compact: { play: 24, skip: 18, gap: 24 }, bar: { play: 20, skip: 16, gap: 14 } }` (tamanho dos glifos em px);
  - `LYRICS = { weight: 750, tracking: "-0.01em", lineHeight: 1.18, gapEm: 0.55, minPx: 24, maxPx: 40, distantBlurPx: 1.2, refs: { column: { width: 380, px: 30 }, wide: { width: 820, px: 32 }, youtubeBeside: { width: 396, px: 28 }, youtubeBelow: { width: 520, px: 24 } } }`;
  - `AUX = { sizeRatio: 0.72, weight: 500, opacityRatio: 0.75 }`;
  - `PILL = { height: 26, top: 8, fill: "rgba(255,255,255,0.14)", text: "rgba(255,255,255,0.9)", textPx: 12, weight: 550 }`. O texto do selo é `meta`: o branco 55% de hoje não passa 3:1 numa capa clara;
  - `SYNC_PILL_BAND = 42`, em `syncPill.ts`. O `SYNC_PILL_CLEARANCE` continua exportado nesta task, porque o `PlayingTwoCol` e o `PlayerLyrics` ainda o importam; a Task 3 tira os dois importadores e a constante;
  - `VEIL_FLOORS = [{ alpha: 1, min: 4.5 }, { alpha: 0.45, min: 3 }, { alpha: 0.21, min: 1.6 }]` (o 0,21 é o menor alfa da linha auxiliar, que mede como `inactive`): o que o véu garante, um por papel. A razão cresce com o alfa, então garantir o menor alfa de cada papel garante todos os maiores (Global Constraints, "Contraste medido");
  - `LIST = { highlight: "rgba(255,255,255,0.10)", radius: 10, sectionPx: 11, sectionWeight: 700, sectionTracking: "0.06em", sectionAlpha: 0.5, controlAlpha: 0.55, disabledAlpha: 0.3, playedAlpha: 0.6, titlePx: 14, detailPx: 13, detailAlpha: 0.62 }`;
  - `SEARCH = { field: 36, fieldRadius: 10, fieldFill: "rgba(255,255,255,0.12)", add: 28, addFill: "rgba(255,255,255,0.14)" }`;
  - `BACKDROP = { blurPx: 60, saturate: 1.6, brightness: 0.58, scale: 1.25, veilTop: 0.1, veilBottom: 0.3, maxExtra: 0.6, fallback: "#14141a" }`;
  - `SWITCH_MS = 180`;
  - `type LyricKind = keyof typeof LYRICS.refs` e `lyricFontPx(kind: LyricKind, width: number, scale = 1): number`. O `width` é a medida da referência (R16): a largura da **janela** na coluna, no lado a lado e no YouTube embaixo; a largura do **painel** no YouTube ao lado. Nunca a largura do retângulo da letra (no lado a lado, 368 daria o piso de 24);
  - `type LineLook = { opacity: number; blurPx: number; role: "current" | "inactive" | "meta" }`, `lineLook(index: number, currentIndex: number | null, synced: boolean): LineLook` e `auxLook(line: LineLook): { opacity: number; sizeRatio: number; weight: number }`.
- **Consumes:** `contrast.ts` (Task 1).
- **Produces (`veil.ts`):**
  - `readCells(image: HTMLImageElement, aspect: "square" | "16:9"): RGB[] | null`: uma grade de 16×16 ou 16×9, com o recorte 16:9 do `readThumbnail` de hoje; `null` se o canvas falhar;
  - `veilFor(cells: RGB[]): number`: o preto extra, de 0 a `BACKDROP.maxExtra`, em passos de 0,01;
  - `coverCells(src: string, aspect: "square" | "16:9"): Promise<Stamp<RGB[]> | null>` (R9): o **leitor único** das células de uma capa, carimbado com o `src` pelo `stamped`. O `Backdrop` (Task 3) e a `NoLyricsScreen` (Task 6) usam este, e nenhum componente abre um segundo canvas;
  - `veilShown(stamp: Stamp<number> | null, src: string | null): number` (R10): o véu que o `Backdrop` desenha. É o véu lido só quando o carimbo é da mesma capa; sem capa, com a capa ainda carregando ou com o carimbo de outra capa, é o véu do fallback (`BACKDROP.maxExtra`, o mais escuro, que passa em qualquer capa).
- **Produces (`strokeIcons.ts`):** `STROKE_VIEWBOX = "0 0 16 16"` e `STROKE_ICONS: Record<"close" | "minimize" | "dock" | "search" | "lyrics" | "queue" | "leave" | "expand" | "note", string>` (traços desenhados à mão, `stroke-linecap: round`).
- **Produces (outros):**
  - `syncPillKind(synced: boolean, sync: SyncStatus | null): "working" | "done" | "plain"` (`syncPill.ts`);
  - `queueSections(queue: readonly QueueItem[], current: number | null): { played: number[]; now: number | null; next: number[] }` (`queue.ts`).

- [ ] **Step 1: Testes que falham.**
  - **`look.test.ts`:**
    ```ts
    test("lyric_sizes_at_their_reference_widths", () => {
      expect([lyricFontPx("column", 380), lyricFontPx("wide", 820), lyricFontPx("youtubeBeside", 396), lyricFontPx("youtubeBelow", 520)]).toEqual([30, 32, 28, 24]);
    });
    test("it_grows_with_the_width_up_to_40_and_never_below_24", () => {
      expect(lyricFontPx("column", 760)).toBe(40);
      expect(lyricFontPx("wide", 1100)).toBe(40);
      expect(lyricFontPx("youtubeBelow", 480)).toBe(24);
      expect(lyricFontPx("column", 320)).toBeCloseTo(25.26, 2);
    });
    test("the_scale_multiplies_after_the_cap", () => expect(lyricFontPx("wide", 1100, 1.2)).toBe(48));
    test("the_default_scale_is_1", () => { expect(DEFAULT_LYRIC_TEXT_SCALE).toBe(1); expect(lyricTextScale(undefined)).toBe(1); });
    test("line_look_by_distance", () => {
      expect(lineLook(3, 3, true)).toEqual({ opacity: 1, blurPx: 0, role: "current" });
      expect(lineLook(2, 3, true)).toEqual({ opacity: 0.3, blurPx: 0, role: "inactive" });
      expect(lineLook(4, 3, true)).toEqual({ opacity: 0.4, blurPx: 0, role: "inactive" });
      expect(lineLook(1, 3, true)).toEqual({ opacity: 0.28, blurPx: 1.2, role: "inactive" });
      expect(lineLook(0, null, true)).toEqual({ opacity: 0.4, blurPx: 0, role: "inactive" }); // before the first line, it is "next"
      expect(lineLook(2, null, true).opacity).toBe(0.28);
      expect(lineLook(5, null, false)).toEqual({ opacity: 0.85, blurPx: 0, role: "meta" });
    });
    test("the_aux_line_follows_its_line", () => {
      const aux = auxLook(lineLook(2, 3, true));
      expect(aux.opacity).toBeCloseTo(0.225, 6); // 0.3 × 0.75 is not exactly 0.225 in floating point
      expect({ sizeRatio: aux.sizeRatio, weight: aux.weight }).toEqual({ sizeRatio: 0.72, weight: 500 });
    });
    test("the_bottom_block_is_117_tall", () => expect(bottomBlockHeight()).toBe(117));
    ```
  - **`veil.test.ts`:**
    - `a_dark_cover_gets_no_extra_veil`: 256 células `{0.15, 0.05, 0.05}` dão `0`;
    - `a_white_cover_gets_the_least_veil_that_passes_every_role`: 256 células brancas dão `v`, e `v` é 0,39 (± 0,01). Com `v`, o modelo (célula × 0,58, véu de 0,10 e `v`) passa os três `VEIL_FLOORS`: branco 1 ≥ 4,5, branco 0,45 ≥ 3 e branco 0,21 ≥ 1,6. Com `v − 0.01`, algum falha;
    - `the_brightest_cell_decides_the_veil`: 240 células vermelho-escuras e 16 brancas dão o mesmo véu que 256 brancas (Review Focus 1);
    - `never_above_the_cap`: o resultado é `<= BACKDROP.maxExtra` sempre;
    - `a_veil_read_for_another_cover_is_never_shown` (Review Focus 2): `veilShown({ key: "a.jpg", value: 0.1 }, "b.jpg")` é `BACKDROP.maxExtra`; `veilShown({ key: "a.jpg", value: 0.1 }, "a.jpg")` é 0,1; `veilShown(null, "a.jpg")` (capa ainda carregando) e `veilShown(null, null)` (sem capa) são `BACKDROP.maxExtra`.
  - **`syncPill.test.ts`:**
    - `the_pill_says_working_or_done`: `syncPillKind(false, { status: "transcribing" })` é `"working"`; `(true, { status: "corrected" })` é `"done"`; `(true, { status: "unavailable" })` e `(false, { status: "unavailable" })` são `"plain"`;
    - entra `the_reserved_band_holds_the_pill`: `expect(SYNC_PILL_BAND).toBe(42)` e `>= PILL.top + PILL.height + 8`. O teste antigo do `SYNC_PILL_CLEARANCE` fica até a Task 3.
  - **`transport.test.ts`:** `formatRemaining(84_000, 227_000)` é `"−2:23"`, com U+2212; sem duração, continua `"—"`. As três asserções de hoje com hífen no `formatRemaining` passam a U+2212 (R19).
  - **`queue.test.ts`:**
    - `sections_split_played_now_and_next`: com 5 itens e `current = 2`, dá `{ played: [0, 1], now: 2, next: [3, 4] }`;
    - com `null` ou fora da fila, dá `{ played: [], now: null, next: [0, 1, 2, 3, 4] }`.
  - **`i18n.test.ts`:**
    - `openPlayer`: "Tocar pelo YouTube" / "Play with YouTube";
    - `playSomething`: "Toque uma música em qualquer player e a letra aparece aqui" / "Play a song in any player and the lyrics show up here";
    - as chaves `nowPlayingSection` ("Tocando agora" / "Now playing") e `playedSection` ("Já tocadas" / "Played") existem nos dois idiomas.

- [ ] **Step 2: Ver falhar.** `bun test src/lib src/player`. Esperado: FAIL nos testes novos, e só neles.

- [ ] **Step 3: Implementar** com as assinaturas acima.
  - **`lyricFontPx`:** `min(max(ref.px × width / ref.width, LYRICS.minPx), LYRICS.maxPx) × scale`.
  - **`lineLook`:**
    - sem tempo, 0,85, papel `meta`;
    - com tempo e sem atual, vale como se a atual fosse −1;
    - distância 0 é a atual, −1 a anterior, +1 a próxima, e |d| ≥ 2 é distante.
  - **`veilFor`:**
    1. pega a célula de maior luminância relativa;
    2. aplica `× BACKDROP.brightness` e o véu de topo (`over(preto, 0.10)`);
    3. procura por bisseção o menor preto extra (passos de 0,01, arredondado para cima) que faz os três `VEIL_FLOORS` passarem, todos com `over`.
    - O modelo ignora o `saturate`. Se a medição das capturas reprovar uma capa clara que o modelo aprova, sobe-se uma margem única `VEIL_MARGIN` (somada a cada mínimo), nunca um ajuste por capa.
  - **`design.ts`:** `DEFAULT_LYRIC_TEXT_SCALE = LYRIC_TEXT_SCALE.medium` (1), e `lyricTextScale(undefined)` cai em `medium`.
  - **`design.test.ts` e `dock.test.ts`:** as asserções `toBe(1.2)` da escala padrão passam a `toBe(1)`, e o título do teste do default passa a "o default é 1". No teste do default, `lyricsFontSize(720, 400)` passa a 34 e `lyricsFontSize(360, 250)` a ≈ 22,923 (os valores de hoje ÷ 1,2). Até as Tasks 3 e 5, a letra antiga fica 1/1,2 menor; as capturas dessas telas só viram portão quando elas são refeitas.

- [ ] **Step 4: Ver passar.** `bun test` e `bun run typecheck`. Esperado: PASS.

- [ ] **Step 5: Commit.** `feat(ui): números do redesenho, véu por luminância, contraste, ícones de traço e textos novos`.

### Task 3: Tocando, coluna (tela 1), estados da letra (tela 7), selo e linha auxiliar

**Files:**
- **Create:**
  - `src/lib/{Backdrop,LyricLines,NowPlayingBlock,ProgressBar,Transport,StateMessage,StrokeIcon}.svelte`;
  - `src/lib/playingLayout.ts` e `src/lib/playingLayout.test.ts`.
- **Modify:**
  - `src/lib/{transport.ts,transport.test.ts}` (`progressAttributes`, R8);
  - `src/lib/{PlayingTwoCol,LyricsStates,SyncPill}.svelte`;
  - `src/lib/{syncPill.ts,syncPill.test.ts,syncPillCue.svelte.ts}` (sai o `SYNC_PILL_CLEARANCE`; o aviso pode ficar parado numa fixture);
  - `src/lib/design.ts`: nada sai ainda. O `LYRICS_OPACITY` e o `COVER_SCRIMS` ficam até a Task 7, porque o `lyricLens.ts` os importa até lá. O `lineRole` fica para sempre, porque o `wordPieces` usa o papel dele;
  - `src/player/{PlayerChrome,RegularWindow,PlayerLyrics,YouTubeSurface}.svelte` (a barra nova, a lista comum e a altura da barra dada pelo pai; o resto do YouTube é da Task 7);
  - `src/App.svelte`: a barra ocupa a largura inteira (`chromeWidth = size.width`) e o `PlayingTwoCol` recebe `layout: "column" | "wide"` a partir de `surface`;
  - `src/lib/fixtures.ts` e `scripts/snapshots/shots.ts`;
  - `tests/e2e/{ui.e2e.test.ts,sync.e2e.test.ts,player.e2e.test.ts}` (o texto do selo e o `scrollerTop`; tabela de expectativas).

**Interfaces:**
- **Consumes:** `look.ts`, `veil.ts`, `contrast.ts`, `syncPillKind`, `STROKE_ICONS` e `SYNC_PILL_BAND` (Task 2).
- **Produces:**
  - **`Backdrop.svelte`:**
    - props `{ src: string | null; aspect: "square" | "16:9" }`;
    - pinta o fundo de borda a borda (imagem com o filtro de `BACKDROP`, o véu em gradiente e o véu extra);
    - lê as células pelo `coverCells(src, aspect)` da Task 2 (o leitor único) e desenha o véu de `veilShown(carimbo, src)`, nunca um véu de outra capa;
    - sem `src`, ou antes de ler a capa, pinta `BACKDROP.fallback` com o gradiente;
    - expõe `data-backdrop-veil="<número>"`, não pega ponteiro e leva `data-tauri-drag-region`.
  - **`LyricLines.svelte`:**
    - props `{ lines: LyricLine[]; currentLineId: string | null; synced: boolean; positionMs: number; calibrationOffsetMs: number; fontPx: number; padX: number; anchor?: number; pill: { text: string; kind: "working" | "done" | "plain" } | null; reserveBand: boolean; aux?: Record<string, string[]> | null; onSeekLine?: (line: LyricLine) => void }`;
    - renderiza um pai com o `SyncPill` e o `[data-lyrics-scroller]` como irmãos;
    - a faixa `SYNC_PILL_BAND` fica reservada sempre que `reserveBand`;
    - a linha atual fica na fração `anchor` (padrão 0,5) da altura do scroller. O `scrollTop` é calculado: `linha.offsetTop + linha.offsetHeight / 2 − anchor × scroller.clientHeight`, com um espaço em branco no começo e no fim da lista para a primeira e a última linha chegarem lá. Isso substitui o `scrollIntoView({ block: "center" })` de hoje;
    - mantém a rolagem manual (`shouldAutoFollow`), o karaokê (`wordPieces`), as bolinhas (`InstrumentalDots`, sem mudar a animação), o fade nas bordas que têm mais letra e o toque na linha para buscar (com `onSeekLine`).
    - As linhas levam `dir="auto"`, `data-line`, `data-active` e `data-contrast` (o `role` do `lineLook`).
    - O `lineLook` decide a opacidade, o desfoque e o papel da medição. O `wordPieces` continua recebendo o papel do `lineRole(index, currentIndex, synced)`, que é o `LyricRole` que ele aceita.
    - O `aux[lineId]` vira um `<span class="line__aux" data-aux data-contrast="inactive">` por item, em bloco, sob o texto, com o `auxLook`. A opacidade dela vai de 0,21 a 0,30 e mede como `inactive` (R5). É o encaixe que o plano 6 alimenta.
    - As linhas e as auxiliares levam `data-content` (R22): são letra, não texto da interface.
  - **`ProgressBar.svelte`:**
    - props `{ positionMs; durationMs; onSeek?: (fraction: number) => void; showTimes?: boolean; height?: number }`;
    - **sem `onSeek`, só mostra** (R8): `role="progressbar"`, com `aria-valuenow` e `aria-valuetext`, sem ponteiro e sem teclado. Com `onSeek`, é o `role="slider"` de hoje. Os atributos vêm de `progressAttributes(seekable: boolean, positionMs, durationMs)` (`transport.ts`), que o teste cobre;
    - o arrasto e o teclado (`scrubStep`, `fractionAtX`, `adjustedSeekFraction`, `progressAccessibilityValue`, `role="slider"`) saem do fio de hoje do `PlayingTwoCol`, com o `Origem:` dele;
    - os tempos ficam embaixo: `formatTime` à esquerda e `formatRemaining` à direita.
  - **`Transport.svelte`:** props `{ isPlaying; size: "regular" | "compact" | "bar"; onPrevious; onPlayPause; onNext; skipDisabled?: boolean }`, com os glifos `backward`, `play`/`pause` e `forward`, `data-action="previous" | "playPause" | "next"` e `data-playing={String(isPlaying)}` no tocar/pausar.
  - **`NowPlayingBlock.svelte`:** props `{ title; artist; cover: string | null; positionMs; durationMs; isPlaying; onPlayPause; onPrevious; onNext; onSeek?; skipDisabled?: boolean }`, com o gradiente de 190 px atrás, `data-optic="bottom-block"` e título e artista `data-contrast="meta"` e `data-content`. O `skipDisabled` vai para o `Transport` (R7: a defesa contra o pulo duplo, `TRANSPORT_METRICS.skipDisabledOpacity`, não muda).
  - **`StateMessage.svelte`:** props `{ spinner?: boolean; title: string; detail?: string | null; action?: { label: string; onClick: () => void } | null; size: "lyric" | "panel" }`:
    - `lyric`: título de 19 px, peso 650, e indicador de 22 px;
    - `panel`: título de 15 px, peso 600;
    - detalhe de 14 px, branco 60%;
    - o botão é uma pílula branca de 40 px com texto escuro.
  - **`cuedSyncPill(read, options?: { hold?: boolean })`** (`syncPillCue.svelte.ts`): com `hold`, o aviso que acaba (`corrected`, `unavailable`) não some depois de `SYNC_CUE_MS`. O `App.svelte` passa `hold: true` só quando há `?fixture=`, para as capturas `*-sync-done` não dependerem do relógio.
  - **`PlayerChrome.svelte`:** ocupa `height: 100%` do contêiner que o pai dá. O `RegularWindow` dá 48 px. A `YouTubeSurface` dá o `header` do `playerLayout`, que continua com 38 px até a Task 7 mudar o layout, então a barra nunca passa por cima do vídeo no meio do caminho.
  - **`playingLayout.ts`:** `columnLayout(width: number, height: number): { lyrics: Rect; block: { x: number; width: number; bottom: number } }`, com `lyrics = { x: 0, y: 48, width, height: height − 48 − 18 − 117 }`.

- [ ] **Step 1: Testes que falham.**
  - **`transport.test.ts`:** `a_progress_bar_without_seek_only_shows` (R8): `progressAttributes(false, 60_000, 214_000)` tem `role: "progressbar"`, `aria-valuenow` e `aria-valuetext`, e nem `tabindex` nem `aria-orientation`; `progressAttributes(true, …)` tem `role: "slider"` e `tabindex: 0`.
  - **`playingLayout.test.ts`:**
    - `column_layout_at_380x600`: `columnLayout(380, 600)` dá `{ lyrics: { x: 0, y: 48, width: 380, height: 417 }, block: { x: 20, width: 340, bottom: 18 } }`;
    - `a_short_window_gives_no_negative_box`: `columnLayout(320, 100).lyrics.height` é 0.
  - **`ui.e2e.test.ts`:**
    - o "timed lyrics whose sync ended…" passa a esperar `gone.scrollerTop` igual a `SYNC_PILL_BAND` (importado de `src/lib/syncPill.ts`);
    - os dois `pill` do arquivo deixam a regex do HTML e leem `document.querySelector('[data-sync-status]')?.textContent.trim() ?? null` pelo `ctl eval`, como o `PILL_PROBE`. A regex pararia no ícone que o selo ganha antes do texto e devolveria "";
  - **`sync.e2e.test.ts`:** o `pill` muda do mesmo jeito.
  - **`player.e2e.test.ts`:** o `scrollerTop` depois do aviso passa a `SYNC_PILL_BAND`, porque o `PlayerLyrics` já reserva a faixa nesta task.
  - **`ui.e2e.test.ts`, teste novo** `the_bottom_block_and_the_bar_are_always_shown`: com a faixa tocando em 380×600, sem nenhum evento de mouse, `[data-action=playPause]`, o título (`[data-optic=bottom-block] [data-contrast=meta]`) e `[data-action=hideWindow]` existem e têm `getBoundingClientRect().height > 0` e `opacity` computada 1.
  - **`fixtures.ts`, as capturas novas** (grupo `column`, `check: true`, 380×600, dois tons). Elas substituem, e esta task apaga das fixtures e do `shots.ts` (R23), a `playing1col-tall`, a `playing1col-tall-resolving`, a `playing1col-tall-instrumental`, a `playing1col-tall-words` e a `playing1col-tall-syncing`. A `playing1col-tall-none-stalled` sai na Task 6, e a `playing1col-tall-search` na Task 8. A `playing-unsynced` tem `synced: false` e `sync: { status: "unavailable", reason: "no-equivalent" }`, porque sem sincronia o `syncPill` não mostra o selo "Esta letra não tem tempo". As fixtures: `playing-column`, `playing-resolving`, `playing-unsynced`, `playing-instrumental`, `playing-words`, `playing-syncing`, `playing-sync-done` (sincronia `corrected` sobre letra com tempo), `playing-aux` (duas linhas auxiliares sob as três linhas do meio), `playing-nocover` (`cover: null`), `playing-long` (título, artista e uma linha de 120 caracteres sem espaço) e `playing-rtl` (linhas em hebraico). A busca na coluna fica para a Task 8.

- [ ] **Step 2: Ver falhar.** `bun test src/lib/playingLayout.test.ts`. Esperado: FAIL.

- [ ] **Step 3: Implementar.**
  - **`PlayingTwoCol.svelte`:**
    - **Estrutura**, nesta ordem: `Backdrop` → `.ptc__body` (`LyricLines`, `LyricsStates` ou o painel da busca) → `NowPlayingBlock`.
    - **Retângulo da letra:** em `layout="column"`, a letra fica no `columnLayout().lyrics`; o `layout="wide"` desenha a coluna até a Task 4.
    - **Tamanho da letra:** `lyricFontPx("column", width, textScale)`, em que `width` é a largura da **janela** (R16), com `padX` 20.
    - **`skipDisabled`:** continua chegando ao `NowPlayingBlock` (R7).
    - **O que sai:** o vidro, a lente, os scrims e a tinta da borda; o hover do tempo; o fio de 3 px (o progresso agora é o do bloco); o selo de 44 px.
    - **O que fica:** a prop `approximateTiming` e o selo dela, `onSeek` no toque da linha, `skipDisabled` e o painel da barra no lugar da letra.
  - **`PlayerChrome.svelte`:**
    - 48 px, sem bolhas;
    - ✕ – à esquerda, e à direita "encolher" (se `onDock`) e as abas;
    - a aba ativa ganha `TOP_BAR.activeFill`;
    - `StrokeIcon` nos glifos e `data-contrast="control"` em cada ícone;
    - **uma só** marca `data-optic="top-bar"` (R6): um invólucro de 48 px de altura dentro da barra, com `margin: 0 10px`, que contém os dois grupos de ícones. A margem medida dá 10/10 e a altura dá 48, como a medição da Task 1 espera;
    - o `onLeave` passa para o grupo da direita, antes das abas.
  - **`RegularWindow.svelte`:** a barra com `height: 48px` e a largura dada. A busca no "nada tocando" começa em `top: 48px`.
  - **`LyricsStates.svelte`:** só o "procurando" na coluna: `StateMessage` com `spinner` e `t("loadingLyrics")`, no lugar das barras redigidas. O ramo "sem letra" fica para a tela sem letra (Task 6).
  - **`SyncPill.svelte`:**
    - 26 px, alinhado ao início da letra (`left: padX`), `top: PILL.top`;
    - com `kind="working"`, um anel de 12 px girando antes do texto; com `done`, o `check` de 12 px;
    - mantém `data-sync-status` e `pointer-events: none`, e não tem caractere de ✓ no texto.
  - **`PlayerLyrics.svelte`:** troca a lista própria pelo `LyricLines`, sem `onSeekLine` (hoje a letra do modo YouTube não busca posição no toque) e com `reserveBand` sempre que há linhas, como na janela comum (`lyricFontPx("youtubeBeside" | "youtubeBelow", …)` fica para a Task 7; aqui, o mesmo tamanho de hoje).
  - **`syncPill.ts`:** sai o `SYNC_PILL_CLEARANCE`, junto com o teste antigo da faixa.
  - **`App.svelte`:** passa `pill: { text: pill.text, kind: syncPillKind(synced, sync) }` e `reserveBand: lines.length > 0`.

- [ ] **Step 4: Ver passar.** `bun test` e `bun run typecheck`. Esperado: PASS.

- [ ] **Step 5: e2e.** `E2E_UI` e `E2E_PLAYER`, mais o `sync.e2e` com a receita do `AGENTS.md` (`LINEA_E2E_SYNC=1`, na máquina Linux de testes). Esperado: PASS, com o `scrollerTop` novo e o texto do selo lido pelo `textContent`.

- [ ] **Step 6: Capturas.** `SHOTS t3 --only column`. Esperado: status 0 (todas as do grupo `column` passam nos quatro papéis, na óptica, nas margens e sem inglês). O revisor lê os 22 PNGs e confere contra o quadro 1 da direita do `lote1.png` e o quadro 8 do `lote2.png`:
  - a letra começa perto de 150 px do topo, à esquerda;
  - ~5 linhas visíveis;
  - o bloco de baixo como no desenho;
  - a letra não pula com o selo (`playing-syncing` contra `playing-column`: a primeira linha no mesmo y);
  - `playing-sync-done` mostra o selo com ✓ (ele não some, pelo `hold`);
  - `playing-rtl` alinhado à direita;
  - `playing-long` com reticências e sem nada sob a barra.

- [ ] **Step 7: Commit.** `feat(ui): coluna com fundo único, letra grande à esquerda, barra de 48 px e bloco de baixo sempre visível`.

### Task 4: Tocando, lado a lado (tela 2) e a troca entre os dois (tela 3)

**Files:**
- **Modify:**
  - `src/lib/{PlayingTwoCol.svelte,playingLayout.ts,playingLayout.test.ts}`;
  - `src/lib/{twoColumn.ts,twoColumn.test.ts}`;
  - `src/App.svelte`, `src/lib/fixtures.ts`, `scripts/snapshots/shots.ts` e `tests/e2e/ui.e2e.test.ts`.

**Interfaces:**
- **Produces:** `WIDE_MIN_COVER = 96` e `wideLayout(width: number, height: number): { cover: { x: 48; y: 64; size: number }; meta: { x: 48; y: number; width: number }; lyrics: Rect; anchor: number } | null`:
  - `size = min(height − 260, round(0.366 × width))`;
  - `null` quando `size < WIDE_MIN_COVER`, ou seja, numa janela larga e baixa (de 221 a 355 de altura, acima da altura da barra). Aí o `PlayingTwoCol` desenha a disposição da coluna, que tem o bloco de baixo, e nenhuma medida sai negativa;
  - `meta.y = 64 + size + 16`;
  - `lyrics = { x: 48 + size + 64, y: 48, width: width − (48 + size + 64) − 40, height: height − 48 − 24 }`;
  - `anchor = (64 + size / 2 − (48 + SYNC_PILL_BAND)) / (lyrics.height − SYNC_PILL_BAND)`, limitado a [0, 1]: a linha atual fica na altura do meio da capa.

- [ ] **Step 1: Testes que falham.**
  - **`playingLayout.test.ts`:**
    - `wide_layout_at_820x560`: a capa tem 300 em (48, 64), `meta.y` é 380, `lyrics` é `{ x: 412, y: 48, width: 368, height: 488 }` e `anchor` ≈ 0,278;
    - `the_cover_fits_the_height`: `wideLayout(1100, 500).cover.size` é 240;
    - `the_cover_follows_the_width`: `wideLayout(760, 560).cover.size` é 278 e `lyrics.x` é 390;
    - `a_wide_window_too_short_for_the_cover_uses_the_column`: `wideLayout(820, 240)` e `wideLayout(820, 355)` são `null`; `wideLayout(820, 356).cover.size` é 96, e o `anchor` dele está entre 0 e 1.
  - **`ui.e2e.test.ts`:** `crossing_the_switch_back_and_forth_leaves_one_transport` (Review Focus 4):
    1. com a faixa tocando, `window --size` em 740×560, 760×560, 740×560 e 760×560, sem esperar entre elas;
    2. depois, `surfaceIs("wide")`;
    3. o `document.querySelectorAll('[data-action=playPause]').length` é 1;
    4. `ctl click "[data-action=playPause]"` muda o `playing` do estado.

- [ ] **Step 2: Ver falhar.** `bun test src/lib/playingLayout.test.ts`. Esperado: FAIL.

- [ ] **Step 3: Implementar.**
  - **`layout="wide"`:**
    - capa nítida (`<img>`, cantos de 10, sombra `0 12px 40px rgba(0,0,0,0.45)`) no retângulo da capa;
    - sob ela, título de 17 px, artista de 15 px (os dois com `data-contrast="meta"` e `data-content`), `ProgressBar` na largura da capa e `Transport` `regular` centrado, que recebe o `skipDisabled` (R7);
    - a letra em `wideLayout().lyrics`, com `lyricFontPx("wide", width, textScale)`, em que `width` é a largura da **janela** e não a do retângulo da letra (R16: 820 dá 32 px; 368 daria o piso de 24), `padX` 0 e o `anchor` dado;
    - sem divisória e sem segundo painel;
    - a busca da barra ocupa o retângulo da letra.
  - **A troca:**
    - a superfície continua a do `surfaceFor`, que troca em `twoColumnProgress > 0.5` (largura acima de 750);
    - a disposição nova entra com `opacity` de 0 a 1 em `SWITCH_MS`, sem animação de saída, então nunca há dois transportes montados;
    - com `prefers-reduced-motion`, sem animação.
  - **`twoColumn.ts`:** sai o que ficou sem chamador (a tabela de expectativas), com os testes.

- [ ] **Step 4: Ver passar.** `bun test` e `bun run typecheck`. Esperado: PASS.

- [ ] **Step 5: e2e.** `E2E_UI`. Esperado: PASS.

- [ ] **Step 6: Capturas.**
  - Grupos novos, todos com `check: true`:
    - `wide`: `playing-wide`, `playing-wide-syncing` e `playing-wide-long`, a 820×560, e `playing-wide-short`, a 820×300 (a disposição da coluna). Saem a `playing2col-dark` e a `playing2col-syncing`, que elas substituem (R23); a `playing2col-search` sai na Task 8;
    - `switch`: `playing-auto`, sem `surface` forçada, a 650×560, 700×560 e 760×560.
  - Comando: `SHOTS t4 --only column,wide,switch`. Esperado: status 0.
  - O revisor confere contra o quadro 2 do `lote1.png`:
    - capa de 300 a 48 da borda e a 64 do topo;
    - letra em x≈412 com 32 px;
    - a linha atual na altura do meio da capa, com a linha anterior inteira acima dela e a anterior a essa cortada pelo esmaecido do topo (R15: o `anchor` ≈ 0,278 deixa uns 124 px acima do centro da atual, e meia linha atual, o intervalo e duas linhas anteriores pedem uns 130; o `anchor` não muda);
    - nenhuma das três larguras com layout quebrado (texto cortado, sobreposto ou fora da janela).

- [ ] **Step 7: Commit.** `feat(ui): lado a lado num fundo só, com troca curta no lugar do morph`.

### Task 5: A barra (tela 4) e a barra travada sem música

**Files:**
- **Modify:**
  - `src/lib/{DockBar.svelte,dock.ts,dock.test.ts}`;
  - `src/lib/{surface.ts,surface.test.ts}` e `src/App.svelte`;
  - `src/lib/fixtures.ts` e `scripts/snapshots/shots.ts`.

**Interfaces:**
- **Consumes:** `Backdrop`, `Transport` (`size="bar"`) e `StrokeIcon` (`expand`).
- **Produces:**
  - `DockBar` ganha `nextLine: string | null`, a próxima linha não instrumental depois da atual, calculada no `App` sobre `displayLines`;
  - `DockBar` aceita `title === ""` (sem faixa);
  - `DOCK = { cover: 48, coverRadius: 8, linePx: 17, lineWeight: 750, nextPx: 13, nextAlpha: 0.5, progress: 2, padX: 12, gap: 12 }`, em `dock.ts`;
  - `surfaceFor`: sem faixa, a superfície é `dockLocked ? "bar" : "idle"`. A regra do modo YouTube continua primeiro.

- [ ] **Step 1: Testes que falham.**
  - **`surface.test.ts`:** `a_locked_bar_stays_a_bar_with_nothing_playing`. `surfaceFor({ width: 420, height: 70, hasTrack: false, phase: "idle", dockLocked: true, playerShown: false })` dá `"bar"`; sem a trava, dá `"idle"`.
  - **`dock.test.ts`:**
    - saem os testes da tabela de expectativas;
    - entra `the_bar_values`: `DOCK` igual ao valor acima;
    - entra `the_progress_runs_inside_the_bar`: `dockProgressRect(width: 420, height: 70, transportLeft: 300)` dá `{ x: 72, width: 216, y: 68, height: 2 }`, de depois da capa (12 + 48 + 12) até 12 antes do transporte, sem tocar os cantos.

- [ ] **Step 2: Ver falhar.** `bun test src/lib/dock.test.ts src/lib/surface.test.ts`. Esperado: FAIL.

- [ ] **Step 3: Implementar.**
  - **`DockBar.svelte`:**
    - `Backdrop` de fundo;
    - capa de 48×48 com cantos de 8;
    - a linha atual com 17 px, peso 750, numa linha só, com `text-overflow: ellipsis`. Sai o encolhimento (`dockLineFitScale` e a sonda);
    - a próxima linha embaixo, com 13 px em branco 50%;
    - à direita, anterior, tocar/pausar, próxima e expandir, todos sempre visíveis (saem o hover, `skipVisible` e `expandVisible`);
    - progresso de 2 px por dentro (`dockProgressRect`);
    - as bolinhas do instrumental e o karaokê na linha atual continuam;
    - sem faixa: capa vazia (branco 8% com o ícone `note`), `t("nothingPlaying")` no lugar da linha, só o expandir à direita e sem progresso;
    - `data-contrast` (`current` na linha, `meta` na próxima, `control` nos glifos).
  - **`App.svelte`:** passa `nextLine`.
  - **Fixtures:**
    - `dock` e `dock-long`, a 420×70, com a linha atual e a próxima;
    - `dock-wide`, a 820×70;
    - `dock-idle`, com `title: ""` e `surface: "dock"`;
    - todas no grupo `dock`, com `check: true`. Sai a `playing-dock`, que elas substituem (R23).

- [ ] **Step 4: Ver passar.** `bun test` e `bun run typecheck`. Esperado: PASS.

- [ ] **Step 5: e2e.** `E2E_UI` e `E2E_PLAYER`. Esperado: PASS. O `bar_to_player_and_back_keeps_the_bar_locked` não muda.

- [ ] **Step 6: Capturas.** `SHOTS t5 --only dock`. Esperado: status 0. O revisor confere contra o quadro 3 do `lote1.png`:
  - capa de 48;
  - linha grande com a próxima embaixo;
  - progresso por dentro dos cantos;
  - os quatro controles sempre visíveis;
  - a linha de `dock-long` com reticências antes do transporte.

- [ ] **Step 7: Commit.** `feat(ui): barra com a próxima linha, transporte sempre visível e progresso por dentro`.

### Task 6: Sem letra (tela 6) e nada tocando (tela 5) no formato compacto

**Files:**
- **Create:** `src/lib/{NoLyricsScreen,YouTubeMark}.svelte`, `src/lib/{retry.ts,retry.test.ts}` e `tests/e2e/resize-recorder.ts` (R17: o `RECORDER`, `resizes` e `between`, saídos do `player.e2e.test.ts`; o `player.e2e` e o `ui.e2e` importam dele. O do `player-youtube.e2e` fica como está, a menos que seja idêntico, e aí também passa a importar).
- **Modify (o resto):** `src/lib/{veil.ts,veil.test.ts}` (`topScrimFor`).
- **Modify:**
  - `crates/linea-core/src/playback/{hub.rs,tests.rs}`;
  - `tests/media/lrclib-fake.ts` (`FakeLyrics.failures?: number`: responde 503 às primeiras N buscas daquele título) e `tests/e2e/lyrics-fake.ts` (uma faixa "flaky song" com `failures: 1`, na lista do e2e);
  - `src-tauri/src/media_commands.rs` e `src-tauri/src/lib.rs` (o comando novo nos dois `generate_handler!`);
  - `src/lib/{IdleScreen,LyricsStates}.svelte`;
  - `src/lib/{surface.ts,surface.test.ts}` e `src/App.svelte`;
  - `src/lib/fixtures.ts` e `scripts/snapshots/shots.ts`;
  - `tests/e2e/{player.e2e.test.ts,ui.e2e.test.ts}` e `scripts/macos/capture-modes.sh`.

**Interfaces:**
- **Consumes:** `Backdrop`, `ProgressBar`, `Transport`, `StateMessage` e `COMPACT_SIZE` (320×528).
- **Produces:**
  - `compactFor(surface, lyricsPhase)`: `null` no YouTube; `true` em `idle`; senão, como hoje;
  - **`NoLyricsScreen.svelte`:**
    - props `{ title; artist; cover: string | null; cause: NoLyricsCause; positionMs; durationMs; isPlaying; onPlayPause; onPrevious; onNext; onSeek?; skipDisabled?: boolean; onRetry?: () => void; retrying?: boolean; panel?: Snippet }`. O `skipDisabled` vai para o `Transport` (R7);
    - título e artista com `data-contrast="meta"` e `data-content` (R22);
    - atrás de tudo, o `Backdrop` da capa (sem capa, o de `src: null`);
    - capa nítida de 320×320 no topo. Por cima dela, nos 96 px de cima, um preto de `topScrimFor(células)` (as células vêm do mesmo `coverCells(cover, "square")` que o `Backdrop` lê, R9; de 0 a 48 px, sob a barra do topo) que some até 0 em 96 px. Os ícones da barra (branco 75%, `control`) ficam ≥ 3:1 sobre a capa nítida, que não tem o véu do `Backdrop`. Sem capa, o quadrado é a capa vazia: branco 8% com o ícone `note` de 96 px em branco 50%;
    - embaixo, título de 16 px, artista de 14 px, a linha de estado (12 px, branco 45%), progresso e transporte `regular`;
    - com a causa `track`, a linha de estado diz `t("noLyrics")`;
    - com `stalled`, ela diz `t("stalledTitle")` · `t("stalledDetail")` ("A letra não carregou" · "Verifique sua conexão"). Embaixo dela vem a pílula branca de 32 px `t("retry")` ("Tentar de novo"), com `data-action="retryLyrics"`;
    - **"tentando de novo"**: com `retrying`, a mesma tela mostra o indicador e `t("retrying")` (o texto de hoje) na linha de estado, e a pílula fica desabilitada. O `App.svelte` é dono do `retrying`: liga ao tocar no botão e desliga quando o `retryLyrics()` volta. A fixture o liga direto, porque no rig ninguém toca no botão;
    - tudo cabe em 320×528: 320 + 14 + 20 + 2 + 18 + 6 + 16 + 10 + 32 + 7 + 4 + 4 + 13 + 8 + 36 + 18 = 528 (o vão mínimo até o progresso é 7);
    - com `panel`, a busca ocupa de 48 px até o título, no lugar da capa.
  - **`PlaybackHub::retry_lyrics(&self) -> bool`** (`hub.rs`):
    - se a letra da faixa atual está em `Retrying`, resolve uma vez agora, com o pedido guardado no `Current` (um campo `request: Option<LyricsTrackRequest>`, preenchido onde a faixa muda);
    - aplica o resultado pelo mesmo caminho do laço (R3). O `Shared` é privado (`hub.rs`), então: o corpo do laço vira uma função interna sobre `&Shared` (`fn apply_resolution_to(shared: &Shared, epoch, resolution, live) -> bool`, que devolve se ainda é para tentar de novo), e o teste chega nela por um método `pub(super) fn apply_resolution(&self, epoch, resolution, live) -> bool` de `PlaybackHub`, como o `deliver_sync` e o `epoch` de hoje;
    - o `apply_resolution` só escreve quando a letra da época está em `Loading` ou `Retrying`. Assim, um resultado que chega atrasado (o do laço ou o do botão) nunca troca um `Found` por `Retrying`;
    - devolve `true` se a letra foi achada; em qualquer outro estado, não faz nada e devolve `false`.
    - O `resolve_with_retry` passa a sair, depois de cada espera, também quando a letra da época dele já não está em `Retrying`. Assim, uma letra achada pelo botão encerra o laço.
  - **`#[tauri::command] pub async fn retry_lyrics(context: tauri::State<'_, AppContext>) -> Result<bool, String>`** (`media_commands.rs`), sempre `Ok` (R2): no Tauri 2, um comando `async` que recebe `State<'_, …>` precisa devolver `Result`, como o `player_search` (`player/commands.rs`).
  - **`retryLyrics(call = invoke): Promise<boolean>`** (`src/lib/retry.ts`): chama `call("retry_lyrics")` e devolve `false` se a chamada rejeitar (R2). O `App.svelte` passa à `NoLyricsScreen` um `onRetry` que liga o `retrying`, espera o `retryLyrics()` e desliga.
  - **`topScrimFor(cells: RGB[]): number`** (`src/lib/veil.ts`): o menor preto (passos de 0,01, piso de 0,3 pelo desenho) que faz branco 0,75 ≥ 3:1 sobre a célula mais clara das três fileiras de cima da grade de 16×16 da capa, sem desfoque e sem brilho reduzido. Numa capa branca, dá 0,51.

- [ ] **Step 1: Testes que falham.**
  - **`crates/linea-core/src/playback/tests.rs`**, com o `flaky_hub(title, failures)` que o módulo já tem (ele conta as chamadas do LRCLIB) e o tempo do tokio pausado:
    - `retry_lyrics_resolves_now_and_ends_the_loop`:
      1. com `flaky_hub("t", 1)`: `tick`, `sleep(100 ms)` e o segundo `tick` dá `Retrying` (R4: o primeiro `tick` devolve `Loading`; a falha chega depois da tarefa, como no `provider_failure_retries_in_background_until_found`);
      2. sem avançar o tempo, `hub.retry_lyrics().await` é `true`, e o estado é `Found`;
      3. depois de avançar 120 s, as chamadas continuam 2.
    - `retry_lyrics_does_nothing_unless_retrying`: com a letra já `Found`, `retry_lyrics().await` é `false` e não chama o LRCLIB;
    - `a_failed_resolution_never_overwrites_found_lyrics`: com a letra da época já `Found`, um `hub.apply_resolution(…)` de uma resolução sem documento e com `provider_failed` deixa `Found` e o documento como estavam.
  - **`veil.test.ts`:** `the_top_scrim_keeps_the_top_icons_readable`:
    - 256 células brancas dão 0,51;
    - 256 células escuras dão 0,3, o piso;
    - células brancas só nas fileiras de baixo também dão 0,3, porque só as três de cima contam.
  - **`src/lib/retry.test.ts`:** `the_button_asks_the_core_with_retry_lyrics`: com um `call` falso que guarda os argumentos, `retryLyrics(call)` chama `call("retry_lyrics")` uma vez e devolve o que ele devolveu; com um `call` que rejeita, devolve `false`.
  - **`surface.test.ts`:** `nothing_playing_is_the_mini_player`: `compactFor("idle", "idle")` é `true`. Sair do YouTube sem nada tocando já tem teste de unidade (`still_without_lyrics_it_goes_straight_to_the_mini_player`, que recebe o booleano); o que muda é o `compactFor`, e o `reset()` do e2e prova a saída de ponta a ponta.
  - **`ui.e2e.test.ts`:**
    - `nothing_playing_is_the_mini_player_and_a_song_brings_the_size_back`:
      1. com a faixa em 600×600, `fake --clear`;
      2. espera a janela em 320×528 e `surfaceIs("idle")`;
      3. toca "the cure" e espera 600×600 de volta.
    - `a_track_change_through_nothing_never_resizes_the_window` (Review Focus 5):
      1. com a faixa em 600×600, grava os `resize` (o `RECORDER` de `tests/e2e/resize-recorder.ts`);
      2. `fake --clear` e lê a superfície da página a cada ~20 ms, até ela ser `idle` (o estado chega a cada 250 ms);
      3. no mesmo instante em que vê `idle`, sem espera, o `ctl fake` da outra faixa com letra. Assim, a faixa nova chega dentro dos 600 ms do `COMPACT_DEBOUNCE_MS`. O valor é dois tiques do estado (`STATE_TICK_MS`, 250 ms, o `TICK` de `app_state.rs`) mais 100 ms de folga, porque um intervalo sem faixa mais curto que um tique pode ficar visível para a UI por até dois tiques. Com 350 ms, menos que dois tiques, o teste falhava às vezes e uma pessoa trocando de faixa também via a janela mudar;
      4. espera 1 s;
      5. nenhum `resize` foi gravado, e a janela continua 600×600.
    - `retry_now_finds_the_lyrics_that_failed`:
      1. anota a hora `t0` **antes** de tocar a faixa;
      2. toca a "flaky song" (o LRCLIB falso responde 503 à primeira busca);
      3. espera `[data-action=retryLyrics]` na página;
      4. `ctl click "[data-action=retryLyrics]"`;
      5. a letra aparece (`wait --state found`) em menos de 1,5 s depois de `t0`. A falha só acontece depois de `t0`, então a nova tentativa automática nunca vem antes de `t0` + 2 s, e achar antes disso prova que foi o botão.
  - **`player.e2e.test.ts`:**
    - o `reset()`, depois de sair do player, destrava a barra se ela estiver travada: se `settings().dockLocked`, `window --size 600x600` (a altura acima da barra destrava, como no fim do `bar_to_player_and_back_keeps_the_bar_locked`) e espera `!dockLocked`. Sem isso, um teste que falhou com a barra travada deixaria o próximo `reset()` esperando um `idle` que nunca vem;
    - depois, ele termina em `surfaceIs("idle")` e na janela 320×528, sem `windowAt(WINDOW_DEFAULT)`. Sai o `WINDOW_DEFAULT`;
    - o tamanho de antes do compacto volta quando a próxima faixa toca. Por isso, todo teste que espera uma superfície (entre eles os dois que esperam `column` no fim do arquivo) faz `window --size` explícito depois de a faixa tocar, em vez de herdar o tamanho do teste anterior.

- [ ] **Step 2: Ver falhar.** `bun test src/lib/surface.test.ts src/lib/retry.test.ts src/lib/veil.test.ts` e `cargo test -p linea-core retry_lyrics`. Esperado: FAIL nos testes novos.

- [ ] **Step 3: Implementar.**
  - **`App.svelte`:** `idle` → `IdleScreen`; `nolyrics` → `NoLyricsScreen`; o resto → `PlayingTwoCol`. No `idle`, `onDock` fica `undefined`, e o topo fica só com ✕, – e busca.
  - **`IdleScreen.svelte`:**
    - fundo em gradiente com `--brand-accent`: `linear-gradient(160deg, color-mix(in srgb, var(--brand-accent) 45%, #14141a), #14141a 70%)`;
    - capa vazia de 200×200 (branco 8%, cantos de 12) com o ícone `note` de 64 px em branco 50%;
    - `nothingPlaying` com 20 px e peso 700;
    - `playSomething` com 14 px, branco 60%;
    - botão branco em pílula de 40 px com o `YouTubeMark` (o símbolo de play do YouTube, vermelho, 20×14) e `t("openPlayer")`. Ele mantém `data-action="openPlayer"`.
  - **`LyricsStates.svelte`:** o ramo "sem letra" sai, junto com o `onRetry` dele. A tela sem letra é dona do "não carregou", porque o `retrying` do core vira a superfície `nolyrics` (spec 5.2, item 7).
  - **`capture-modes.sh`:**
    - o `shoot idle` espera a janela em 320×528 (`ctl window`);
    - depois de cada `ctl fake` vindo do "nada tocando", espera o tamanho voltar antes do `window --size`.
  - **Fixtures:**
    - `idle` (a 320×528, grupo `idle`, `check: true`);
    - `idle-search` (a 320×528, grupo `idle`) entra com `check: false` (R21): o texto da busca só ganha `data-contrast` na Task 8, então aqui ela passaria sem medir. A Task 8 a liga;
    - `nolyrics`, `nolyrics-stalled`, `nolyrics-retrying` e `nolyrics-nocover` (a 320×528, grupo `nolyrics`, `check: true`). A `nolyrics-retrying` usa um campo novo da fixture, `retrying: true`. Sai a `playing1col-tall-none-stalled`, que a `nolyrics-stalled` substitui (R23).

- [ ] **Step 4: Ver passar.** `bun test`, `bun run typecheck` e `cargo test -p linea-core` e `cargo clippy --workspace --all-targets -- -D warnings`. Esperado: PASS.

- [ ] **Step 5: e2e.** `E2E_UI` e `E2E_PLAYER`, completos. Esperado: PASS. Toda expectativa que mudou está na tabela, linha do `reset()`.

- [ ] **Step 6: Capturas.** `SHOTS t6 --only idle,nolyrics`. Esperado: status 0. O revisor confere contra o quadro 4 do `lote1.png`:
  - 320×528, o rótulo do desenho (a primeira versão deste plano usou 320 × 590, o `COMPACT_SIZE` de então, e deixou ~110 px vazios no "sem letra"; corrigido em 2026-12-17);
  - capa vazia, os dois textos e o botão;
  - a capa de borda a borda com os ícones por cima;
  - a linha de estado nos três casos, e a pílula "Tentar de novo" no `stalled`.

- [ ] **Step 7: Commit.** `feat(ui): nada tocando e sem letra no formato do mini-player, com "Tentar de novo" que refaz a busca da letra`.

### Task 7: O modo YouTube (telas 8, 9 e 11)

**Files:**
- **Modify:**
  - `src/player/{layout.ts,layout.test.ts,searchFit.test.ts,YouTubeSurface.svelte,PlayerStrip.svelte,PlayerLyrics.svelte,PlayerFrame.svelte}`;
  - `src/App.svelte` (`durationMs` para o modo YouTube, e o mesmo `onRetry` e `retrying` da `NoLyricsScreen` para o `PlayerLyrics`, pela `YouTubeSurface`);
  - `src/lib/surface.test.ts` (o mínimo novo; tabela de expectativas);
  - `src/lib/coverTint.ts` e `coverTint.test.ts` (saem as funções sem chamador; `waitUntilReadable` fica);
  - `src/lib/design.ts` e `design.test.ts`: saem o `LYRICS_OPACITY` e o `COVER_SCRIMS`, junto com o `lyricLens.ts`, e o `LyricRole` passa a ser o tipo literal `"current" | "previous" | "next" | "inactive"`. Saem também, com os testes deles (R18), os exports da letra e do transporte antigos que ficaram sem chamador: `lyricsFontSize`, `lyricsScrollInset`, `scrimSideWidths`, `LYRICS_LINE_GAP`, `LYRICS_HORIZONTAL_INSET`, `LYRICS_LINE_HEIGHT`, `LYRICS_VIEWPORT_INSET`, `PFB_FOOTER_RESERVE`, `TRANSPORT_CLUSTER_WIDTH` e `QUEUE_PLATE`. Antes de apagar cada um, um `grep` confirma que não sobrou chamador;
  - `src/lib/lyrics.test.ts` (saem os dois testes da lente; o `playhead_resyncs_after_hidden` fica);
  - `src/lib/fixtures.ts` e `scripts/snapshots/shots.ts`;
  - `tests/e2e/player.e2e.test.ts`, `tests/e2e/player-youtube.e2e.test.ts` (o `GRID` sem o `.yt__backdrop` e sem o `rule.backdrop`) e `scripts/macos/capture-modes.sh`.
- **Delete:** `src/lib/lyricLens.ts`, `src/lib/panelContrast.ts`, `src/player/backdrop.ts` e os testes deles. O `tsconfig.json` inclui `tests/**`, então o typecheck pega qualquer importador esquecido, inclusive nos e2e.

**Interfaces:**
- **Produces (`layout.ts`):**
  - `PlayerLayout = { mode: "beside" | "below"; header: Rect; video: Rect; strip: Rect; panel: Rect; bands: Rect[] }`, sem `backdrop`;
  - `STRIP_HEIGHT = 72` (linha de informação de 44 mais progresso de 28);
  - `PLAYER_MIN_SIZE = { width: 480, height: 536 }` (48 + 270 + 72 + 146);
  - `VIDEO_INSET_MAX = 16`;
  - o `BELOW_PANEL_MIN` (146), o limite do `beside` (largura ≥ 800 e proporção ≥ 1,3) e a largura do painel (`clamp(round(w × 0.36), 320, 440)`) continuam;
  - `header = { 0, 0, w, 48 }` nos dois modos;
  - a área do vídeo é `area = w − painel` ao lado e `w` embaixo, com `inset = clamp((area − 480) / 2, 0, 16)`;
  - o vídeo é o maior 16:9 em `area − 2·inset` por `h − 48 − 72` ao lado, ou por `h − 48 − 72 − 146` embaixo, centrado na área, com `y = 48`;
  - a faixa (`strip`) fica logo sob o vídeo, com o x e a largura dele;
  - o painel fica em `{ area, 48, painel, h − 48 }` ao lado e em `{ 0, 48 + vídeo + 72, w, resto }` embaixo;
  - `bands`: a coluna do vídeo (ao lado, `{ 0, 48, area, h − 48 }`; embaixo, `{ 0, 48, w, vídeo + 72 }`) menos o vídeo e a faixa, na ordem de cima, de baixo, da esquerda e da direita, só as não vazias.
- **Produces (`PlayerStrip`):**
  - props `{ title; detail; note: { text: string; spinner: boolean } | null; isPlaying; positionMs; durationMs; onPlayPause; onPrevious; onNext }`;
  - linha de informação com título (14/650) e artista ou recado (13, branco 62%) à esquerda e `Transport` `compact` à direita. O recado fica **no lugar do artista**, como hoje (`strip__detail--note`), e o título continua (R12; a spec 5.2(11) foi corrigida para dizer isso);
  - título e artista com `data-contrast="meta"` e `data-content` (R22);
  - embaixo, `ProgressBar` sem `onSeek`: no modo YouTube a barra só mostra (`role="progressbar"`, sem arrasto nem teclado). Buscar posição ali seria uma quinta mudança de comportamento, fora da spec.
- **Produces (`YouTubeSurface`):**
  - o recado é: `loading` → `t("playerLoading")` com o indicador; `failed` → `t("playerFailed")`; o item atual marcado `unplayable` → o motivo dele (`unplayable*`); senão, `null`;
  - a letra usa `LyricLines` com `lyricFontPx(mode === "beside" ? "youtubeBeside" : "youtubeBelow", largura)` e `padX` 24. A `largura` é a do **painel** ao lado (396 em 1100 dá 28 px) e a da **janela** embaixo (520 dá 24 px), nunca a do retângulo da letra (R16).
- **Produces (`PlayerLyrics`, sem linhas):** o `pl__empty` vira `StateMessage` `panel`:
  - procurando: com o indicador e `t("loadingLyrics")`;
  - sem letra (`track`): `t("noLyricsTitle")`;
  - não carregou (`stalled`): `t("stalledTitle")` e `t("stalledDetail")`, com a ação `t("retry")` (`data-action="retryLyrics"`, o mesmo `onRetry` do `App`); com `retrying`, o indicador e `t("retrying")`.

- [ ] **Step 1: Testes que falham.**
  - **`layout.test.ts`** (reescrito com números absolutos):
    - `beside_at_1100x600`: o painel é `{ 704, 48, 396, 552 }`, o vídeo `{ 16, 48, 672, 378 }`, a faixa `{ 16, 426, 672, 72 }` e as bandas `[{ 0, 498, 704, 102 }, { 0, 48, 16, 450 }, { 688, 48, 16, 450 }]`;
    - `below_at_520x700`: o vídeo é `{ 16, 48, 488, 275 }`, a faixa `{ 16, 323, 488, 72 }`, o painel `{ 0, 395, 520, 305 }` e as bandas `[{ 0, 48, 16, 347 }, { 504, 48, 16, 347 }]`;
    - `the_minimum_window_keeps_the_480x270_video`: em 480×536, o vídeo é `{ 0, 48, 480, 270 }` e o painel tem 146 de altura;
    - `the_player_size_kept_is_never_below_its_minimum` (`surface.test.ts`) passa a `[480, 536]`, `[900, 536]` e `{ width: 480, height: 536 }`;
    - `a_size_saved_under_the_old_minimum_opens_at_the_new_one` (`surface.test.ts`): `playerEntry({ size: { width: 600, height: 600 }, compact: null, sizeBeforeCompact: null, lastPlayerSize: [480, 520] }).target` é `{ width: 480, height: 536 }`. O `playerSizeToKeep` já sobe para o mínimo; o teste prende isso;
    - `searchFit.test.ts`: as bordas `[480, 520]` e `[799, 520]` passam a `[480, 536]` e `[799, 536]`, e a fileira compacta é a de `playerLayout(480, 536)`;
    - continuam, com os números novos: `the_panel_never_overlaps_the_video`, `the_title_and_transport_never_overlap_the_video`, `the_video_never_reaches_a_rounded_corner`, `the_bands_drag_and_never_hold_the_video_or_a_control`, `a window still on its way…` e `the_player_loads_only_once_the_video_fits`.
  - **`player.e2e.test.ts`:**
    - as bandas em 1100×600 viram `[{…height: 102}, {…height: 450}, {…height: 450}]`;
    - 810×520 vira 810×536 (o teste do cartão estreito).
    - Entra `the_strip_says_loading_and_the_video_stays_visible`: com o vídeo `lineastuck1` do player falso (fica sem começar, sem dados, como a segunda forma da tela anti-robô), logo depois de `player play`, enquanto o estado é `loading`, o `[data-player-note]` existe e o `iframe[data-yt-player]` é o elemento do topo nos 25 pontos (a mesma sonda do `the_video_is_never_covered`).

- [ ] **Step 2: Ver falhar.** `bun test src/player/layout.test.ts`. Esperado: FAIL.

- [ ] **Step 3: Implementar.**
  - **`YouTubeSurface.svelte`:**
    - `Backdrop` com a miniatura (`aspect="16:9"`) atrás de tudo, sem vidro e sem tinta por região;
    - `data-player-tinted` e `data-player-backdrop` passam a dizer se o `Backdrop` leu a miniatura;
    - o `PlayerChrome` na largura inteira, com ✕ – à esquerda e sair, letra, fila e busca à direita;
    - as bandas continuam elementos vazios com `data-player-band` e `data-tauri-drag-region`.
  - **`PlayerFrame.svelte`:** só no rig, o bloco vazio mostra a miniatura do item atual, para a comparação com o desenho.
  - **Sincronia concluída:** "✓ Sincronizada" é o `SyncPill` `done` na faixa reservada, por `SYNC_CUE_MS` (4 s), a regra de hoje; "Sincronizada pelo áudio" fica no `aria-label` e no `title` (decisão do dono, 2026-12-17).
  - **`capture-modes.sh`:** as duas capturas do YouTube em 810×520 (`youtube-beside-lyrics` e `youtube-beside-search`) passam a 810×536. As duas da janela comum em 810×520 (`wide-search` e `wide-syncing`) ficam como estão.
  - **`player-youtube.e2e.test.ts`:** o `GRID` deixa de exigir o `.yt__backdrop` e de comparar o `rule.backdrop`. Ele passa a conferir que o `Backdrop` cobre a janela inteira (`{ 0, 0, innerWidth, innerHeight }`). Esse e2e só roda por `workflow_dispatch`; aqui ele passa pelo typecheck.
  - **Fixtures**, grupo `youtube`, `check: true`:
    - `youtube-beside-lyrics`, a 1100×600;
    - `youtube-below-lyrics`, a 520×700;
    - `youtube-lyrics-unsynced` (com `synced: false` e `sync: { status: "unavailable", reason: "no-equivalent" }`, como a `playing-unsynced`) e `youtube-lyrics-syncing`, a 960×600;
    - `youtube-sync-done`, a 960×600;
    - `youtube-loading`, `youtube-failed` e `youtube-blocked` (o item atual com `embed-blocked` e status `ended`), a 960×600;
    - `youtube-min`, a 480×536;
    - `youtube-long`, a 960×600 (R14, Review Focus 3): título, canal e uma linha de letra de 120 caracteres sem espaço. A linha de informação mostra reticências antes do transporte, e a letra quebra sem passar do painel.

- [ ] **Step 4: Ver passar.** `bun test` e `bun run typecheck`. Esperado: PASS, e `grep -rn "lyricLens\|panelContrast\|player/backdrop\|yt__backdrop" src tests scripts` vazio.

- [ ] **Step 5: e2e.** `E2E_PLAYER` completo. Esperado: PASS.

- [ ] **Step 6: Capturas.** `SHOTS t7 --only youtube`. Esperado: status 0. O revisor confere contra os quadros 5 e 9 do `lote2.png`:
  - o vídeo encostado sob a barra;
  - a linha de informação e o progresso;
  - o selo e a letra à direita, sobre o mesmo fundo;
  - sem faixas tingidas;
  - os estados do player na linha de informação, com o retângulo do vídeo intacto.

- [ ] **Step 7: Commit.** `feat(player): modo YouTube num fundo só, vídeo encostado na barra e estados na linha de informação`.

### Task 8: Fila e busca (telas 9 e 10)

**Files:**
- **Modify:**
  - `src/player/{QueuePanel,QueueRow,SearchPanel,SearchResultRow}.svelte`;
  - `src/player/{searchFit.ts,searchFit.test.ts,search.ts,search.test.ts}`;
  - `src/lib/design.ts` (saem os `QUEUE_*` e `CHROME_*` que ficaram sem chamador; o `QUEUE_PLATE` já saiu na Task 7) e `src/lib/design.test.ts`;
  - `src/player/{queue.ts,queue.test.ts}` (R18): o `upNextCount` passa a ser `queueSections(queue, current).next.length`, num invólucro de uma linha que mantém o nome e os testes de hoje;
  - `src/lib/fixtures.ts` e `scripts/snapshots/shots.ts`.

**Interfaces:**
- **Consumes:** `queueSections` e `LIST`/`SEARCH` (Task 2), `StateMessage` (Task 3) e `THUMB` (128×72).
- **Produces:**
  - `createSearchSession(search, initial: Partial<SearchView> | null)`: o rig pode começar buscando ou com erro;
  - `YouTubeFixture` e `PfbFixture.regular` ganham `searching?: boolean` e `error?: "network" | "changed"`;
  - `SEARCH_FIELD = { regular: { top: 12, height: 36, below: 10, bottom: 14 }, compact: { top: 8, height: 36, below: 6, bottom: 4 } }`.

- [ ] **Step 1: Testes que falham.**
  - **`search.test.ts`:** `the_rig_can_start_searching_or_failed`. `createSearchSession(null, { query: "x", searching: true }).get().searching` é `true`; com `{ error: "network" }`, o `error` é `"network"`.
  - **`searchFit.test.ts`:**
    - `one_whole_result_card_fits_in_every_panel_of_the_mode` continua (146 cabe a fileira compacta e uma linha de 90);
    - o campo passa a 36 nas duas fileiras.

- [ ] **Step 2: Ver falhar.** `bun test src/player`. Esperado: FAIL.

- [ ] **Step 3: Implementar.**
  - **`QueuePanel.svelte`:**
    - seções pelo `queueSections`:
      - `t("playedSection")`, com as linhas em opacidade 0,6;
      - `t("nowPlayingSection")`;
      - `t("upNext") · N`, com `N` do `upNextCount`, que mantém `data-queue-header`;
    - cada seção leva `data-queue-section="played|now|next"`;
    - "Já tocadas" e "Tocando agora" só aparecem quando têm item. "A seguir · N" aparece sempre que a fila tem itens, mesmo com N = 0, como o cabeçalho de hoje;
    - nas linhas de "Já tocadas", o título fica `meta` (0,6) e o artista e ↑ ↓ ✕ ficam `inactive` (0,62 × 0,6 e 0,55 × 0,6), pela regra de "Contraste medido";
    - fila vazia: `StateMessage` `panel` com `t("queueEmpty")`;
    - mantém os índices e os atributos de hoje.
  - **`QueueRow.svelte`:**
    - sem cartão, sem vidro e sem pílula;
    - a linha atual ganha `LIST.highlight` com cantos de 10 e o glifo `equalizer` antes de ↑ ↓ ✕ (`aria-label` `nowPlayingItem`);
    - ↑ ↓ ✕ em branco 55% (`control`), e os desabilitados em 30% (`inactive`);
    - o arranjo estreito (container query de 330 px) continua;
    - o título é `data-contrast="meta"`; título e detalhe levam `data-content` (R22).
  - **`SearchPanel.svelte`:**
    - campo de 36, cantos de 10, branco 12%, sem borda e sem `backdrop-filter`;
    - estados com `StateMessage` `panel`: buscando (com indicador), nada encontrado, sem rede e a busca mudou, com os textos de hoje.
  - **`SearchResultRow.svelte`:**
    - título (`[data-title]`) e canal (`[data-channel]`) com `data-content` (R22);
    - sem cartão visível. O primeiro filho do `<li>` continua sendo a caixa da linha, com o `padding` de hoje (`ROW.paddingX` = 10 e `ROW.paddingY` = 9, de `searchFit.ts`; R11) e a altura de 90 (`RESULT_CARD_HEIGHT`): o `ADD_PLACEMENT` mede essa caixa e espera altura 90 e o "+" a 10 da direita;
    - realce `LIST.highlight` no hover;
    - "+" de 28 px no círculo branco 14%, na linha do título;
    - o detalhe é `<span data-kind={result.kind}>Música</span>&nbsp;·&nbsp;<span data-channel>` mais `<span data-duration>&nbsp;· 3:47</span>`, sem pílula na etiqueta. O `data-kind` tem o valor do tipo (`song` ou `video`), que o `player.e2e` lê pelo `dataset.kind`.
  - **Fixtures**, grupo `lists`, `check: true`:
    - `youtube-beside-queue` e `youtube-beside-search`, a 810×536;
    - `youtube-below-queue` e `youtube-below-search`, a 520×700;
    - `youtube-below-search-min`, a 480×536;
    - `youtube-queue-empty`, a 810×536;
    - `youtube-search-searching`, `youtube-search-nothing`, `youtube-search-offline` e `youtube-search-changed`, a 810×536;
    - `playing-search` (coluna, 380×600) e `playing-wide-search` (820×560). Saem a `playing1col-tall-search` e a `playing2col-search`, que elas substituem (R23);
    - a `idle-search` da Task 6 passa a `check: true` (R21);
    - a fila de `youtube-*-queue` tem uma tocada, a atual e três a seguir.

- [ ] **Step 4: Ver passar.** `bun test` e `bun run typecheck`. Esperado: PASS.

- [ ] **Step 5: e2e.** `E2E_UI` e `E2E_PLAYER`. Esperado: PASS, com o `ADD_PLACEMENT`, o `RESULT_LENGTHS` e as miniaturas de 128×72 sem mudança de expectativa.

- [ ] **Step 6: Capturas.** `SHOTS t8 --only lists`. Esperado: status 0. O revisor confere contra os quadros 6 e 7 do `lote2.png`:
  - linhas soltas;
  - a atual destacada com o equalizador;
  - "Já tocadas" apagada;
  - os resultados na ordem dada, sem seções;
  - "Música · …" e "Vídeo · …";
  - o bloco de baixo visível com a busca na coluna.

- [ ] **Step 7: Commit.** `feat(player): fila em seções e busca em linhas soltas, sem cartão dentro de janela`.

### Task 9: Galeria completa, página para o dono, janela real e revisão da branch

**Files:**
- **Create:** `scripts/gallery-page.ts`, `scripts/gallery-page.test.ts` e `scripts/headless/run-linux.test.ts`.
- **Modify (testes):** `src/lib/fixtures.test.ts` (`every_fixture_is_shot`).
- **Modify (docs):** `AGENTS.md`, em "How to test": o `LINEA_HEADLESS_ONLY=1` do `run-linux.sh` e o `LINEA_HEADLESS=1` (com o `XVFB_DISPLAY`) que deixa o `capture-modes.sh` rodar sob o Xvfb dele (R20).
- **Modify:**
  - `scripts/snapshots/shots.ts` (todas as capturas com `check: true`);
  - `tests/media/lrclib-fake.ts` (`FakeLyrics.coverFile?: string`: a capa daquela faixa é o arquivo, servido como `image/jpeg`, no lugar do PNG gerado);
  - `tests/e2e/lyrics-fake.ts`: só o `CAPTURE_TRACKS` usa as capas CC BY, por cópias (`{ ...THE_CURE, coverFile: "tests/fixtures/covers/dirty-wings.jpg" }` e o mesmo para "Shake It Off" com `the-beautiful-machine.jpg`). O `THE_CURE` da lista do e2e continua com a capa PNG gerada, então o `base.e2e.test.ts` continua achando `data:image/png;base64,` (o Rust escolhe o tipo pelos bytes, `sniff_mime`);
  - `scripts/macos/capture-modes.sh`: o `shoot` usa `screencapture -x` no macOS e `ffmpeg -f x11grab` do `$DISPLAY` no Linux. A trava passa a aceitar também `LINEA_HEADLESS=1`, mas só quando o `uname -s` é `Linux` **e** o `XVFB_DISPLAY` existe e é igual ao `$DISPLAY` (R20). Essa dupla só existe quando o próprio `run-linux.sh` subiu o Xvfb; um `$DISPLAY` qualquer, de uma mesa X de verdade, não basta. Num Mac, sem `$DISPLAY` ou com um `$DISPLAY` que não é o Xvfb, ela recusa com a mesma frase de hoje (`runs in CI (CI=true) or with LINEA_ALLOW_WINDOWS=1`), porque abriria a janela na mesa de alguém (regra 4);
  - `scripts/macos/capture-modes.test.ts`: o teste de hoje continua igual;
  - `scripts/headless/run-linux.sh`: passa a exportar `LINEA_HEADLESS=1` e `XVFB_DISPLAY` junto com o `DISPLAY`, só depois de subir o Xvfb dele. Com `LINEA_HEADLESS_ONLY=1`, prepara o Xvfb, o D-Bus (`dbus-run-session`) e o ambiente e roda o comando sem subir o app (o `capture-modes.sh` sobe o dele depois dos falsos).

**Interfaces:**
- **Produces:**
  - `MOCKUP_FRAMES: Record<string, { sheet: "lote1" | "lote2"; x: number; y: number; width: number; height: number } | { none: string }>`, em pixels reais dos PNGs dos desenhos, medidos uma vez pelo executor. A regra:
    - cada captura aponta para o quadro que desenha a mesma superfície no mesmo estado;
    - se só o conteúdo muda (`*-long`, `playing-nocover`, `playing-rtl`, `playing-aux`, `playing-wide-short`, `youtube-min`, `dock-idle`), ela aponta para o quadro da mesma superfície;
    - `{ none: "<motivo>" }` só quando nenhum quadro desenha a superfície, com o motivo escrito, que a página mostra no lugar do recorte;
  - `galleryPage(shots: { name: string; tone: string; file: string }[], frames): string`: o HTML com uma linha por tela, com a captura escura, a clara e o recorte do desenho (por `background-position` sobre a folha inteira).

- [ ] **Step 1: Testes que falham.**
  - **`gallery-page.test.ts`:**
    - `every_shot_has_a_mockup_or_says_why_not`: toda captura de `SHOTS` tem uma chave em `MOCKUP_FRAMES`, e todo `none` tem um motivo não vazio;
    - `each_frame_is_inside_its_sheet`: cada recorte cabe nas dimensões reais da folha, lidas do cabeçalho IHDR do PNG;
    - `the_page_pairs_both_tones_with_the_frame`: com duas capturas e um recorte, o HTML tem as duas `<img>` e o recorte.
  - **`fixtures.test.ts`:** `every_fixture_is_shot` (R23): todo nome de `PFB_FIXTURES` aparece em algum `SHOTS[i].fixture`. Junto com o `every_shot_names_a_fixture` da Task 1, os dois sentidos ficam conferidos e nenhuma fixture antiga sobra.

  - **`capture-modes.test.ts`**, com os mesmos substitutos de hoje e mais um `uname` falso:
    - `headless_on_a_mac_refuses`: `LINEA_HEADLESS=1`, `DISPLAY=:9` e `uname` dizendo `Darwin` saem com 2, a frase de hoje e nenhuma marca;
    - `headless_without_a_display_refuses`: `LINEA_HEADLESS=1`, `uname` dizendo `Linux` e sem `DISPLAY` saem com 2, sem marca;
    - `headless_on_a_real_display_refuses` (R20): `LINEA_HEADLESS=1`, `uname` dizendo `Linux`, `DISPLAY=:0` e `XVFB_DISPLAY` ausente (e, num segundo caso, `XVFB_DISPLAY=:9`) saem com 2, sem marca;
    - `headless_on_linux_with_a_display_starts`: `LINEA_HEADLESS=1`, `DISPLAY=:9`, `XVFB_DISPLAY=:9` e `uname` dizendo `Linux` passam da trava (o `bun` falso deixa a marca). Os substitutos ganham um `sleep` que sai com 0 na hora. Sem ele, o laço que espera o `curl` (61 voltas de 0,5 s, 30,5 s) passaria do limite de 5 s do teste. O script sai com 3 ("the lyrics fake did not start"), e o teste confere a marca, não o status.
  - **`scripts/headless/run-linux.test.ts`:** `headless_only_runs_the_command_without_the_app`, só no Linux (`test.skipIf(process.platform !== "linux")`, como o `capture-modes.test.ts` pula o Windows; o `xvfb.sh` usa o `/proc`). Os substitutos no `PATH`:
    - um `Xvfb` que escreve um número de tela no descritor do `-displayfd` e fica esperando;
    - um `dbus-run-session` que descarta os argumentos até o `--` e faz `exec "$@"`;
    - o `LINEA_APP_BIN` aponta para um app falso executável que só deixa uma marca. Sem ele, o `run-linux.sh` sai com 2 numa máquina sem `target/debug/linea`, como o job `web` do CI.
    
    `LINEA_HEADLESS_ONLY=1 sh scripts/headless/run-linux.sh 'echo "ran:$LINEA_HEADLESS:$XVFB_DISPLAY:$DISPLAY"'` imprime `ran:1:` seguido duas vezes da mesma tela do `Xvfb` falso, sai com 0 e não deixa a marca do app.

- [ ] **Step 2: Ver falhar.** `bun test scripts/gallery-page.test.ts scripts/macos/capture-modes.test.ts scripts/headless/run-linux.test.ts`. Esperado: FAIL nos testes novos.

- [ ] **Step 3: Implementar.**
  - Os recortes dos desenhos, medidos nos PNGs.
  - O `snapshots.ts`, no fim, grava `index.html` (`galleryPage`) ao lado dos PNGs e copia as duas folhas para a pasta.

- [ ] **Step 4: Ver passar.** `bun test` e `bun run typecheck`. Esperado: PASS.

- [ ] **Step 5: A galeria inteira.** `SHOTS final`. Esperado: status 0 em todas as capturas, nos dois tons. O executor lê os PNGs de `shots/final/` um por um, ao lado dos recortes dos desenhos. Ele não abre o `index.html` num navegador, que abriria uma janela na mesa do dono: a página é para o dono.

- [ ] **Step 6: A janela real no Linux.**
  ```sh
  bun install --frozen-lockfile && bun run build \
    && cargo build -p linea --features control,tauri/custom-protocol \
    && LINEA_HEADLESS_ONLY=1 sh scripts/headless/run-linux.sh "sh scripts/macos/capture-modes.sh shots/linux"
  ```
  Esperado: status 0 e um PNG por modo em `shots/linux/`, com a janela no tamanho daquele modo (o revisor confere as dimensões de cada PNG contra o `window --size` do modo). Aqui não há promessa de transparência: o Xvfb não tem compositor. A transparência, a sombra e os cantos ficam provados pelas capturas do Mac do CI (Step 7; spec 6, "janela real") (R20).

- [ ] **Step 7: A janela real no Mac do CI.**
  - Antes do push, `E2E_UI` e `E2E_PLAYER` completos. Esperado: PASS, com o `base.e2e` ainda achando a capa PNG.
  - Commit, push da branch e PR em rascunho, com base `feat/fase1-player-youtube` (`gh pr create --draft --base feat/fase1-player-youtube`).
  - O `ui.yml` roda em todo `pull_request` que toca `src/**` ou `scripts/macos/**`, sem filtro de branch de base, então o PR empilhado também o dispara. Com `gh run download <id> -n ui-macos-shots`, o executor lê as capturas do Mac e o `shot.png` do job `app-linux` do `ci.yml`.
  - Esperado: os jobs verdes e as capturas com as capas CC BY, na escura e na clara.

- [ ] **Step 8: Revisão da branch inteira** (a revisão final do subagent-driven-development):
  - o diff contra `feat/fase1-player-youtube`;
  - a spec seção por seção contra a galeria;
  - os anti-objetivos da spec 2, um por um, com a captura que prova cada um.
  - Correções voltam para a task dona e repetem o passo de capturas dela.

- [ ] **Step 9: Entrega ao dono.**
  - A mensagem leva:
    - o caminho do `index.html`;
    - as capturas do Mac e do Linux;
    - as Decisões deste plano;
    - os itens da spec 8 para conferir, mais a linha auxiliar, que não foi desenhada (spec 5.1).
  - O dono aprova olhando. Depois, ele testa ao vivo no Mac dele.
  - Commit do que faltar: `test(ui): galeria completa com o desenho ao lado e capturas da janela real no Linux`.

### Task 10: O plano 6 aponta para o código novo (só documentação)

**Files:**
- **Modify:** `docs/plans/2026-12-14-fase1-traducao-romanizacao.md`.

- [ ] **Step 1: Trocar as referências da UI por nomes de símbolo, sem número de linha.**
  - **Arquitetura e Task 7 do plano 6:** "a linha auxiliar fica sob a original (`PlayingTwoCol.svelte:756-759`)" passa a dizer:
    - a lista é o `LyricLines.svelte`, e a linha auxiliar já é desenhada pela prop `aux: Record<string, string[]>`, com a romanização e depois a tradução;
    - o plano 6 só alimenta essa prop a partir do `state`, no `App.svelte`, para o `PlayingTwoCol` (Coluna e Wide);
    - o `PlayerLyrics` do modo YouTube recebe `aux: null`, porque o plano 6 diz Coluna e Wide.
  - **Os números da linha auxiliar do plano 6 não mudam** (0,72× e × 0,75, a decisão 8 do dono). Só o lugar deles muda: eles já moram no `AUX` de `look.ts`, e o plano 6 aponta para lá em vez de definir os valores no componente.
  - **O aviso de preparo:**
    - `.ptc__approx`, `WindowControls.svelte` e `top: 38px` não existem mais;
    - o aviso é uma segunda pílula do `SyncPill`, na mesma faixa reservada (`SYNC_PILL_BAND`), depois do selo quando os dois aparecem;
    - a faixa fica sob a barra do topo de 48 px, então o aviso nunca cobre um controle;
    - o teste `the_notice_never_covers_the_window_controls` mede contra `[data-regular-chrome]` no lugar de `.wc`.
  - **`App.svelte:153`, `:160`, `:242`, `:290-308` e `:75`:** viram `dock()`, `expand()`, o `onResize` do `onMount`, o `<PlayingTwoCol>` e a prop `approximateTiming`.
  - **`PlayingTwoCol.svelte:740-750` (a regra do `data-tauri-drag-region` da linha):** vira a mesma regra no `LyricLines.svelte`.
  - **A conferência de geometria que o plano 6 punha no `snapshots.ts`:** passa a ser marcas `data-optic` medidas pelo `scripts/snapshots/check.ts`. A fixture `playing2col-notice-approx` usa as capas de `COVERS`.
  - **Os seletores e campos que o plano 6 cita** (R13):
    - `.ptc__aux` vira `[data-aux]` (classe `.line__aux`), o span que o `LyricLines` já desenha;
    - `.ptc__notice` vira a segunda pílula do `SyncPill`, como acima;
    - o `aux?` da `PfbFixture` já existe depois da Task 3 deste plano; o plano 6 só o preenche;
    - o `.wc` do teste da linha 660 do plano 6 vira `[data-regular-chrome]`;
    - o que o plano 6 diz do `sync.e2e.test.ts` continua valendo, sem mudança.

- [ ] **Step 2: Conferir.** `grep -n "PlayingTwoCol.svelte:\|WindowControls\|ptc__\|App.svelte:[0-9]\|\.wc\b" docs/plans/2026-12-14-fase1-traducao-romanizacao.md` não acha nada (R13).

- [ ] **Step 3: Commit.** `docs(plano 6): a linha auxiliar e o aviso apontam para o código do redesenho`.

---

## Decisões deste plano (para o dono conferir junto com a spec 8)

A spec atualizada já resolve as miniaturas da fila (128×72), o mini-player em 320×528, as quatro mudanças de comportamento (com o `retry_lyrics`), o "não carregou" no formato do mini-player, a troca de colunas em 750 px, o véu pela parte mais clara da capa e a linha auxiliar da decisão 8. Ficam as escolhas do plano que a spec não fixa:

1. **Estados do player.** O recado fica no lugar do artista, como hoje, e não do título (R12; a spec 5.2(11) foi corrigida no mesmo PR e cita esta decisão na seção 8, item 10). "Vídeo bloqueado" não é um status do player: é a marca do item (a fila avança). O recado só aparece quando o item atual ficou marcado.
2. **O véu é medido numa grade da capa** (16×16, ou 16×9 no YouTube), e a célula mais clara decide. A borda que o `coverTint` lê não vê uma parte clara no meio da capa.
3. **"Tentando de novo" é a espera do `retry_lyrics`.** No núcleo, o estado é um só (`Retrying`). A tela mostra o texto `retrying` enquanto o pedido do botão não volta. O laço automático continua igual.
4. **"24 nas janelas pequenas"** virou um piso de 24 para toda letra, com o YouTube embaixo tendo 24 na janela de 520 como referência.
5. **O progresso do modo YouTube só mostra.** Ele não busca posição: buscar seria uma quinta mudança de comportamento, fora das quatro da spec.
6. **O mínimo do modo YouTube sobe de 480×520 para 480×536,** pela barra de 48 e pelo progresso sob o vídeo.
7. **A fixture `playing1col-tall-erro` sai.** Nenhum componente desenha `commandError`.
8. **Na fila, um item que não toca escurece só a miniatura.** Antes o título e o detalhe também caíam para 0,5. Numa linha de "Já tocadas" (0,6) isso daria 0,3 no título, abaixo do piso de 0,45 do `meta`, e 0,19 no detalhe, abaixo do piso de 0,21 do `inactive`. O texto fica inteiro, e o motivo, em laranja, diz por que o item não toca.
