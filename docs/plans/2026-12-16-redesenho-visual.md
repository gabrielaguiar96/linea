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
- **O que muda de comportamento:** a escolha da superfície (`surface.ts`) continua a mesma, com duas exceções pedidas pela spec 5.2.5:
  - "nada tocando" entra no formato compacto;
  - a barra travada continua barra sem música.
- **O que não muda:** a sincronia, a fila, a busca e o player.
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
- **Comandos pesados nunca rodam no Mac do dono.** Teste, typecheck, build, e2e e capturas rodam no PC de testes com o prefixo `on-pc`.
  - O `on-pc` sincroniza só de ida e não leva `dist/`. Por isso, todo comando que precisa do `dist/` roda o `bun run build` no mesmo `on-pc`.
  - O cargo precisa de `export PATH=$HOME/.cargo/bin:$PATH` dentro do comando.
  - Receitas, usadas pelos passos de verificação (`$SCRATCH` é uma pasta temporária do executor, fora do repositório):
    - **unidade:** `on-pc bun test` e `on-pc bun run typecheck`;
    - **capturas** (`SHOTS <pasta> [--only grupo,…]`):
      ```sh
      line=$(on-pc sh -c 'bun install --frozen-lockfile >&2 && bun run build >&2 && bun scripts/snapshots.ts shots/<pasta> <args> --pack' | grep '^LINEA-SHOTS ')
      code=$(printf '%s' "$line" | cut -d' ' -f2)
      printf '%s' "$line" | cut -d' ' -f3 | base64 -d > "$SCRATCH/<pasta>.tgz"
      mkdir -p "$SCRATCH/<pasta>" && tar -xzf "$SCRATCH/<pasta>.tgz" -C "$SCRATCH/<pasta>"
      test "$code" = 0 && jq -e '[.[] | select(.check and ((.boxes | any(.pass | not)) or (.optics | length > 0) or (.margins | length > 0) or (.english | length > 0)))] | length == 0' "$SCRATCH/<pasta>/report.json"
      ```
      - O `--pack` imprime numa linha só, `LINEA-SHOTS <status> <base64 do .tgz>`, com os PNGs, o `report.json` e o `index.html`. Todo o resto sai no stderr.
      - O status viaja **dentro da linha**, porque o status de um pipeline é o do último comando (o `tar`), não o da medição.
      - O último comando confere duas vezes: o status e o `report.json`, que precisa ter zero falhas nas capturas com `check`. "Esperado: status 0" nos passos quer dizer que essa última linha saiu com 0. Sem a linha `LINEA-SHOTS`, o `code` fica vazio e a conferência falha;
    - **e2e da janela (`E2E_UI`):**
      ```sh
      on-pc sh -c 'export PATH=$HOME/.cargo/bin:$PATH && bun install --frozen-lockfile && bun run build \
        && cargo build -p linea --features control,tauri/custom-protocol \
        && LINEA_E2E=1 LINEA_LRCLIB_URL=http://127.0.0.1:47912 LINEA_NETEASE_URL=http://127.0.0.1:47912 \
           sh scripts/headless/run-linux.sh "bun test tests/e2e"'
      ```
    - **e2e do player (`E2E_PLAYER`):** a mesma preparação, com o comando do player do `AGENTS.md` (`LINEA_E2E_PLAYER=1 LINEA_YT_FAKE=1`, portas 47913 e 47914, `tests/e2e/player.e2e.test.ts`).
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
  - **Linha auxiliar:** 0,6 do tamanho da linha, peso 500, opacidade da linha × 0,8, sem karaokê, nunca na barra.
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
  - `current` ≥ 4,5:1;
  - `meta` (título, artista, tempos, letra sem tempo, títulos de linha das listas, mensagens de estado) ≥ 3:1;
  - `control` (ícones e transporte) ≥ 3:1;
  - `inactive` (linhas fora da atual) ≥ 1,6:1.
- **Medição óptica:**
  - nenhuma caixa de texto marcada fica sob a barra do topo, exceto os botões da própria barra;
  - nenhuma caixa cruza um canto arredondado de 18 px;
  - grupos iguais têm margens iguais: o bloco de baixo, 20/20/18; a barra do topo, 10 dos dois lados.
- **Atributos que os e2e leem e que ficam como estão:**
  - `data-surface`, `data-action=*`, `data-player-tab`, `data-regular-chrome` e `data-regular-panel`;
  - `.ptc__body`, `[data-lyrics-scroller]` (com o selo como irmão dentro do mesmo pai), `[data-sync-status]` e `[data-line]`;
  - `.yt__strip`, `.yt__panel`, `[data-player-band]`, `data-player-layout`, `data-player-size`, `data-player-status`, `data-player-reason`, `data-player-tinted` e `data-player-backdrop`;
  - `[data-queue-index]`, `data-queue-current`, `[data-queue-header]`, `[data-result-index]`, `[data-thumb]`, `[data-title]`, `[data-kind]`, `[data-channel]`, `[data-duration]` (texto "· m:ss"), `[data-square]`, `[data-song-backdrop]`, `[data-search-input]` e `[data-search-error]`;
  - `data-playing` no tocar/pausar do `.yt__strip`;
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
| `design.test.ts`: `lyricsFontSize`, `lineRole`, "o default da preferência é large", constantes da fila e do cromo | saem; entram `look.test.ts` (`lyricFontPx`, `lineLook`, escala padrão 1) | 2, 3 |
| `transport.test.ts`: `formatRemaining` | "−2:23" com U+2212 | 2 |
| `i18n.test.ts` | `openPlayer` e `playSomething` novos; chaves `nowPlayingSection` e `playedSection` | 2 |
| `syncPill.test.ts`: "the band the pill takes is below its box" | `SYNC_PILL_BAND` = 42 ≥ 8 + 26 + 8 | 2 |
| `lyricLens.test.ts`, `panelContrast.test.ts`, `src/player/backdrop.test.ts` | saem com os módulos; os testes de WCAG vão para `contrast.test.ts` e o véu para `veil.test.ts` | 2, 3, 7 |
| `twoColumn.test.ts`: `columnSplit`, `lyricsRect`, `coverWidth`, `panelWidth`, `preferredPanelWidth`, `liveTwoColumnProgress`, `snappedTallSurface`, `searchOwnsColumn` | saem (o morph vira troca); ficam `smoothstep` e `twoColumnProgress` | 4 |
| `ui.e2e.test.ts` e `player.e2e.test.ts`: `gone.scrollerTop` / `scrollerTop` `toBe(0)` depois do aviso | `toBe(SYNC_PILL_BAND)` (a faixa fica reservada) | 3, 7 |
| `dock.test.ts`: "visibilidade do transporte", "largura do cluster", `dockLineFitScale`, "a cadeia largura → fonte", `dockThumbSize` | transporte sempre visível, linha com reticências e capa fixa de 48 | 5 |
| `surface.test.ts` | `idle` com `dockLocked` dá `bar`; `compactFor("idle", …)` é `true` | 5, 6 |
| `player.e2e.test.ts`: `reset()` termina em 600×600 (`WINDOW_DEFAULT`) | termina no mini-player 320×590 de "nada tocando"; testes que precisam de um tamanho comum o definem depois de a faixa tocar | 6 |
| `layout.test.ts` | barra de 48, vídeo encostado no topo, faixa de 72 (`STRIP_HEIGHT`), mínimo 480×536, sem `backdrop` no layout | 7 |
| `player.e2e.test.ts`: bandas `[50, 50]` em 1100×600 | `[102, 450, 450]` | 7 |
| `player.e2e.test.ts`, `capture-modes.sh`, `snapshots.ts`: 810×520 e 480×520 | 810×536 e 480×536 (o mínimo novo) | 7 |
| `searchFit.test.ts` | o campo tem 36 nas duas fileiras | 8 |

## Mapa de arquivos

- **Novos em `src/lib/`:**
  - `look.ts`: os números do design, `lyricFontPx`, `lineLook` e `auxLook`;
  - `contrast.ts`: `RGB`, `relativeLuminance`, `contrastRatio` e `over`;
  - `veil.ts`: `readCells` e `veilFor`;
  - `playingLayout.ts`: `columnLayout` e `wideLayout`;
  - `strokeIcons.ts`;
  - os componentes `Backdrop`, `LyricLines`, `NowPlayingBlock`, `ProgressBar`, `Transport`, `StateMessage`, `StrokeIcon`, `NoLyricsScreen` e `YouTubeMark` (`.svelte`);
  - os testes de cada módulo puro.
