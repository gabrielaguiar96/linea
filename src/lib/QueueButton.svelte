<script lang="ts" module>
  /** The queue's button on the transport's row; it is in the top bar where there is no such row. */
  export interface QueueFace {
    lit: boolean;
    onPress: () => void;
  }
</script>

<script lang="ts">
  import { t } from "./i18n";
  import { TOP_BAR } from "./look";

  /** ≡ at the left end of the transport's row (direction A, 2026-12-27), a tab as the top bar's: it opens the queue in the
   *  lyrics' place and puts the lyrics back. It is put at a point: its box's left edge, in the middle of the row. */
  let { queue, size, covered = false }: { queue: QueueFace; size: number; covered?: boolean } = $props();
  const HIT = 6;
</script>

<div class="queue" class:covered role="tablist" style:left="{-HIT}px">
  <button
    class:lit={queue.lit}
    style:width="{size + 2 * HIT}px"
    style:height="{size + 2 * HIT}px"
    style:--lit={TOP_BAR.activeFill}
    style:border-radius="{TOP_BAR.activeRadius}px"
    type="button"
    role="tab"
    aria-selected={queue.lit}
    aria-label={t("tabQueue")}
    title={t("tabQueue")}
    data-player-tab="queue"
    onclick={queue.onPress}
  >
    <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" data-contrast={covered ? undefined : "control"}><path d="M3.1 6.4H20.9M3.1 12H18.6M3.1 17.6H13" /></svg>
  </button>
</div>

<style>
  .queue {
    position: absolute;
    top: 0;
    transform: translateY(-50%);
    transition: opacity 160ms;
  }
  .covered {
    opacity: 0;
  }
  button {
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    color: #fff;
    background: transparent;
    cursor: pointer;
    transition: background-color 120ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  .lit {
    background: var(--lit);
  }
  button:focus-visible {
    outline: 1px solid rgba(255, 255, 255, 0.85);
    outline-offset: 2px;
  }
  svg {
    display: block;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  @media (prefers-reduced-motion: reduce) {
    .queue,
    button {
      transition: none;
    }
  }
</style>
