<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (sem fila, volume, aleatório e repetir; a busca da barra entra como `panel`; o selo é o `SyncPill` no retângulo da letra, com o escurecimento da capa do `searchColumn` de 88cc64d6) -->
<script lang="ts">
  import {
    COVER_SCRIMS,
    DEFAULT_LYRIC_TEXT_SCALE,
    LYRICS_HORIZONTAL_INSET,
    LYRICS_LINE_GAP,
    LYRICS_LINE_HEIGHT,
    LYRICS_OPACITY,
    LYRICS_VIEWPORT_INSET,
    QUEUE_PLATE,
    TRANSPORT_CLUSTER_WIDTH,
    lineRole,
    lyricsFontSize,
    formatTime,
    lyricsScrollInset,
    scrimSideWidths,
  } from "./design";
  import { columnSplit, lyricsRect, searchOwnsColumn, twoColumnProgress } from "./twoColumn";
  import { APPROXIMATE_CUE_MS, shouldAutoFollow } from "./playhead";
  import { type Snippet, tick, untrack } from "svelte";
  import Icon from "./Icon.svelte";
  import { t } from "./i18n";
  import InstrumentalDots from "./InstrumentalDots.svelte";
  import SyncPill from "./SyncPill.svelte";
  import { SYNC_PILL_CLEARANCE } from "./syncPill";
  import LyricsStates from "./LyricsStates.svelte";
  import {
    type HSB,
    edgeTint,
    glassColorForWhiteLyrics,
    sampleEdgeHSB,
    surfaceGradient,
    waitUntilReadable,
  } from "./coverTint";
  import { panelTintAlpha } from "./panelContrast";
  import { type Stamp, stamped } from "./stamp";
  import {
    type LyricLine,
    instrumentalDisplayLines,
    instrumentalEndsAtMs,
  } from "./instrumental";
  import { lensBlurPx, lensTintAlpha, sampleLensRegion } from "./lyricLens";
  import type { LyricsPhase, NoLyricsCause } from "./lyricsPhase";
  import {
    type DragPhase,
    TRANSPORT_METRICS,
    adjustedSeekFraction,
    fractionAtX,
    fractionToPositionMs,
    lyricSeekFraction,
    progressAccessibilityValue,
    scrubStep,
  } from "./transport";
  import { WORD_TONE_COLORS, currentWordIndex, wordPieces } from "./wordHighlight";

  /**
   * "Tocando" em 2 colunas: capa nítida à esquerda, coluna de vidro à direita.
   *
   * GÊMEO EM SWIFT: `floating-native/Sources/LineaFloating/PlayingSurfaceView.swift`,
   * ramo `tallBody` (o `HStack(spacing: 0)` de capa + vidro), com a divisão
   * vindo de `PlayingSurfaceGeometry` — portada em `./twoColumn.ts`.
   *
   * NÃO é a `PlayingPiPView`: aquela não tem call site em `Sources/` (só o rig
   * a instancia) e diverge da tela viva em seis pontos que importam — vidro
   * 0.72 contra 0.62, `panelColor` cru contra o `brightnessScaled`, letra com
   * insets 38/84 contra altura cheia, painel mínimo 240 flat, costura tingida
   * de 80pt e prev/next só no hover. Portar os números dela dá uma tela
   * parecida e errada.
   *
   * A COSTURA entre as colunas é o que a tela viva tem hoje: a queda lateral
   * PRETA do scrim da capa (transparente → preto 0.35, até 72pt) mais o traço
   * especular branco de 1pt do próprio vidro. O degradê TINGIDO (`seamGradient`)
   * foi REMOVIDO pelo dono em 2026-07-19 — em capa escura a borda clara virava
   * glow na junta. Não ressuscitar.
   *
   * Este componente cobre também o meio do morph (700…800pt), porque é o mesmo
   * ramo no Swift: as larguras vêm de `columnSplit` e o retângulo da letra de
   * `lyricsRect`, os dois em função do progresso. Em p=0 ele degenera no
   * desenho de 1 coluna, o que é exatamente o que o nativo faz.
   */

  /**
   * A linha da letra. É o MESMO tipo de `instrumental.ts`, por ALIAS e não por
   * cópia: as funções de janela instrumental e de karaokê consomem exatamente
   * ele, e uma segunda declaração divergiria na primeira mudança de campo.
   *
   * `timestampMs` some do JSON numa linha sem tempo (`skip_serializing_if`).
   * `isInstrumental` e `words` a ponte JÁ entrega — era a UI que os descartava.
   * `words` chega SEMPRE, como `[]` quando não há tempo por palavra, e `[]` é
   * truthy: teste sempre o tamanho, nunca a presença.
   */
  type Line = LyricLine;

  let {
    title,
    artist,
    isPlaying = true,
    positionMs = 0,
    durationMs = 0,
    calibrationOffsetMs = 0,
    /** URL da capa, OU um `background-image` CSS pronto (o fixture do rig). */
    cover = null,
    coverIsCss = false,
    lines = [] as Line[],
    lyricsSynced = true,
    approximateTiming = false,
    /** O selo da sincronia pelo áudio (`cuedSyncPill`, do App: a mesma regra e o mesmo texto do
     *  modo YouTube), no lugar do selo de tempo aproximado. */
    syncText = null as string | null,
    /**
     * A busca da barra (`RegularWindow.svelte`), no lugar da letra: no MESMO retângulo
     * (`lyricsRect`), embaixo da barra em uma coluna e na coluna de vidro em duas, com a capa 28%
     * mais escura enquanto ela é dona da coluna (`searchOwnsColumn`), como na tela antiga.
     */
    panel = undefined as Snippet | undefined,
    /** `LayoutTunePreference.lyricsHorizontalInset` — o dono ajusta por slider. */
    horizontalInset = LYRICS_HORIZONTAL_INSET,
    textScale = DEFAULT_LYRIC_TEXT_SCALE,
    currentLineId = null as string | null,
    onPlayPause = () => {},
    onPrevious = () => {},
    onNext = () => {},
    /**
     * Os estados da letra, vindos do evento `media:player-state`. A MÁQUINA
     * (timeout de 15s, auto-retry, debounce do veredito) continua em Swift:
     * aqui só chega o resultado.
     */
    lyricsPhase = "idle" as LyricsPhase,
    noLyricsCause = "track" as NoLyricsCause,
    onRetryLyrics,
    /**
     * O seek do fio de borda. AUSENTE = o fio segue sendo o indicador inerte
     * de hoje (ver o comentário na marcação do `.ptc__wire`).
     */
    onSeek,
    onScrub,
    /** `isNavigatingTrack`: os skips travam e esmaecem, sem sumir. */
    skipDisabled = false,
  }: {
    title: string;
    artist: string;
    isPlaying?: boolean;
    positionMs?: number;
    durationMs?: number;
    /** `doc.calibrationOffsetMs`: o deslocamento entre letra e vídeo. */
    calibrationOffsetMs?: number;
    cover?: string | null;
    coverIsCss?: boolean;
    lines?: Line[];
    lyricsSynced?: boolean;
    approximateTiming?: boolean;
    syncText?: string | null;
    panel?: Snippet;
    horizontalInset?: number;
    textScale?: number;
    currentLineId?: string | null;
    onPlayPause?: () => void;
    onPrevious?: () => void;
    onNext?: () => void;
    lyricsPhase?: LyricsPhase;
    noLyricsCause?: NoLyricsCause;
    onRetryLyrics?: () => void;
    onSeek?: (fraction: number) => void;
    onScrub?: (fraction: number) => void;
    skipDisabled?: boolean;
  } = $props();

  /**
   * A ALTURA da superfície entra na conta tanto quanto a largura: é ela que
   * trava a capa em quadrada (`min(h, w - painelPreferido)`). Medir as duas é
   * obrigatório, não conveniência.
   */
  let frameWidth = $state(0);
  let frameHeight = $state(0);
  let scroller: HTMLDivElement | null = $state(null);
  /**
   * Quando o dono rolou a letra com a mão. Enquanto a janela do gêmeo dura, o
   * auto-follow CALA: rolar para trás para reler um verso era desfeito na
   * próxima troca de linha, e a vista era puxada de volta.
   */
  let ultimaRolagemManual = $state<number | null>(null);
  /**
   * O selo "Sincronia aproximada" some sozinho depois de 4 s — é informativo, e
   * ficava para sempre quando nenhuma fonte com tempo chegava. Rearma quando a
   * faixa muda ou quando o estado de aproximado muda, como o `.task(id:)`.
   */
  let mostraSeloAproximado = $state(true);
  $effect(() => {
    const chave = `${title}|${artist}|${approximateTiming}`;
    void chave;
    if (!approximateTiming) {
      mostraSeloAproximado = false;
      return;
    }
    mostraSeloAproximado = true;
    const timer = setTimeout(() => (mostraSeloAproximado = false), APPROXIMATE_CUE_MS);
    return () => clearTimeout(timer);
  });
  let hovering = $state(false);

  /** O selo que aparece agora (nenhum sobre a busca), e a faixa que ele ocupa no topo do retângulo
   *  da letra: o scroller (que recorta as linhas) começa abaixo dela, e nenhuma linha passa por
   *  baixo do selo, parada ou rolada (`SYNC_PILL_CLEARANCE`). */
  const pillText = $derived(
    panel || lines.length === 0 ? null : approximateTiming && mostraSeloAproximado ? t("approximateTiming") : syncText,
  );
  const pillBand = $derived(pillText === null ? 0 : SYNC_PILL_CLEARANCE);

  const progress = $derived(twoColumnProgress(frameWidth));
  const split = $derived(columnSplit(frameWidth, frameHeight, progress));
  const lyrics = $derived(lyricsRect(frameWidth, frameHeight, progress));
  /** O painel da barra é dono da coluna de vidro (opaca, e a capa escurece). */
  const panelInColumn = $derived(panel !== undefined && searchOwnsColumn(split.panel));

  // A letra recebe 8pt A MENOS que o painel como largura de viewport, e é essa
  // largura que entra em `lyricsFontSize`. A ALTURA do painel é o teto do
  // glifo — em 2 colunas ela é cheia, então o teto quase nunca morde.
  const fontSize = $derived(
    lyricsFontSize(Math.max(1, lyrics.width - LYRICS_VIEWPORT_INSET), lyrics.height, textScale),
  );
  const scrollInset = $derived(lyricsScrollInset(lyrics.height));

  // As quedas laterais são da COLUNA DA CAPA, não da janela: a da direita É a
  // costura com o vidro, e calculá-la sobre a largura da janela a põe no lugar
  // errado (larga demais, e mordendo o painel).
  const sides = $derived(scrimSideWidths(split.cover));
  const vignette = $derived(
    COVER_SCRIMS.vignette
      .map(({ at, alpha }) => `rgba(0,0,0,${alpha}) ${at * 100}%`)
      .join(", "),
  );

  // Degrau seco, não interpolado: basta o morph começar (w ≈ 702) para o
  // padding do cantinho cair de 20 para 16 de uma vez.
  const chromePadding = $derived(progress > 0.01 ? 16 : 20);

  /**
   * A letra COM as janelas instrumentais fabricadas. Quem fabrica é o CLIENTE:
   * nenhuma fonte em Rust liga `isInstrumental`, todos os construtores gravam
   * `false`. No nativo isso acontece uma vez no view model; aqui acontece no
   * componente porque o contrato de props entrega `lines` CRU.
   *
   * A porteira de documento genuinamente sincronizado mora dentro de
   * `instrumentalDisplayLines` — em letra de tempo fabricado ela devolve a
   * lista intacta, então este `$derived` é inerte nesse caso.
   */
  /**
   * Tocar numa linha busca aquele trecho — o gesto mais óbvio de uma tela de
   * letra sincronizada, e que a UI web não tinha: o mousedown sobre a linha
   * ARRASTAVA a janela.
   *
   * GÊMEO: `FloatingLyricsPanel.tapSeekHandler` (:510-519), e as duas porteiras
   * são dele: sem duração não há fração honesta, e com tempo aproximado o alvo
   * seria um chute — o nativo desliga o toque nos dois casos em vez de pular
   * para o lugar errado.
   */
  const podeBuscarNaLinha = $derived(onSeek !== undefined && durationMs > 0 && !approximateTiming);

  function buscarLinha(line: { timestampMs?: number | null; isInstrumental?: boolean }): void {
    if (!podeBuscarNaLinha) return;
    const ms = line.timestampMs;
    if (ms === null || ms === undefined) return;
    onSeek?.(lyricSeekFraction(ms, durationMs, calibrationOffsetMs));
  }

  const displayLines = $derived(
    instrumentalDisplayLines(lines, {
      synced: lyricsSynced,
      approximateTiming,
      durationMs,
    }),
  );

  // Sobre a lista AUMENTADA, sempre: os índices deslocam quando uma janela
  // instrumental entra, e resolver o papel na lista crua acenderia a linha
  // errada a partir da primeira quebra.
  const resolvedIndex = $derived.by(() => {
    if (currentLineId === null) return null;
    const index = displayLines.findIndex((line) => line.id === currentLineId);
    return index < 0 ? null : index;
  });

  /**
   * A palavra ativa dentro da linha atual (a varredura de karaokê).
   *
   * Usa `positionMs`, e não um relógio interpolado: o contrato de props não
   * entrega o `interpolatedPositionMs` do nativo. É a mesma posição que já
   * governa o resto desta superfície, então o realce nunca discorda da linha.
   */
  // Lyric time: the track position minus the calibration offset (a line plays at `timestamp + offset`).
  const lyricTimeMs = $derived(positionMs - calibrationOffsetMs);
  const activeWordIndex = $derived(currentWordIndex(displayLines, currentLineId, lyricTimeMs));

  /**
   * `!title.isEmpty` — o mesmo portão que o `noLyricsCollapsed` do view model
   * usa. Não vira prop: o contrato é fechado e idêntico nos dois modos.
   */
  const hasTrack = $derived(title !== "");

  const playedFraction = $derived(
    durationMs > 0 ? Math.min(1, Math.max(0, positionMs / durationMs)) : 0,
  );

  // --- Fio de borda com arrasto (`PlayingSurfaceView.edgeScrubberInteractive`)

  let wireTrack: HTMLDivElement | null = $state(null);
  let wireHovered = $state(false);
  let wireDragging = $state(false);
  /** Fração pintada durante o arrasto; `null` fora dele. */
  let wirePreview = $state<number | null>(null);
  const wireFraction = $derived(wirePreview ?? playedFraction);

  /**
   * Um tique do arrasto. A regra de coalescência é do `scrubStep`, a MESMA do
   * `Scrubber.svelte`: durante o gesto só a PRÉVIA anda, e o seek sai no
   * soltar — mandar seek a cada tique faz o player raspar o áudio.
   */
  function applyWire(phase: DragPhase, clientX: number) {
    const rect = wireTrack?.getBoundingClientRect();
    // Largura zero = ainda não houve layout. Sem esta guarda um toque nessa
    // janela vira fração 0 e o soltar manda a música para t=0.
    if (rect === undefined || rect.width === 0) return;
    const step = scrubStep(phase, fractionAtX(clientX, rect.left, rect.width));
    wirePreview = step.preview;
    if (step.preview !== null) onScrub?.(step.preview);
    if (step.seek !== null) onSeek?.(step.seek);
  }

  function onWirePointerDown(event: PointerEvent) {
    // Sem duração conhecida buscar arrancaria a música para t=0 — a mesma
    // porteira do `guard durationMs > 0` das duas fases do gesto nativo.
    if (durationMs <= 0) return;
    // `setPointerCapture` não é opcional: sem ele o `pointermove` para de
    // chegar assim que o cursor sai da faixa de 20pt, e o arrasto morre no
    // meio. No nativo quem segura o gesto inteiro é o painel (Rust).
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    wireDragging = true;
    // Um clique seco TEM de buscar: o gesto nativo é um
    // `DragGesture(minimumDistance: 0)`, ou seja, `begin` + `end` no mesmo ponto.
    applyWire("begin", event.clientX);
  }

  function onWirePointerMove(event: PointerEvent) {
    if (!wireDragging) return;
    applyWire("move", event.clientX);
  }

  function onWirePointerUp(event: PointerEvent) {
    if (!wireDragging) return;
    wireDragging = false;
    applyWire("end", event.clientX);
  }

  /**
   * Arrasto órfão (ponteiro cancelado pelo sistema, janela perdendo o foco):
   * solta a prévia SEM comandar nada — o gêmeo do `ControlDragMonitor.clear()`.
   */
  function onWirePointerCancel() {
    if (!wireDragging) return;
    wireDragging = false;
    wirePreview = scrubStep("cancel", 0).preview;
  }

  /**
   * O `{#if onSeek}` desmonta a faixa SEM disparar `pointerleave`. Se o
   * callback sumir com o cursor em cima (o `App.svelte` troca o bloco de props
   * inteiro ao mudar de modo), `wireHovered` ficaria preso em `true` e o fio
   * inerte renderizaria para sempre gordo (5pt) e claro (0.35) — exatamente o
   * "mexeu num pixel do que já estava certo". É o gêmeo do
   * `ControlDragMonitor.clear()` no desaparecimento do slot.
   */
  $effect(() => {
    if (onSeek !== undefined) return;
    wireHovered = false;
    wireDragging = false;
    wirePreview = null;
  });

  /**
   * O único caminho de ponteiro é um arrasto de precisão, que não tem
   * equivalente em leitor de tela — por isso a faixa é UM elemento ajustável e
   * as setas andam ±5% pelo mesmo `onSeek`. O nativo não expõe nada aqui, e é
   * uma falta dele: o fio é o ÚNICO jeito de buscar nesta superfície.
   */
  function onWireKeyDown(event: KeyboardEvent) {
    const increment =
      event.key === "ArrowRight" || event.key === "ArrowUp"
        ? true
        : event.key === "ArrowLeft" || event.key === "ArrowDown"
          ? false
          : null;
    if (increment === null) return;
    const target = adjustedSeekFraction(positionMs, durationMs, increment);
    if (target === null) return;
    event.preventDefault();
    onSeek?.(target);
  }

  /**
   * `GlassOpacityPreference.defaultPanel` — a densidade do vidro da COLUNA.
   *
   * Não é a mesma da placa da fila (`queueFloorOpacity`, 0.55): a coluna é 0.62
   * e a placa entra POR CIMA dela com a sua própria densidade, como no nativo.
   */
  const PANEL_COVER_OPACITY = 0.62;

  /**
   * A cor do vidro, tirada da BORDA DIREITA da capa — o `@State panelColor` do
   * nativo. Enquanto a amostra não sai (fixture com capa em CSS, capa que ainda
   * não carregou), vale o mesmo fallback que o painel pinta.
   */
  // Stamped with the cover it was read from: a new track never wears the previous cover's tint.
  let panelStamp = $state<Stamp<HSB>>(null);
  const panelColor = $derived(stamped(panelStamp, cover));
  /** Darkening the panel needs for white lyrics to keep 4.5:1 (owner, 2026-12-07); 0 on dark covers. */
  const panelTint = $derived(panelColor === null ? 0 : panelTintAlpha(panelColor));
  const glass = $derived(
    panelColor === null
      ? { top: QUEUE_PLATE.fallbackColor, bottom: QUEUE_PLATE.fallbackColor }
      : surfaceGradient(panelColor),
  );

  /**
   * A capa que a lente amostra, carimbada com o `cover` que a carregou. O
   * `<img>` é o MESMO elemento entre faixas (só o `src` troca), então sem o
   * carimbo a lente da faixa anterior valeria até a nova capa carregar.
   */
  let lensSource = $state<{ image: HTMLImageElement; cover: string } | null>(null);
  /**
   * A tinta da lente do 1-coluna (ver `lyricLens.ts`). 0 = sem lente: capa
   * escura, capa em CSS, capa ainda carregando — o mesmo desenho de antes.
   * Recalcula só quando a capa carrega ou a janela muda de tamanho.
   */
  const lensAlpha = $derived(
    lensSource === null || lensSource.cover !== cover || progress >= 1
      ? 0
      : lensTintAlpha(sampleLensRegion(lensSource.image, frameWidth, frameHeight, lyrics)),
  );

  function readCoverTint(event: Event) {
    const image = event.currentTarget as HTMLImageElement;
    const loaded = cover;
    // No WKWebView o `load` chega antes de a capa ser legível por canvas
    // (ver `waitUntilReadable`).
    void waitUntilReadable(image).then(() => {
      // A faixa trocou enquanto esperava: o `load` da capa nova cuida dela.
      if (loaded !== cover) return;
      if (loaded) lensSource = { image, cover: loaded };
      const edge = sampleEdgeHSB(image);
      if (edge === null) return;
      const tint = edgeTint(edge);
      if (loaded) panelStamp = { key: loaded, value: glassColorForWhiteLyrics(tint.color, tint.isLight) };
    });
  }

  // Segue a linha atual no centro óptico do painel — o equivalente do
  // `.scrollPosition(id:anchor: .center)` do SwiftUI.
  //
  // Depende de `fontSize` e `scrollInset` de propósito: as duas SÓ têm o valor
  // final depois que a janela foi medida, e uma centralização calculada com a
  // medida provisória (painel de altura 0) deixa a linha atual fora da tela.
  $effect(() => {
    const index = resolvedIndex;
    const id = index === null ? null : displayLines[index].id;
    // Leitura explícita: é o que assina o efeito para o re-layout.
    void fontSize;
    void scrollInset;
    // A faixa do selo muda a altura do scroller: a linha atual volta ao centro quando ela vem ou vai.
    void pillBand;
    if (id === null || scroller === null) return;
    // A rolagem MANUAL manda enquanto a janela dura. `untrack` porque isto é
    // uma leitura de guarda: assinar o efeito ao carimbo o faria re-disparar
    // quando a janela expira, centralizando fora de uma troca de linha.
    if (!shouldAutoFollow(untrack(() => ultimaRolagemManual), Date.now())) return;
    const element = scroller;
    let cancelled = false;
    // `tick()`, e NÃO `requestAnimationFrame`: o rAF não dispara enquanto a
    // janela está oculta ou coberta, e a letra ficava parada na primeira linha
    // — medido ao vivo em 2026-09-06, com a linha ativa já na 35ª.
    void tick().then(() => {
      if (cancelled) return;
      element
        .querySelector<HTMLElement>(`[data-line="${CSS.escape(id)}"]`)
        ?.scrollIntoView({ block: "center", behavior: "instant" });
    });
    return () => {
      cancelled = true;
    };
  });