- **Reescritos por dentro, com o mesmo nome:** `PlayingTwoCol.svelte` (coluna e lado a lado), `DockBar.svelte`, `IdleScreen.svelte`, `LyricsStates.svelte`, `SyncPill.svelte`, `src/player/{PlayerChrome,YouTubeSurface,PlayerStrip,PlayerLyrics,QueuePanel,QueueRow,SearchPanel,SearchResultRow}.svelte` e `src/player/layout.ts`.
- **Apagados quando o último chamador sai:** `src/lib/lyricLens.ts` (Task 3), `src/lib/panelContrast.ts` e `src/player/backdrop.ts` (Task 7), com os testes deles.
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
  - `src/lib/fixtures.test.ts`.
- **Modify:**
  - `scripts/snapshots.ts`;
  - `src/lib/fixtures.ts`;
  - `src/lib/artwork.ts` e `src/lib/reviewFixes.test.ts`;
  - `src/App.svelte` (o parâmetro `tone`);
  - `src/lib/PlayingTwoCol.svelte` (só as marcas `data-contrast` nas linhas e no título, para a medição ter o que medir antes do redesenho);
  - `.gitignore` (`shots/`).

**Interfaces:**
- **Produces:**
  - `type Role = "current" | "meta" | "control" | "inactive"` e `ROLE_MIN: Record<Role, number> = { current: 4.5, meta: 3, control: 3, inactive: 1.6 }` (`check.ts`);
  - `type Box = { label: string; role: Role; x: number; y: number; width: number; height: number; color: { r: number; g: number; b: number; a: number } }`, em pixels CSS;
  - `contrastOf(color: Box["color"], background: RGB[]): number`: compõe a cor sobre cada pixel (alfa normal, em sRGB) e devolve a menor razão;
  - `opticFailures(boxes: Box[], size: { width: number; height: number }, rules: { topBar: number; radius: number; exempt?: string[] }): string[]`;
  - `marginFailures(groups: { name: string; x: number; y: number; width: number; height: number }[], size): string[]`, com `MARGIN_RULES = { "bottom-block": { left: 20, right: 20, bottom: 18 }, "top-bar": { left: 10, right: 10 } }` e tolerância de 1 px;
  - `englishLeaks(texts: string[]): string[]`: os textos iguais a um `STRINGS.en[k]` que difere de `STRINGS["pt-BR"][k]`;
  - `type Shot = { fixture: string; width: number; height: number; group: string; tones: ("dark" | "light")[]; check: boolean; name?: string }` e `SHOTS: Shot[]` (`shots.ts`). O `check` liga a medição como portão daquela captura;
  - `fixtureFor(name: string, tone: "dark" | "light"): PfbFixture | null` (`fixtures.ts`). O `App.svelte` lê `?fixture=<nome>&tone=<tom>` por ela, com `dark` como padrão;
  - `COVERS = { dark: "/fixture-covers/dirty-wings.jpg", light: "/fixture-covers/the-beautiful-machine.jpg" }`, com as outras quatro capas para as miniaturas das listas.

- [ ] **Step 1: Branch e documentos.**
  ```sh
  git switch -c feat/redesenho-visual feat/fase1-player-youtube
  git merge --no-ff docs/redesenho-visual -m "merge: spec, desenhos e plano do redesenho visual (e os planos 6 a 8 de main)"
  ```
  Esperado: o merge entra sem conflito. A branch de docs só acrescenta arquivos em `docs/`.

- [ ] **Step 2: As capas.**
  - Copiar as seis de `landing/assets/covers/` do repositório antigo (`lyric-overlay-plus`), reduzidas a 600 px no lado maior, em JPEG de qualidade ~82.
  - No Mac, isso é leve: `sips -Z 600 -s formatOptions 82 <origem> --out tests/fixtures/covers/<nome>.jpg`.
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
    - `english_on_a_portuguese_system_leaks`: `englishLeaks(["Nada tocando", "Nothing playing", "Gravity"])` dá `["Nothing playing"]`.
  - **`fixtures.test.ts`:**
    - `every_fixture_wears_both_tones`: para cada nome de `PFB_FIXTURES` que tem capa, a capa de `fixtureFor(nome, "dark")` difere da de `"light"`, e a de `light` é `COVERS.light`;
    - `every_shot_names_a_fixture`: todo `SHOTS[i].fixture` existe.
  - **`reviewFixes.test.ts`:** `F11: the rig's covers are their own image URL`.
    - `artworkDataUrl("/fixture-covers/ashes.jpg")` resolve para o mesmo texto, sem chamar o `invoke`;
    - `artworkDataUrl("/Users/x/cover.jpg")` ainda passa pelo `invoke`: só o prefixo exato do rig é aceito.

- [ ] **Step 4: Rodar e ver falhar.** `on-pc bun test scripts/snapshots src/lib/fixtures.test.ts src/lib/reviewFixes.test.ts`. Esperado: FAIL nos testes novos.

- [ ] **Step 5: Implementar.**
  - **`artwork.ts`:** só um caminho que começa com o prefixo exato `/fixture-covers/` devolve a si mesmo, como o `data:` de hoje. Qualquer outro caminho continua passando pelo `artwork_data_url`, para que uma capa do disco nunca vire uma `<img>` quebrada.
  - **`fixtures.ts`:**
    - as capas passam a vir de `COVERS`, e as miniaturas da fila e da busca também;
    - saem os SVGs `DARK_COVER`, `BRIGHT_COVER`, `FIXTURE_THUMB`, `videoThumb` e `songArt`;
    - a `BASE` vira "Gravity" de "Josh Woodward", com as cinco linhas do `lote1.png`;
    - os itens do YouTube viram "Saboteurs", "Gravity", "Let It In", "Space Camp" e "The Key", do canal "Josh Woodward";
    - saem as duplicatas de tom (`*-bright`, `playing1col-dark`, `playing1col-tall-dark`), a `playing2col-tinted` (o caminho do vidro tingido acaba na Task 3) e a `playing1col-tall-erro`. Esta última existe só no `fixtures.ts`: nenhum componente desenha `commandError`, então não há o que capturar.
  - **`fixtureFor`:** troca a capa da fixture e a miniatura do item atual do YouTube pela capa do tom.
  - **`measure.ts`** (expressões em texto para o `Runtime.evaluate`):
    - `MARKED_BOXES`: as caixas de cada `[data-contrast]`.
      - O retângulo é a união dos `Range.getClientRects()` dos nós de texto do elemento; num `svg`, é o `getBoundingClientRect()`.
      - A cor é o `color` computado (ou o `fill` do `svg`), com o alfa multiplicado pelo `opacity` de cada ancestral.
    - `HIDE_MARKED`: um `<style>` que deixa `[data-contrast]` e os filhos com `color: transparent`, `fill`/`stroke: transparent` e `text-shadow: none`. Não usa `visibility`, que apagaria também o fundo de um botão.
    - `VISIBLE_TEXTS`: os textos visíveis, mais `aria-label` e `title`.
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
    - aceita `--only <grupo,…>` e `--pack`;
    - sai com 1 se alguma captura com `check: true` falhou, e escreve no stderr um resumo de uma linha por falha;
    - a lista atual de capturas vai para `shots.ts`, com `check: false` em todas. Cada task visual liga as dela.
  - **`PlayingTwoCol.svelte`:** `data-contrast` nas linhas (`current` na atual, `inactive` nas outras) e `meta` no título. É provisório: a Task 3 reescreve o componente com as marcas definitivas.

- [ ] **Step 6: Rodar e ver passar.** `on-pc bun test` e `on-pc bun run typecheck`. Esperado: PASS.

- [ ] **Step 7: A galeria de antes.** `SHOTS t1`. Esperado:
  - status 0, porque nenhuma captura tem `check`;
  - cada PNG em pt-BR, com as capas reais;
  - o `report.json` traz razões medidas nas linhas e no título de hoje.
  - O revisor lê `playing1col-tall-*` nos dois tons e confere no relatório que o tom claro mede menos que o escuro. É a prova de que a medição enxerga a capa.

