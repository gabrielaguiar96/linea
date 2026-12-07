<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/DockBar.svelte -->
<script lang="ts">
  import { DEFAULT_LYRIC_TEXT_SCALE, lyricsFontSize } from "./design";
  import Icon from "./Icon.svelte";
  import { t } from "./i18n";
  import InstrumentalDots from "./InstrumentalDots.svelte";
  import type { LyricLine } from "./instrumental";
  import { WORD_TONE_COLORS, wordPieces } from "./wordHighlight";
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
    DOCK_COVER_PLACEHOLDER,
    DOCK_COVER_RADIUS,
    DOCK_GLASS_COVER_OPACITY,
    DOCK_GLASS_FALLBACK_COLOR,
    DOCK_HORIZONTAL_PADDING,
    DOCK_HOVER_DURATION_MS,
    DOCK_LINE_CURRENT_SCALE,
    DOCK_LINE_MIN_SCALE,
    DOCK_RESIZE_EDGE,
    DOCK_ROW_GAP,
    DOCK_TITLE_FONT_SIZE,
    DOCK_TITLE_MIN_SCALE,
    DOCK_TRANSPORT,
    DOCK_TRANSPORT_COLORS,
    DOCK_WIRE_HEIGHT,
    dockBarHeight,
    dockLineFitScale,
    dockLineWidth,
    dockThumbSize,
    expandVisible,
    skipVisible,
  } from "./dock";

  /**
   * O MODO DOCK da reprodução: a janela inteira vira uma barra de vidro de uma
   * linha só.
   *
   * GÊMEO EM SWIFT: `floating-native/Sources/LineaFloating/PlayingSurfaceView.swift`,
   * ramo `dockBody` (linhas 421-470) — mais `PlayingSurfaceGeometry.makeDock`,
   * `transportCluster(reserveSkipSlots: false)` e `edgeScrubberVisualWire`.
   *
   * NÃO é a `PlayingDockView.swift`: aquele arquivo é a fase 3 original, tem a
   * melhor documentação do assunto e NENHUM call site em `Sources/` — só o rig
   * de snapshot o instancia. Ele diverge do vivo em sete valores (cor de fundo,
   * sombra do play, opacidade dos skips, espaçamento do cluster, trilho do fio,
   * um padding extra embaixo) e não tem o botão de expandir, que no app existe.
   * Copiar de lá é copiar a superfície errada.
   *
   * O dock é TRANSPORT-FIRST: a barra de cromo utilitária é suprimida de
   * propósito (`RootView` só a monta fora do dock). Numa janela de uma linha o
   * cromo revelado apagaria a linha de letra e deixaria o play inalcançável.
   * Por isso esta barra é a ÚNICA superfície, e os quatro controles que ela
   * mostra são tudo que existe.
   */

  let {
    title,
    cover = null,
    coverIsCss = false,
    /** O TEXTO da linha atual (o pai resolve o id); `null` cai no título. */
    currentLine = null,
    currentLineData = null,
    currentLineEndsAtMs = null,
    currentWordIndex = null,
    /** Trocando de faixa: os skips esmaecem e não aceitam clique. */
    skipDisabled = false,
    isPlaying = true,
    positionMs = 0,
    /** Lyric time = track position − offset: the dots run on lyric time. */
    calibrationOffsetMs = 0,
    durationMs = 0,
    /**
     * `LineaDesign.LyricTextScale` — o default resolvido é LARGE (1.2), não
     * medium. Passar 1 encolhe a letra em 20% em relação ao app nativo, e no
     * dock, onde a fonte já é pequena, o erro é proporcionalmente maior.
     */
    textScale = DEFAULT_LYRIC_TEXT_SCALE,
    onPlayPause = () => {},
    onPrevious = () => {},
    onNext = () => {},
    /**
     * Sair do dock. AUSENTE = botão OCULTO: é o contrato do
     * `DockExitPolicy.expandTarget` (nil = primeira sessão sem memória do
     * último modo alto → não há para onde expandir).
     */
    /** O modo alto de destino, para o botão NOMEAR para onde vai. */
    expandDestination = null,
    onExpand,
  }: {
    title: string;
    /**
     * O `dockLineLabel` do vivo desenha `Text(title)` e MAIS NADA — não há
     * artista no dock. A prop existe só para o pai poder passar o mesmo objeto
     * de faixa que as outras telas recebem, e de propósito não é lida.
     */
    artist?: string;
    cover?: string | null;
    coverIsCss?: boolean;
    currentLine?: string | null;
    /**
     * A linha atual INTEIRA — é ela que carrega `words` e `isInstrumental`.
     * O `currentLine` de texto continua existindo porque a MEDIÇÃO da fonte
     * (a sonda que decide o tamanho) precisa de texto puro.
     *
     * Sem isto o dock desenhava um `<span>` de cor uniforme: nada indicava onde
     * a música está DENTRO da linha — que é o único conteúdo desta superfície —
     * e um trecho instrumental mostrava o texto cru, ou caía no título da faixa.
     */
    currentLineData?: LyricLine | null;
    /** Fim do vão instrumental, para as bolinhas saberem quando acabam. */
    currentLineEndsAtMs?: number | null;
    /** Índice da palavra em curso. Calculado por quem tem a LISTA, não aqui. */
    currentWordIndex?: number | null;
    skipDisabled?: boolean;
    isPlaying?: boolean;
    positionMs?: number;
    calibrationOffsetMs?: number;
    durationMs?: number;
    textScale?: number;
    onPlayPause?: () => void;
    onPrevious?: () => void;
    onNext?: () => void;
    expandDestination?: "oneColumn" | "twoColumn" | null;
    onExpand?: () => void;
  } = $props();

  /**
   * O rótulo NOMEIA o destino, como o `help` do gêmeo ("Expandir painel — Uma
   * coluna"). Sem isso o botão não diz para onde vai, e o dock virava um
   * caminho de mão única para o modo errado.
   */
  const rotuloExpandir = $derived(
    expandDestination === "twoColumn"
      ? t("expandWide")
      : t("expandColumn"),
  );

  let frameWidth = $state(0);
  let frameHeight = $state(0);
  let hovering = $state(false);

  /** `barH = min(size.height, heightDock)` — a faixa de vidro dentro da janela. */
  const barHeight = $derived(dockBarHeight(frameHeight));
  const thumb = $derived(dockThumbSize(barHeight));

  const showLine = $derived(currentLine !== null && currentLine !== "");
  const centerText = $derived(showLine ? (currentLine as string) : title);

  /**
   * A fonte sai da largura CALCULADA (`dockLineWidth`), não da caixa medida do
   * rótulo. As duas são diferentes de propósito: a reserva de 90pt é nominal e
   * o cluster real mede 58 em repouso e 138 no hover, então o rótulo reflui
   * quando o mouse entra — mas o tipo não pode saltar junto.
   *
   * E `viewportHeight` NÃO é passado: no dock o corte por altura não se aplica
   * (numa faixa de 56pt ele derrubaria a linha de 23.7pt para 16.8pt).
   */
  const baseFontSize = $derived(
    showLine
      ? lyricsFontSize(dockLineWidth(frameWidth, barHeight), undefined, textScale)
      : DOCK_TITLE_FONT_SIZE,
  );

  const skipsOn = $derived(skipVisible(hovering, false));
  const expandOn = $derived(expandVisible(hovering, false));
  const playedFraction = $derived(
    durationMs > 0 ? Math.min(1, Math.max(0, positionMs / durationMs)) : 0,
  );

  // --- `minimumScaleFactor`, que a web não tem -----------------------------
  //
  // O dock mostra a linha INTEIRA: `lineLimit(1)` + `minimumScaleFactor(0.4)`
  // encolhe o tipo até 40% em vez de quebrar (não há altura) ou reticenciar (a
  // linha é o motivo da superfície existir). O título fallback usa 0.6.
  //
  // A medida sai de uma sonda ESCONDIDA no tamanho base, e não do próprio
  // texto visível: medir o elemento já encolhido realimentaria a conta.
  let labelWidth = $state(0);
  let probe: HTMLSpanElement | null = $state(null);
  let naturalWidth = $state(0);
  let fontsReady = $state(false);

  $effect(() => {
    // Leituras explícitas: são elas que assinam o efeito para a re-medida.
    void centerText;
    void baseFontSize;
    void fontsReady;
    if (probe === null) return;
    naturalWidth = probe.getBoundingClientRect().width;
  });

  // `font-display: block` deixa o texto com as métricas da fonte de sistema até
  // a Inter chegar, e uma escala calculada ali fica errada até a linha trocar.
  $effect(() => {
    void document.fonts.ready.then(() => {
      fontsReady = true;
    });
  });

  // A caixa alvo da LINHA desconta o realce de 1.03 do papel atual: ele é
  // aplicado depois do layout, então mirar a largura cheia deixaria a linha
  // renderizando 3% maior que a caixa e o clip comeria a primeira e a última
  // letra — justo na linha que é o motivo da barra existir.
  const fitScale = $derived(
    dockLineFitScale(
      showLine ? labelWidth / DOCK_LINE_CURRENT_SCALE : labelWidth,
      naturalWidth,
      showLine ? DOCK_LINE_MIN_SCALE : DOCK_TITLE_MIN_SCALE,
    ),
  );
  const fontSize = $derived(baseFontSize * fitScale);

  /**
   * A cor do vidro, tirada da BORDA da capa — o `@State panelColor` do nativo.
   * Enquanto a amostra não sai (capa em CSS do fixture, capa ainda carregando)
   * vale o mesmo fallback que o painel pinta.
   */
  // Stamped with the cover it was read from: a new track never wears the previous cover's tint.
  let panelStamp = $state<Stamp<HSB>>(null);
  const panelColor = $derived(stamped(panelStamp, cover));
  /** Darkening for white lyrics to keep 4.5:1 on a light cover; the bar's glass has no light base. */
  const glassTint = $derived(panelColor === null ? 0 : panelTintAlpha(panelColor, 0));
  const glass = $derived(
    panelColor === null
      ? { top: DOCK_GLASS_FALLBACK_COLOR, bottom: DOCK_GLASS_FALLBACK_COLOR }
      : surfaceGradient(panelColor),
  );

  function readCoverTint(event: Event) {
    const image = event.currentTarget as HTMLImageElement;
    const loaded = cover;
    // In WKWebView the `load` event comes before the image can be read by a canvas.
    void waitUntilReadable(image).then(() => {
      if (loaded !== cover || !loaded) return; // the track changed while waiting
      const edge = sampleEdgeHSB(image);
      if (edge === null) return;
      const tint = edgeTint(edge);
      panelStamp = { key: loaded, value: glassColorForWhiteLyrics(tint.color, tint.isLight) };
    });
  }
