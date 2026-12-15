<script lang="ts">
  import { tick, untrack } from "svelte";
  import InstrumentalDots from "../lib/InstrumentalDots.svelte";
  import {
    LYRICS_HORIZONTAL_INSET,
    LYRICS_LINE_GAP,
    LYRICS_LINE_HEIGHT,
    LYRICS_OPACITY,
    LYRICS_VIEWPORT_INSET,
    lineRole,
    lyricsFontSize,
    lyricsScrollInset,
  } from "../lib/design";
  import { type StringKey, t } from "../lib/i18n";
  import { type LyricLine, instrumentalEndsAtMs } from "../lib/instrumental";
  import type { LyricsPhase, NoLyricsCause } from "../lib/lyricsPhase";
  import { shouldAutoFollow } from "../lib/playhead";
  import type { SyncStatus } from "../lib/state";
  import { WORD_TONE_COLORS, currentWordIndex, wordPieces } from "../lib/wordHighlight";

  /**
   * The lyrics in the YouTube surface's panel: the same pure pieces and the same look as the
   * lyrics surfaces (`PlayingTwoCol`: big, centred, white with a soft shadow, the current line a
   * little larger and brighter, added light over the tinted glass), never over the video. One small
   * line tells the sync's status.
   */
  let {
    lines,
    synced,
    currentLineId,
    positionMs,
    calibrationOffsetMs,
    phase,
    cause,
    sync,
  }: {
    /** With the instrumental rows (`instrumentalDisplayLines`), as the active line is resolved on. */
    lines: LyricLine[];
    synced: boolean;
    currentLineId: string | null;
    positionMs: number;
    calibrationOffsetMs: number;
    phase: LyricsPhase;
    cause: NoLyricsCause;
    sync: SyncStatus | null;
  } = $props();

  let width = $state(0);
  let height = $state(0);
  let scroller = $state<HTMLDivElement | null>(null);
  let manualScrollAt = $state<number | null>(null);

  const fontSize = $derived(lyricsFontSize(Math.max(1, width - LYRICS_VIEWPORT_INSET), height));
  const inset = $derived(synced ? lyricsScrollInset(height) : LYRICS_LINE_GAP);
  /**
   * An end of the scroller that has more lyrics past it fades over a line box and a half: a line scrolled
   * half out never shows a cut glyph. An end with nothing past it does not fade, so the first line
   * at rest is whole.
   */
  const fade = $derived(Math.round(1.5 * fontSize * LYRICS_LINE_HEIGHT));
  let more = $state({ above: false, below: false });
  function readEdges() {
    const element = scroller;
    if (element === null) return;
    const above = element.scrollTop > 0;
    const below = element.scrollTop + element.clientHeight < element.scrollHeight - 1;
    if (above !== more.above || below !== more.below) more = { above, below };
  }
  $effect(() => {
    void lines;
    void fontSize;
    void inset;
    void height;
    void tick().then(readEdges);
  });
  const currentIndex = $derived.by(() => {
    if (currentLineId === null) return null;
    const index = lines.findIndex((line) => line.id === currentLineId);
    return index < 0 ? null : index;
  });
  const lyricTimeMs = $derived(positionMs - calibrationOffsetMs);
  const activeWord = $derived(currentWordIndex(lines, currentLineId, lyricTimeMs));

  const status = $derived.by((): string | null => {
    if (lines.length === 0) return null;
    if (!synced) return t("unsynced");
    const keys: Record<SyncStatus["status"], StringKey> = {
      "finding-audio": "syncFindingAudio",
      preparing: "syncPreparing",
      transcribing: "syncTranscribing",
      corrected: "syncCorrected",
      unavailable: "syncUnavailable",
    };
    if (sync === null) return null;
    return sync.status === "preparing" ? `${t(keys.preparing)} ${Math.round(sync.percent)}%` : t(keys[sync.status]);
  });

  // The current line in the panel's optical centre; `tick()`, never `requestAnimationFrame`, which
  // stops in a hidden window. A manual scroll holds it for a while.
  $effect(() => {
    const id = currentIndex === null ? null : lines[currentIndex].id;
    void fontSize;
    void inset;
    if (id === null || scroller === null) return;
    if (!shouldAutoFollow(untrack(() => manualScrollAt), Date.now())) return;
    const element = scroller;
    let cancelled = false;
    void tick().then(() => {
      if (cancelled) return;
      element.querySelector<HTMLElement>(`[data-line="${CSS.escape(id)}"]`)?.scrollIntoView({ block: "center", behavior: "instant" });
      readEdges();
    });
    return () => {
      cancelled = true;
    };
  });