- [ ] **Step 8: Commit.**
  ```sh
  git add tests/fixtures/covers scripts/snapshots scripts/snapshots.ts src/lib/fixtures.ts src/lib/fixtures.test.ts src/lib/artwork.ts src/lib/reviewFixes.test.ts src/App.svelte src/lib/PlayingTwoCol.svelte .gitignore
  git commit -m "test(ui): galeria em pt-BR com capas CC BY e medição de contraste e de geometria nas capturas"
  ```

### Task 2: Fundamentos: números, véu, contraste, ícones e textos

**Files:**
- **Create:** `src/lib/{look.ts,look.test.ts,contrast.ts,contrast.test.ts,veil.ts,veil.test.ts,strokeIcons.ts}`.
- **Modify:**
  - `src/lib/icons.ts` (glifos cheios `backward`, `forward` e `equalizer`, à mão, com comentário como o do `plus`);
  - `src/lib/{i18n.ts,i18n.test.ts,syncPill.ts,syncPill.test.ts,transport.ts,transport.test.ts}`;
  - `src/player/{queue.ts,queue.test.ts,backdrop.ts}` (o `backdrop.ts` passa a importar de `contrast.ts`);
  - `src/lib/lyricLens.ts` (reexporta de `contrast.ts` até sair, na Task 3);
  - `src/lib/design.ts` (`LYRIC_TEXT_SCALE` relativo a 1).

**Interfaces:**
- **Produces (`look.ts`):**
  - `TOP_BAR = { height: 48, button: 30, icon: 16, stroke: 1.6, padX: 10, gap: 4, color: "rgba(255,255,255,0.75)", activeFill: "rgba(255,255,255,0.16)", activeRadius: 7 }`;
  - `BOTTOM_BLOCK = { marginX: 20, marginBottom: 18, thumb: 40, thumbRadius: 6, titlePx: 14, titleWeight: 650, artistPx: 13, artistAlpha: 0.62, scrim: 190, row: 40, rowGap: 12, timeGap: 4, timeRow: 13, transportGap: 8, transportRow: 36 }`;
  - `bottomBlockHeight(): number`: 40 + 12 + 4 + 4 + 13 + 8 + 36 = 117;
  - `PROGRESS = { height: 4, track: "rgba(255,255,255,0.22)", fill: "rgba(255,255,255,0.85)", timePx: 10.5, timeAlpha: 0.62, hit: 16 }`;
  - `TRANSPORT = { regular: { play: 30, skip: 22, gap: 32 }, compact: { play: 24, skip: 18, gap: 24 }, bar: { play: 20, skip: 16, gap: 14 } }` (tamanho dos glifos em px);
  - `LYRICS = { weight: 750, tracking: "-0.01em", lineHeight: 1.18, gapEm: 0.55, minPx: 24, maxPx: 40, distantBlurPx: 1.2, refs: { column: { width: 380, px: 30 }, wide: { width: 820, px: 32 }, youtubeBeside: { width: 396, px: 28 }, youtubeBelow: { width: 520, px: 24 } } }`;
  - `AUX = { sizeRatio: 0.6, weight: 500, opacityRatio: 0.8 }`;
  - `PILL = { height: 26, top: 8, fill: "rgba(255,255,255,0.14)", textPx: 12, weight: 550 }` e `SYNC_PILL_BAND = 42`, que fica em `syncPill.ts` no lugar de `SYNC_PILL_CLEARANCE`;
  - `LIST = { highlight: "rgba(255,255,255,0.10)", radius: 10, sectionPx: 11, sectionWeight: 700, sectionTracking: "0.06em", sectionAlpha: 0.5, controlAlpha: 0.55, disabledAlpha: 0.3, playedAlpha: 0.6, titlePx: 14, detailPx: 13, detailAlpha: 0.62 }`;
  - `SEARCH = { field: 36, fieldRadius: 10, fieldFill: "rgba(255,255,255,0.12)", add: 28, addFill: "rgba(255,255,255,0.14)" }`;
  - `BACKDROP = { blurPx: 60, saturate: 1.6, brightness: 0.58, scale: 1.25, veilTop: 0.1, veilBottom: 0.3, maxExtra: 0.6, fallback: "#14141a" }`;
  - `SWITCH_MS = 180`;
  - `type LyricKind = keyof typeof LYRICS.refs` e `lyricFontPx(kind: LyricKind, width: number, scale = 1): number`;
  - `type LineLook = { opacity: number; blurPx: number; role: "current" | "inactive" | "meta" }`, `lineLook(index: number, currentIndex: number | null, synced: boolean): LineLook` e `auxLook(line: LineLook): { opacity: number; sizeRatio: number; weight: number }`.
- **Produces (`contrast.ts`):** `type RGB = { r: number; g: number; b: number }` (de 0 a 1), `relativeLuminance(c: RGB)`, `contrastRatio(l1, l2)` e `over(color: RGB, alpha: number, bg: RGB): RGB`. A Task 1 usa canais de 0 a 255 no `check.ts`, que converte antes de chamar.
- **Produces (`veil.ts`):**
  - `readCells(image: HTMLImageElement, aspect: "square" | "16:9"): RGB[] | null`: uma grade de 16×16 ou 16×9, com o recorte 16:9 do `readThumbnail` de hoje; `null` se o canvas falhar;
  - `veilFor(cells: RGB[]): number`: o preto extra, de 0 a `BACKDROP.maxExtra`, em passos de 0,01.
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
    test("the_aux_line_follows_its_line", () => expect(auxLook(lineLook(2, 3, true))).toEqual({ opacity: 0.24, sizeRatio: 0.6, weight: 500 }));
    test("the_bottom_block_is_117_tall", () => expect(bottomBlockHeight()).toBe(117));
    ```
  - **`contrast.test.ts`:** os três testes de WCAG de `lyricLens.test.ts` ("branco sobre preto é 21:1", ordem dos argumentos, `#101216`), mais `over_is_alpha_in_srgb`: `over({r:1,g:1,b:1}, 0.3, {r:0.2,g:0.2,b:0.2})` dá 0,44 por canal.
  - **`veil.test.ts`:**
    - `a_dark_cover_gets_no_extra_veil`: 256 células `{0.15, 0.05, 0.05}` dão `0`;
    - `a_white_cover_gets_the_least_veil_that_passes_every_role`: 256 células brancas dão `v > 0`. Com `v`, o modelo (célula × 0,58, véu de 0,10 e `v`) passa branco 1 ≥ 4,5, branco 0,75 ≥ 3, branco 0,62 ≥ 3 e branco 0,28 ≥ 1,6; com `v − 0.01`, algum falha;
    - `the_brightest_cell_decides_the_veil`: 240 células vermelho-escuras e 16 brancas dão o mesmo véu que 256 brancas (Review Focus 1);
    - `never_above_the_cap`: o resultado é `<= BACKDROP.maxExtra` sempre;
    - `a_veil_read_for_another_cover_is_never_shown`: `stamped({ key: "a.jpg", value: 0.3 }, "b.jpg")` é `null` (o `stamp.ts` de hoje, usado pelo `Backdrop`; Review Focus 2).
  - **`syncPill.test.ts`:**
    - `the_pill_says_working_or_done`: `syncPillKind(false, { status: "transcribing" })` é `"working"`; `(true, { status: "corrected" })` é `"done"`; `(true, { status: "unavailable" })` e `(false, { status: "unavailable" })` são `"plain"`;
    - o teste da faixa passa a `expect(SYNC_PILL_BAND).toBe(42)` e `>= PILL.top + PILL.height + 8`.
  - **`transport.test.ts`:** `formatRemaining(84_000, 227_000)` é `"−2:23"`, com U+2212; sem duração, continua `"—"`.
  - **`queue.test.ts`:**
    - `sections_split_played_now_and_next`: com 5 itens e `current = 2`, dá `{ played: [0, 1], now: 2, next: [3, 4] }`;
    - com `null` ou fora da fila, dá `{ played: [], now: null, next: [0, 1, 2, 3, 4] }`.
  - **`i18n.test.ts`:**
    - `openPlayer`: "Tocar pelo YouTube" / "Play with YouTube";
    - `playSomething`: "Toque uma música em qualquer player e a letra aparece aqui" / "Play a song in any player and the lyrics show up here";
    - as chaves `nowPlayingSection` ("Tocando agora" / "Now playing") e `playedSection` ("Já tocadas" / "Played") existem nos dois idiomas.