</script>

<!-- O hover é da SUPERFÍCIE inteira, não da capa: no nativo o `.onHover` está
     no `GeometryReader` externo, então passar o mouse sobre a coluna da LETRA
     já acende o relógio lá na coluna da capa. Prender o hover ao elemento da
     capa muda o comportamento sem ninguém perceber na revisão.

     A janela INTEIRA arrasta, como no painel nativo: só a fila e o scrubber se
     registram como "não arraste aqui" (`NoDragSlot`). Os botões são filhos SEM
     o atributo, e por isso continuam clicando em vez de arrastar. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="ptc"
  bind:clientWidth={frameWidth}
  bind:clientHeight={frameHeight}
  data-tauri-drag-region
  onmouseenter={() => {
    hovering = true;
  }}
  onmouseleave={() => {
    hovering = false;
  }}
>
  <!-- Coluna da capa. Título, transporte e fio ficam SEMPRE aqui: o painel de
       vidro é música pura — letra, fila ou busca —, nunca controles. -->
  <div class="ptc__cover" style:width="{split.cover}px" data-tauri-drag-region>
    {#if cover && coverIsCss}
      <div class="ptc__art" style:background-image={cover} data-tauri-drag-region></div>
    {:else if cover}
      <img class="ptc__art" src={cover} alt="" onload={readCoverTint} data-tauri-drag-region />
    {/if}
    {#if panelInColumn}
      <!-- `Color.black.opacity(0.28)`: a capa CONTINUA à vista enquanto o painel é dono da coluna
           de vidro. Depois da arte (por cima dela) e antes dos scrims e do cantinho; não pega clique. -->
      <div class="ptc__cover-dim" aria-hidden="true"></div>
    {/if}

    <!-- Scrims sempre ligados sobre a capa INTEIRA (owner 2026-07-18), não só
         na junta. Sem eles a letra branca some numa capa clara. -->
    <div class="ptc__scrims" aria-hidden="true">
      <div style:background="rgba(0,0,0,{COVER_SCRIMS.wash})"></div>
      <div style:background="linear-gradient(to bottom, {vignette})"></div>
      <div
        class="ptc__scrim-side"
        style:width="{sides.left}px"
        style:left="0"
        style:background="linear-gradient(to right, rgba(0,0,0,{COVER_SCRIMS.leftAlpha}), transparent)"
      ></div>
      <!-- Esta é a costura com o vidro: preta, não tingida. -->
      <div
        class="ptc__scrim-side"
        style:width="{sides.right}px"
        style:right="0"
        style:background="linear-gradient(to right, transparent, rgba(0,0,0,{COVER_SCRIMS.rightAlpha}))"
      ></div>
    </div>

    <!-- A lente do 1-coluna: tinta + vidro sobre a capa INTEIRA, só o quanto a
         capa exige (`lyricLens.ts`). Abaixo do cantinho, que continua nítido.
         Com tinta 0 ela nem monta — capa escura fica idêntica. Some com o
         morph: em 2 colunas a letra já está no vidro. -->
    {#if lensAlpha > 0}
      <div
        class="ptc__lens"
        aria-hidden="true"
        style:opacity={1 - progress}
        style:--lens-alpha={lensAlpha}
        style:--lens-blur="{lensBlurPx(lensAlpha)}px"
      ></div>
    {/if}

    <!-- Cantinho: título, artista e o transporte. -->
    <div class="ptc__chrome" style:padding="0 {chromePadding}px 18px" data-tauri-drag-region>
      <div class="ptc__meta" data-tauri-drag-region>
        <!-- O tempo é OVERLAY, não entra no fluxo: no nativo ele é um
             `.overlay(alignment: .topLeading)` com `offset(y: -16)` justamente
             para o hover não empurrar o título ("nome quebra no hover"). -->
        {#if hovering && durationMs > 0}
          <span class="ptc__time">{formatTime(positionMs)} / {formatTime(durationMs)}</span>
        {/if}
        <span class="ptc__title" data-tauri-drag-region data-content data-contrast="meta">{title}</span>
        {#if artist}<span class="ptc__artist" data-tauri-drag-region data-content>{artist}</span>{/if}
      </div>
      <!-- No modo alto os slots dos skips são RESERVADOS (`reserveSkipSlots:
           true`); só o dock os esconde fora do hover.

           NÃO é o cluster de cinco botões: no gêmeo o cantinho recebe
           `transportCluster(playSize: 50, skipSize: 36, reserveSkipSlots: true)`
           — anterior · tocar · próxima, e mais nada. Aleatório, repetir e
           volume só existem na `NowPlayingShellView`, que o `RootView` removeu
           (ver a nota no bloco de props). -->
      <div
        class="ptc__transport"
        style:width="{TRANSPORT_CLUSTER_WIDTH}px"
        style:--skip-disabled-opacity={TRANSPORT_METRICS.skipDisabledOpacity}
      >
        <button
          class="ptc__skip"
          type="button"
          onclick={onPrevious}
          disabled={skipDisabled}
          aria-label={t("previous")}
          data-action="previous"
        >
          <Icon name="previous" size={14} />
        </button>
        <button
          class="ptc__play"
          type="button"
          onclick={onPlayPause}
          aria-label={isPlaying ? t("pause") : t("play")}
          data-action="playPause"
        >
          <Icon name={isPlaying ? "pause" : "play"} size={18} />
        </button>
        <button
          class="ptc__skip"
          type="button"
          onclick={onNext}
          disabled={skipDisabled}
          aria-label={t("next")}
          data-action="next"
        >
          <Icon name="next" size={14} />
        </button>
      </div>
    </div>

    <!-- Fio do scrubber: largura da CAPA, não da janela.
         Com `onSeek` ele vira o `edgeScrubberInteractive` do gêmeo: MESMA
         geometria em repouso (3pt colados na base), com uma faixa de acerto de
         20pt por cima e o trilho engordando para 5pt sob o cursor.

         NÃO é o `Scrubber.svelte`: aquele é o gêmeo do
         `FloatingPlayerScrubber`, com polegar de 12pt e os dois rótulos de
         tempo — coisas que a superfície full-bleed não tem. Montá-lo aqui
         trocaria 3pt de fio por uma linha de 30pt e jogaria fora a paridade
         óptica já medida.

         SEM `onSeek` a faixa nem é montada: 20pt de "não arraste aqui" sempre
         ligados matariam o arrasto da janela na base da capa, que hoje
         funciona. -->
    <div
      class="ptc__wire"
      class:is-tall={wireHovered || wireDragging}
      class:is-lit={wireHovered}
      bind:this={wireTrack}
    >
      <span style:width="{wireFraction * 100}%"></span>
      {#if onSeek}
        <div
          class="ptc__wire-band"
          role="slider"
          tabindex="0"
          aria-label={t("trackProgress")}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round(wireFraction * 100)}
          aria-valuetext={progressAccessibilityValue(
            wirePreview === null ? positionMs : fractionToPositionMs(wirePreview, durationMs),
            durationMs,
            t("of"),
          )}
          aria-disabled={durationMs <= 0}
          onpointerdown={onWirePointerDown}
          onpointermove={onWirePointerMove}
          onpointerup={onWirePointerUp}
          onpointercancel={onWirePointerCancel}
          onkeydown={onWireKeyDown}
          onpointerenter={() => (wireHovered = true)}
          onpointerleave={() => (wireHovered = false)}
        ></div>
      {/if}
    </div>
  </div>

  <!-- Coluna de vidro. Entra por fade LINEAR no progresso (`glassOpacity = p`):
       a coluna já existe com a largura final antes de estar opaca. O gate de
       montagem é o mesmo do nativo, `panelW > 0.5`. -->
  {#if split.panel > 0.5}
    <div
      class="ptc__glass"
      style:width="{split.panel}px"
      style:opacity={panelInColumn ? 1 : Math.max(0, Math.min(1, progress))}
      style:--glass-top={glass.top}
      style:--glass-bottom={glass.bottom}
      style:--glass-opacity={PANEL_COVER_OPACITY}
      data-tauri-drag-region
    >
      {#if panelTint > 0}
        <div class="ptc__glass-tint" aria-hidden="true" style:background="rgba(0,0,0,{panelTint})"></div>
      {/if}
    </div>
  {/if}

  <!-- Letra OU fila, no retângulo que a geometria devolve. Em 2 colunas ele é a
       coluna de vidro de altura CHEIA (y=0) e a barra de cromo passa POR CIMA,
       sem faixa vazia; no meio do morph ele atravessa a fronteira das colunas,
       que é o desenho e não um defeito.

       Com a busca engajada ele DESMONTA inteiro — é o `!model.searchVisible` do
       portão de `PlayingSurfaceView.swift:222`, que leva junto letra e fila.
       Desmontar o `div` e não só o conteúdo importa: um `position:absolute`
       vazio deixaria uma região de arrasto morta por cima da busca. -->

  <div
    class="ptc__body"
    style:left="{lyrics.x}px"
    style:top="{lyrics.y}px"
    style:width="{lyrics.width}px"
    style:height="{lyrics.height}px"
    data-tauri-drag-region={panel ? undefined : ""}
  >
      {#if panel}
        <div class="ptc__panel">{@render panel()}</div>
      {:else if displayLines.length > 0}
        <div
          class="ptc__scroller"
          data-lyrics-scroller
          bind:this={scroller}
          onwheel={() => (ultimaRolagemManual = Date.now())}
          ontouchmove={() => (ultimaRolagemManual = Date.now())}
          style:margin-top="{pillBand}px"
          style:height="calc(100% - {pillBand}px)"
          style:padding="{scrollInset}px {horizontalInset}px"
          style:gap="{LYRICS_LINE_GAP}px"
          style:font-size="{fontSize}px"
          style:line-height={LYRICS_LINE_HEIGHT}
          data-tauri-drag-region
        >
          {#each displayLines as line, index (line.id)}
            {@const role = lineRole(index, resolvedIndex, lyricsSynced)}
            <!-- `words` chega SEMPRE do Rust, como `[]` quando não há tempo por
                 palavra — e `[]` é truthy. O `?? []` mais o teste de TAMANHO é
                 o que impede toda letra do lrclib de entrar no caminho de
                 karaokê com zero palavras e renderizar a linha VAZIA. -->
            {@const words = line.words ?? []}
            <!-- `data-tauri-drag-region` SÓ quando a linha não é buscável. O
                 atributo pelado do Tauri é "clique direto" (drag.js:65), então
                 mantê-lo aqui faria o mousedown arrastar a janela e engolir o
                 toque. O gêmeo faz a mesma troca: a linha com `onTapSeek` é
                 gesto, não área de arrasto. -->
            <!-- svelte-ignore a11y_no_noninteractive_tabindex: the line only takes a tabindex when it is role=button (seekable) -->
            <p
              class="ptc__line"
              class:is-current={role === "current"}
              class:is-seekable={podeBuscarNaLinha && line.timestampMs != null}
              data-line={line.id}
              data-content
              data-contrast={role === "current" ? "current" : "inactive"}
              data-active={role === "current" ? "true" : "false"}
              style:opacity={LYRICS_OPACITY[role]}
              data-tauri-drag-region={podeBuscarNaLinha && line.timestampMs != null
                ? undefined
                : ""}
              role={podeBuscarNaLinha && line.timestampMs != null ? "button" : undefined}
              tabindex={podeBuscarNaLinha && line.timestampMs != null ? -1 : undefined}
              aria-label={podeBuscarNaLinha && line.timestampMs != null && !line.isInstrumental
                ? `${t("goToLine")}: ${line.text}`
                : undefined}
              onclick={() => buscarLinha(line)}
              onkeydown={(event) => {
                if (event.key === "Enter" || event.key === " ") {
                  event.preventDefault();
                  buscarLinha(line);
                }
              }}
            >
              {#if line.isInstrumental}
                <!-- A fileira entra NO LUGAR do texto, na mesma linha da lista:
                     é assim que ela participa do papel e da rolagem sem
                     nenhum caminho paralelo. O fim do vão sai da lista
                     AUMENTADA (`instrumentalEndsAtMs` avisa: na lista crua os
                     índices deslocam e o alvo é outro). -->
                <InstrumentalDots
                  startMs={line.timestampMs ?? 0}
                  endsAtMs={instrumentalEndsAtMs(displayLines, index)}
                  positionMs={lyricTimeMs}
                />
              {:else if words.length > 0}
                <!-- Karaokê: a varredura é marcada por COR e só por cor. Nada
                     de peso ou espaçamento por palavra — qualquer coisa que
                     mude a largura de avanço remede a linha e faz as palavras
                     PULAREM de fileira conforme são cantadas. A emenda entre
                     tokens já vem dentro do texto de cada pedaço (`" "`, ou
                     nada entre tokens CJK), então os `<span>` ficam COLADOS:
                     um respiro aqui viraria espaço duplicado na tela.
                     A sombra continua a da LINHA — pôr uma por palavra é
                     outra camada de tinta sobre a paridade já medida.

                     Cada `<span>` LEVA o `data-tauri-drag-region`, e isso não é
                     enfeite: o atributo pelado do Tauri é "só clique DIRETO"
                     (`attr === '' → el === composedPath[0]`, drag.js:65). Um nó
                     de texto solto não é alvo de evento, então hoje o mousedown
                     sobre a letra acerta o `<p>` e a janela arrasta; embrulhar
                     as palavras em spans mudaria o alvo e MATARIA o arrasto em
                     cima de toda linha com tempo por palavra. Spans são inertes
                     (não clicam, não rolam), então o atributo é seguro aqui. -->
                {#each wordPieces(words, role === "current" ? activeWordIndex : null, role) as piece, wordIndex (wordIndex)}<span
                    style:color={WORD_TONE_COLORS[piece.tone]}
                    data-tauri-drag-region={podeBuscarNaLinha && line.timestampMs != null
                      ? undefined
                      : ""}>{piece.text}</span
                  >{/each}
              {:else}
                {line.text}
              {/if}
            </p>
          {/each}
        </div>
      {:else}
        <!-- Procurando / sem letra / ocioso, na MESMA região que a letra
             ocuparia. Fora do `.ptc__scroller` de propósito: no gêmeo o
             `.blendMode(.plusLighter)` está no `lyricsScroller` sozinho
             (`FloatingLyricsPanel:408-409`), não no `lyricsBody` — as barras
             redigidas e a cópia de "sem letra" não somam com o fundo.

             `lineCount` fica no default 0: o portão de linhas é o `{#if}`
             acima, que é o caminho que o próprio componente documenta. -->
        <LyricsStates
          phase={lyricsPhase}
          cause={noLyricsCause}
          {hasTrack}
          onRetry={onRetryLyrics}
        />
      {/if}

      <!-- O selo (`pillText`): o tempo aproximado, que é obrigação dizer, ou o
           estado da sincronia. Ele mesmo fica fora do fluxo (absoluto, no topo),
           mas enquanto aparece a rolagem da letra começa abaixo dele
           (`pillBand`, `SYNC_PILL_CLEARANCE` = 44 px): a letra desce 44 px quando
           o selo chega e sobe quando ele sai, e a linha atual é recentrada.
           Sem selo sobre a busca. -->
      {#if pillText !== null}
        <SyncPill text={pillText} sync={pillText === syncText} />
      {/if}
  </div>
</div>

<style>
  .ptc {
    /* Contém a mistura aditiva da letra: sem isolar, `plus-lighter` sobe e
       mistura com o que estiver atrás da janela. */
    isolation: isolate;
    position: relative;
    display: flex;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: #0b0b0f;
  }

  /* `HStack(spacing: 0)`: as duas colunas se TOCAM. Qualquer respiro aqui abre
     uma fresta preta entre a capa e o vidro. */
  .ptc__cover {
    position: relative;
    flex: none;
    height: 100%;
    overflow: hidden;
  }

  /* `CoverFillImage(contentMode: .fill)` — quadrado central preenchendo a
     coluna, que é o que mata as barras 16:9 do YouTube. */
  .ptc__art {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    background-size: cover;
    background-position: center;
  }

  .ptc__scrims,
  .ptc__scrims > div {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  /* Precisa ser MAIS específico que `.ptc__scrims > div`, senão o `inset: 0`
     de lá vence e a queda lateral direita — a costura — é desenhada colada na
     esquerda, virando uma faixa escura no meio da capa. */
  .ptc__scrims > div.ptc__scrim-side {
    left: auto;
    right: auto;
    top: 0;
    bottom: 0;
  }

  /* `AlbumGlassSurface.surface`: vidro + degradê da cor da capa (topo mais
     claro, base mais escura) na densidade do painel. */


  .ptc__glass {
    position: relative;
    flex: none;
    height: 100%;
    overflow: hidden;
    /* A BASE CLARA é o que faltava, e não um filtro.
     *
     * O gêmeo pinta a tinta da capa sobre `glassEffect(.clear)` — o Liquid
     * Glass, um material CLARO. A web pintava a mesma tinta sobre a capa
     * escura borrada, e a coluna saía cinzenta e apagada.
     *
     * Levou uma rodada para eu ver que `backdrop-filter` não resolvia: ele age
     * no que está ATRÁS, e o degradê a 62% cobre quase todo o efeito — subir
     * brilho e saturação nele mexeu 2 pontos. A camada de baixo é que decide.
     *
     * Medido no rig, com a MESMA capa sintética dos dois lados (é para isso que
     * as capas dos fixtures viraram imagem — antes o caminho de tinta nem
     * rodava lá e o rig era CEGO para esta cor):
     *
     *   fixture escuro   nativa (103, 73, 114)   web antes (58, 53, 67)
     *   fixture claro    nativa (145, 122, 144)  web antes (100, 102, 97)
     *
     * Com a base clara o maior desvio por canal caiu de 47 para ~17, e o
     * resíduo é o MESMO nos dois fixtures — sinal de que o mecanismo está
     * certo. O que sobra é croma: o Liquid Glass tinge, o branco não, e o CSS
     * não tem equivalente. Tentei reforçar com uma segunda camada de tinta e
     * PIOROU o caso escuro (22 contra 17), então ficou de fora.
     */
    background-color: rgba(255, 255, 255, 0.34);
    background-image: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--glass-top) calc(var(--glass-opacity) * 100%), transparent),
      color-mix(in srgb, var(--glass-bottom) calc(var(--glass-opacity) * 100%), transparent)
    );
    backdrop-filter: blur(24px) saturate(120%);
    -webkit-backdrop-filter: blur(24px) saturate(120%);
  }
  /* `.stroke(LinearGradient([.white(0.28), .white(0.06), .clear]), lineWidth: 1)`
     no retângulo de raio 0 do painel: é a linha fininha na borda ESQUERDA do
     vidro, a outra metade da junta. Anel recortado por máscara, não `border`:
     com o preenchimento translúcido um degradê de borda vaza por baixo. */
  .ptc__glass-tint {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .ptc__glass::before {
    content: "";
    position: absolute;
    inset: 0;
    padding: 1px;
    background: linear-gradient(
      to bottom,
      rgba(255, 255, 255, 0.28),
      rgba(255, 255, 255, 0.06),
      transparent
    );
    mask:
      linear-gradient(#000 0 0) content-box,
      linear-gradient(#000 0 0);
    -webkit-mask:
      linear-gradient(#000 0 0) content-box,
      linear-gradient(#000 0 0);
    mask-composite: exclude;
    -webkit-mask-composite: xor;
    pointer-events: none;
  }

  /* A capa inteira, uniforme: uma faixa borrada só atrás da letra lia como
     cartão (dono, 2026-09-30). */
  .ptc__lens {
    position: absolute;
    inset: 0;
    pointer-events: none;
    background: rgba(0, 0, 0, var(--lens-alpha));
    backdrop-filter: blur(var(--lens-blur));
    -webkit-backdrop-filter: blur(var(--lens-blur));
  }

  /* `.clipped()` no frame da letra: em 2 colunas o vizinho é a CAPA, e a linha
     atual (que cresce 3%) transbordaria para cima dela sem o corte. */
  .ptc__body {
    position: absolute;
    overflow: hidden;
  }

  .ptc__panel {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
  }
  .ptc__panel > :global(*) {
    flex: 1;
    min-height: 0;
  }

  .ptc__cover-dim {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.28);
    pointer-events: none;
  }

  /* Fade simétrico: o meio óptico coincide com o meio geométrico.
     A mistura ADITIVA (`.blendMode(.plusLighter)` no painel inteiro, depois do
     `compositingGroup`) é o que faz as linhas vizinhas continuarem legíveis
     sobre o vidro tingido: elas SOMAM com o fundo em vez de esmaecerem. */
  .ptc__scroller {
    mix-blend-mode: plus-lighter;
    display: flex;
    flex-direction: column;
    height: 100%;
    overflow-y: auto;
    scrollbar-width: none;
    mask-image: linear-gradient(
      to bottom,
      transparent 0%,
      #000 14%,
      #000 86%,
      transparent 100%
    );
  }
  .ptc__scroller::-webkit-scrollbar {
    display: none;
  }

  /* Peso UNIFORME: a linha atual se distingue por cor/opacidade/escala/brilho,
     nunca por peso — trocar o peso reflui a linha e sacode o bloco. */
  .ptc__line.is-seekable {
    cursor: pointer;
  }

  .ptc__line {
    margin: 0;
    text-align: center;
    font-weight: 700;
    color: #fff;
    text-shadow: 0 1px 12px rgba(0, 0, 0, 0.5);
  }
  .ptc__line.is-current {
    transform: scale(1.03);
    filter: brightness(1.05);
    text-shadow: 0 1px 20px rgba(0, 0, 0, 0.72);
  }



  .ptc__chrome {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    align-items: flex-end;
    gap: 12px;
  }

  .ptc__time {
    position: absolute;
    top: -16px;
    left: 0;
    font-size: 11px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.82);
    text-shadow: 0 1px 8px rgba(0, 0, 0, 0.45);
    white-space: nowrap;
    pointer-events: none;
  }

  .ptc__meta {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }
  .ptc__title,
  .ptc__artist {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ptc__title {
    font-size: 16px;
    font-weight: 600;
    color: #fff;
    text-shadow: 0 2px 12px rgba(0, 0, 0, 0.45);
  }
  .ptc__artist {
    font-size: 12.5px;
    color: rgba(255, 255, 255, 0.72);
    text-shadow: 0 1px 10px rgba(0, 0, 0, 0.35);
  }

  .ptc__transport {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }

  .ptc__skip {
    color: rgba(255, 255, 255, 0.92);
    filter: drop-shadow(0 1px 4px rgba(0, 0, 0, 0.4));
    flex: none;
    width: 36px;
    height: 36px;
    border: 0;
    background: none;
    padding: 0;
    cursor: pointer;
    display: grid;
    place-items: center;
  }

  /* `.disabled(isNavigatingTrack)` + `.opacity(skipDisabledOpacity)`: travado e
     ESMAECIDO, nunca sumido — o slot segue reservado (`reserveSkipSlots`), e o
     que muda é só a tinta. É a defesa contra o duplo-skip. */
  .ptc__skip:disabled {
    cursor: default;
    opacity: var(--skip-disabled-opacity);
  }

  .ptc__play {
    flex: none;
    width: 50px;
    height: 50px;
    border: 0;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.94);
    box-shadow: 0 2px 16px rgba(0, 0, 0, 0.35);
    display: grid;
    place-items: center;
    cursor: pointer;
    padding: 0;
    /* `Color(red: 0.09, green: 0.07, blue: 0.06)` */
    color: #17120f;
  }

  /* Trilho branco 0.22, e NÃO 0.2: os 0.22 são os da superfície viva
     (`PlayingSurfaceView.edgeScrubberVisualWire` e `edgeScrubberInteractive`,
     as duas com `Color.white.opacity(0.22)`); 0.2 é justamente o número da
     `PlayingPiPView` LEGADA que o cabeçalho deste arquivo diz não portar. */
  .ptc__wire {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    /* `edgeScrubberTrackHeight` = 3. */
    height: 3px;
    background: rgba(255, 255, 255, 0.22);
    /* Inerte por padrão: quem recebe o ponteiro é a faixa de acerto, e só
       quando ela existe. */
    pointer-events: none;
    /* `.animation(.easeOut(duration: 0.12), value: edgeScrubberHovered)`. Não
       toca no preenchimento: o fio anda com a música, sem transição. */
    transition:
      height 0.12s ease-out,
      background-color 0.12s ease-out;
  }
  /* `edgeScrubberTrackHoverHeight` = 5. O trilho engorda no hover E durante o
     arrasto (`edgeScrubberHovered || controlDrag.scrubberFraction != nil`). */
  .ptc__wire.is-tall {
    height: 5px;
  }
  /* Mas CLAREIA só no hover: o nativo lê `edgeScrubberHovered ? 0.35 : 0.22`,
     SEM o arrasto no meio. As duas condições ficam separadas porque são duas
     no gêmeo — um clique seco de teclado (setas, sem cursor na faixa) engorda
     nada e não clareia nada, e um arrasto começado fora do hover engorda sem
     clarear. (Durante a captura de ponteiro o `pointerleave` não chega, então
     um arrasto que sai da faixa continua ACESO aqui e apagaria no nativo:
     diferença conhecida, invisível em uso, e o preço de não perseguir o
     cursor com listeners no documento.) */
  .ptc__wire.is-lit {
    background: rgba(255, 255, 255, 0.35);
  }
  .ptc__wire span {
    display: block;
    height: 100%;
    background: #fff;
  }

  /* `edgeScrubberHitHeight` = 20, ancorada na BASE e transbordando o fio para
     cima — os últimos 2pt cobrem a borda de baixo do botão de tocar (o cromo
     tem 18pt de respiro), e no gêmeo é igual: o `edgeScrubber` é o último do
     `ZStack`, então ganha esses pixels. É o desenho, não um defeito.

     Sem `data-tauri-drag-region` aqui nem em nada acima que engula o evento: o
     arrasto da janela comeria o arrasto do fio. No nativo o equivalente é a
     faixa se registrar como `NoDragSlot(.scrubber)`. */
  .ptc__wire-band {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 20px;
    pointer-events: auto;
    cursor: pointer;
    /* Sem isto o navegador trata o arrasto como rolagem e rouba o gesto. */
    touch-action: none;
  }
  .ptc__wire-band[aria-disabled="true"] {
    cursor: default;
  }
  .ptc__wire-band:focus-visible {
    outline: 1px solid rgba(255, 255, 255, 0.85);
    outline-offset: 2px;
  }
</style>
