# Redesenho sem espaço vazio: plano de implementação

> **Para agentes:** SUB-SKILL OBRIGATÓRIA: superpowers:subagent-driven-development. Os passos usam `- [ ]`.

**Goal:** acabar com o espaço vazio do redesenho (PR #16): a janela do modo YouTube abraça o conteúdo, e as telas da seção 10 da spec mudam junto.

**Architecture:** as regras de tamanho são funções puras (`src/player/layout.ts`, `src/player/fit.ts`, `src/lib/autoCompact.ts`), testadas sem janela. O `App.svelte` só as aplica. Um comando Rust responde se o botão do mouse está apertado, e é isso que separa a pessoa arrastando a borda de um tamanho pedido por programa.

**Tech Stack:** Svelte 5, TypeScript, Bun, Tauri 2.13, Rust.

**Spec:** `docs/specs/2026-12-16-redesenho-visual-design.md`, seção 10 (vence as anteriores onde houver conflito). Desenhos: `docs/specs/assets/2026-12-16-redesenho/lote3-youtube.png` e `lote3-outras-telas.png`.

## Global Constraints

- Vídeo no mínimo 480 × 270, sempre 16:9, e nada por cima dele.
- Barra do topo 48; vão 13; linha de informação 72; margem de baixo 20. A 960 de largura, a janela tem 480.
- Ao lado: largura ≥ 760 e largura/altura ≥ 1,3.
- Lado a lado na janela normal: a partir de 640.
- Nada tocando 320 × 300; sem letra 320 × 488; com painel aberto ou "Tentar de novo", 320 × 528.
- Fundo borrado: brilho 0,40; cor dominante a 50%.
- Controles, título e progresso sempre visíveis. Coluna, barra e linhas da busca e da fila não mudam.
- Textos pelo `i18n.ts`, pt-BR e inglês.
- Nada de `cargo`, `bun test` ou build no Mac: sempre `on-pc`. Nenhuma janela no Mac do dono. Repo público: sem hostname, IP ou nome de máquina.
- Todo teste cuja expectativa mudou de propósito é atualizado no mesmo commit, com o motivo na mensagem.

## Review Focus

1. Parar o mouse no meio do arrasto sem soltar: a janela não pode pular (Task 2).
2. Gerenciador de janelas que recusa o tamanho: um pedido só, sem laço, e a disposição preenche (Task 2).
3. Sair do modo YouTube logo depois de soltar a borda: o ajuste pendente não pode mudar a janela normal (Task 2).
4. Capa em preto e branco: o fundo não pode ganhar uma cor inventada (Task 3).
5. Uma música começa com a busca aberta em "Nada tocando": a janela volta ao tamanho de antes, não a 320 × 528 (Task 4).

---

### Task 1: Layout do modo YouTube sem sobra

**Files:** Modify `src/player/layout.ts`, `src/player/PlayerStrip.svelte`, `src/player/YouTubeSurface.svelte`, `src/player/PlayerLyrics.svelte`. Test `src/player/layout.test.ts`.

**Interfaces — Produces:**
- `BESIDE_MIN_WIDTH = 760`, `BESIDE_RATIO = 1.3`, `BESIDE_BOTTOM = 20`, `PLAYER_DEFAULT_SIZE = { width: 960, height: 480 }`
- `isBeside(width: number, height: number): boolean`
- `besideHeight(width: number): number`; `belowMinHeight(width: number): number`
- `PlayerLayout` ganha `stripShape: "row" | "stack"` e `scale: number` (1 a 1,25)

- [ ] **Step 1: testes que falham** em `layout.test.ts`:
  - `besideHeight(960) === 480`; `playerLayout(960, 480).video` é `{ x: 16, y: 48, width: 582, height: 327 }`, `stripShape === "row"` e o painel vai de `y: 48` até o fim da janela.
  - `belowMinHeight(480) === 536`; em `playerLayout(w, belowMinHeight(w))`, para `w` de 512 a 759, o vídeo tem `w − 32` de largura.
  - `isBeside(760, 423)` e `!isBeside(759, 423)`; a 760, vídeo 480 × 270 e painel 248.
  - `playerLayout(960, 600)`: `stripShape === "stack"`, painel 320, vídeo 608 × 342, sobra de cima = `floor(sobra / 3)`.
  - `playerLayout(1440, 900)`: painel 432 e vídeo de 976 de largura.
  - Varredura: para `w` de 480 a 1920 (passo 8), no tamanho ajustado (`besideHeight` ou `belowMinHeight`), nenhuma faixa acima do vídeo, no máximo 20 px embaixo (ao lado) e no máximo 16 px de cada lado (embaixo). Em 960 × 600, 1280 × 800, 1440 × 900 e 1920 × 1080, nenhuma faixa passa de 10% da altura. (Ampliada na implementação: todo tamanho ao lado, da altura ajustada até a razão 1,3.)
- [ ] **Step 2:** `on-pc bun test src/player/layout.test.ts`: falha.
- [ ] **Step 3: implementar.** `stack` só quando a sobra da `row` comporta a pilha inteira (medidas do lado a lado em `look.ts`). Na `stack`, o painel é `clamp(round(w × 0,30), 320, 440)`, sem nunca deixar o vídeo abaixo de 480. A âncora da letra ao lado passa a ser o topo da linha atual a `max(3,5 em, 45% da área da letra − 3 em)` (corrigido: os 30% do plano punham a linha a 207 px do topo a 960 × 480, e o desenho a põe a 182; esta regra dá 188, 230 a 960 × 600 e 342 a 1440 × 900, contra 182, 231 e 369 dos desenhos), e a regra do começo da letra continua. As constantes e os textos do antigo centrado saem. Acrescentado, porque a varredura mostrou faixas acima de 10% em janelas quase 4:3: a sobra que passa do limite faz o painel ceder até 320, depois a escala ir a 1,25, depois o painel ceder até 248; e uma janela onde a disposição embaixo cabe inteira (`belowMinHeight`, só acima de 1250 de largura) fica embaixo.
- [ ] **Step 4:** os testes de `src/player` e `src/lib` passam, e o typecheck também.
- [ ] **Step 5:** commit `feat(player): ao lado, a letra usa a altura toda e o layout não deixa sobra`.

### Task 2: A janela abraça o conteúdo

**Files:** Create `src/player/fit.ts`, `src/player/fit.test.ts`, `src-tauri/src/pointer.rs`. Modify `src/App.svelte`, `src/lib/surface.ts`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src-tauri/src/control/server.rs`, `tools/linea-ctl.ts`. Test `src/lib/surface.test.ts`, `tests/e2e/player.e2e.test.ts`.

**Interfaces — Consumes:** Task 1. **Produces:**
- `fitPlayer(from: Size, to: Size): Size`: o tamanho ajustado depois de um arrasto de `from` a `to`.
- ~~`createFitSession`~~ (saiu em 2026-12-23): o estado da janela do modo é um módulo puro, `src/player/modeWindow.ts`, com um passo para cada coisa que pode acontecer.
- comando Tauri `window_now()` (no lugar de `pointer_pressed`): o tamanho real, a área útil, se a pessoa arrastou a borda desde a última leitura e se o botão está apertado agora. O botão vem do macOS por `NSEvent::pressedMouseButtons`, do Windows por `GetAsyncKeyState(VK_LBUTTON)` e do Linux pelo ponteiro no GDK (`false` onde o compositor não diz).
- controle: `linea-ctl window --drag WxH`, que redimensiona com o botão dado como apertado e depois o solta. Só com a feature `control`.

- [ ] **Step 1: testes que falham** em `fit.test.ts`:
  - `fitPlayer({960,480},{1100,480})` dá altura `besideHeight(1100)`; `{960,480}→{1100,700}` também.
  - `{960,480}→{960,560}` dá altura 560 e a largura cuja `besideHeight` é 560 (±1).
  - `{960,480}→{960,800}` fica embaixo, com a altura no mínimo `belowMinHeight(960)`; `{520,700}→{520,540}` volta a `belowMinHeight(520)`, que é 549 (corrigido: 560 já é maior que ele e fica).
  - o resultado é ponto fixo: ajustar de novo não muda nada.
  - sessão: sem botão apertado durante o `resized`, nunca chama `resize`; com o botão apertado, espera soltar (mesmo parado por 2 s) e chama uma vez só; se a janela não chega ao pedido, não pede de novo; `stop()` com ajuste pendente não chama `resize`; `locked()` (tela cheia ou maximizada) e resultado maior que `bounds()` não ajustam.
- [ ] **Step 2:** `on-pc bun test src/player/fit.test.ts`: falha.
- [ ] **Step 3: implementar.** Assentado = 150 ms sem evento e botão solto. `playerEntry` ajusta o tamanho salvo (`[960, 600]` → `960 × 480`), e `playerSizeToKeep` guarda sem impor 536 a uma janela ao lado. O mínimo da janela no modo passa a 480 × 423, e uma janela embaixo mais baixa que `belowMinHeight` é corrigida ao soltar. Com o painel menor que 146 px antes disso, o vídeo mantém os 480 × 270. Todo `resize` passa pela fila `inWindow`.
- [ ] **Step 4: e2e** (Linux, app em background): abrir o modo com `lastPlayerSize` 960 × 600 dá 960 × 480; `window --drag 1100x480` assenta em `1100 × besideHeight(1100)`; `window --size 960x600` não ajusta e mostra `stack`; sair do modo logo após um `--drag` volta ao tamanho de antes.
- [ ] **Step 5:** testes de unidade, typecheck, `cargo test -p linea`, clippy e os e2e de `ui` e `player` passam. O guarda de release do `ci.yml` continua sem achar nada de controle.
- [ ] **Step 6:** commit `feat(player): a janela do modo YouTube abraça o conteúdo ao soltar a borda`.

### Task 3: Fundo com a cor da capa

**Files:** Modify `src/lib/look.ts`, `src/lib/veil.ts`, `src/lib/Backdrop.svelte`. Test `src/lib/veil.test.ts`, `src/lib/look.test.ts`, `src/lib/Backdrop.test.ts`.

**Interfaces — Produces:** `coverTone(cells: RGB[]): RGB | null` (média das células pesada pela saturação; `null` quando a capa não tem cor); `BACKDROP.tone = 0.5`; `BACKDROP.brightness = 0.40`; `tinted(cell: RGB, tone: RGB | null, amount: number): RGB`, com a mesma conta do `mix-blend-mode: color`.

- [ ] **Step 1: testes que falham:** Dirty Wings dá um tom vermelho (R > 2 × G e R > 2 × B); uma grade toda cinza dá `null`; uma quase branca (245, 244, 240) também dá `null`; `tinted` com `null` devolve a célula; os pisos valem sobre a célula colorida, na varredura do cubo de cores que já existe em `veil.test.ts`.
- [ ] **Step 2:** falha. **Step 3: implementar:** a camada da cor fica entre a capa e o véu, dentro de um contexto isolado, e o modelo do véu conta a cor (o `color` conserva a luma, não a luminância do WCAG). A coluna (`sharp`) não ganha cor.
- [ ] **Step 4:** testes passam, e a galeria mede os contrastes sem falhas. **Step 5:** commit `feat(ui): o fundo borrado ganha a cor da capa no lugar do cinza`.

### Task 4: As outras telas

**Files:** Modify `src/lib/design.ts`, `src/lib/twoColumn.ts`, `src/lib/autoCompact.ts`, `src/lib/IdleScreen.svelte`, `src/lib/NoLyricsScreen.svelte`, `src/player/RegularWindow.svelte`, `src/player/PlayerLyrics.svelte`, `src/player/QueuePanel.svelte`, `src/player/PlayerFrame.svelte`, `src/player/YouTubeSurface.svelte`, `src/lib/surface.ts`, `src/App.svelte`, `src/lib/i18n.ts`. Test os `.test.ts` correspondentes e `tests/e2e/ui.e2e.test.ts`.

**Interfaces — Produces:** `compactSize(input: { surface: "idle" | "nolyrics"; panelOpen: boolean; stalled: boolean }): Size`.

- [ ] **Step 1: testes que falham:**
  - `surfaceFor` dá `wide` a 640 e `column` a 639; `wideLayout(640, 560)` tem capa ≥ 96 e nenhuma medida negativa.
  - `compactSize`: idle 320 × 300; nolyrics 320 × 488; qualquer uma com painel aberto 320 × 528; nolyrics com `stalled` 320 × 528.
  - `restoreStillValid` e `playerExit` usam o tamanho compacto aplicado, não uma constante; música que começa com o painel aberto restaura o tamanho de antes.
  - YouTube sem letra: com 3 próximos, título, "A seguir · 3" e três linhas; sem próximos, a frase; `stalled` continua com o botão.
  - Modo aberto com a fila vazia começa na busca; o retângulo do vídeo mostra a capa vazia só enquanto nenhum vídeo foi carregado, e nunca sobre um vídeo.
- [ ] **Step 2:** falha. **Step 3: implementar** conforme a spec 10.2 e `lote3-outras-telas.png`. O tamanho compacto troca pela mesma fila e pelo mesmo mínimo/máximo fixo de hoje.
- [ ] **Step 4:** unidade, typecheck e o e2e de `ui` passam. **Step 5:** commit `feat(ui): nada tocando, sem letra, 640 px e a fila no lugar do painel vazio`.

### Task 5: Portão de faixa vazia, galeria e documentação

**Files:** Modify `scripts/snapshots/check.ts`, `scripts/snapshots/measure.ts`, `scripts/snapshots/shots.ts`, `scripts/snapshots.ts`, `scripts/gallery-page.ts`, `scripts/macos/capture-modes.sh`, `AGENTS.md`, a spec. Test `scripts/snapshots/*.test.ts`.

**Interfaces — Produces:** `emptyBandFailures(boxes: PlayerBoxes): string[]`, no lugar de `centredFailures`.

- [ ] **Step 1: testes que falham:** a disposição de antes (960 × 600, vídeo 582 × 327 em y 118) reprova; a de 960 × 480 passa; um vídeo de 480 centrado em 799 × 536 reprova.
- [ ] **Step 2: implementar.** Os limites são os da spec 10.3. O lado a lado entra no mesmo portão.
- [ ] **Step 3: galeria:** as capturas do modo YouTube passam aos tamanhos ajustados; entram `960 × 600`, `1280 × 800` e `1440 × 900` (YouTube e lado a lado), 640 e 799; `lote3-*.png` vira a referência das telas da seção 10.
- [ ] **Step 4:** galeria completa sem falhas de contraste, óptica, margem, inglês, DOM ou faixa vazia. O `AGENTS.md` descreve `window --drag`. As seções antigas da spec que a 10 substitui apontam para ela.
- [ ] **Step 5:** commit `test(galeria): faixa vazia grande reprova; as telas novas e os tamanhos grandes`.

## Depois das tasks

1. Revisão do branch inteiro pelo revisor externo; todos os achados são corrigidos no mesmo PR.
2. CI verde nos três sistemas.
3. O dono vê as telas e testa ao vivo. Só então vêm os merges do #10 e do #16.
