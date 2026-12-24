<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (sem fila, volume, aleatório e repetir; a busca da barra entra como `panel`; o selo é o `SyncPill` no retângulo da letra; o redesenho de 2026-12-16 troca a capa, o vidro e o fio por um fundo só, a letra grande à esquerda e o bloco de baixo; em 2026-12-17 o fundo da coluna passa a ser a capa quase nítida) -->
<script lang="ts">
  import { type Snippet } from "svelte";
  import Backdrop from "./Backdrop.svelte";
  import { DEFAULT_LYRIC_TEXT_SCALE } from "./design";
  import { t } from "./i18n";
  import { type LyricLine, instrumentalDisplayLines } from "./instrumental";
  import { fade } from "svelte/transition";
  import { BOTTOM_BLOCK, LYRICS, PROGRESS, SWITCH_MS, WIDE_COVER, lyricFontPx, playingBackdrop } from "./look";
  import LyricLines from "./LyricLines.svelte";
  import LyricsStates from "./LyricsStates.svelte";
  import { NO_STAGE, type Stage } from "./lineStep";
  import type { LyricsPhase } from "./lyricsPhase";
  import NowPlayingBlock from "./NowPlayingBlock.svelte";
  import { APPROXIMATE_CUE_MS } from "./playhead";
  import { COLUMN_ANCHOR, columnLayout, columnLyricsEnd, wideLayout, wideList } from "./playingLayout";
  import ProgressBar from "./ProgressBar.svelte";
  import StrokeIcon from "./StrokeIcon.svelte";
  import { SYNC_PILL_BAND } from "./syncPill";
  import Transport from "./Transport.svelte";
  import { lyricSeekFraction } from "./transport";

  /**
   * "Tocando" na janela comum, no redesenho (spec 5.1, 5.2 itens 1 e 7): um fundo só (`Backdrop`), a
   * letra grande alinhada ao início entre a barra do topo e o bloco de baixo (`columnLayout`), e o bloco
   * de baixo sempre à vista (`NowPlayingBlock`). Nesta ordem, de baixo para cima: fundo, corpo (a letra,
   * os estados dela ou a busca da barra) e bloco. Na coluna, o fundo é a própria capa, quase nítida, sob
   * um degradê que escurece até o bloco, e a letra tem uma sombra suave (decisão do dono, 2026-12-17).
   *
   * `layout="wide"` desenha o lado a lado (`wideLayout`): a capa nítida à esquerda, com título, artista,
   * progresso e transporte embaixo, e a letra grande à direita, sobre o fundo borrado (`playingBackdrop`
   * escolhe o fundo pela disposição desenhada). Uma janela larga e baixa demais para a capa, ou alta demais
   * para a largura (`wideLayout` dá `null`), desenha a coluna, que tem o bloco de baixo e o fundo da coluna. A troca entre as duas
   * disposições é um fade curto de entrada (`SWITCH_MS`), sem saída: a antiga some na hora, então nunca há
   * dois transportes montados.
   *
   * `lines` chega CRU: as janelas instrumentais são fabricadas aqui (`instrumentalDisplayLines`), e a
   * linha atual é resolvida sobre a lista AUMENTADA. `words` chega sempre, como `[]` sem tempo por
   * palavra: teste o tamanho, nunca a presença.
   */
  let {
    title,
    artist,
    hasTrack,
    isPlaying = true,
    positionMs = 0,
    durationMs = 0,
    calibrationOffsetMs = 0,
    /** A URL de imagem da capa (`data:` na janela, `/fixture-covers/` na galeria). */
    cover = null,
    lines = [] as LyricLine[],
    lyricsSynced = true,
    approximateTiming = false,
    /** O selo da sincronia pelo áudio (`cuedSyncPill`, do App, com o desenho de `syncPillKind`). */
    pill = null,
    /** A faixa do selo fica reservada sempre que há linhas (`SYNC_PILL_BAND`). */
    reserveBand = false,
    /** As linhas auxiliares (romanização e tradução, plano 6) por id de linha. */
    aux = null,
    /**
     * A busca da barra (`RegularWindow.svelte`), no lugar da letra: no MESMO retângulo, embaixo da
     * barra do topo e acima do bloco de baixo, que continua à vista.
     */
    panel = undefined as Snippet | undefined,
    textScale = DEFAULT_LYRIC_TEXT_SCALE,
    currentLineId = null as string | null,
    layout = "column",
    onPlayPause = () => {},
    onPrevious = () => {},
    onNext = () => {},
    /** Os estados da letra, vindos do estado: aqui só chega o resultado. */
    lyricsPhase = "idle" as LyricsPhase,
    /** A busca de posição (o progresso e o toque na linha). AUSENTE = o progresso só mostra (R8). */
    onSeek,
    stage = NO_STAGE,
    /** `isNavigatingTrack`: os pulos travam e esmaecem, sem sumir (R7). */
    skipDisabled = false,
  }: {
    title: string;
    artist: string;
    /**
     * Há uma faixa (o `hasTrack` do App, como o da barra): sem ela, os estados da letra dizem "nada
     * tocando". Nunca o título vazio, que um player MPRIS pode mandar por um instante com a faixa já ali.
     */
    hasTrack: boolean;
    isPlaying?: boolean;
    positionMs?: number;
    durationMs?: number;
    /** `doc.calibrationOffsetMs`: o deslocamento entre letra e vídeo. */
    calibrationOffsetMs?: number;
    cover?: string | null;
    lines?: LyricLine[];
    lyricsSynced?: boolean;
    approximateTiming?: boolean;
    pill?: { text: string; kind: "working" | "done" | "plain"; label?: string | null; percent?: number | null } | null;
    reserveBand?: boolean;
    aux?: Record<string, string[]> | null;
    panel?: Snippet;
    textScale?: number;
    currentLineId?: string | null;
    layout?: "column" | "wide";
    onPlayPause?: () => void;
    onPrevious?: () => void;
    onNext?: () => void;
    lyricsPhase?: LyricsPhase;
    onSeek?: (fraction: number) => void;
    /** `LyricLines`' `stage`. */
    stage?: Stage;
    skipDisabled?: boolean;
  } = $props();

  /** The lyrics' inset from the window's sides: the bottom block's, so both start on one edge. */
  const PAD_X = BOTTOM_BLOCK.marginX;

  let frameWidth = $state(0);
  let frameHeight = $state(0);

  /**
   * O selo "Sincronia aproximada" some sozinho depois de 4 s: é informativo, e ficava para sempre quando
   * nenhuma fonte com tempo chegava. Rearma quando a faixa muda ou quando o estado de aproximado muda.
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

  /** O selo que aparece agora: o tempo aproximado, que é obrigação dizer, ou o da sincronia; nenhum sobre a busca. */
  const pillShown = $derived(
    panel || lines.length === 0
      ? null
      : approximateTiming && mostraSeloAproximado
        ? { text: t("approximateTiming"), kind: "plain" as const, sync: false }
        : pill,
  );

  /** `null` na coluna, e na janela larga e baixa demais para a capa. */
  const wide = $derived(layout === "wide" ? wideLayout(frameWidth, frameHeight) : null);
  const mode = $derived(wide ? "wide" : "column");
  const rect = $derived(wide ? (panel ? wideList(wide.cover, wide.lyrics, frameWidth) : wide.lyrics) : columnLayout(frameWidth, frameHeight).lyrics);
  /** O tamanho pela largura da JANELA (R16), nunca pela do retângulo da letra (368 daria o piso de 24). */
  const fontPx = $derived(lyricFontPx(mode, frameWidth, textScale));
  const padX = $derived(wide ? 0 : PAD_X);
  const indent = $derived(wide ? 0 : LYRICS.columnIndent);
  /** O fundo pela disposição desenhada; antes de medir, pela pedida (`playingBackdrop`). */
  const backdrop = $derived(playingBackdrop(layout, frameWidth > 0 ? mode : null));
  /**
   * In the column the lyrics end above the bottom block with the sheet's air (`columnLyricsEnd`), the next
   * line stays whole out of the fade and the lines after it show whole or not at all (`keepNext`,
   * `columnBottom`). Side by side, at the rectangle's end, its last line whole as drawn. A column too low to
   * keep the air (`lyricsEnd` 0) keeps the side by side's rule.
   */
  const lyricsEnd = $derived(wide ? 0 : columnLyricsEnd(rect.height - (reserveBand ? SYNC_PILL_BAND : 0)));

  /**
   * A duração do fade de entrada da camada. A primeira camada (a da abertura, quando a janela ainda não foi
   * medida) entra seca: só a TROCA de disposição tem fade. Com `prefers-reduced-motion`, a troca é seca.
   */
  let firstLayer = true;
  function switchMs(): number {
    const first = firstLayer;
    firstLayer = false;
    const reduced = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
    return first || reduced ? 0 : SWITCH_MS;
  }

  const displayLines = $derived(
    instrumentalDisplayLines(lines, {
      synced: lyricsSynced,
      approximateTiming,
      durationMs,
    }),
  );

  /**
   * Tocar numa linha busca aquele trecho. Sem duração não há fração honesta, e com tempo aproximado o
   * alvo seria um chute: nos dois casos o toque fica desligado em vez de pular para o lugar errado.
   */
  const podeBuscarNaLinha = $derived(onSeek !== undefined && durationMs > 0 && !approximateTiming);

  function buscarLinha(line: LyricLine): void {
    const ms = line.timestampMs;
    if (ms === null || ms === undefined) return;
    onSeek?.(lyricSeekFraction(ms, durationMs, calibrationOffsetMs));
  }
