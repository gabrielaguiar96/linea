<script lang="ts">
  import { t } from "../lib/i18n";
  import type { LyricLine } from "../lib/instrumental";
  import LyricLines from "../lib/LyricLines.svelte";
  import { PILL } from "../lib/look";
  import type { AnchorEdge } from "../lib/playingLayout";
  import { NO_STAGE, type Stage } from "../lib/lineStep";
  import type { LyricsPhase, NoLyricsCause } from "../lib/lyricsPhase";
  import type { QueueItem, QueueOp } from "../lib/state";
  import StateMessage from "../lib/StateMessage.svelte";
  import { upNextCount } from "./queue";
  import QueuePanel from "./QueuePanel.svelte";

  /**
   * The lyrics in the YouTube surface's panel, never over the video: the same list as the regular window
   * (`LyricLines`: the look, the follow, the karaoke, the dots), with the same pill (`pill`, App's
   * `cuedSyncPill`) in the same band, reserved whenever there are lines. The lines do not seek on a tap
   * here and do not drag the window, as before. The size and the anchor are the surface's (`lyricFontPx` of
   * the mode, `lyricsAnchor`).
   *
   * With no lines, the state in the panel's place (`StateMessage`): looking for the lyrics; none for this
   * track, or nothing playing, said at the panel's top with what comes next in the queue under it (its rows and
   * their actions, `QueuePanel`'s), or alone when nothing does; or did not load, with "Try again" (the App's `onRetry`, the one the no-lyrics screen has), which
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
    pillTop = PILL.top,
    stage = NO_STAGE,
    retrying = false,
    queue,
    current,
    lead = 0,
    onQueue,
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
    /** The pill's top in its band (`pillTopOf`). */
    pillTop?: number;
    /** `LyricLines`' `stage`. */
    stage?: Stage;
    /** "Try again" is running. */
    retrying?: boolean;
    /** Linea's queue, for what comes next when there are no lyrics. */
    queue: QueueItem[];
    current: number | null;
    /** The room above that list (`queueLead`). */
    lead?: number;
    onQueue: (op: QueueOp) => void;
    onRetry: () => void;
  } = $props();

  /** Why the panel has no lyrics to show, when the track is what has none. */
  const nothing = $derived(phase === "none" ? t("noLyrics") : phase === "idle" ? t("nothingPlaying") : null);
</script>

<div class="pl">
  {#if lines.length > 0}
    <LyricLines {lines} {currentLineId} {synced} {positionMs} {calibrationOffsetMs} {fontPx} {padX} {anchor} {anchorEdge} fillAbove {pill} {pillTop} {stage} reserveBand drag={false} />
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
  {:else if nothing !== null}
    {#if upNextCount(queue, current) > 0}
      <QueuePanel {queue} {current} {lead} intro={nothing} onOp={onQueue} />
    {:else}
      <StateMessage title={nothing} size="panel" />
    {/if}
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
