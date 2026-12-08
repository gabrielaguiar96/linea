# Fase 1, plano 3: UI flutuante (Coluna, Largo e Barra)

> Registro histórico deste plano (texto como executado). O código antigo que ele cita fica no repo privado arquivado `lyric-overlay-plus`.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a janela flutuante do Linea, a cena principal do README (spec 4.1). Ela mostra a letra sincronizada por cima do desktop enquanto qualquer player toca, em três modos:

- **Coluna:** capa nítida de borda a borda, com a letra na lente.
- **Largo:** capa à esquerda e painel tingido pela capa com a letra à direita.
- **Barra:** dock de vidro com uma linha.

A janela tem os controles do player real, capa do álbum e textos em pt-BR ou inglês.

**Architecture:**
- **UI:** transplante da UI Svelte do repo antigo. Vêm só a superfície de reprodução e suas peças puras, com os testes:
  - superfícies: `PlayingTwoCol` (morph de 1 para 2 colunas) e `DockBar`;
  - letra: lente, destaque por palavra e bolinhas do instrumental;
  - base: playhead interpolado, tokens e design.
- **Estado:** a UI deriva tudo de `linea://state`. O contrato antigo de vários eventos não volta (`media:session`, `media:lyrics-document`, `prepare_lyric_lines`).
- **Núcleo:** ganha a capa do álbum (busca do iTunes, transplantada) e o comando de controle.
- **Janela:** Tauri, transparente, sempre por cima e sem moldura.

**Tech Stack:** Svelte 5, TypeScript, Tauri 2 (`macOSPrivateApi` para transparência no Mac), Rust (`reqwest`), Inter embutida, bun.

**Spec:**
- `docs/specs/2026-12-05-linea-revival-design.md`, seções 4.1, 4.6 (idioma da UI) e 7.4.
- Decisões de design do dono, todas valendo:
  - modos fechados em 2026-07-18;
  - sem janela dentro de janela;
  - legibilidade da linha atual com scrim e fade;
  - bolinhas do instrumental, varredura da esquerda para a direita, gatilho com ≥ 9 s de silêncio.

**Referências** (`OLD` = repo antigo, `origin/master`):
- `src/` (UI Svelte): as peças listadas em cada task.
- `src-tauri/src/artwork/album_resolver.rs` e `data_url.rs`: capa via iTunes e download para `data:`.
- Commit `5fa935bc`: `FloatingPanel.svelte`, o fundo compartilhado do painel (inventário 7.1, `docs/heranca.md`).
- Commit `3e474418`: ação de superfície tipada. Vem **só o padrão** (inventário 7.1).

## Global Constraints

- **Cores:**
  - A letra é **sempre branca**; o acento da UI é **branco neutro**, não azul.
  - A cor vem da capa (tinta e bloom). O azul de marca `#5B7CFA` só aparece na marca.
- **Legibilidade da linha atual:** branca, em negrito, com scrim atrás e fade no topo e na base (sem corte seco). Contraste ≥ 4,5:1 em capa clara e escura.
- **Sem cards com moldura dentro da janela.** Nos estados compactos a própria janela é o objeto.
- **Estados compactos:**
  - **Sem letra:** mini-player de tamanho fixo `COMPACT_SIZE` (320 × 590, do `autoCompact.ts`), capa de borda a borda.
  - **Barra:** abaixo de `HEIGHT_COMPACT_BAR` = 220 px de altura, ou quando o dono fixa a barra (`dockLocked`).
- **Instrumental:** as 3 bolinhas preenchem da esquerda para a direita. Só em letra realmente sincronizada, com silêncio ≥ 9 s. Com movimento reduzido, ficam estáticas.
- **Capa como `data:`.** A CSP fica `img-src 'self' data:`; a UI nunca carrega imagem por URL externa.
- **Uma fonte dona por decisão:** a capa vem do iTunes, sem cadeia de alternativas. Sem capa, vale o desenho sem capa.
- **Textos de tela:** uma tabela, pt-BR e inglês, escolhidos pelo idioma do sistema (`navigator.language`).
- **Fora deste plano, de propósito** (nenhum player externo os expõe de forma uniforme nos três sistemas):
  - volume, shuffle e repeat;
  - fila, busca, home, onboarding, contas e serviços;
  - a faixa colada no vídeo (`AttachedStrip`, plano 7).
- **"Entregue"** é: DOM e interação verificados pela CLI em Xvfb, e capturas de cada modo **lidas e medidas por mim** antes de chegar ao dono. Captura sozinha não prova clique.
- Nenhum teste abre janela ou toca som na máquina de quem desenvolve (spec 7.4).

## Review Focus

1. **Capa clara (branca) no modo Coluna.** A letra continua legível, com contraste ≥ 4,5:1 graças ao tint adaptativo. Teste `lens_tint_keeps_contrast_on_light_cover` (Task 3).
2. **Arrastar a borda entre 1 e 2 colunas e entre alto e barra.** O layout morpha sem pular e sem buraco. Testes portados de `twoColumn.test.ts` e `dock.test.ts` (Task 4).
3. **Letra sem tempo (não sincronizada).**
   - Aparece inteira, sem linha ativa e sem bolinhas.
   - Teste `unsynced_lyrics_show_all_lines_without_active` (Task 3).
