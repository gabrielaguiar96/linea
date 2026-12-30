<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/LyricsStates.svelte (o ramo "sem letra": a cópia por causa e o "Tentar de novo" só no travamento; agora a tela do mini-player, com a capa nítida, o progresso e o transporte) -->
<script lang="ts">
  import { type Snippet, onDestroy } from "svelte";
  import { PagePlace } from "../player/pagePlace.svelte";
  import Backdrop from "./Backdrop.svelte";
  import { fittedRow } from "./places";
  import QueueButton, { type QueueFace } from "./QueueButton.svelte";
  import Rating, { type RatingFace } from "./Rating.svelte";
  import Volume, { type VolumeFace } from "./Volume.svelte";
  import { t } from "./i18n";
  import { BOTTOM_BLOCK, EMPTY_COVER, ENDS, NO_LYRICS, RATE, SWITCH_MS, TOP_BAR, TOP_SCRIM, rateInk } from "./look";
  import type { NoLyricsCause } from "./lyricsPhase";
  import ProgressBar from "./ProgressBar.svelte";
  import { type Stamp, stamped } from "./stamp";
  import StrokeIcon from "./StrokeIcon.svelte";
  import Transport from "./Transport.svelte";
  import { coverTopScrim, topScrimFor } from "./veil";

  /**
   * No lyrics (spec 5.2, item 6, and 10.2), the mini-player of 320 × 488 (528 with a panel open or with
   * the "Try again" pill, `compactSize`): the sharp cover edge to edge in the top
   * 320 × 320, the top bar's icons over it on a black that fades out by 96 px (`topScrimFor`), then the
   * title, the artist, the progress and the transport, over the cover's backdrop.
   *
   * Why there are no lyrics: the track has none (`track`), said on the artist's line ("Artist · No lyrics",
   * where a long artist is what gives way), or they did not load (`stalled`, the core retrying in the
   * background), said on a state line of its own with the white "Try again" pill under it. While the
   * pill's retry runs (`retrying`, the App's), the line spins and says so ("Trying again…"), and the pill is locked: the block keeps the
   * stalled line's layout, so the pill keeps its height.
   *
   * The text hangs under the cover, and the progress and the transport follow it, `NO_LYRICS.progressGap`
   * under the state line, as drawn (lote 1, frame 4), or `lineProgressGap` under the artist's; the window's spare height goes under the transport,
   * where the drawing leaves it, inside the block's 20/20/18 (`data-optic="bottom-block"`). With the retry
   * pill the room above the progress gives way first, down to `progressGapMin`, so the pill's case fits
   * 320 × 528, retrying or not.
   * An ad takes the cover's place under the bar, or the search's top; the artist's line says there is one.
   * With `panel` (the bar's search), the search takes the cover's place and the spare height, from under
   * the bar down to the title: the text, the progress and the transport keep their order and their 20/20/18,
   * on the bottom margin, always shown.
   */
  let {
    title,
    artist,
    cover,
    cause,
    positionMs,
    durationMs,
    isPlaying,
    onPlayPause,
    onPrevious,
    onNext,
    onSeek = undefined,
    skipDisabled = false,
    onRetry = undefined,
    retrying = false,
    onTryAgain = undefined,
    againText = t("retry"),
    ad = false,
    offline = false,
    panel = undefined,
    queue = null,
    volume = null,
    rating = null,
  }: {
    title: string;
    artist: string;
    cover: string | null;
    cause: NoLyricsCause;
    positionMs: number;
    durationMs: number;
    isPlaying: boolean;
    onPlayPause: () => void;
    onPrevious: () => void;
    onNext: () => void;
    onSeek?: (fraction: number) => void;
    /** `isNavigatingTrack`: the skips lock and dim, never hide (R7). */
    skipDisabled?: boolean;
    /** "Try again": asks the core for the lyrics now. Without it, no pill. */
    onRetry?: () => void;
    /** The pill's retry is running. */
    retrying?: boolean;
    /** Linea's player failed, which the artist's line says: plays the song again. */
    onTryAgain?: () => void;
    /** What its button says. */
    againText?: string;
    /** Linea's player says an ad plays. */
    ad?: boolean;
    /** The snapshot rig: nothing is invoked. */
    offline?: boolean;
    panel?: Snippet;
    /** The queue's button and the volume, at the ends of the transport's row; no volume, no speaker. */
    queue?: QueueFace | null;
    volume?: VolumeFace | null;
    /** Like and dislike, at the end of the title's row; with none, the text goes to that end. */
    rating?: RatingFace | null;
  } = $props();

  // svelte-ignore state_referenced_locally
  const page = new PagePlace(() => ad, offline);
  /** As wide as the window is: it is this form's own a moment after the song, and a tiling desktop keeps its own. */
  let width = $state<number>(NO_LYRICS.cover);
  const row = $derived(fittedRow(width - 2 * BOTTOM_BLOCK.marginX));
  const rateSize = $derived(row.size * RATE.share);
  const rateRoom = $derived(rating ? rateInk(rateSize, RATE.apart) + RATE.text : 0);
  let volumeOpen = $state(false);
  const adPlace = $derived({ x: 0, y: TOP_BAR.height, width, height: panel ? (NO_LYRICS.cover * 9) / 16 : NO_LYRICS.cover - TOP_BAR.height });
  $effect(() => page.keep(adPlace, false));
  onDestroy(() => page.destroy());

  const n = NO_LYRICS;

  /** The top scrim read for this cover, from its top band at one cell per device pixel (`coverTopScrim`);
   *  stamped with the cover it was read for. */
  let read = $state<Stamp<number>>(null);
  $effect(() => {
    const src = cover;
    if (src === null) return;
    let cancelled = false;
    void coverTopScrim(src, Math.round(n.cover * (window.devicePixelRatio || 1))).then((stamp) => {
      if (!cancelled) read = { key: src, value: stamp?.value ?? topScrimFor([]) };
    });
    return () => {
      cancelled = true;
    };
  });
  /** Before this cover is read (or when it cannot be), the black a white cover needs: it holds on any.
   *  The read value comes in over `SWITCH_MS` (the scrim's opacity), so a dark cover's lighter black never
   *  pops; with `prefers-reduced-motion`, at once. */
  const scrim = $derived(stamped(read, cover) ?? topScrimFor([]));

  const showRetry = $derived(cause === "stalled" && onRetry !== undefined);
  /** The state line's text; `null` when the artist's line says it. */
  const status = $derived(
    retrying ? t("tryingAgain") : cause === "stalled" ? t("stalledTitle") : null,
  );
