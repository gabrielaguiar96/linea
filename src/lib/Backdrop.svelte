<script lang="ts">
  import { untrack } from "svelte";
  import { BACKDROP, BACKDROP_LOOKS, type BackdropLookName, type LookSwitch, backdropFilter, switchLook, veilGradient } from "./look";
  import { type Stamp, stamped } from "./stamp";
  import { type LookCells, blurInCells, lookCells, lookVeil } from "./veil";

  /**
   * The window's one background, edge to edge: the cover (on YouTube, the video's thumbnail) drawn by its
   * `look` (`BACKDROP_LOOKS`), enlarged past its edges, under the look's black gradient, plus the extra
   * black the cover's brightest cell needs (`veilFor`, on the look's grid blurred as this window's size
   * draws it, `blurInCells`) so white text keeps its floors anywhere on it.
   * - `blurred` (every surface but the column): blurred, saturated and darkened, under 10% to 30% of black.
   * - `sharp` (the column, owner 2026-12-17): the cover nearly sharp and darkened, under a gradient that
   *   strengthens toward the bottom block. It never needs extra black (`readsCover`).
   *
   * The cells come from the one cover reader, read once when the cover loads (`lookCells`, on the grid of
   * the look that reads the cover), stamped with the cover they were read for: the veil shown is always
   * this cover's (`lookVeil`), never the last track's, and a resize across the column's width switches to
   * the other look's veil at once (the read never depends on the look). With no cover, or before this one
   * is read, the flat fallback with the gradient shows instead, never a black slab and never the previous
   * cover. A cover that cannot be read is shown with the darkest veil, which passes on any cover.
   *
   * A change of look cross-fades (`switchMs`, the window's layout switch, spec 5.2(3)): the new look's
   * layer fades in over the old one, which stays whole under it until the fade ends, so the window never
   * shows the fallback between them. Never on the first look the window settles on (`switchMs` is 0 until
   * then, and a change made before the fade was on is instant), and never with `prefers-reduced-motion`.
   * The root says the look asked for (`data-backdrop-look`) and its veil (`data-backdrop-veil`), whatever
   * is still fading.
   *
   * It takes no pointer, so it is never what a press lands on and carries no drag mark: the containers
   * above it (`data-tauri-drag-region` on the window's empty areas) are what drag the window.
   *
   * `cellsRead` (bindable, for the YouTube mode's `data-player-backdrop`): this very `src` was read, on a grid at least; a read that failed is not.
   */
  let {
    src,
    aspect,
    look = "blurred",
    switchMs = 0,
    cellsRead = $bindable(false),
  }: { src: string | null; aspect: "square" | "16:9"; look?: BackdropLookName; switchMs?: number; cellsRead?: boolean } = $props();

  /** The cells read for a cover; a grid's cells `null` when it could not be read. The look is not read here: a change of look reads nothing. */
  let read = $state<Stamp<LookCells>>(null);
  let width = $state(0);
  let height = $state(0);
  // The read depends on the cover and its aspect only (`Backdrop.test.ts` holds it to that).
  $effect(() => {
    const cover = src;
    if (cover === null) return;
    let cancelled = false;
    void lookCells(cover, aspect).then((cells) => {
      if (!cancelled) read = cells;
    });
    return () => {
      cancelled = true;
    };
  });
  $effect(() => {
    cellsRead = Object.values(stamped(read, src) ?? {}).some((cells) => cells !== null);
  });
  /** The cover is shown once it was read for this very `src`. */
  const ready = $derived(read !== null && read.key === src);
  /** A look's veil for these cells at this size; a grid that could not be read gets the darkest. */
  const veilOf = (name: BackdropLookName) => lookVeil(read, src, name, blurInCells(width, height, aspect, BACKDROP_LOOKS[name]));
  const veil = $derived(veilOf(look));

  /** The look drawn on top, and the one it is fading in over (`switchLook`). */
  let looks = $state<LookSwitch>({ shown: untrack(() => look), under: null, fadeMs: 0, armed: false });
  const reducedMotion = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  $effect(() => {
    const next = look;
    const ms = switchMs;
    untrack(() => {
      const after = switchLook(looks, next, ms, reducedMotion());
      if (after !== looks) looks = after;
    });
  });
  // The old look goes once the new one is whole over it.
  $effect(() => {
    if (looks.under === null) return;
    const timer = setTimeout(() => (looks = { ...looks, under: null }), looks.fadeMs);
    return () => clearTimeout(timer);
  });
  const layers = $derived(looks.under === null ? [looks.shown] : [looks.under, looks.shown]);
</script>

<div
  class="backdrop"
  style:background={BACKDROP.fallback}
  data-backdrop-veil={veil}
  data-backdrop-look={look}
  aria-hidden="true"
  bind:clientWidth={width}
  bind:clientHeight={height}
>
  {#each layers as name (name)}
    {@const drawn = BACKDROP_LOOKS[name]}
    <div class="backdrop__look" class:is-entering={looks.under !== null && name === looks.shown} style:--fade-ms="{looks.fadeMs}ms">
      {#if ready && src}
        <img class="backdrop__art" {src} alt="" style:filter={backdropFilter(drawn)} style:transform="scale({drawn.scale})" />
        <div class="backdrop__layer" style:background="rgba(0,0,0,{veilOf(name)})"></div>
      {/if}
      <div class="backdrop__layer" style:background={veilGradient(drawn)}></div>
    </div>
  {/each}
</div>

<style>
  .backdrop {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }
  .backdrop__look,
  .backdrop__art,
  .backdrop__layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .backdrop__look {
    overflow: hidden;
  }
  .backdrop__look.is-entering {
    animation: backdrop-in var(--fade-ms) ease-out both;
  }
  .backdrop__art {
    object-fit: cover;
  }
  @keyframes backdrop-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .backdrop__look.is-entering {
      animation: none;
    }
  }
</style>
