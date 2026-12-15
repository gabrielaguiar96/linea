<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { formatTime } from "../lib/design";
  import { type StringKey, t } from "../lib/i18n";
  import type { QueueItem, QueueOp, Unplayable } from "../lib/state";

  /**
   * The local queue: the current item marked, why an item cannot play, and play, remove, move up and
   * move down. Play stays on for a marked item: playing it on purpose clears the mark and tries it
   * again (a block can pass), and if it fails again it is marked again. No thumbnails: a thumbnail that starts playback must be at least 120 × 70 (YouTube's
   * rules), and the title, the channel and the duration are enough here. An item whose metadata
   * the 30-day guard cleared shows "YouTube video" and its id.
   */
  let { queue, current, onOp }: { queue: QueueItem[]; current: number | null; onOp: (op: QueueOp) => void } = $props();

  const REASONS: Record<Unplayable, StringKey> = {
    invalid: "unplayableInvalid",
    html5: "unplayableHtml5",
    "not-found": "unplayableNotFound",
    "embed-blocked": "unplayableEmbedBlocked",
  };
</script>

{#if queue.length === 0}
  <p class="q__empty">{t("queueEmpty")}</p>
{:else}
  <ol class="q">
    {#each queue as item, index (`${index}:${item.videoId}`)}
      <li
        class="q__row"
        class:is-current={index === current}
        class:is-unplayable={item.unplayable != null}
        data-queue-index={index}
        data-queue-current={index === current ? "true" : undefined}
        data-unplayable={item.unplayable ?? undefined}
        aria-current={index === current ? "true" : undefined}
      >
        <div class="q__text">
          <span class="q__title">
            {#if index === current}<span class="q__now">{t("nowPlayingItem")}</span>{/if}
            {item.title ?? t("youtubeVideo")}
          </span>
          <span class="q__detail">
            {#if item.title == null}
              {item.videoId}
            {:else}
              {[item.channel, item.durationMs != null ? formatTime(item.durationMs) : null].filter(Boolean).join(" · ")}
            {/if}
          </span>
          {#if item.unplayable}
            <span class="q__reason">{t(REASONS[item.unplayable])}</span>
          {/if}
        </div>
        <div class="q__actions">
          <button type="button" class="q__button" aria-label={t("play")} data-action="queuePlay" onclick={() => onOp({ op: "play", index })}>
            <Icon name="play" size={12} />
          </button>
          <button type="button" class="q__button" aria-label={t("moveUp")} data-action="queueUp" disabled={index === 0} onclick={() => onOp({ op: "move", from: index, to: index - 1 })}>
            <Icon name="moveUp" size={12} />
          </button>
          <button
            type="button"
            class="q__button"
            aria-label={t("moveDown")}
            data-action="queueDown"
            disabled={index === queue.length - 1}
            onclick={() => onOp({ op: "move", from: index, to: index + 1 })}
          >
            <Icon name="moveDown" size={12} />
          </button>
          <button type="button" class="q__button" aria-label={t("remove")} data-action="queueRemove" onclick={() => onOp({ op: "remove", index })}>
            <Icon name="removeRow" size={12} />
          </button>
        </div>
      </li>
    {/each}
  </ol>
{/if}

<style>
  .q {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 12px;
    list-style: none;
  }
  .q__empty {
    margin: 0;
    padding: 24px 16px;
    font: var(--font-body);
    color: var(--text-secondary);
    text-align: center;
  }
  .q__row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 8px 8px 12px;
    border-radius: 10px;
  }
  .q__row.is-current {
    background: var(--surface-lit-fill);
  }
  .q__row.is-unplayable .q__title,
  .q__row.is-unplayable .q__detail {
    opacity: 0.5;
  }
  .q__text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .q__title {
    overflow: hidden;
    font: var(--font-body-emphasis);
    color: var(--text-primary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .q__now {
    margin-right: 6px;
    font: var(--font-chrome);
    color: var(--brand-accent);
    text-transform: uppercase;
  }
  .q__detail,
  .q__reason {
    overflow: hidden;
    font: var(--font-caption);
    color: var(--text-secondary);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .q__reason {
    color: #f0a35b;
  }
  .q__actions {
    display: flex;
    flex: none;
    gap: 2px;
  }
  .q__button {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 0;
    border-radius: 8px;
    color: var(--text-control-label);
    background: transparent;
    cursor: pointer;
  }
  .q__button:hover:not(:disabled) {
    background: var(--surface-hover-fill);
  }
  .q__button:disabled {
    opacity: 0.3;
    cursor: default;
  }
</style>