- [ ] **Step 2: Ver falhar.** `on-pc bun test src/lib src/player`. Esperado: FAIL nos testes novos.

- [ ] **Step 3: Implementar** com as assinaturas acima.
  - **`lyricFontPx`:** `min(max(ref.px × width / ref.width, LYRICS.minPx), LYRICS.maxPx) × scale`.
  - **`lineLook`:**
    - sem tempo, 0,85, papel `meta`;
    - com tempo e sem atual, vale como se a atual fosse −1;
    - distância 0 é a atual, −1 a anterior, +1 a próxima, e |d| ≥ 2 é distante.
  - **`veilFor`:**
    1. pega a célula de maior luminância relativa;
    2. aplica `× BACKDROP.brightness` e o véu de topo (`over(preto, 0.10)`);
    3. procura por bisseção o menor preto extra (passos de 0,01, arredondado para cima) que faz os quatro papéis passarem (branco 1 ≥ 4,5; 0,75 ≥ 3; 0,62 ≥ 3; 0,28 ≥ 1,6, todos com `over`).
    - O modelo ignora o `saturate`. Se a medição das capturas reprovar uma capa clara que o modelo aprova, sobe-se uma margem única `VEIL_MARGIN` (somada a cada mínimo), nunca um ajuste por capa.
  - **`design.ts`:** `DEFAULT_LYRIC_TEXT_SCALE = LYRIC_TEXT_SCALE.medium` (1), e `lyricTextScale(undefined)` cai em `medium`.

- [ ] **Step 4: Ver passar.** `on-pc bun test` e `on-pc bun run typecheck`. Esperado: PASS.

- [ ] **Step 5: Commit.** `feat(ui): números do redesenho, véu por luminância, contraste, ícones de traço e textos novos`.

### Task 3: Tocando, coluna (tela 1), estados da letra (tela 7), selo e linha auxiliar

**Files:**
- **Create:**
  - `src/lib/{Backdrop,LyricLines,NowPlayingBlock,ProgressBar,Transport,StateMessage,StrokeIcon}.svelte`;
  - `src/lib/playingLayout.ts` e `src/lib/playingLayout.test.ts`.
- **Modify:**
  - `src/lib/{PlayingTwoCol,LyricsStates,SyncPill}.svelte`;
  - `src/player/{PlayerChrome,RegularWindow,PlayerLyrics}.svelte` (a barra nova e a lista comum; o resto do YouTube é da Task 7);
  - `src/App.svelte`: a barra ocupa a largura inteira (`chromeWidth = size.width`) e o `PlayingTwoCol` recebe `layout: "column" | "wide"` a partir de `surface`;
  - `src/lib/fixtures.ts`, `scripts/snapshots/shots.ts` e `tests/e2e/ui.e2e.test.ts`.
- **Delete:** `src/lib/lyricLens.ts` e `src/lib/lyricLens.test.ts`.

**Interfaces:**
- **Consumes:** `look.ts`, `veil.ts`, `contrast.ts`, `syncPillKind`, `STROKE_ICONS` e `SYNC_PILL_BAND` (Task 2).
- **Produces:**
  - **`Backdrop.svelte`:**
    - props `{ src: string | null; aspect: "square" | "16:9" }`;
    - pinta o fundo de borda a borda (imagem com o filtro de `BACKDROP`, o véu em gradiente e o véu extra de `veilFor`, carimbado com o `src` pelo `stamped`);
    - sem `src`, ou antes de ler a capa, pinta `BACKDROP.fallback` com o gradiente;
    - expõe `data-backdrop-veil="<número>"`, não pega ponteiro e leva `data-tauri-drag-region`.
  - **`LyricLines.svelte`:**
    - props `{ lines: LyricLine[]; currentLineId: string | null; synced: boolean; positionMs: number; calibrationOffsetMs: number; fontPx: number; padX: number; anchor?: number; pill: { text: string; kind: "working" | "done" | "plain" } | null; reserveBand: boolean; aux?: Record<string, string[]> | null; onSeekLine?: (line: LyricLine) => void }`;
    - renderiza um pai com o `SyncPill` e o `[data-lyrics-scroller]` como irmãos;
    - a faixa `SYNC_PILL_BAND` fica reservada sempre que `reserveBand`;
    - a linha atual fica na fração `anchor` (padrão 0,5) da altura do scroller;
    - mantém a rolagem manual (`shouldAutoFollow`), o karaokê (`wordPieces`), as bolinhas (`InstrumentalDots`, sem mudar a animação), o fade nas bordas que têm mais letra e o toque na linha para buscar (com `onSeekLine`).
    - As linhas levam `dir="auto"`, `data-line`, `data-active` e `data-contrast` (o `role` do `lineLook`).
    - O `aux[lineId]` vira um `<span class="line__aux" data-aux>` por item, em bloco, sob o texto, com o `auxLook`. É o encaixe que o plano 6 alimenta.
  - **`ProgressBar.svelte`:**
    - props `{ positionMs; durationMs; onSeek?: (fraction: number) => void; showTimes?: boolean; height?: number }`;
    - o arrasto e o teclado (`scrubStep`, `fractionAtX`, `adjustedSeekFraction`, `progressAccessibilityValue`, `role="slider"`) saem do fio de hoje do `PlayingTwoCol`, com o `Origem:` dele;
    - os tempos ficam embaixo: `formatTime` à esquerda e `formatRemaining` à direita.
  - **`Transport.svelte`:** props `{ isPlaying; size: "regular" | "compact" | "bar"; onPrevious; onPlayPause; onNext; skipDisabled?: boolean }`, com os glifos `backward`, `play`/`pause` e `forward`, e `data-action="previous" | "playPause" | "next"`.
  - **`NowPlayingBlock.svelte`:** props `{ title; artist; cover: string | null; positionMs; durationMs; isPlaying; onPlayPause; onPrevious; onNext; onSeek? }`, com o gradiente de 190 px atrás, `data-optic="bottom-block"` e título e artista `data-contrast="meta"`.
  - **`StateMessage.svelte`:** props `{ spinner?: boolean; title: string; detail?: string | null; action?: { label: string; onClick: () => void } | null; size: "lyric" | "panel" }`:
    - `lyric`: título de 19 px, peso 650, e indicador de 22 px;
    - `panel`: título de 15 px, peso 600;
    - detalhe de 14 px, branco 60%;
    - o botão é uma pílula branca de 40 px com texto escuro.
  - **`playingLayout.ts`:** `columnLayout(width: number, height: number): { lyrics: Rect; block: { x: number; width: number; bottom: number } }`, com `lyrics = { x: 0, y: 48, width, height: height − 48 − 18 − 117 }`.

- [ ] **Step 1: Testes que falham.**
  - **`playingLayout.test.ts`:**
    - `column_layout_at_380x600`: `columnLayout(380, 600)` dá `{ lyrics: { x: 0, y: 48, width: 380, height: 417 }, block: { x: 20, width: 340, bottom: 18 } }`;
    - `a_short_window_gives_no_negative_box`: `columnLayout(320, 100).lyrics.height` é 0.
  - **`ui.e2e.test.ts`:**
    - o "timed lyrics whose sync ended…" passa a esperar `gone.scrollerTop` igual a `SYNC_PILL_BAND` (importado de `src/lib/syncPill.ts`);
    - teste novo `the_bottom_block_and_the_bar_are_always_shown`: com a faixa tocando em 380×600, sem nenhum evento de mouse, `[data-action=playPause]`, o título (`[data-optic=bottom-block] [data-contrast=meta]`) e `[data-action=hideWindow]` existem e têm `getBoundingClientRect().height > 0` e `opacity` computada 1.
  - **`fixtures.ts`, as capturas novas** (grupo `column`, `check: true`, 380×600, dois tons): `playing-column`, `playing-resolving`, `playing-unsynced`, `playing-instrumental`, `playing-words`, `playing-syncing`, `playing-sync-done` (sincronia `corrected` sobre letra com tempo), `playing-aux` (duas linhas auxiliares sob as três linhas do meio), `playing-nocover` (`cover: null`), `playing-long` (título, artista e uma linha de 120 caracteres sem espaço) e `playing-rtl` (linhas em hebraico). A busca na coluna fica para a Task 8.