</script>

<!-- A janela INTEIRA arrasta: no dock não há barra de cromo, então se a barra
     de vidro não arrastar não sobra nada que arraste. O atributo vai nos
     elementos NÃO interativos (o fundo, a capa, o rótulo); os botões são
     filhos SEM ele, e por isso continuam clicando.

     O hover é da SUPERFÍCIE INTEIRA, como o `.onHover` do `PlayingSurfaceView`:
     entrar em qualquer ponto da barra revela anterior, próxima e expandir. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="dock"
  bind:clientWidth={frameWidth}
  bind:clientHeight={frameHeight}
  style:--dock-hover-ms="{DOCK_HOVER_DURATION_MS}ms"
  style:--dock-line-scale={DOCK_LINE_CURRENT_SCALE}
  data-tauri-drag-region
  onmouseenter={() => {
    hovering = true;
  }}
  onmouseleave={() => {
    hovering = false;
  }}
>
  <!-- `AlbumGlassSurface.surface(cornerRadius: 18, coverColorOpacity: 0.62)`:
       vidro + degradê da cor da capa (topo mais claro, base mais escura) + a
       borda especular que clareia no topo. `allowsHitTesting(false)` no
       original — aqui `pointer-events: none`, para o arrasto cair na raiz. -->
  <div
    class="dock__glass"
    aria-hidden="true"
    style:--glass-top={glass.top}
    style:--glass-bottom={glass.bottom}
    style:--glass-opacity={DOCK_GLASS_COVER_OPACITY}
  ></div>
  {#if glassTint > 0}
    <div class="dock__glass-tint" aria-hidden="true" style:background="rgba(0,0,0,{glassTint})"></div>
  {/if}

  <div
    class="dock__row"
    style:height="{barHeight}px"
    style:gap="{DOCK_ROW_GAP}px"
    style:padding="0 {DOCK_HORIZONTAL_PADDING}px"
    data-tauri-drag-region
  >
    <!-- Miniatura: `CoverFillImage(contentMode: .fill)` no quadrado do thumb. -->
    {#if cover && coverIsCss}
      <div
        class="dock__cover"
        style:width="{thumb}px"
        style:height="{thumb}px"
        style:border-radius="{DOCK_COVER_RADIUS}px"
        style:background-image={cover}
        data-tauri-drag-region
      ></div>
    {:else if cover}
      <img
        class="dock__cover"
        style:width="{thumb}px"
        style:height="{thumb}px"
        style:border-radius="{DOCK_COVER_RADIUS}px"
        src={cover}
        alt=""
        onload={readCoverTint}
        data-tauri-drag-region
      />
    {:else}
      <div
        class="dock__cover"
        style:width="{thumb}px"
        style:height="{thumb}px"
        style:border-radius="{DOCK_COVER_RADIUS}px"
        style:background={DOCK_COVER_PLACEHOLDER}
        data-tauri-drag-region
      ></div>
    {/if}

    <!-- O centro tem só DOIS estados nesta superfície: a linha atual, ou o
         título. Os estados ricos de "procurando"/"sem letra" (`DockPillContent`)
         pertencem ao shell legado, que não está neste caminho. -->
    <div class="dock__label" bind:clientWidth={labelWidth} data-tauri-drag-region>
      <span
        class="dock__probe"
        bind:this={probe}
        aria-hidden="true"
        style:font-size="{baseFontSize}px"
        style:font-weight={showLine ? 700 : 600}>{centerText}</span
      >
      <!-- As MESMAS três formas da tela de duas colunas: bolinhas no
           instrumental, varredura por palavra quando há tempo por palavra, e
           texto puro no resto. A capacidade já existia na UI web e estava
           ligada só lá. -->
      {#if currentLineData?.isInstrumental}
        <span class="dock__center is-line" style:font-size="{fontSize}px">
          <InstrumentalDots
            startMs={currentLineData.timestampMs ?? 0}
            endsAtMs={currentLineEndsAtMs}
            positionMs={positionMs - calibrationOffsetMs}
          />
        </span>
      {:else if showLine && (currentLineData?.words?.length ?? 0) > 0}
        <span class="dock__center is-line" style:font-size="{fontSize}px"
          >{#each wordPieces(currentLineData?.words ?? [], currentWordIndex, "current") as piece, i (i)}<span
              style:color={WORD_TONE_COLORS[piece.tone]}
              data-tauri-drag-region>{piece.text}</span
            >{/each}</span
        >
      {:else}
        <span
          class="dock__center"
          class:is-line={showLine}
          style:font-size="{fontSize}px"
          data-tauri-drag-region>{centerText}</span
        >
      {/if}
    </div>

    <!-- `transportCluster(playSize: 34, skipSize: 28, playFont: 13, skipFont: 12,
         reserveSkipSlots: false, showExpand:)`.

         Anterior, próxima e expandir COLAPSAM A LARGURA fora do hover — não
         basta ficarem invisíveis, o espaço tem de voltar para a letra (owner
         2026-08-21, 2ª rodada). Os três espaçamentos de 8 permanecem mesmo com
         os slots em zero: o cluster mede 58 em repouso e 138 no hover.

         O expandir é IRMÃO SEQUENCIAL do next no MESMO flex, nunca overlay:
         como overlay ancorado à direita ele ficava ATRÁS do next (3ª rodada). -->
    <div class="dock__transport" style:gap="{DOCK_TRANSPORT.gap}px">
      <span
        class="dock__slot"
        class:is-open={skipsOn}
        style:width="{skipsOn ? DOCK_TRANSPORT.skip : 0}px"
      >
        <button
          class="dock__skip"
          type="button"
          onclick={onPrevious}
          disabled={skipDisabled}
          tabindex={skipsOn && !skipDisabled ? 0 : -1}
          aria-label={t("previous")}
          data-action="previous"
          style:width="{DOCK_TRANSPORT.skip}px"
          style:height="{DOCK_TRANSPORT.skip}px"
          style:color={DOCK_TRANSPORT_COLORS.skip}
        >
          <Icon name="previous" size={DOCK_TRANSPORT.skipGlyph} />
        </button>
      </span>

      <button
        class="dock__play"
        type="button"
        onclick={onPlayPause}
        aria-label={isPlaying ? t("pause") : t("play")}
          data-action="playPause"
        style:width="{DOCK_TRANSPORT.play}px"
        style:height="{DOCK_TRANSPORT.play}px"
        style:background={DOCK_TRANSPORT_COLORS.playFill}
        style:color={DOCK_TRANSPORT_COLORS.playGlyph}
      >
        <Icon name={isPlaying ? "pause" : "play"} size={DOCK_TRANSPORT.playGlyph} />
      </button>

      <span
        class="dock__slot"
        class:is-open={skipsOn}
        style:width="{skipsOn ? DOCK_TRANSPORT.skip : 0}px"
      >
        <button
          class="dock__skip"
          type="button"
          onclick={onNext}
          disabled={skipDisabled}
          tabindex={skipsOn && !skipDisabled ? 0 : -1}
          aria-label={t("next")}
          data-action="next"
          style:width="{DOCK_TRANSPORT.skip}px"
          style:height="{DOCK_TRANSPORT.skip}px"
          style:color={DOCK_TRANSPORT_COLORS.skip}
        >
          <Icon name="next" size={DOCK_TRANSPORT.skipGlyph} />
        </button>
      </span>

      {#if onExpand}
        <span
          class="dock__slot"
          class:is-open={expandOn}
          style:width="{expandOn ? DOCK_TRANSPORT.expand : 0}px"
        >
          <!-- `zoom` é o `arrows-out-simple` do Phosphor, o mesmo SF Symbol
               "arrow.up.left.and.arrow.down.right" que o `DockExitPolicy` fixa
               e que a barra de cromo já usa. Setas PARA FORA: o glifo anterior,
               para dentro, lia como colapsar. -->
          <button
            class="dock__expand"
            type="button"
            onclick={() => onExpand?.()}
            tabindex={expandOn ? 0 : -1}
            title={rotuloExpandir}
            aria-label={rotuloExpandir}
            style:width="{DOCK_TRANSPORT.expand}px"
            style:height="{DOCK_TRANSPORT.expandHeight}px"
            style:color={DOCK_TRANSPORT_COLORS.expand}
          >
            <Icon name="zoom" size={DOCK_TRANSPORT.expandGlyph} />
          </button>
        </span>
      {/if}
    </div>
  </div>

  <!-- Fio de progresso: INDICADOR, nunca alvo de clique.
       O scrubber interativo compartilhado registrava um slot de "não arraste
       aqui" também no dock, e sequestrava o resize da borda inferior,
       transformando o arrasto em seek (log 19:59–20:00, owner 2026-07-29).

       A faixa de 8pt (`ResizeFrameView.borderThickness`) fica SEM
       `data-tauri-drag-region`: o Tauri checa o atributo no alvo exato do
       mousedown, então esta tira sombreia o arrasto da raiz e deixa a borda de
       baixo livre. O fio dentro dela é `pointer-events: none`. -->
  <div class="dock__edge" style:height="{DOCK_RESIZE_EDGE}px" aria-hidden="true">
    <div
      class="dock__wire"
      style:height="{DOCK_WIRE_HEIGHT}px"
      style:background={DOCK_TRANSPORT_COLORS.wireTrack}
    >
      <span
        style:width="{playedFraction * 100}%"
        style:background={DOCK_TRANSPORT_COLORS.wirePlayed}
      ></span>
    </div>
  </div>
</div>

<style>
  .dock {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    /* `LineaDesign.Layout.panelRadius` — a barra de vidro E o clip da janela. */
    border-radius: var(--panel-radius);
    display: flex;
    flex-direction: column;
    /* A faixa de vidro é centrada na janela; o fio fica na base dela. Com a
       janela na altura da Dock as duas coincidem, mas no dock TRAVADO o frame
       ainda pode estar alto no meio do morph. */
    justify-content: center;
  }

  .dock__glass-tint {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
  }
  .dock__glass {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    background: linear-gradient(
      to bottom,
      color-mix(in srgb, var(--glass-top) calc(var(--glass-opacity) * 100%), transparent),
      color-mix(in srgb, var(--glass-bottom) calc(var(--glass-opacity) * 100%), transparent)
    );
    backdrop-filter: blur(24px) saturate(120%);
    -webkit-backdrop-filter: blur(24px) saturate(120%);
  }
  /* A borda especular do `AlbumGlassSurface`: anel recortado por máscara, não
     `border` — com o preenchimento translúcido um degradê de borda vaza por
     baixo da superfície inteira. */
  .dock__glass::before {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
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
  }

  .dock__row {
    position: relative;
    display: flex;
    align-items: center;
  }

  .dock__cover {
    flex: none;
    object-fit: cover;
    background-size: cover;
    background-position: center;
    /* `.shadow(color: .black.opacity(0.3), radius: 4, y: 1)` — o raio do
       SwiftUI vale ~2× em blur de CSS. */
    box-shadow: 0 1px 8px rgba(0, 0, 0, 0.3);
  }

  .dock__label {
    position: relative;
    flex: 1;
    /* Sem isto o texto empurra o flex e o rótulo deixa de ser
       independente do conteúdo — a sonda passaria a se medir a si mesma. */
    min-width: 0;
    display: flex;
    justify-content: center;
    align-items: center;
  }

  /* A sonda mede o texto no tamanho BASE, sem quebra. Fora do fluxo e
     invisível: só o `getBoundingClientRect` a enxerga. */
  .dock__probe {
    position: absolute;
    left: 0;
    top: 0;
    visibility: hidden;
    pointer-events: none;
    white-space: nowrap;
  }

  .dock__center {
    max-width: 100%;
    /* Item de flex encolhe até o min-content por padrão, e sem isto uma linha
       longa demais estoura a caixa em vez de reticenciar — o caso em que nem o
       piso de 40% dá conta. */
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    text-align: center;
    color: #fff;
    /* `Text(title)`: 14pt semibold, sombra preta 0.40 raio 4 y+1. */
    font-weight: 600;
    text-shadow: 0 1px 8px rgba(0, 0, 0, 0.4);
  }
  /* `FloatingLyricLineView(role: .current, uniformLegibilityShadow: true)`:
     peso UNIFORME (trocar o peso por palavra re-mede o glifo e faz a linha
     pular), branco cheio, sombra preta 0.72 raio 10 y+1, e o realce do papel
     atual — escala 1.03 e brilho ADITIVO de +0.05. */
  .dock__center.is-line {
    font-weight: 700;
    text-shadow: 0 1px 20px rgba(0, 0, 0, 0.72);
    /* O encaixe já mirou `largura / 1.03`, então este realce leva a linha
       exatamente às bordas do rótulo em vez de estourá-las. */
    transform: scale(var(--dock-line-scale));
    filter: brightness(1.05);
  }
  @media (prefers-reduced-motion: reduce) {
    .dock__center.is-line {
      transform: none;
      filter: none;
    }
  }

  .dock__transport {
    flex: none;
    display: flex;
    align-items: center;
  }

  /* `.frame(width: slot).clipped()`: o slot colapsa, o botão dentro dele
     mantém a caixa — sem isso o glifo se espremeria durante a transição. */
  .dock__slot {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    opacity: 0;
    /* `allowsHitTesting(false)` enquanto o slot está fechado. */
    pointer-events: none;
    /* `.animation(.easeInOut(duration: 0.16), value: hovering)`. */
    transition:
      width var(--dock-hover-ms) ease-in-out,
      opacity var(--dock-hover-ms) ease-in-out;
  }
  .dock__slot.is-open {
    opacity: 1;
    pointer-events: auto;
  }

  .dock__skip,
  .dock__expand,
  .dock__play {
    flex: none;
    border: 0;
    padding: 0;
    background: none;
    display: grid;
    place-items: center;
    cursor: pointer;
  }

  .dock__play {
    border-radius: 50%;
    /* `.shadow(color: .black.opacity(0.35), radius: 5, y: 1)` — o raio 8 / y 2
       só vale acima de 40pt de diâmetro, o que não acontece no dock. */
    box-shadow: 0 1px 10px rgba(0, 0, 0, 0.35);
  }

  .dock__edge {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    align-items: flex-end;
  }

  .dock__wire {
    width: 100%;
    pointer-events: none;
  }
  .dock__wire span {
    display: block;
    height: 100%;
  }

  @media (prefers-reduced-motion: reduce) {
    .dock__slot {
      transition: none;
    }
  }
</style>