</script>

<!-- A janela INTEIRA arrasta, como no painel nativo; os botões, o progresso e as linhas que buscam não
     levam o atributo, e por isso continuam clicando em vez de arrastar. -->
<div class="ptc" bind:clientWidth={frameWidth} bind:clientHeight={frameHeight} data-layout={layout} data-floors={backdrop} data-tauri-drag-region>
  <!-- The backdrop's look cross-fades with the layout (`SWITCH_MS`), never before the first measure. -->
  <Backdrop src={cover} aspect="square" look={backdrop} switchMs={frameWidth > 0 ? SWITCH_MS : 0} />

  <!-- Tudo menos o fundo muda de disposição na troca: a chave remonta a camada, que entra em fade. -->
  <!-- A janela ainda não medida (0) não desenha camada: a primeira disposição já nasce a certa. -->
  {#if frameWidth > 0}
    {#key mode}
      <div class="ptc__layer" in:fade={{ duration: switchMs() }} data-tauri-drag-region>
        <!-- A letra, os estados dela ou a busca, no retângulo da disposição. Com a busca não há área de
             arrasto: um retângulo vazio que arrasta ficaria por cima dela. -->
        <div
          class="ptc__body"
          style:left="{rect.x}px"
          style:top="{rect.y}px"
          style:width="{rect.width}px"
          style:height="{rect.height}px"
          data-tauri-drag-region={panel ? undefined : ""}
        >
          {#if panel}
            <div class="ptc__panel">{@render panel()}</div>
          {:else if displayLines.length > 0}
            <LyricLines
              lines={displayLines}
              {currentLineId}
              synced={lyricsSynced}
              {positionMs}
              {calibrationOffsetMs}
              {fontPx}
              {padX}
              {indent}
              shadow={wide ? null : LYRICS.columnShadow}
              {backdrop}
              anchor={wide ? wide.anchor : COLUMN_ANCHOR}
              pill={pillShown}
              {reserveBand}
              end={lyricsEnd}
              keepNext={lyricsEnd > 0}
              fillAbove={wide !== null}
              {aux}
              {stage}
              onSeekLine={podeBuscarNaLinha ? buscarLinha : undefined}
            />
          {:else}
            <LyricsStates phase={lyricsPhase} {hasTrack} />
          {/if}
        </div>

        {#if wide}
          <div
            class="ptc__cover"
            style:left="{wide.cover.x}px"
            style:top="{wide.cover.y}px"
            style:width="{wide.cover.size}px"
            style:height="{wide.cover.size}px"
            style:border-radius="{WIDE_COVER.radius}px"
            style:box-shadow={WIDE_COVER.shadow}
            data-tauri-drag-region
          >
            {#if cover}
              <img src={cover} alt="" data-tauri-drag-region />
            {:else}
              <StrokeIcon name="note" size={Math.round(wide.cover.size / 4)} />
            {/if}
          </div>
          <div class="ptc__meta" style:left="{wide.meta.x}px" style:top="{wide.meta.y}px" style:width="{wide.meta.width}px" data-tauri-drag-region>
            <span class="ptc__title" style:font-size="{WIDE_COVER.titlePx * wide.meta.scale}px" style:line-height={WIDE_COVER.lineHeight} style:font-weight={BOTTOM_BLOCK.titleWeight} data-contrast="meta" data-content data-tauri-drag-region>{title}</span>
            {#if artist}
              <span
                class="ptc__artist"
                style:font-size="{WIDE_COVER.artistPx * wide.meta.scale}px"
                style:line-height={WIDE_COVER.lineHeight}
                style:margin-top="{WIDE_COVER.artistGap * wide.meta.scale}px"
                style:color="rgba(255,255,255,{WIDE_COVER.artistAlpha})"
                data-contrast="meta" data-content data-tauri-drag-region>{artist}</span>
            {:else}
              <!-- No artist: its line stays (`WIDE_META` counts it), so the band under the controls does not grow. -->
              <span
                class="ptc__artist"
                style:font-size="{WIDE_COVER.artistPx * wide.meta.scale}px"
                style:line-height={WIDE_COVER.lineHeight}
                style:margin-top="{WIDE_COVER.artistGap * wide.meta.scale}px"
                aria-hidden="true" data-tauri-drag-region>&nbsp;</span>
            {/if}
            <div style:margin-top="{WIDE_COVER.progressGap * wide.meta.scale}px"><ProgressBar {positionMs} {durationMs} {onSeek} height={PROGRESS.height * wide.meta.scale} scale={wide.meta.scale} /></div>
            <div class="ptc__transport" style:margin-top="{BOTTOM_BLOCK.transportGap * wide.meta.scale}px" style:height="{BOTTOM_BLOCK.transportRow * wide.meta.scale}px" data-tauri-drag-region>
              <Transport {isPlaying} size="regular" scale={wide.meta.scale} {onPrevious} {onPlayPause} {onNext} {skipDisabled} />
            </div>
          </div>
        {:else}
          <NowPlayingBlock
            {title}
            {artist}
            {positionMs}
            {durationMs}
            {isPlaying}
            {onPlayPause}
            {onPrevious}
            {onNext}
            {onSeek}
            {skipDisabled}
          />
        {/if}
      </div>
    {/key}
  {/if}
</div>

<style>
  .ptc {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  .ptc__layer {
    position: absolute;
    inset: 0;
  }

  .ptc__body {
    position: absolute;
    overflow: hidden;
  }

  .ptc__cover {
    position: absolute;
    display: grid;
    place-items: center;
    overflow: hidden;
    color: rgba(255, 255, 255, 0.6);
    background: rgba(255, 255, 255, 0.12);
  }
  .ptc__cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .ptc__meta {
    position: absolute;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .ptc__title,
  .ptc__artist {
    overflow: hidden;
    color: #fff;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ptc__transport {
    display: flex;
    justify-content: center;
  }
  .ptc__transport > :global(.transport) {
    height: 100%;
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
</style>