- [ ] **Step 2: Ver falhar.** `on-pc bun test src/lib/playingLayout.test.ts`. Esperado: FAIL.

- [ ] **Step 3: Implementar.**
  - **`PlayingTwoCol.svelte`:**
    - **Estrutura**, nesta ordem: `Backdrop` → `.ptc__body` (`LyricLines`, `LyricsStates` ou o painel da busca) → `NowPlayingBlock`.
    - **Retângulo da letra:** em `layout="column"`, a letra fica no `columnLayout().lyrics`; o `layout="wide"` desenha a coluna até a Task 4.
    - **Tamanho da letra:** `lyricFontPx("column", width, textScale)`, com `padX` 20.
    - **O que sai:** o vidro, a lente, os scrims e a tinta da borda; o hover do tempo; o fio de 3 px (o progresso agora é o do bloco); o selo de 44 px.
    - **O que fica:** a prop `approximateTiming` e o selo dela, `onSeek` no toque da linha, `skipDisabled` e o painel da barra no lugar da letra.
  - **`PlayerChrome.svelte`:**
    - 48 px, sem bolhas;
    - ✕ – à esquerda, e à direita "encolher" (se `onDock`) e as abas;
    - a aba ativa ganha `TOP_BAR.activeFill`;
    - `StrokeIcon` nos glifos, `data-optic="top-bar"` e `data-contrast="control"` em cada ícone;
    - o `onLeave` passa para o grupo da direita, antes das abas.
  - **`RegularWindow.svelte`:** a barra com `height: 48px` e a largura dada. A busca no "nada tocando" começa em `top: 48px`.
  - **`LyricsStates.svelte`:** só o "procurando" na coluna: `StateMessage` com `spinner` e `t("loadingLyrics")`, no lugar das barras redigidas. O ramo "sem letra" fica para a tela sem letra (Task 6).
  - **`SyncPill.svelte`:**
    - 26 px, alinhado ao início da letra (`left: padX`), `top: PILL.top`;
    - com `kind="working"`, um anel de 12 px girando antes do texto; com `done`, o `check` de 12 px;
    - mantém `data-sync-status` e `pointer-events: none`, e não tem caractere de ✓ no texto.
  - **`PlayerLyrics.svelte`:** troca a lista própria pelo `LyricLines` (`lyricFontPx("youtubeBeside" | "youtubeBelow", …)` fica para a Task 7; aqui, o mesmo tamanho de hoje).
  - **`App.svelte`:** passa `pill: { text: pill.text, kind: syncPillKind(synced, sync) }` e `reserveBand: lines.length > 0`.

- [ ] **Step 4: Ver passar.** `on-pc bun test` e `on-pc bun run typecheck`. Esperado: PASS.

- [ ] **Step 5: e2e.** `E2E_UI`. Esperado: PASS, com o `scrollerTop` novo.

- [ ] **Step 6: Capturas.** `SHOTS t3 --only column`. Esperado: status 0 (todas as do grupo `column` passam nos quatro papéis, na óptica, nas margens e sem inglês). O revisor lê os 22 PNGs e confere contra o quadro 1 da direita do `lote1.png` e o quadro 8 do `lote2.png`:
  - a letra começa perto de 150 px do topo, à esquerda;
  - ~5 linhas visíveis;
  - o bloco de baixo como no desenho;
  - a letra não pula com o selo (`playing-syncing` contra `playing-column`: a primeira linha no mesmo y);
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
- **Produces:** `wideLayout(width: number, height: number): { cover: { x: 48; y: 64; size: number }; meta: { x: 48; y: number; width: number }; lyrics: Rect; anchor: number }`:
  - `size = min(height − 260, round(0.366 × width))`;
  - `meta.y = 64 + size + 16`;
  - `lyrics = { x: 48 + size + 64, y: 48, width: width − (48 + size + 64) − 40, height: height − 48 − 24 }`;
  - `anchor = (64 + size / 2 − (48 + SYNC_PILL_BAND)) / (lyrics.height − SYNC_PILL_BAND)`: a linha atual fica na altura do meio da capa.

- [ ] **Step 1: Testes que falham.**
  - **`playingLayout.test.ts`:**
    - `wide_layout_at_820x560`: a capa tem 300 em (48, 64), `meta.y` é 380, `lyrics` é `{ x: 412, y: 48, width: 368, height: 488 }` e `anchor` ≈ 0,278;
    - `the_cover_fits_the_height`: `wideLayout(1100, 500).cover.size` é 240;
    - `the_cover_follows_the_width`: `wideLayout(760, 560).cover.size` é 278 e `lyrics.x` é 390.
  - **`ui.e2e.test.ts`:** `crossing_the_switch_back_and_forth_leaves_one_transport` (Review Focus 4):
    1. com a faixa tocando, `window --size` em 740×560, 760×560, 740×560 e 760×560, sem esperar entre elas;
    2. depois, `surfaceIs("wide")`;
    3. o `document.querySelectorAll('[data-action=playPause]').length` é 1;
    4. `ctl click "[data-action=playPause]"` muda o `playing` do estado.

- [ ] **Step 2: Ver falhar.** `on-pc bun test src/lib/playingLayout.test.ts`. Esperado: FAIL.

- [ ] **Step 3: Implementar.**
  - **`layout="wide"`:**
    - capa nítida (`<img>`, cantos de 10, sombra `0 12px 40px rgba(0,0,0,0.45)`) no retângulo da capa;
    - sob ela, título de 17 px, artista de 15 px, `ProgressBar` na largura da capa e `Transport` `regular` centrado;
    - a letra em `wideLayout().lyrics`, com `lyricFontPx("wide", width, textScale)`, `padX` 0 e o `anchor` dado;
    - sem divisória e sem segundo painel;
    - a busca da barra ocupa o retângulo da letra.
  - **A troca:**
    - a superfície continua a do `surfaceFor`, que troca em `twoColumnProgress > 0.5` (largura acima de 750);
    - a disposição nova entra com `opacity` de 0 a 1 em `SWITCH_MS`, sem animação de saída, então nunca há dois transportes montados;
    - com `prefers-reduced-motion`, sem animação.
  - **`twoColumn.ts`:** sai o que ficou sem chamador (a tabela de expectativas), com os testes.

- [ ] **Step 4: Ver passar.** `on-pc bun test` e `on-pc bun run typecheck`. Esperado: PASS.

- [ ] **Step 5: e2e.** `E2E_UI`. Esperado: PASS.

- [ ] **Step 6: Capturas.**
  - Grupos novos, todos com `check: true`:
    - `wide`: `playing-wide`, `playing-wide-syncing` e `playing-wide-long`, a 820×560;
    - `switch`: `playing-auto`, sem `surface` forçada, a 650×560, 700×560 e 760×560.
  - Comando: `SHOTS t4 --only column,wide,switch`. Esperado: status 0.
  - O revisor confere contra o quadro 2 do `lote1.png`:
    - capa de 300 a 48 da borda e a 64 do topo;
    - letra em x≈412 com 32 px;
    - a linha atual na altura do meio da capa;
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

- [ ] **Step 2: Ver falhar.** `on-pc bun test src/lib/dock.test.ts src/lib/surface.test.ts`. Esperado: FAIL.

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
    - todas no grupo `dock`, com `check: true`.

- [ ] **Step 4: Ver passar.** `on-pc bun test` e `on-pc bun run typecheck`. Esperado: PASS.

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
- **Create:** `src/lib/{NoLyricsScreen,YouTubeMark}.svelte`.
- **Modify:**
  - `crates/linea-core/src/playback/{hub.rs,tests.rs}`;
  - `src-tauri/src/media_commands.rs` e `src-tauri/src/lib.rs` (o comando novo nos dois `generate_handler!`);
  - `src/lib/{IdleScreen,LyricsStates}.svelte`;
  - `src/lib/{surface.ts,surface.test.ts}` e `src/App.svelte`;
  - `src/lib/fixtures.ts` e `scripts/snapshots/shots.ts`;
  - `tests/e2e/{player.e2e.test.ts,ui.e2e.test.ts}` e `scripts/macos/capture-modes.sh`.

