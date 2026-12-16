<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (sem fila, volume, aleatório e repetir; a busca da barra entra como `panel`; o selo é o `SyncPill` no retângulo da letra; o redesenho de 2026-12-16 troca a capa, o vidro e o fio por um fundo só, a letra grande à esquerda e o bloco de baixo) -->
<script lang="ts">
  import { type Snippet } from "svelte";
  import Backdrop from "./Backdrop.svelte";
  import { DEFAULT_LYRIC_TEXT_SCALE } from "./design";
  import { t } from "./i18n";
  import { type LyricLine, instrumentalDisplayLines } from "./instrumental";
  import { BOTTOM_BLOCK, lyricFontPx } from "./look";
  import LyricLines from "./LyricLines.svelte";
  import LyricsStates from "./LyricsStates.svelte";
  import type { LyricsPhase, NoLyricsCause } from "./lyricsPhase";
  import NowPlayingBlock from "./NowPlayingBlock.svelte";
  import { APPROXIMATE_CUE_MS } from "./playhead";
  import { columnLayout } from "./playingLayout";
  import { lyricSeekFraction } from "./transport";

  /**
   * "Tocando" na janela comum, no redesenho (spec 5.1, 5.2 itens 1 e 7): um fundo só (a capa borrada,
   * `Backdrop`), a letra grande alinhada ao início entre a barra do topo e o bloco de baixo
   * (`columnLayout`), e o bloco de baixo sempre à vista (`NowPlayingBlock`). Nesta ordem, de baixo para
   * cima: fundo, corpo (a letra, os estados dela ou a busca da barra) e bloco.
   *
   * `layout="wide"` desenha a coluna até o lado a lado ganhar o desenho dele (Task 4 do plano).
   *
   * `lines` chega CRU: as janelas instrumentais são fabricadas aqui (`instrumentalDisplayLines`), e a
   * linha atual é resolvida sobre a lista AUMENTADA. `words` chega sempre, como `[]` sem tempo por
   * palavra: teste o tamanho, nunca a presença.
   */
  let {
    title,
    artist,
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
    noLyricsCause = "track" as NoLyricsCause,
    onRetryLyrics,
    /** A busca de posição (o progresso e o toque na linha). AUSENTE = o progresso só mostra (R8). */
    onSeek,
    /** `isNavigatingTrack`: os pulos travam e esmaecem, sem sumir (R7). */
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
    lines?: LyricLine[];
    lyricsSynced?: boolean;
    approximateTiming?: boolean;
    pill?: { text: string; kind: "working" | "done" | "plain" } | null;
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
    noLyricsCause?: NoLyricsCause;
    onRetryLyrics?: () => void;
    onSeek?: (fraction: number) => void;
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

  // Both layouts draw the column for now: the side-by-side screen gets its own in Task 4.
  const rect = $derived(columnLayout(frameWidth, frameHeight).lyrics);
  /** The column's size by the WINDOW's width (R16), never the lyrics rectangle's. */
  const fontPx = $derived(lyricFontPx("column", frameWidth, textScale));

  const displayLines = $derived(
    instrumentalDisplayLines(lines, {
      synced: lyricsSynced,
      approximateTiming,
      durationMs,
    }),
  );

  /** `!title.isEmpty`: o mesmo portão que o `noLyricsCollapsed` do view model usa. */
  const hasTrack = $derived(title !== "");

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
<div class="ptc" bind:clientWidth={frameWidth} bind:clientHeight={frameHeight} data-layout={layout} data-tauri-drag-region>
  <Backdrop src={cover} aspect="square" />

  <!-- A letra, os estados dela ou a busca, no retângulo entre a barra do topo e o bloco de baixo. Com a
       busca não há área de arrasto: um retângulo vazio que arrasta ficaria por cima dela. -->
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
        padX={PAD_X}
        pill={pillShown}
        {reserveBand}
        {aux}
        onSeekLine={podeBuscarNaLinha ? buscarLinha : undefined}
      />
    {:else}
      <LyricsStates phase={lyricsPhase} cause={noLyricsCause} {hasTrack} onRetry={onRetryLyrics} />
    {/if}
  </div>

  <NowPlayingBlock
    {title}
    {artist}
    {cover}
    {positionMs}
    {durationMs}
    {isPlaying}
    {onPlayPause}
    {onPrevious}
    {onNext}
    {onSeek}
    {skipDisabled}
  />
</div>

<style>
  .ptc {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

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
</style>