</script>

<div class="nls" bind:clientWidth={width} data-tauri-drag-region>
  <Backdrop src={cover} aspect="square" />

  {#if panel}
    <!-- The search takes the room the spare height had: from under the bar down to the title, with the
         text, the progress and the transport on the bottom margin, so a third result fits where the window
         is tall enough. -->
    <div class="nls__stack" data-tauri-drag-region style:top="{TOP_BAR.height + (page.ad ? adPlace.height : 0)}px">
      <div class="nls__panel">{@render panel()}</div>
      <div
        class="nls__block"
        style:margin="{n.coverGap}px {BOTTOM_BLOCK.marginX}px {BOTTOM_BLOCK.marginBottom}px"
        data-optic="bottom-block"
        data-tauri-drag-region
      >
        {@render block()}
      </div>
    </div>
  {:else}
    <div class="nls__cover" style:height="{n.cover}px" data-tauri-drag-region>
      {#if cover}
        <img src={cover} alt="" data-tauri-drag-region />
        <div
          class="nls__scrim"
          style:height="{TOP_SCRIM.height}px"
          style:background="linear-gradient(to bottom, #000 0, #000 {TOP_SCRIM.solid}px, rgba(0,0,0,0) {TOP_SCRIM.height}px)"
          style:opacity={scrim}
          style:transition="opacity {SWITCH_MS}ms ease-out"
          data-top-scrim={scrim}
          aria-hidden="true"
        ></div>
      {:else}
        <div class="nls__empty" style:color={EMPTY_COVER.note} style:background={EMPTY_COVER.fill} data-tauri-drag-region>
          <!-- Decorative: the empty cover's note says nothing the title does not, so it carries no mark. -->
          <StrokeIcon name="note" size={n.emptyNote} strokePx={EMPTY_COVER.strokePx} />
        </div>
      {/if}
    </div>
    <div
      class="nls__block nls__block--placed"
      style:top="{n.cover + n.coverGap}px"
      style:right="{BOTTOM_BLOCK.marginX}px"
      style:bottom="{BOTTOM_BLOCK.marginBottom}px"
      style:left="{BOTTOM_BLOCK.marginX}px"
      data-optic="bottom-block"
      data-tauri-drag-region
    >
      {@render block()}
    </div>
  {/if}
  {#if page.ad}
    <div class="nls__ad" style="top:{panel ? adPlace.y : 0}px;width:{adPlace.width}px;height:{panel ? adPlace.height : n.cover}px" data-ad-place data-tauri-drag-region></div>
  {/if}
</div>

<!-- The text, the state line, the pill, the progress and the transport: one block, placed by the branch above. -->
{#snippet block()}
  {#if rating}<div class="nls__rate" style:top="{(n.titleRow + n.artistGap + n.artistRow) / 2}px"><Rating {rating} size={rateSize} apart={RATE.apart} /></div>{/if}
  <span
    class="nls__line"
    style:margin-right="{rateRoom}px"
    style:font-size="{n.titlePx}px"
    style:line-height="{n.titleRow}px"
    style:font-weight={BOTTOM_BLOCK.titleWeight}
    data-contrast="meta"
    data-content
    dir="auto"
    data-tauri-drag-region>{title}</span
  >
  {#if status === null}
    <p
      class="nls__artist"
      style:margin-right="{rateRoom}px"
      style:margin-top="{n.artistGap}px"
      style:font-size="{n.artistPx}px"
      style:line-height="{n.artistRow}px"
      style:color="rgba(255,255,255,{BOTTOM_BLOCK.artistAlpha})"
      data-no-lyrics={cause}
      data-tauri-drag-region
    >
      {#if artist}<span class="nls__line" title={onTryAgain ? artist : undefined} data-contrast="meta" data-content dir="auto" data-tauri-drag-region>{artist}</span>{/if}
      {#if onTryAgain}
        <button class="nls__again" type="button" data-action="retryPlayer" onclick={onTryAgain}><span data-contrast="control">{againText}</span></button>
      {:else}
        <span class="nls__short" data-contrast="meta" data-tauri-drag-region>{artist ? "\u00a0· " : ""}{t("noLyricsShort")}</span>
      {/if}
    </p>
  {:else if artist}
    <span
      class="nls__line"
      style:margin-right="{rateRoom}px"
      style:margin-top="{n.artistGap}px"
      style:font-size="{n.artistPx}px"
      style:line-height="{n.artistRow}px"
      style:color="rgba(255,255,255,{BOTTOM_BLOCK.artistAlpha})"
      data-contrast="meta"
      data-content
      dir="auto"
      data-tauri-drag-region>{artist}</span
    >
  {/if}
  {#if status !== null}
    <p
      class="nls__status"
      style:margin-top="{n.statusGap}px"
      style:font-size="{n.statusPx}px"
      style:line-height="{n.statusRow}px"
      style:color="rgba(255,255,255,{n.statusAlpha})"
      data-no-lyrics={retrying ? "retrying" : cause}
      data-tauri-drag-region
    >
      {#if retrying}
        <span class="nls__spinner" style:width="{n.statusPx}px" style:height="{n.statusPx}px" aria-hidden="true"></span>
      {/if}
      <span data-contrast="meta" data-tauri-drag-region>{status}</span>
    </p>
  {/if}
  {#if showRetry}
    <!-- No drag region on the pill: the drag would swallow the click. -->
    <button
      type="button"
      class="nls__retry"
      style:margin-top="{n.retryGap}px"
      style:height="{n.retry}px"
      style:opacity={retrying ? n.retryBusyAlpha : 1}
      disabled={retrying}
      data-action="retryLyrics"
      onclick={onRetry}
    >
      <span data-contrast={retrying ? "inactive" : "control"}>{t("retry")}</span>
    </button>
  {/if}
  <!-- Over the search (`panel`) the block keeps its least height, so the list keeps the room. -->
  <div
    class="nls__gap"
    style:flex-basis="{panel ? n.progressGapMin : status === null ? n.lineProgressGap : n.progressGap}px"
    style:min-height="{n.progressGapMin}px"
    data-tauri-drag-region
  ></div>
  <ProgressBar song={title} {positionMs} {durationMs} {onSeek} />
  <div class="nls__transport" style:margin-top="{BOTTOM_BLOCK.transportGap}px" style:height="{BOTTOM_BLOCK.transportRow}px" data-tauri-drag-region>
    {#if queue}<div class="nls__end" style:left="{-ENDS.queueInk * row.size}px"><QueueButton {queue} size={row.size} /></div>{/if}
    <Transport {isPlaying} size="regular" {onPrevious} {onPlayPause} {onNext} {skipDisabled} covered={volume && (volumeOpen || volume.held) ? row.pill.covers : null} />
    {#if volume}<div class="nls__end" style:right="0"><Volume {volume} size={row.size} width={row.pill.width} bind:open={volumeOpen} /></div>{/if}
  </div>
  {#if !panel}<div class="nls__spare" data-tauri-drag-region></div>{/if}
{/snippet}

<style>
  .nls {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }
  .nls__cover,
  .nls__stack {
    position: absolute;
    right: 0;
    left: 0;
  }
  .nls__block--placed {
    position: absolute;
  }
  .nls__stack {
    bottom: 0;
    display: flex;
    flex-direction: column;
  }
  .nls__stack > .nls__block {
    position: relative;
    flex: none;
  }
  .nls__ad {
    position: absolute;
    left: 0;
    background: #000;
  }
  .nls__cover {
    top: 0;
    overflow: hidden;
  }
  .nls__cover img,
  .nls__empty {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .nls__empty {
    display: grid;
    place-items: center;
  }
  .nls__scrim {
    position: absolute;
    top: 0;
    right: 0;
    left: 0;
    pointer-events: none;
  }
  .nls__panel {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .nls__panel > :global(*) {
    flex: 1;
    min-height: 0;
  }
  .nls__rate {
    position: absolute;
    right: 0;
    width: 0;
  }
  .nls__block {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    min-width: 0;
  }
  .nls__line {
    overflow: hidden;
    color: #fff;
    /* On the left whatever the script, whose own end is the one cut (`dir`). */
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .nls__artist {
    display: flex;
    margin-bottom: 0;
    margin-left: 0;
  }
  .nls__artist > .nls__line {
    min-width: 0;
    color: inherit;
  }
  .nls__again {
    flex: none;
    padding: 0 0 0 6px;
    border: 0;
    color: #fff;
    background: none;
    font: inherit;
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }
  .nls__again:focus-visible {
    outline: 2px solid #fff;
    outline-offset: -2px;
  }
  /* "No lyrics" is never what a long artist cuts. */
  .nls__short {
    flex: none;
    white-space: nowrap;
  }
  .nls__status {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-right: 0;
    margin-bottom: 0;
    margin-left: 0;
  }
  .nls__spinner {
    flex: none;
    box-sizing: border-box;
    border: 1.5px solid rgba(255, 255, 255, 0.25);
    border-top-color: #fff;
    border-radius: 50%;
    animation: nls-spin 0.9s linear infinite;
  }
  .nls__retry {
    align-self: flex-start;
    padding: 0 16px;
    border: 0;
    border-radius: 999px;
    color: #111;
    background: #fff;
    font-family: inherit;
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
  }
  .nls__retry:disabled {
    cursor: default;
  }
  .nls__retry:focus-visible {
    outline: 2px solid rgba(255, 255, 255, 0.85);
    outline-offset: 2px;
  }
  /* The room above the progress gives way first, down to its least (its shrink outweighs every other
     item's); only a block taller still would squeeze the rest. The spare height is under the transport. */
  .nls__gap {
    flex-grow: 0;
    flex-shrink: 1000;
  }
  .nls__spare {
    flex-grow: 1;
    flex-shrink: 0;
  }
  .nls__end {
    position: absolute;
    top: 50%;
    width: 0;
  }
  .nls__transport {
    position: relative;
    display: flex;
    justify-content: center;
  }
  .nls__transport > :global(.transport) {
    height: 100%;
  }
  @keyframes nls-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .nls__spinner {
      animation: none;
    }
    .nls__scrim {
      transition: none !important;
    }
  }
</style>