**Interfaces:**
- **Consumes:** `Backdrop`, `ProgressBar`, `Transport`, `StateMessage` e `COMPACT_SIZE` (320×590).
- **Produces:**
  - `compactFor(surface, lyricsPhase)`: `null` no YouTube; `true` em `idle`; senão, como hoje;
  - **`NoLyricsScreen.svelte`:**
    - props `{ title; artist; cover; cause: NoLyricsCause; positionMs; durationMs; isPlaying; onPlayPause; onPrevious; onNext; onSeek?; onRetry?: () => Promise<unknown>; panel?: Snippet }`;
    - capa nítida de 320×320 no topo, com gradiente preto de 0,45 a 0 nos 96 px de cima;
    - embaixo, título de 16 px, artista de 14 px, a linha de estado (12 px, branco 45%), progresso e transporte `regular`;
    - com a causa `track`, a linha de estado diz `t("noLyrics")`;
    - com `stalled`, ela diz `t("stalledTitle")` · `t("stalledDetail")` ("A letra não carregou" · "Verifique sua conexão"). Embaixo dela vem a pílula branca de 32 px `t("retry")` ("Tentar de novo"), com `data-action="retryLyrics"`;
    - **"tentando de novo"**: enquanto a promessa do `onRetry` não volta, a mesma tela mostra o indicador e `t("retrying")` (o texto de hoje) na linha de estado, e a pílula fica desabilitada;
    - tudo cabe em 320×590: 320 + 14 + 20 + 2 + 18 + 6 + 16 + 10 + 32 + 14 + 4 + 4 + 13 + 8 + 36 + 18 = 539;
    - com `panel`, a busca ocupa de 48 px até o título, no lugar da capa.
  - **`PlaybackHub::retry_lyrics(&self) -> bool`** (`hub.rs`):
    - se a letra da faixa atual está em `Retrying`, resolve uma vez agora, com o pedido guardado no `Current` (um campo `request: Option<LyricsTrackRequest>`, preenchido onde a faixa muda);
    - aplica o resultado pelo mesmo caminho do laço (o corpo do laço vira `apply_resolution(&strong, epoch, resolution, live) -> bool`, que devolve se ainda é para tentar de novo);
    - devolve `true` se a letra foi achada; em qualquer outro estado, não faz nada e devolve `false`.
    - O `resolve_with_retry` passa a sair, depois de cada espera, também quando a letra da época dele já não está em `Retrying`. Assim, uma letra achada pelo botão encerra o laço.
  - **`#[tauri::command] pub async fn retry_lyrics(context: tauri::State<'_, AppContext>) -> bool`** (`media_commands.rs`). O `App.svelte` passa `onRetry = () => invoke("retry_lyrics")` à `NoLyricsScreen`.

- [ ] **Step 1: Testes que falham.**
  - **`crates/linea-core/src/playback/tests.rs`**, com o `flaky_hub(title, failures)` que o módulo já tem (ele conta as chamadas do LRCLIB) e o tempo do tokio pausado:
    - `retry_lyrics_resolves_now_and_ends_the_loop`:
      1. com `flaky_hub("t", 1)`, o primeiro `tick` dá `Retrying`;
      2. sem avançar o tempo, `hub.retry_lyrics().await` é `true`, e o estado é `Found`;
      3. depois de avançar 120 s, as chamadas continuam 2.
    - `retry_lyrics_does_nothing_unless_retrying`: com a letra já `Found`, `retry_lyrics().await` é `false` e não chama o LRCLIB.
  - **`surface.test.ts`:**
    - `nothing_playing_is_the_mini_player`: `compactFor("idle", "idle")` é `true`;
    - `leaving_youtube_with_nothing_playing_lands_on_the_mini_player`: `playerExit({ width: 600, height: 600 }, { width: 960, height: 600 }, true)` dá `{ target: COMPACT_SIZE, compactFrom: { width: 600, height: 600 } }`.
  - **`ui.e2e.test.ts`:**
    - `nothing_playing_is_the_mini_player_and_a_song_brings_the_size_back`:
      1. com a faixa em 600×600, `fake --clear`;
      2. espera a janela em 320×590 e `surfaceIs("idle")`;
      3. toca "the cure" e espera 600×600 de volta.
    - `a_track_change_through_nothing_never_resizes_the_window` (Review Focus 5):
      1. com a faixa em 600×600, grava os `resize` (o `RECORDER` do `player.e2e`, movido para um helper comum);
      2. `fake --clear` e, em seguida (menos de 200 ms), outra faixa com letra;
      3. espera 1 s;
      4. nenhum `resize` foi gravado.
  - **`player.e2e.test.ts`:**
    - o `reset()` termina em `surfaceIs("idle")` e na janela 320×590, sem `windowAt(WINDOW_DEFAULT)`. Sai o `WINDOW_DEFAULT`;
    - os testes que dependiam dele medem o tamanho de onde saíram (como o `bar_to_player_and_back_keeps_the_bar_locked` já faz com `column`) ou o definem depois de a faixa tocar.

- [ ] **Step 2: Ver falhar.** `on-pc bun test src/lib/surface.test.ts` e `on-pc sh -c 'export PATH=$HOME/.cargo/bin:$PATH && cargo test -p linea-core retry_lyrics'`. Esperado: FAIL nos dois.

- [ ] **Step 3: Implementar.**
  - **`App.svelte`:** `idle` → `IdleScreen`; `nolyrics` → `NoLyricsScreen`; o resto → `PlayingTwoCol`. No `idle`, `onDock` fica `undefined`, e o topo fica só com ✕, – e busca.
  - **`IdleScreen.svelte`:**
    - fundo em gradiente com `--brand-accent`: `linear-gradient(160deg, color-mix(in srgb, var(--brand-accent) 45%, #14141a), #14141a 70%)`;
    - capa vazia de 200×200 (branco 8%, cantos de 12) com o ícone `note` de 64 px em branco 50%;
    - `nothingPlaying` com 20 px e peso 700;
    - `playSomething` com 14 px, branco 60%;
    - botão branco em pílula de 40 px com o `YouTubeMark` (o símbolo de play do YouTube, vermelho, 20×14) e `t("openPlayer")`. Ele mantém `data-action="openPlayer"`.
  - **`LyricsStates.svelte`:** o ramo "sem letra" sai, junto com o `onRetry` dele. A tela sem letra é dona do "não carregou", porque o `retrying` do core vira a superfície `nolyrics` (Decisões, item 3).
  - **`capture-modes.sh`:**
    - o `shoot idle` espera a janela em 320×590 (`ctl window`);
    - depois de cada `ctl fake` vindo do "nada tocando", espera o tamanho voltar antes do `window --size`.
  - **Fixtures:**
    - `idle` e `idle-search` (a 320×590, grupo `idle`);
    - `nolyrics`, `nolyrics-stalled` e `nolyrics-retrying` (a 320×590, grupo `nolyrics`). A última usa um campo novo da fixture, `retryPending: true`, que deixa a promessa do `onRetry` sem voltar;
    - todas com `check: true`.

- [ ] **Step 4: Ver passar.** `on-pc bun test`, `on-pc bun run typecheck` e `on-pc sh -c 'export PATH=$HOME/.cargo/bin:$PATH && cargo test -p linea-core && cargo clippy --workspace --all-targets -- -D warnings'`. Esperado: PASS.

- [ ] **Step 5: e2e.** `E2E_UI` e `E2E_PLAYER`, completos. Esperado: PASS. Toda expectativa que mudou está na tabela, linha do `reset()`.

- [ ] **Step 6: Capturas.** `SHOTS t6 --only idle,nolyrics`. Esperado: status 0. O revisor confere contra o quadro 4 do `lote1.png`:
  - 320×590, e não os 320×528 do rótulo do desenho;
  - capa vazia, os dois textos e o botão;
  - a capa de borda a borda com os ícones por cima;
  - a linha de estado nos três casos, e a pílula "Tentar de novo" no `stalled`.

- [ ] **Step 7: Commit.** `feat(ui): nada tocando e sem letra no formato do mini-player, com "Tentar de novo" que refaz a busca da letra`.

### Task 7: O modo YouTube (telas 8, 9 e 11)