</script>

<div class="pl" bind:clientWidth={width} bind:clientHeight={height}>
  {#if lines.length > 0}
    <div
      class="pl__scroller"
      bind:this={scroller}
      onwheel={() => (manualScrollAt = Date.now())}
      onscroll={readEdges}
      style:padding="{inset}px {LYRICS_HORIZONTAL_INSET}px"
      style:gap="{LYRICS_LINE_GAP}px"
      style:font-size="{fontSize}px"
      style:line-height={LYRICS_LINE_HEIGHT}
      style:--fade-top="{more.above ? fade : 0}px"
      style:--fade-bottom="{more.below ? fade : 0}px"
    >
      {#each lines as line, index (line.id)}
        {@const role = lineRole(index, currentIndex, synced)}
        {@const words = line.words ?? []}
        <p class="pl__line" class:is-current={role === "current"} data-line={line.id} data-active={role === "current" ? "true" : "false"} style:opacity={LYRICS_OPACITY[role]}>
          {#if line.isInstrumental}
            <InstrumentalDots startMs={line.timestampMs ?? 0} endsAtMs={instrumentalEndsAtMs(lines, index)} positionMs={lyricTimeMs} />
          {:else if words.length > 0}
            {#each wordPieces(words, role === "current" ? activeWord : null, role) as piece, wordIndex (wordIndex)}<span
                style:color={WORD_TONE_COLORS[piece.tone]}>{piece.text}</span
              >{/each}
          {:else}
            {line.text}
          {/if}
        </p>
      {/each}
    </div>
  {:else}
    <p class="pl__empty">
      {#if phase === "resolving"}
        {t("loadingLyrics")}
      {:else if phase === "none"}
        {t(cause === "stalled" ? "stalledTitle" : "noLyricsTitle")}
      {/if}
    </p>
  {/if}
  {#if status !== null}
    <p class="pl__status" data-sync-status>{status}</p>
  {/if}
</div>

<style>
  .pl {
    /* Contains the lines' additive blend (`plus-lighter`), as in `PlayingTwoCol`. */
    isolation: isolate;
    position: relative;
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    min-height: 0;
  }
  .pl__scroller {
    /* `.blendMode(.plusLighter)`: the neighbour lines add to the tinted glass instead of greying. */
    mix-blend-mode: plus-lighter;
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: none;
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, #000 var(--fade-top), #000 calc(100% - var(--fade-bottom)), transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0, #000 var(--fade-top), #000 calc(100% - var(--fade-bottom)), transparent 100%);
  }
  .pl__scroller::-webkit-scrollbar {
    display: none;
  }
  .pl__line {
    margin: 0;
    text-align: center;
    font-weight: 700;
    color: #fff;
    text-shadow: 0 1px 12px rgba(0, 0, 0, 0.5);
    overflow-wrap: anywhere;
  }
  .pl__line.is-current {
    transform: scale(1.03);
    filter: brightness(1.05);
    text-shadow: 0 1px 20px rgba(0, 0, 0, 0.72);
  }
  .pl__empty {
    display: grid;
    flex: 1;
    place-content: center;
    margin: 0;
    padding: 16px;
    font-size: 15px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.72);
    text-align: center;
  }
  /* The old "approximate timing" pill (`.ptc__approx`), at the panel's foot. */
  .pl__status {
    flex: none;
    align-self: center;
    margin: 0 0 12px;
    padding: 5px 10px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.62);
    white-space: nowrap;
    background: rgba(0, 0, 0, 0.28);
  }
</style>
