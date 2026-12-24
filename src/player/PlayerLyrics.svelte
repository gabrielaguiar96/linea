<script lang="ts">
  import { t } from "../lib/i18n";
  import type { LyricsPhase, NoLyricsCause } from "../lib/lyricsPhase";
  import type { QueueItem, QueueOp } from "../lib/state";
  import StateMessage from "../lib/StateMessage.svelte";
  import { upNextCount } from "./queue";
  import QueuePanel from "./QueuePanel.svelte";

  /**
   * What is beside the clip while there are no lyrics: looking for them; none for this track, or nothing playing, said
   * at the panel's top with what comes next in the queue under it (its rows and their actions, `QueuePanel`'s), or
   * alone when nothing does; or did not load, with "Try again" (the App's `onRetry`, the one the no-lyrics screen has),
   * which spins and locks while its retry runs (`retrying`).
   */
  let {
    phase,
    cause,
    retrying = false,
    queue,
    current,
    lead = 0,
    onQueue,
    onRetry,
  }: {
    phase: LyricsPhase;
    cause: NoLyricsCause;
    /** "Try again" is running. */
    retrying?: boolean;
    /** Linea's queue, for what comes next. */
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
  {#if phase === "resolving"}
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