**Files:**
- **Modify:**
  - `src/player/{layout.ts,layout.test.ts,YouTubeSurface.svelte,PlayerStrip.svelte,PlayerLyrics.svelte,PlayerFrame.svelte}`;
  - `src/App.svelte` (`durationMs` e `onSeek` para o modo YouTube);
  - `src/lib/coverTint.ts` e `coverTint.test.ts` (saem as funções sem chamador; `waitUntilReadable` fica);
  - `src/lib/fixtures.ts` e `scripts/snapshots/shots.ts`;
  - `tests/e2e/player.e2e.test.ts` e `scripts/macos/capture-modes.sh`.
- **Delete:** `src/lib/panelContrast.ts`, `src/player/backdrop.ts` e os testes deles.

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
  - props `{ title; detail; note: { text: string; spinner: boolean } | null; isPlaying; positionMs; durationMs; onSeek?; onPlayPause; onPrevious; onNext }`;
  - linha de informação com título (14/650) e artista ou recado (13, branco 62%) à esquerda e `Transport` `compact` à direita;
  - embaixo, `ProgressBar`.
- **Produces (`YouTubeSurface`):**
  - o recado é: `loading` → `t("playerLoading")` com o indicador; `failed` → `t("playerFailed")`; o item atual marcado `unplayable` → o motivo dele (`unplayable*`); senão, `null`;
  - a letra usa `LyricLines` com `lyricFontPx(mode === "beside" ? "youtubeBeside" : "youtubeBelow", largura do painel ao lado / da janela embaixo)` e `padX` 24.

- [ ] **Step 1: Testes que falham.**
  - **`layout.test.ts`** (reescrito com números absolutos):
    - `beside_at_1100x600`: o painel é `{ 704, 48, 396, 552 }`, o vídeo `{ 16, 48, 672, 378 }`, a faixa `{ 16, 426, 672, 72 }` e as bandas `[{ 0, 498, 704, 102 }, { 0, 48, 16, 450 }, { 688, 48, 16, 450 }]`;
    - `below_at_520x700`: o vídeo é `{ 16, 48, 488, 275 }`, a faixa `{ 16, 323, 488, 72 }`, o painel `{ 0, 395, 520, 305 }` e as bandas `[{ 0, 48, 16, 347 }, { 504, 48, 16, 347 }]`;
    - `the_minimum_window_keeps_the_480x270_video`: em 480×536, o vídeo é `{ 0, 48, 480, 270 }` e o painel tem 146 de altura;
    - `a_size_saved_under_the_old_minimum_opens_at_the_new_one` (`surface.test.ts`): `playerEntry({ size: { width: 600, height: 600 }, compact: null, sizeBeforeCompact: null, lastPlayerSize: [480, 520] }).target` é `{ width: 480, height: 536 }`. O `playerSizeToKeep` já sobe para o mínimo; o teste prende isso;
    - continuam, com os números novos: `the_panel_never_overlaps_the_video`, `the_title_and_transport_never_overlap_the_video`, `the_video_never_reaches_a_rounded_corner`, `the_bands_drag_and_never_hold_the_video_or_a_control`, `a window still on its way…` e `the_player_loads_only_once_the_video_fits`.
  - **`player.e2e.test.ts`:**
    - as bandas em 1100×600 viram `[{…height: 102}, {…height: 450}, {…height: 450}]`;
    - o `scrollerTop` depois do aviso vira `SYNC_PILL_BAND`;
    - 810×520 vira 810×536.
    - Entra `the_strip_says_loading_and_the_video_stays_visible`: logo depois de `player play`, enquanto o estado é `loading`, o `[data-player-note]` existe e o `iframe[data-yt-player]` é o elemento do topo nos 25 pontos (a mesma sonda do `the_video_is_never_covered`).

- [ ] **Step 2: Ver falhar.** `on-pc bun test src/player/layout.test.ts`. Esperado: FAIL.

- [ ] **Step 3: Implementar.**
  - **`YouTubeSurface.svelte`:**
    - `Backdrop` com a miniatura (`aspect="16:9"`) atrás de tudo, sem vidro e sem tinta por região;
    - `data-player-tinted` e `data-player-backdrop` passam a dizer se o `Backdrop` leu a miniatura;
    - o `PlayerChrome` na largura inteira, com ✕ – à esquerda e sair, letra, fila e busca à direita;
    - as bandas continuam elementos vazios com `data-player-band` e `data-tauri-drag-region`.
  - **`PlayerFrame.svelte`:** só no rig, o bloco vazio mostra a miniatura do item atual, para a comparação com o desenho.
  - **Sincronia concluída:** "✓ Sincronizada pelo áudio" é o `SyncPill` `done` na faixa reservada, por `SYNC_CUE_MS` (4 s), a regra de hoje.
  - **`capture-modes.sh`:** 810×520 vira 810×536.
  - **Fixtures**, grupo `youtube`, `check: true`:
    - `youtube-beside-lyrics`, a 1100×600;
    - `youtube-below-lyrics`, a 520×700;
    - `youtube-lyrics-unsynced` e `youtube-lyrics-syncing`, a 960×600;
    - `youtube-sync-done`, a 960×600;
    - `youtube-loading`, `youtube-failed` e `youtube-blocked` (o item atual com `embed-blocked` e status `ended`), a 960×600;
    - `youtube-min`, a 480×536.

- [ ] **Step 4: Ver passar.** `on-pc bun test` e `on-pc bun run typecheck`. Esperado: PASS, e `grep -rn "panelContrast\|player/backdrop" src` vazio.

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
  - `src/lib/design.ts` (saem `QUEUE_*` e `CHROME_*` sem chamador) e `src/lib/design.test.ts`;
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

- [ ] **Step 2: Ver falhar.** `on-pc bun test src/player`. Esperado: FAIL.

- [ ] **Step 3: Implementar.**
  - **`QueuePanel.svelte`:**
    - seções pelo `queueSections`:
      - `t("playedSection")`, com as linhas em opacidade 0,6;
      - `t("nowPlayingSection")`;
      - `t("upNext") · N`, com `N` do `upNextCount`, que mantém `data-queue-header`;
    - cada seção leva `data-queue-section="played|now|next"`;
    - vazia: `StateMessage` `panel` com `t("queueEmpty")`;
    - mantém os índices e os atributos de hoje.
  - **`QueueRow.svelte`:**
    - sem cartão, sem vidro e sem pílula;
    - a linha atual ganha `LIST.highlight` com cantos de 10 e o glifo `equalizer` antes de ↑ ↓ ✕ (`aria-label` `nowPlayingItem`);
    - ↑ ↓ ✕ em branco 55%, e os desabilitados em 30%;
    - o arranjo estreito (container query de 330 px) continua;
    - o título é `data-contrast="meta"`.
  - **`SearchPanel.svelte`:**
    - campo de 36, cantos de 10, branco 12%, sem borda e sem `backdrop-filter`;
    - estados com `StateMessage` `panel`: buscando (com indicador), nada encontrado, sem rede e a busca mudou, com os textos de hoje.
  - **`SearchResultRow.svelte`:**
    - sem cartão;
    - realce `LIST.highlight` no hover;
    - "+" de 28 px no círculo branco 14%, na linha do título;
    - o detalhe é `<span data-kind>Música</span>&nbsp;·&nbsp;<span data-channel>` mais `<span data-duration>&nbsp;· 3:47</span>`, sem pílula na etiqueta.
  - **Fixtures**, grupo `lists`, `check: true`:
    - `youtube-beside-queue` e `youtube-beside-search`, a 810×536;
    - `youtube-below-queue` e `youtube-below-search`, a 520×700;
    - `youtube-below-search-min`, a 480×536;
    - `youtube-queue-empty`;
    - `youtube-search-searching`, `youtube-search-nothing`, `youtube-search-offline` e `youtube-search-changed`;
    - `playing-search` (coluna, 380×600) e `playing-wide-search` (820×560);
    - a fila de `youtube-*-queue` tem uma tocada, a atual e três a seguir.

