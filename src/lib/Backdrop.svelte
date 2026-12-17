<script lang="ts">
  import { BACKDROP, BACKDROP_LOOKS, type BackdropLookName, backdropFilter, veilGradient } from "./look";
  import { type Stamp, stamped } from "./stamp";
  import { type LookCells, blurInCells, lookCells, lookVeil } from "./veil";

  /**
   * The window's one background, edge to edge: the cover (on YouTube, the video's thumbnail) drawn by its
   * `look` (`BACKDROP_LOOKS`), enlarged past its edges, under the look's black gradient, plus the extra
   * black the cover's brightest cell needs (`veilFor`, on the look's grid blurred as this window's size
   * draws it, `blurInCells`) so white text keeps its floors anywhere on it.
   * - `blurred` (every surface but the column): blurred, saturated and darkened, under 10% to 30% of black.
   * - `sharp` (the column, owner 2026-12-17): the cover nearly sharp and darkened, under a gradient that
   *   strengthens toward the bottom block.
   *
   * The cells come from the one cover reader, on both looks' grids at once when the cover loads
   * (`lookCells`), stamped with the cover they were read for: the veil shown is always this cover's, on
   * this look's grid (`lookVeil`), never the last track's nor the other look's, and a resize across the
   * column's width switches to the other look's veil at once (its grid is already read). With no cover, or
   * before this one is read, the flat fallback with the gradient shows instead, never a black slab and never
   * the previous cover. A cover that cannot be read is shown with the darkest veil, which passes on any cover.
   * It takes no pointer, so it is never what a press lands on and carries no drag mark: the containers
   * above it (`data-tauri-drag-region` on the window's empty areas) are what drag the window.
   *
   * `cellsRead` (bindable, for the YouTube mode's `data-player-backdrop`): this very `src` was read, on a grid at least; a read that failed is not.
   */
  let {
    src,
    aspect,
    look = "blurred",
    cellsRead = $bindable(false),
  }: { src: string | null; aspect: "square" | "16:9"; look?: BackdropLookName; cellsRead?: boolean } = $props();

  /** The cells read for a cover on both looks' grids; a grid's cells `null` when it could not be read. The look is not read here: a change of look reads nothing. */
  let read = $state<Stamp<LookCells>>(null);
  let width = $state(0);
  let height = $state(0);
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
  const drawn = $derived(BACKDROP_LOOKS[look]);
  /** This look's veil for these cells at this size; a grid that could not be read gets the darkest. */
  const veil = $derived(lookVeil(read, src, look, blurInCells(width, height, aspect, drawn)));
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
  {#if ready && src}
    <img class="backdrop__art" {src} alt="" style:filter={backdropFilter(drawn)} style:transform="scale({drawn.scale})" />
    <div class="backdrop__layer" style:background="rgba(0,0,0,{veil})"></div>
  {/if}
  <div class="backdrop__layer" style:background={veilGradient(drawn)}></div>
</div>

<style>
  .backdrop {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }
  .backdrop__art,
  .backdrop__layer {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .backdrop__art {
    object-fit: cover;
  }
</style>
