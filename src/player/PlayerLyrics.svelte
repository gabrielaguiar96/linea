<script lang="ts">
  import { t } from "../lib/i18n";
  import type { LyricLine } from "../lib/instrumental";
  import LyricLines from "../lib/LyricLines.svelte";
  import { PILL } from "../lib/look";
  import type { AnchorEdge } from "../lib/playingLayout";
  import type { LyricsPhase, NoLyricsCause } from "../lib/lyricsPhase";
  import StateMessage from "../lib/StateMessage.svelte";

  /**
   * The lyrics in the YouTube surface's panel, never over the video: the same list as the regular window
   * (`LyricLines`: the look, the follow, the karaoke, the dots), with the same pill (`pill`, App's
   * `cuedSyncPill`) in the same band, reserved whenever there are lines. The lines do not seek on a tap
   * here and do not drag the window, as before. The size and the anchor are the surface's (`lyricFontPx` of
   * the mode, `lyricsAnchor`).
   *
   * With no lines, the state in the panel's place (`StateMessage`): looking for the lyrics; none for this
   * track; or did not load, with "Try again" (the App's `onRetry`, the one the no-lyrics screen has), which
   * spins and locks while its retry runs (`retrying`).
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
    fontPx,
    padX,
    anchor,
    anchorEdge = "middle",
    above = 1,
    pillTop = PILL.top,
    retrying = false,
    onRetry,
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
    pill: { text: string; kind: "working" | "done" | "plain"; label?: string | null; percent?: number | null } | null;
    fontPx: number;
    padX: number;
    /** Where the current line rests (`lyricsAnchor`), and which part of it (`lyricsAnchorEdge`). */
    anchor: number;
    anchorEdge?: AnchorEdge;
    /** The lines before the current one that show whole, where they fit. */
    above?: number;
    /** The pill's top in its band (`pillTopOf`). */
    pillTop?: number;
    /** "Try again" is running. */
    retrying?: boolean;
    onRetry: () => void;
  } = $props();
</script>

<div class="pl">
  {#if lines.length > 0}
    <LyricLines {lines} {currentLineId} {synced} {positionMs} {calibrationOffsetMs} {fontPx} {padX} {anchor} {anchorEdge} {above} {pill} {pillTop} reserveBand drag={false} />
  {:else if phase === "resolving"}
    <StateMessage spinner title={t("loadingLyrics")} size="panel" />
  {:else if phase === "none" && cause === "stalled"}
    {#if retrying}
      <StateMessage
        spinner
        title={t("retrying")}
        action={{ label: t("retry"), onClick: onRetry, name: "retryLyrics", disabled: true }}
        size="panel"
      />
    {:else}
      <StateMessage
        title={t("stalledTitle")}
        detail={t("stalledDetail")}
        action={{ label: t("retry"), onClick: onRetry, name: "retryLyrics" }}
        size="panel"
      />
    {/if}
  {:else if phase === "none"}
    <StateMessage title={t("noLyricsTitle")} size="panel" />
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
</style>
