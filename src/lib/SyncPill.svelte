<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (o selo `.ptc__approx` de "tempo aproximado", saído para um componente: o mesmo selo, no mesmo lugar, para a janela comum e o modo YouTube) -->
<script lang="ts">
  import Icon from "./Icon.svelte";
  import { t } from "./i18n";
  import { PILL } from "./look";

  /**
   * The small pill over the lyrics: the old "approximate timing" pill (`.ptc__approx`), which also tells
   * what the audio sync is doing (`syncPill`). One look and one place for every surface that shows lyrics:
   * a 26 px pill at the start of the lyrics (`left`, their own inset) or in their middle, as their rows are, in the band reserved above them
   * (`SYNC_PILL_BAND`), so it never covers a line and the lines never jump when it comes or goes. A ring
   * before the text while a sync works: filled to the percent where the sync knows one (`percent`), spinning
   * otherwise; a check once it is done. Its short text stands for a whole sentence (`label`, the step of a
   * running sync), which it keeps as its `aria-label` and `title`: the pill takes the pointer only for that
   * title, and a click on it does nothing but on its "Try again" (`retry`), which only the lyrics that did not load have. The parent is the lyrics' rectangle and is positioned.
   */
  let {
    text,
    label = null,
    percent = null,
    kind = "plain",
    top = PILL.top,
    left,
    right = left,
    centre = 0,
    measure = 0,
    sync = false,
    dark = false,
    retry = null,
    onRetry = undefined,
  }: {
    text: string;
    /** The whole sentence the text stands for (`syncPillLabel`), or `null` where the text says it all. */
    label?: string | null;
    /** The percent a working sync knows (`syncPillPercent`): the ring fills to it instead of spinning. */
    percent?: number | null;
    kind?: "working" | "done" | "plain";
    /** Its top in the band (`PILL.top`; beside the YouTube video, `pillTopOf`). */
    top?: number;
    /** Where the lyrics start, so the pill lines up with them. */
    left: number;
    /** Where the lyrics end: the pill is never wider than the room between. */
    right?: number;
    /** How far it is from the start of the lyrics' text, `measure` wide, to the middle of it: 0 to 1, as their rows. */
    centre?: number;
    measure?: number;
    /** A sync status (the e2e reads it by `data-sync-status`). */
    sync?: boolean;
    /** Over a clip, whose picture may be as light as the pill. */
    dark?: boolean;
    retry?: "ready" | "busy" | null;
    onRetry?: () => void;
  } = $props();

  /** The ring's radius in its 12 px box: the middle of its 1.5 px stroke. */
  const RING_R = 5.25;
</script>

<span
  class="pill"
  role={label === null ? undefined : "status"}
  aria-label={label ?? undefined}
  title={label ?? undefined}
  style:top="{top}px"
  style:inset-inline-start="{left}px"
  style:max-width="calc(100% - {left + right}px)"
  style:transform={centre === 0 ? undefined : `translateX(calc(${centre} * (${measure / 2}px - 50%)))`}
  style:height="{PILL.height}px"
  style:background={dark ? PILL.dark : PILL.fill}
  style:color={PILL.text}
  style:font-size="{PILL.textPx}px"
  style:font-weight={PILL.weight}
  data-sync-status={sync ? "" : undefined}
>
  {#if kind === "working" && percent !== null}
    <svg class="pill__progress" viewBox="0 0 12 12" aria-hidden="true" data-pill-percent={Math.round(percent)}>
      <circle cx="6" cy="6" r={RING_R} class="pill__track" />
      <circle cx="6" cy="6" r={RING_R} class="pill__fill" pathLength="100" stroke-dasharray="{percent} 100" transform="rotate(-90 6 6)" />
    </svg>
  {:else if kind === "working"}
    <span class="pill__ring" aria-hidden="true"></span>
  {:else if kind === "done"}
    <Icon name="check" size={12} />
  {/if}
  <span class="pill__text" data-contrast="meta">{text}</span>
  {#if retry !== null}<button class="pill__retry" type="button" disabled={retry === "busy"} onclick={onRetry} data-action="retryLyrics">{t("retry")}</button>{/if}
</span>

<style>
  .pill {
    position: absolute;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    box-sizing: border-box;
    padding: 0 10px;
    border-radius: 999px;
    white-space: nowrap;
    /* The pill takes the pointer for its title (the whole sentence); a click on it does nothing. */
    pointer-events: auto;
    cursor: default;
  }
  .pill__text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pill__retry {
    flex: none;
    padding: 0;
    border: 0;
    color: #fff;
    background: none;
    font: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }
  .pill__retry:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .pill__retry:focus-visible {
    outline: 2px solid #fff;
    outline-offset: 2px;
    border-radius: 3px;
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
  .pill__progress {
    flex: none;
    width: 12px;
    height: 12px;
  }
  .pill__track,
  .pill__fill {
    fill: none;
    stroke-width: 1.5;
  }
  .pill__track {
    stroke: rgba(255, 255, 255, 0.3);
  }
  .pill__fill {
    stroke: rgba(255, 255, 255, 0.9);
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