- [ ] **Step 4: Ver passar.** `on-pc bun test` e `on-pc bun run typecheck`. Esperado: PASS.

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
- **Create:** `scripts/gallery-page.ts` e `scripts/gallery-page.test.ts`.
- **Modify:**
  - `scripts/snapshots/shots.ts` (todas as capturas com `check: true`);
  - `tests/media/lrclib-fake.ts` (`FakeLyrics.coverFile?: string`, servido como `image/jpeg`);
  - `tests/e2e/lyrics-fake.ts` (a capa de "the cure" é `dirty-wings.jpg` e a de "Shake It Off" é `the-beautiful-machine.jpg`);
  - `scripts/macos/capture-modes.sh`: o `shoot` usa `screencapture -x` no macOS e `ffmpeg -f x11grab` do `$DISPLAY` no Linux. A trava aceita `LINEA_HEADLESS=1`, que o `run-linux.sh` exporta;
  - `scripts/headless/run-linux.sh`: com `LINEA_HEADLESS_ONLY=1`, prepara o Xvfb, o D-Bus e o ambiente e roda o comando sem subir o app (o `capture-modes.sh` sobe o dele depois dos falsos).

**Interfaces:**
- **Produces:**
  - `MOCKUP_FRAMES: Record<string, { sheet: "lote1" | "lote2"; x: number; y: number; width: number; height: number } | null>`, em pixels reais dos PNGs dos desenhos, medidos uma vez pelo executor. `null` vale só para o que os lotes não desenharam: `playing-aux`, `playing-rtl`, `playing-nocover`, os `*-long`, `dock-idle` e `youtube-min`;
  - `galleryPage(shots: { name: string; tone: string; file: string }[], frames): string`: o HTML com uma linha por tela, com a captura escura, a clara e o recorte do desenho (por `background-position` sobre a folha inteira).

- [ ] **Step 1: Testes que falham.**
  - **`gallery-page.test.ts`:**
    - `every_shot_has_a_mockup_or_says_why_not`: toda captura de `SHOTS` tem uma chave em `MOCKUP_FRAMES`;
    - `each_frame_is_inside_its_sheet`: cada recorte cabe nas dimensões reais da folha, lidas do cabeçalho IHDR do PNG;
    - `the_page_pairs_both_tones_with_the_frame`: com duas capturas e um recorte, o HTML tem as duas `<img>` e o recorte.

- [ ] **Step 2: Ver falhar.** `on-pc bun test scripts/gallery-page.test.ts`. Esperado: FAIL.

- [ ] **Step 3: Implementar.**
  - Os recortes dos desenhos, medidos nos PNGs.
  - O `snapshots.ts`, no fim, grava `index.html` (`galleryPage`) ao lado dos PNGs e copia as duas folhas para a pasta.

- [ ] **Step 4: Ver passar.** `on-pc bun test` e `on-pc bun run typecheck`. Esperado: PASS.

- [ ] **Step 5: A galeria inteira.** `SHOTS final`. Esperado: status 0 em todas as capturas, nos dois tons. O executor lê os PNGs de `$SCRATCH/final/` um por um, ao lado dos recortes dos desenhos. Ele não abre o `index.html` num navegador, que abriria uma janela na mesa do dono: a página é para o dono.

- [ ] **Step 6: A janela real no Linux.**
  ```sh
  line=$(on-pc sh -c 'export PATH=$HOME/.cargo/bin:$PATH; { bun install --frozen-lockfile && bun run build \
    && cargo build -p linea --features control,tauri/custom-protocol \
    && LINEA_HEADLESS_ONLY=1 sh scripts/headless/run-linux.sh "sh scripts/macos/capture-modes.sh shots/linux"; } >&2; \
    code=$?; printf "LINEA-SHOTS %s " "$code"; tar -C shots/linux -czf - . | base64 -w0; echo' | grep '^LINEA-SHOTS ')
  code=$(printf '%s' "$line" | cut -d' ' -f2)
  printf '%s' "$line" | cut -d' ' -f3 | base64 -d > "$SCRATCH/linux.tgz"
  mkdir -p "$SCRATCH/linux" && tar -xzf "$SCRATCH/linux.tgz" -C "$SCRATCH/linux" && test "$code" = 0
  ```
  Esperado: um PNG por modo, com transparência e cantos sobre o fundo do Xvfb.

- [ ] **Step 7: A janela real no Mac do CI.**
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
  - **Os valores da linha auxiliar** passam a ser os da spec do redesenho, 5.1: 0,6 do tamanho, peso 500 e opacidade × 0,8 (`AUX` em `look.ts`), no lugar de 0,72 e × 0,75. A nota diz que a mudança é do redesenho e que o dono confere na galeria.
  - **O aviso de preparo:**
    - `.ptc__approx`, `WindowControls.svelte` e `top: 38px` não existem mais;
    - o aviso é uma segunda pílula do `SyncPill`, na mesma faixa reservada (`SYNC_PILL_BAND`), depois do selo quando os dois aparecem;
    - a faixa fica sob a barra do topo de 48 px, então o aviso nunca cobre um controle;
    - o teste `the_notice_never_covers_the_window_controls` mede contra `[data-regular-chrome]` no lugar de `.wc`.
  - **`App.svelte:153`, `:160`, `:242`, `:290-308` e `:75`:** viram `dock()`, `expand()`, o `onResize` do `onMount`, o `<PlayingTwoCol>` e a prop `approximateTiming`.
  - **`PlayingTwoCol.svelte:740-750` (a regra do `data-tauri-drag-region` da linha):** vira a mesma regra no `LyricLines.svelte`.
  - **A conferência de geometria que o plano 6 punha no `snapshots.ts`:** passa a ser marcas `data-optic` medidas pelo `scripts/snapshots/check.ts`. A fixture `playing2col-notice-approx` usa as capas de `COVERS`.

- [ ] **Step 2: Conferir.** `grep -n "PlayingTwoCol.svelte:\|WindowControls\|ptc__approx\|App.svelte:[0-9]" docs/plans/2026-12-14-fase1-traducao-romanizacao.md` não acha nada.

- [ ] **Step 3: Commit.** `docs(plano 6): a linha auxiliar e o aviso apontam para o código do redesenho`.

---

## Decisões deste plano (para o dono conferir junto com a spec 8)

1. **Miniaturas da fila.** A spec 5.2, item 9, diz 64×36, e a 5.1 e a 8.11 dizem 128×72. Vale 128×72: a linha toca o item, e a regra do YouTube pede ≥ 120×70.
2. **"Nada tocando" em 320×590** (`COMPACT_SIZE`), como diz o texto. O rótulo do `lote1.png` diz 320×528.
3. **"Não carregou" e "tentando de novo".**
   - No core, os dois são o mesmo estado (`Retrying`). Ele vira `none/stalled` (`lyricsPhaseFor`), e `none` vai para a superfície `nolyrics` (`surfaceFor`). Por isso, o estado aparece na tela sem letra, não dentro da coluna como no quadro 8.
   - Hoje o botão "Tentar de novo" não tinha ação: o `App.svelte` não passava `onRetryLyrics`, e nenhum comando refazia a busca. O core só tentava sozinho (2, 4, 8, 16 e depois a cada 30 s).
   - Para a tela da spec existir de verdade, a Task 6 cria o `retry_lyrics`, que tenta agora. A espera dele é o "tentando de novo". É a única mudança de comportamento fora da lista da spec. O laço automático continua igual.
4. **A troca entre coluna e lado a lado fica em 750 px** (`twoColumnProgress > 0.5`, a regra de hoje do `surfaceFor`), e não "perto de 700". As capturas em 650, 700 e 760 continuam.
5. **Estados do player.** O recado fica no lugar do artista, como hoje, e não do título. "Vídeo bloqueado" não é um status do player: é a marca do item (a fila avança). O recado só aparece quando o item atual ficou marcado.
6. **O véu é calculado pela célula mais clara de uma grade da capa,** não pela luminância da borda que o `coverTint` calcula. A borda não vê uma parte clara no meio da capa.
7. **"24 nas janelas pequenas"** virou um piso de 24 para toda letra, com o YouTube embaixo tendo 24 na janela de 520 como referência.
8. **O progresso do modo YouTube busca posição** com o mesmo comando da janela comum (`control_media` `seek`). Hoje esse modo não tinha barra de progresso.
9. **O mínimo do modo YouTube sobe de 480×520 para 480×536,** pela barra de 48 e pelo progresso sob o vídeo.
10. **Linha auxiliar:** a spec do redesenho (0,6 e × 0,8) passa por cima do plano 6 (0,72 e × 0,75). A Task 10 registra isso no plano 6.
11. **A fixture `playing1col-tall-erro` sai.** Nenhum componente desenha `commandError`.
