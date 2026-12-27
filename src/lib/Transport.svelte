<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (o transporte do cantinho, `.ptc__transport`: anterior · tocar · próxima, os pulos travados e esmaecidos com `skipDisabled`) -->
<script lang="ts">
  import Icon from "./Icon.svelte";
  import { t } from "./i18n";
  import type { Covered } from "./places";
  import { TRANSPORT } from "./look";
  import { TRANSPORT_METRICS } from "./transport";

  /**
   * Previous · play/pause · next, in white filled glyphs with no circle (`TRANSPORT[size]`). Always
   * drawn: never only under the pointer. `skipDisabled` (`isNavigatingTrack`) locks and dims the skips
   * without hiding them, the defence against a double skip; dimmed below 0.6 they measure as inactive.
   */
  let {
    isPlaying,
    size,
    onPrevious,
    onPlayPause,
    onNext,
    skipDisabled = false,
    scale = 1,
    glyphs = undefined,
    covered = null,
  }: {
    isPlaying: boolean;
    size: "regular" | "compact" | "bar";
    onPrevious: () => void;
    onPlayPause: () => void;
    onNext: () => void;
    skipDisabled?: boolean;
    /** The glyphs' and the gap's growth (the YouTube stack's, `playerLayout().scale`). */
    scale?: number;
    /** The glyphs' sizes and the gap themselves, on the way between two forms. */
    glyphs?: { play: number; skip: number; gap: number };
    /** What of it the open volume is over (`Pill`): it leaves meanwhile, keeping its place. */
    covered?: Covered;
  } = $props();

  /** Each button is its glyph plus this much hit area; the row's gap takes it back, so glyph to glyph is `gap`. */
  const HIT = 12;
  const metrics = $derived(glyphs ?? { play: TRANSPORT[size].play * scale, skip: TRANSPORT[size].skip * scale, gap: TRANSPORT[size].gap * scale });
  const skipContrast = $derived(skipDisabled ? "inactive" : "control");
</script>

<div class="transport" style:gap="{metrics.gap - HIT}px" style:--skip-disabled-opacity={TRANSPORT_METRICS.skipDisabledOpacity}>
  <button
    class="transport__button"
    type="button"
    style:width="{metrics.skip + HIT}px"
    onclick={onPrevious}
    disabled={skipDisabled}
    aria-label={t("previous")}
    title={t("previous")}
    data-action="previous"
  >
    <Icon name="backward" size={metrics.skip} contrast={skipContrast} />
  </button>
  <button
    class="transport__button"
    class:covered={covered === "play"}
    type="button"
    style:width="{metrics.play + HIT}px"
    onclick={onPlayPause}
    aria-label={isPlaying ? t("pause") : t("play")}
    title={isPlaying ? t("pause") : t("play")}
    data-action="playPause"
    data-playing={String(isPlaying)}
  >
    <Icon name={isPlaying ? "pauseBars" : "play"} size={metrics.play} contrast={covered === "play" ? undefined : "control"} />
  </button>
  <button
    class="transport__button"
    class:covered={covered === "play" || covered === "next"}
    type="button"
    style:width="{metrics.skip + HIT}px"
    onclick={onNext}
    disabled={skipDisabled}
    aria-label={t("next")}
    title={t("next")}
    data-action="next"
  >
    <Icon name="forward" size={metrics.skip} contrast={covered === "play" || covered === "next" ? undefined : skipContrast} />
  </button>
</div>

<style>
  .transport {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
  }
  .transport__button {
    display: grid;
    flex: none;
    place-items: center;
    height: 100%;
    min-height: 32px;
    padding: 0;
    border: 0;
    background: none;
    color: #fff;
    cursor: pointer;
    transition: opacity 160ms;
  }
  .transport__button:active {
    transform: scale(0.94);
  }
  /* Locked and dimmed, never hidden: the slot stays, only the ink changes. */
  .transport__button:disabled {
    cursor: default;
    opacity: var(--skip-disabled-opacity);
  }
  .transport__button.covered {
    opacity: 0;
  }
  @media (prefers-reduced-motion: reduce) {
    .transport__button {
      transition: none;
    }
  }
  .transport__button:focus-visible {
    outline: 1px solid rgba(255, 255, 255, 0.85);
    outline-offset: 2px;
    border-radius: 6px;
  }
</style>
