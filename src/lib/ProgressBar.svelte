<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (o fio de borda com arrasto, `edgeScrubberInteractive`: a prévia que anda no arrasto, o seek só no soltar, o clique seco que busca, o cancelamento sem comando e as setas de ±5%; agora a barra de 4 px do bloco de baixo, com os tempos embaixo) -->
<script lang="ts">
  import { formatTime } from "./design";
  import { BOTTOM_BLOCK, PROGRESS, type ProgressLook } from "./look";
  import {
    type DragPhase,
    adjustedSeekFraction,
    formatRemaining,
    fractionAtX,
    fractionToPositionMs,
    positionFraction,
    progressAttributes,
    scrubStep,
    wholePixels,
  } from "./transport";

  /**
   * The progress: a 4 px track, the played part and, under it, the time played and the time left
   * ("−2:23"). With `onSeek` it is the slider of before (drag, click, arrows); without one it only
   * shows (R8): a `progressbar` that takes no pointer and no keyboard.
   */
  let {
    song,
    positionMs,
    durationMs,
    onSeek = undefined,
    showTimes = true,
    height = PROGRESS.height,
    look = PROGRESS,
    scale = 1,
  }: {
    /** Whose progress it is: a drag is of the song it began on, and never moves the next one. */
    song: string;
    positionMs: number;
    durationMs: number;
    onSeek?: (fraction: number) => void;
    showTimes?: boolean;
    height?: number;
    /** The track's, the played part's and the times' look: `PROGRESS`, or the column's (`COLUMN_BLOCK.progress`). */
    look?: ProgressLook;
    /** The times' growth and their gap's (the YouTube stack's); the track's is `height`. */
    scale?: number;
  } = $props();

  let track: HTMLDivElement | null = $state(null);
  let dragging = $state(false);
  /** The fraction painted during a drag; `null` outside one. */
  let preview = $state<number | null>(null);
  /** How wide the track is, on the page. */
  let width = $state(0);
  /** Whole pixels of the screen, which is all it can show: a change under one would have the window drawn again for nothing. */
  const fraction = $derived(wholePixels(preview ?? positionFraction(positionMs, durationMs), width * devicePixelRatio));
  const shownMs = $derived(preview === null ? positionMs : fractionToPositionMs(preview, durationMs));
  const seekable = $derived(onSeek !== undefined);
  const attributes = $derived(progressAttributes(seekable, shownMs, durationMs));

  /**
   * One tick of the drag. The rule is `scrubStep`'s: during the gesture only the preview moves, and
   * the seek goes on release (a seek per tick makes the player scrape the audio).
   */
  function apply(phase: DragPhase, clientX: number) {
    const rect = track?.getBoundingClientRect();
    // Zero width is no layout yet: a touch then would be fraction 0 and send the track to 0:00.
    if (rect === undefined || rect.width === 0) return;
    const step = scrubStep(phase, fractionAtX(clientX, rect.left, rect.width));
    preview = step.preview;
    if (step.seek !== null) onSeek?.(step.seek);
  }

  function onPointerDown(event: PointerEvent) {
    // Without a known duration a seek would send the track to 0:00.
    if (!seekable || durationMs <= 0) return;
    // Without the capture the moves stop as soon as the pointer leaves the band.
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    dragging = true;
    // A plain click seeks: `begin` and `end` at the same point.
    apply("begin", event.clientX);
  }

  function onPointerMove(event: PointerEvent) {
    if (dragging) apply("move", event.clientX);
  }

  function onPointerUp(event: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    apply("end", event.clientX);
  }

  /** An orphan drag (the system cancelled the pointer): drop the preview and send nothing. */
  function onPointerCancel() {
    if (!dragging) return;
    dragging = false;
    preview = scrubStep("cancel", 0).preview;
  }

  /** The drag has no screen-reader equivalent, so the band is one adjustable element: ±5% per arrow. */
  function onKeyDown(event: KeyboardEvent) {
    const increment =
      event.key === "ArrowRight" || event.key === "ArrowUp" ? true : event.key === "ArrowLeft" || event.key === "ArrowDown" ? false : null;
    if (increment === null) return;
    const target = adjustedSeekFraction(positionMs, durationMs, increment);
    if (target === null) return;
    event.preventDefault();
    onSeek?.(target);
  }

  // The seek going away mid-drag (the parent swapped its props), or the song, leaves nothing held.
  $effect(() => {
    void [song, seekable];
    dragging = false;
    preview = null;
  });
</script>

<div class="progress">
  {#if seekable}
    <!-- The hit band: taller than the track and centred on it; no drag region, or the window's drag
         would eat the scrub. -->
    <div
      class="progress__band is-seekable"
      style:height="{PROGRESS.hit}px"
      style:margin="{(height - PROGRESS.hit) / 2}px 0"
      {...attributes}
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerCancel}
      onkeydown={onKeyDown}
    >
      <div class="progress__track" bind:this={track} bind:clientWidth={width} style:height="{height}px" style:background={look.track}>
        <span style:width="{fraction * 100}%" style:background={look.fill}></span>
      </div>
    </div>
  {:else}
    <div class="progress__band" style:height="{height}px" {...attributes} data-tauri-drag-region>
      <div class="progress__track" bind:this={track} bind:clientWidth={width} style:height="{height}px" style:background={look.track} data-tauri-drag-region>
        <span style:width="{fraction * 100}%" style:background={look.fill}></span>
      </div>
    </div>
  {/if}
  {#if showTimes}
    <div
      class="progress__times"
      style:margin-top="{BOTTOM_BLOCK.timeGap * scale}px"
      style:line-height="{BOTTOM_BLOCK.timeRow * scale}px"
      style:font-size="{look.timePx * scale}px"
      style:color="rgba(255,255,255,{look.timeAlpha})"
      data-tauri-drag-region
    >
      <span data-contrast="meta" data-tauri-drag-region>{formatTime(shownMs)}</span>
      <span data-contrast="meta" data-tauri-drag-region>{formatRemaining(shownMs, durationMs)}</span>
    </div>
  {/if}
</div>

<style>
  .progress {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .progress__band {
    position: relative;
    display: flex;
    align-items: center;
  }
  .progress__band.is-seekable {
    cursor: pointer;
    /* Without it the browser takes the drag for a scroll. */
    touch-action: none;
  }
  .progress__band[aria-disabled="true"] {
    cursor: default;
  }
  .progress__band.is-seekable:focus-visible {
    outline: 1px solid rgba(255, 255, 255, 0.85);
    outline-offset: 2px;
    border-radius: 4px;
  }
  .progress__track {
    flex: 1;
    overflow: hidden;
    border-radius: 999px;
    pointer-events: none;
  }
  .progress__track span {
    display: block;
    height: 100%;
    border-radius: inherit;
  }
  .progress__times {
    display: flex;
    justify-content: space-between;
    font-variant-numeric: tabular-nums;
  }
</style>
