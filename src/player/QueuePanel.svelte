<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/QueueBody.svelte (o cabeçalho "A SEGUIR · N" e a lista de cartões; a fila local inteira, com o item atual marcado, em vez do "a seguir" sem o atual; sem as fases da ponte do YouTube Music) -->
<script lang="ts" module>
  import type { StringKey } from "../lib/i18n";
  import type { Unplayable } from "../lib/state";

  /** Why an item cannot play, as said under it here and, for the current item, in the strip under the video. */
  export const UNPLAYABLE_REASONS: Record<Unplayable, StringKey> = {
    invalid: "unplayableInvalid",
    html5: "unplayableHtml5",
    "not-found": "unplayableNotFound",
    "embed-blocked": "unplayableEmbedBlocked",
  };
</script>

<script lang="ts">
  import { QUEUE_HEADER, QUEUE_LIST, QUEUE_ROW, formatTime } from "../lib/design";
  import { t } from "../lib/i18n";
  import type { QueueItem, QueueOp } from "../lib/state";
  import { upNextCount } from "./queue";
  import QueueRow from "./QueueRow.svelte";

  /**
   * Linea's local queue: "Up next · N" and a glass card per item, each with its 128 × 72
   * thumbnail (the owner's decision of 2026-12-15: the cards of the old screens; a thumbnail that
   * starts playback is at least 120 × 70, so 128 × 72). The current item is lit; why an item cannot
   * play is said under it. Play, move up, move down and remove on every item. An item with no title
   * (one an older build found with the removed Data API search, whose metadata left the disk when
   * the queue was read) shows "YouTube video", its id and no thumbnail.
   */
  let { queue, current, onOp }: { queue: QueueItem[]; current: number | null; onOp: (op: QueueOp) => void } = $props();

  function detail(item: QueueItem): string {
    if (item.title == null) return item.videoId;
    return [item.channel, item.durationMs != null ? formatTime(item.durationMs) : null].filter(Boolean).join(" · ");
  }
</script>

{#if queue.length === 0}
  <p class="hint">{t("queueEmpty")}</p>
{:else}
  <div class="queue">
    <div
      class="queue__header"
      style:font-size="{QUEUE_HEADER.fontSize}px"
      style:letter-spacing="{QUEUE_HEADER.tracking}px"
      style:color="rgba(255,255,255,{QUEUE_HEADER.opacity})"
      style:padding="{QUEUE_HEADER.paddingTop}px {QUEUE_HEADER.paddingX}px {QUEUE_HEADER.paddingBottom}px"
      data-queue-header
    >
      {t("upNext")} · {upNextCount(queue, current)}
    </div>
    <ol class="queue__list" style:gap="{QUEUE_ROW.spacing}px" style:padding="0 {QUEUE_LIST.paddingX}px {QUEUE_LIST.paddingBottom}px">
      {#each queue as item, index (`${index}:${item.videoId}`)}
        <li
          data-queue-index={index}
          data-queue-current={index === current ? "true" : undefined}
          data-unplayable={item.unplayable ?? undefined}
          aria-current={index === current ? "true" : undefined}
        >
          <QueueRow
            title={item.title ?? t("youtubeVideo")}
            detail={detail(item)}
            reason={item.unplayable ? t(UNPLAYABLE_REASONS[item.unplayable]) : null}
            thumbnailUrl={item.thumbnailUrl ?? null}
            isCurrent={index === current}
            unplayable={item.unplayable != null}
            canMoveUp={index > 0}
            canMoveDown={index < queue.length - 1}
            onPlay={() => onOp({ op: "play", index })}
            onMove={(up) => onOp({ op: "move", from: index, to: up ? index - 1 : index + 1 })}
            onRemove={() => onOp({ op: "remove", index })}
          />
        </li>
      {/each}
    </ol>
  </div>
{/if}

<style>
  .hint {
    display: grid;
    place-items: center;
    height: 100%;
    margin: 0;
    padding: 0 16px;
    font-size: 13px;
    color: rgba(255, 255, 255, 0.55);
    text-align: center;
  }
  .queue {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .queue__header {
    flex: none;
    font-weight: 600;
    text-transform: uppercase;
  }
  .queue__list {
    display: flex;
    flex-direction: column;
    min-height: 0;
    margin: 0;
    overflow-y: auto;
    list-style: none;
    scrollbar-width: none;
  }
  .queue__list::-webkit-scrollbar {
    display: none;
  }
  .queue__list > li {
    display: flex;
    flex-direction: column;
    flex: none;
  }
</style>