4. **Janela escondida ou minimizada.**
   - O `requestAnimationFrame` para.
   - Ao voltar, a linha ativa salta para a certa, sem animar o atraso todo.
   - Teste `playhead_resyncs_after_hidden` (Task 3).
5. **Troca de faixa no meio de uma animação.**
   - A capa e a letra da faixa anterior nunca aparecem com a faixa nova.
   - O estado já garante isso desde o PR #3.
   - Teste `artwork_never_pairs_with_another_track` (Task 1).

---

### Task 1: Capa do álbum no núcleo e comando de controle

**Files:**
- **Create:**
  - `crates/linea-core/src/artwork/{mod.rs,itunes.rs,data_url.rs,tests.rs}`: busca do iTunes, transplantada de `album_resolver.rs` com os seus testes, e download para `data:` com tipo detectado e limite de 2 MB.
  - `src-tauri/src/media_commands.rs`.
- **Modify:**
  - `crates/linea-core/src/playback/hub.rs`: a capa é resolvida na troca de faixa, em paralelo com a letra e com o mesmo epoch.
  - `src-tauri/src/lib.rs`.

**Interfaces:**
- **Produces:**
  - `AppState.artwork: ArtworkState { status: "idle" | "loading" | "found" | "none", url: Option<String> }`, em JSON camelCase. A `url` é a do iTunes, em alta resolução.
  - O comando Tauri `artwork_data_url(url: String) -> Option<String>`. Tem cache em disco em `$LINEA_CACHE_DIR/artwork` e só aceita `https://*.mzstatic.com`.
  - O comando Tauri `control_media(action: "play" | "pause" | "next" | "previous" | "seek", positionMs?: u64) -> bool`. Ele vai para `SourceRouter::act`.

- [ ] **Step 1: Testes que falham.**
  - Os portados de `album_resolver.rs`: consulta, escolha do melhor resultado, URL em alta e remoção do sufixo de vídeo.
  - `artwork_never_pairs_with_another_track`: hub com capa da faixa A; troca para B entre ticks; `state().artwork.status == "loading"`.
  - `data_url_sniffs_png_and_jpeg`.
  - `data_url_refuses_other_hosts`.
  - `control_media_reaches_the_router`.
- [ ] **Step 2:** `cargo test --workspace` falha.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** os testes passam, e o clippy passa com e sem `control`.
- [ ] **Step 5:** commit `feat(artwork): capa do álbum via iTunes no estado; comando de controle`.

### Task 2: Base visual, janela e textos

**Files:**
- **Create** (transplante, com os testes):
  - `src/tokens.css`;
  - `src/lib/{design.ts,motion.ts,squircle.ts,icons.ts,Icon.svelte,FloatingPanel.svelte}`;
  - `src/lib/i18n.ts`;
  - `src/assets/fonts/Inter*.woff2`.
- **Modify:**
  - `src-tauri/tauri.conf.json`: janela `transparent`, `decorations: false`, `alwaysOnTop`, `visibleOnAllWorkspaces` e tamanho inicial 420 × 640; `app.macOSPrivateApi: true`.
  - `src-tauri/Cargo.toml`: feature `macos-private-api`.
  - `src-tauri/src/settings.rs`: guarda modo, `dockLocked` e último tamanho alto em `config_dir/linea/settings.json`.
  - `scripts/bundle-config.test.ts`.

**Interfaces:**
- **Produces:**
  - `t(key: StringKey): string`, com as chaves tipadas.
  - `locale(): "pt-BR" | "en"`.
  - Comandos `get_settings() -> Settings` e `set_settings(Settings)`, com `Settings { dockLocked: bool, lastTallSize: Option<[u32; 2]> }`.
  - O componente `FloatingPanel`.

- [ ] **Step 1: Testes que falham.**
  - Os portados de `design`, `motion` e `squircle`.
  - `i18n_falls_back_to_english`.
  - `i18n_has_every_key_in_both_languages`.
  - `settings_round_trip` (Rust).
  - `window_is_a_transparent_floating_panel` (bundle-config).
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** A Inter é servida embutida; a CSP não muda (`font-src` cai em `default-src 'self'`).
- [ ] **Step 4:** passam; o e2e base continua 6/6.
- [ ] **Step 5:** commit `feat(ui): base visual, janela flutuante transparente e textos pt-BR/en`.

### Task 3: A letra: lente, linha ativa, palavra e instrumental

**Files:**
- **Create** (transplante, com os testes):
  - `src/lib/{lyricLens.ts,wordHighlight.ts,instrumental.ts,InstrumentalDots.svelte,lyricsPhase.ts,LyricsStates.svelte,playhead.ts,coverTint.ts}`.
- **Modify:**
  - `src/lib/state.ts` e `state.test.ts`: o view model ganha capa, `synced`, `durationMs` e `positionAtMs` para o playhead, e a fase da letra.

