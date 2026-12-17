<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (o selo `.ptc__approx` de "tempo aproximado", saído para um componente: o mesmo selo, no mesmo lugar, para a janela comum e o modo YouTube) -->
<script lang="ts">
  import Icon from "./Icon.svelte";
  import { PILL } from "./look";

  /**
   * The small pill over the lyrics: the old "approximate timing" pill (`.ptc__approx`), which also tells
   * what the audio sync is doing (`syncPill`). One look and one place for every surface that shows lyrics:
   * a 26 px pill at the start of the lyrics (`left`, their own inset), in the band reserved above them
   * (`SYNC_PILL_BAND`), so it never covers a line and the lines never jump when it comes or goes. A ring
   * spins before the text while a sync works; a check shows once it is done. Never catches a click. The
   * parent is the lyrics' rectangle and is positioned.
   *
   * Where the whole pill is wider than the room between `left` and `right`, a pill with a `step` shows the
   * ring and the step alone (one rule, by measured width: a hidden copy of the whole pill against the
   * room). The rest of the text stays in the pill, visually hidden, so what it says (`textContent`, a
   * screen reader) is always the whole text. Any other pill that does not fit ends in an ellipsis.
   */
  let {
    text,
    step = null,
    kind = "plain",
    left,
    right = left,
    sync = false,
  }: {
    text: string;
    /** The end of `text` the pill keeps alone where the whole does not fit (`syncPillStep`). */
    step?: string | null;
    kind?: "working" | "done" | "plain";
    /** Where the lyrics start, so the pill lines up with them. */
    left: number;
    /** Where the lyrics end: the pill is never wider than the room between. */
    right?: number;
    /** A sync status (the e2e reads it by `data-sync-status`). */
    sync?: boolean;
  } = $props();

  let lane = $state<ResizeObserverSize[]>();
  let whole = $state<ResizeObserverSize[]>();
  const room = $derived(lane?.[0]?.inlineSize ?? 0);
  const wholeWidth = $derived(whole?.[0]?.inlineSize ?? 0);
  const compact = $derived(step !== null && step !== text && text.endsWith(step) && wholeWidth > room);
  const lead = $derived(step === null ? "" : text.slice(0, text.length - step.length));
</script>

{#snippet mark()}
  {#if kind === "working"}
    <span class="pill__ring" aria-hidden="true"></span>
  {:else if kind === "done"}
    <Icon name="check" size={12} />
  {/if}
{/snippet}

<div
  class="lane"
  style:top="{PILL.top}px"
  style:inset-inline-start="{left}px"
  style:inset-inline-end="{right}px"
  style:height="{PILL.height}px"
  style:font-size="{PILL.textPx}px"
  style:font-weight={PILL.weight}
  bind:borderBoxSize={lane}
>
  <span
    class="pill"
    style:background={PILL.fill}
    style:color={PILL.text}
    data-sync-status={sync ? "" : undefined}
    data-pill-compact={compact ? "" : undefined}
  >
    {@render mark()}
    {#if compact}<span class="pill__lead">{lead}</span><span class="pill__text" data-contrast="meta">{step}</span>{:else}<span class="pill__text" data-contrast="meta">{text}</span>{/if}
  </span>
  <span class="pill pill--whole" aria-hidden="true" bind:borderBoxSize={whole}>
    {@render mark()}
    <span class="pill__text">{text}</span>
  </span>
</div>

<style>
  .lane {
    position: absolute;
    z-index: 2;
    display: flex;
    pointer-events: none;
  }
  .pill {
    display: inline-flex;
    flex: 0 1 auto;
    min-width: 0;
    align-items: center;
    gap: 6px;
    box-sizing: border-box;
    padding: 0 10px;
    border-radius: 999px;
    white-space: nowrap;
  }
  /* The whole pill, never drawn: its width decides whether the pill shows its step alone. */
  .pill--whole {
    position: absolute;
    top: 0;
    inset-inline-start: 0;
    height: 100%;
    width: max-content;
    visibility: hidden;
  }
  .pill__text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* The start of the text a compact pill does not show, still in what the pill says. */
  .pill__lead {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .pill__ring {
    flex: none;
    width: 12px;
    height: 12px;
    box-sizing: border-box;
    border: 1.5px solid rgba(255, 255, 255, 0.3);
    border-top-color: rgba(255, 255, 255, 0.9);
    border-radius: 50%;
    animation: pill-spin 0.9s linear infinite;
  }
  @keyframes pill-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pill__ring {
      animation: none;
    }
  }
</style>
