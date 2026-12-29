<script lang="ts">
  import { t } from "./i18n";
  import { TOP_BAR } from "./look";

  /** Beside the queue's button and as it is, with the clip in one column: lit, the lyrics are on the video; if not, under it.
   *  It is put at a point: its box's left edge, in the middle of the row. */
  let { on, size, onPress }: { on: boolean; size: number; onPress: () => void } = $props();
  const HIT = 6;
</script>

<button
  class:lit={on}
  style:left="{-HIT}px"
  style:width="{size + 2 * HIT}px"
  style:height="{size + 2 * HIT}px"
  style:border-radius="{TOP_BAR.activeRadius}px"
  style:--lit={TOP_BAR.activeFill}
  type="button"
  aria-pressed={on}
  aria-label={t("lyricsOnVideo")}
  title={t("lyricsOnVideo")}
  data-action="lyricsOnVideo"
  onclick={onPress}
>
  <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" data-contrast="control"
    ><path d="M5.6 4.4H18.4A2.6 2.6 0 0 1 21 7V17A2.6 2.6 0 0 1 18.4 19.6H5.6A2.6 2.6 0 0 1 3 17V7A2.6 2.6 0 0 1 5.6 4.4ZM7.6 12.1H16.4M9.6 15.9H14.4" /></svg
  >
</button>

<style>
  button {
    position: absolute;
    top: 0;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    color: #fff;
    background: transparent;
    transform: translateY(-50%);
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
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  @media (prefers-reduced-motion: reduce) {
    button {
      transition: none;
    }
  }
</style>