**Interfaces:**
- **Consumes:** `AppState` (Task 1).
- **Produces:**
  - `ViewState` com `{ phase: LyricsPhase, track, artwork, lines, activeIndex, synced, clock: { positionMs, atMs, playing } }`.
  - `interpolatedPositionMs(clock, nowMs)`.
  - `coverTint(dataUrl): Promise<Tint>`.

- [ ] **Step 1: Testes que falham.**
  - Os portados de `lyricLens`, `wordHighlight`, `instrumental`, `lyricsPhase`, `playhead` e `coverTint`.
  - `unsynced_lyrics_show_all_lines_without_active`.
  - `playhead_resyncs_after_hidden`.
  - `lens_tint_keeps_contrast_on_light_cover`: capa branca dá contraste ≥ 4,5:1 com o tint escolhido.
- [ ] **Step 2:** falham.
- [ ] **Step 3: Implementar.** O rAF anima só a posição. Com `document.hidden`, ele para, e ao voltar ressincroniza pela posição do estado.
- [ ] **Step 4:** passam.
- [ ] **Step 5:** commit `feat(ui): letra com lente, linha ativa, palavra e instrumental`.

### Task 4: As superfícies: Coluna, Largo, Barra e sem letra

**Files:**
- **Create** (transplante, cortando fila, busca, volume, shuffle, repeat e serviços):
  - `src/lib/{PlayingTwoCol.svelte,twoColumn.ts,DockBar.svelte,dock.ts,autoCompact.ts,Scrubber.svelte,TransportCluster.svelte,transport.ts,hold.ts,artwork.ts,surfaceAction.ts,fixtures.ts}`.
- **Modify:**
  - `src/App.svelte`: escolhe a superfície (barra, alta ou mini-player sem letra) e liga transporte e scrub a `control_media`.
  - `src/lib/LyricsView.svelte`: sai; vira a lente dentro de `PlayingTwoCol`.

**Interfaces:**
- **Consumes:** Tasks 1–3.
- **Produces:**
  - `type SurfaceAction = { kind: "playPause" | "next" | "previous" | "seek"; positionMs?: number }`, o padrão de `3e474418`.
  - `?fixture=<nome>` na URL (só em dev): renderiza uma superfície com dados fixos. Fixtures:
    - `column-dark`, `column-light`, `wide-dark`, `wide-light`;
    - `bar`, `nolyrics`, `unsynced`, `instrumental`.
  - O DOM continua com `data-lyrics-state`, `data-line-index` e `data-active`, mais `data-surface="column|wide|bar|nolyrics|idle"`.

- [ ] **Step 1: Testes que falham.**
  - Os portados de `twoColumn`, `dock`, `autoCompact`, `transport` e `hold`.
  - `surface_for(size, phase, dockLocked)` cobre os 5 casos.
  - `transport_click_sends_one_action`.
- [ ] **Step 2:** falham.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** passam; typecheck limpo.
- [ ] **Step 5:** commit `feat(ui): superfícies Coluna, Largo, Barra e mini-player sem letra`.

### Task 5: Verificação: interação em background e capturas lidas

**Files:**
- **Modify:**
  - `src-tauri/src/control/server.rs` e `tools/linea-ctl.ts`: comando `window --size WxH` (spec 7.4: "abrir e fechar janelas") e `window --dock on|off`.
- **Create:**
  - `tests/e2e/ui.e2e.test.ts`;
  - `scripts/snapshots.ts`: renderiza cada fixture num Chrome sem tela, no tamanho do modo, e grava PNG;
  - `.github/workflows/ui.yml`: no `macos-15`, compila o app com `control`, põe uma faixa falsa, captura a janela real de cada modo com fundo de desktop e sobe os PNGs como artefato.

- [ ] **Step 1: Testes que falham**, contra o app em Xvfb e pela CLI.
  - `each_size_shows_its_surface`: 420 × 640 dá `column`, 820 × 480 dá `wide`, 600 × 90 dá `bar`; sem letra dá `nolyrics`, com 320 × 590.
  - `transport_buttons_drive_the_player`: um clique no play/pause pelo DOM, via a costura `dom`, pausa a fonte falsa.
  - `active_line_follows_the_clock`.
- [ ] **Step 2:** falham.
- [ ] **Step 3:** implementar o que faltar.
- [ ] **Step 4:** gerar as capturas.
  - Na máquina Linux de testes: `scripts/snapshots.ts`, as 8 fixtures.
  - No Mac do GitHub: o job `ui`, a janela real e a transparência.
  - **Ler cada PNG e medir:** contraste da linha atual, espaços iguais entre grupos, nada cortado no meio do glifo, e nenhum card dentro da janela. Corrigir o que falhar e repetir.
- [ ] **Step 5: Mandar ao dono as capturas aprovadas por mim.** Ele julga a beleza; o merge espera o OK dele (spec 7.4).
- [ ] **Step 6:** commit `test(ui): modos verificados em background; capturas`.
