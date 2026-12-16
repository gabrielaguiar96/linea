<script lang="ts">
  import { LYRICS_HORIZONTAL_INSET, LYRICS_VIEWPORT_INSET, lyricsFontSize } from "../lib/design";
  import { t } from "../lib/i18n";
  import type { LyricLine } from "../lib/instrumental";
  import LyricLines from "../lib/LyricLines.svelte";
  import type { LyricsPhase, NoLyricsCause } from "../lib/lyricsPhase";

  /**
   * The lyrics in the YouTube surface's panel, never over the video: the same list as the regular window
   * (`LyricLines`: the look, the follow, the karaoke, the dots), with the same pill (`pill`, App's
   * `cuedSyncPill`) in the same band, reserved whenever there are lines. The lines do not seek on a tap
   * here and do not drag the window, as before. The size is today's (`lyricsFontSize` of the panel)
   * until the YouTube mode gets its own (Task 7 of the redesign plan).
   */
  let {
    lines,
    synced,
    currentLineId,
    positionMs,
    calibrationOffsetMs,
    phase,
    cause,
    pill,
  }: {
    /** With the instrumental rows (`instrumentalDisplayLines`), as the active line is resolved on. */
    lines: LyricLine[];
    synced: boolean;
    currentLineId: string | null;
    positionMs: number;
    calibrationOffsetMs: number;
    phase: LyricsPhase;
    cause: NoLyricsCause;
    /** The pill over the lyrics, or `null`. */
    pill: { text: string; kind: "working" | "done" | "plain" } | null;
  } = $props();

  let width = $state(0);
  let height = $state(0);
  const fontPx = $derived(lyricsFontSize(Math.max(1, width - LYRICS_VIEWPORT_INSET), height));
</script>

<div class="pl" bind:clientWidth={width} bind:clientHeight={height}>
  {#if lines.length > 0}
    <LyricLines
      {lines}
      {currentLineId}
      {synced}
      {positionMs}
      {calibrationOffsetMs}
      {fontPx}
      padX={LYRICS_HORIZONTAL_INSET}
      {pill}
      reserveBand
      drag={false}
    />
  {:else}
    <p class="pl__empty">
      {#if phase === "resolving"}
        {t("loadingLyrics")}
      {:else if phase === "none"}
        {t(cause === "stalled" ? "stalledTitle" : "noLyricsTitle")}
      {/if}
    </p>
  {/if}
</div>

<style>
  .pl {
    position: relative;
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
    min-height: 0;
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
</style>
