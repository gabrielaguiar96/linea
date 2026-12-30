<script lang="ts" module>
  import type { Rating, RatingButton } from "./state";

  /** What the account thinks of the song that plays, and what the person does to it. */
  export interface RatingFace {
    at: Rating;
    /** An ad plays: they stay in their place, dimmed, and take no press. */
    locked: boolean;
    /** The song was just disliked and is on its way out: another press still keeps it. */
    leaving: boolean;
    onPress: (button: RatingButton) => void;
  }
</script>

<script lang="ts">
  import { letGo } from "./animations";
  import { type StringKey, t } from "./i18n";
  import { RATE } from "./look";
  import { TRANSPORT_METRICS } from "./transport";

  /** Like and dislike (approved on 2026-12-29): the outline of the queue's button and of the speaker, and a hand filled with
   *  white once pressed. They are put at a point: where the last one's ink ends, in the middle of their row. */
  let { rating, size, apart, covered = false }: { rating: RatingFace; size: number; apart: number; covered?: boolean } = $props();
  const HIT = $derived(size + apart);
  /** The least height of a target. */
  const LEAST = 32;
  const BUTTONS: { id: RatingButton; lit: Rating; name: StringKey; undo: StringKey }[] = [
    { id: "like", lit: "liked", name: "like", undo: "likeUndo" },
    { id: "dislike", lit: "disliked", name: "dislike", undo: "dislikeUndo" },
  ];
  const icons: Partial<Record<RatingButton, SVGSVGElement>> = {};
  function press(id: RatingButton, on: boolean) {
    rating.onPress(id);
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    // Lit, the hand jumps to its own side; put out, it only settles.
    const tilt = id === "like" ? -12 : 12;
    const [out, back] = ["cubic-bezier(.3,.7,.4,1)", "ease-in-out"];
    const jump = icons[id]?.animate(
      on
        ? [{ transform: "scale(.84)", easing: out }, { transform: `scale(1.2) rotate(${tilt}deg)`, offset: 0.4, easing: back }, { transform: "scale(.97)", offset: 0.75, easing: back }, { transform: "none" }]
        : [{ transform: "scale(.86)", easing: out }, { transform: "none" }],
      { duration: on ? 420 : 200 },
    );
    if (jump) jump.onfinish = () => letGo(jump);
  }
</script>

<div class="rates" class:covered inert={covered} role="group" aria-label={t("rateSong")} style:right="{-(RATE.ink * size + apart / 2)}px" style:--locked={TRANSPORT_METRICS.skipDisabledOpacity}>
  {#each BUTTONS as { id, lit, name, undo } (id)}
    {@const on = rating.at === lit}
    <button type="button" class:on style:width="{HIT}px" style:height="{Math.max(LEAST, HIT)}px" disabled={rating.locked} aria-pressed={on} aria-label={t(name)} title={t(on ? undo : name)} data-rate={id} onclick={() => press(id, !on)}>
      <svg bind:this={icons[id]} viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" data-contrast={covered || rating.locked ? undefined : "control"}>
        <g transform={id === "dislike" ? "rotate(180 12 12)" : undefined}>
          <path d="M4 10.9V20" />
          <path class="hand" d="M8.3 10.9L11.7 4A2.5 2.5 0 0 1 14.2 6.9L13.7 9.7H18A2.1 2.1 0 0 1 20 12.3L18.4 18.4A2.1 2.1 0 0 1 16.4 20H8.3Z" />
        </g>
      </svg>
    </button>
  {/each}
</div>

<style>
  .rates {
    position: absolute;
    top: 0;
    display: flex;
    transform: translateY(-50%);
    transition: opacity 160ms;
  }
  .covered {
    opacity: 0;
  }
  button {
    display: grid;
    flex: none;
    place-items: center;
    padding: 0;
    border: 0;
    color: #fff;
    background: none;
    cursor: pointer;
    transition: opacity 160ms;
  }
  button:active:not(:disabled) svg {
    scale: 0.88;
  }
  button:disabled {
    cursor: default;
    opacity: var(--locked);
  }
  button:focus-visible {
    outline-offset: -2px;
    border-radius: 7px;
  }
  svg {
    display: block;
    overflow: visible;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .hand {
    fill: currentColor;
    fill-opacity: 0;
    transition: fill-opacity 140ms;
  }
  .on .hand {
    fill-opacity: 1;
  }
  @media (prefers-reduced-motion: reduce) {
    .rates,
    button,
    .hand {
      transition: none;
    }
  }
</style>
