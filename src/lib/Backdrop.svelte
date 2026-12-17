<script lang="ts">
  import { BACKDROP, BACKDROP_LOOKS, type BackdropLookName, backdropFilter, veilGradient } from "./look";
  import { type Stamp, stamped } from "./stamp";
  import type { RGB } from "./contrast";
  import { blurInCells, coverCells, veilFor, veilShown } from "./veil";

  /**
   * The window's one background, edge to edge: the cover (on YouTube, the video's thumbnail) drawn by its
   * `look` (`BACKDROP_LOOKS`), enlarged past its edges, under the look's black gradient, plus the extra
   * black the cover's brightest cell needs (`veilFor`, on the look's grid blurred as this window's size
   * draws it, `blurInCells`) so white text keeps its floors anywhere on it.
   * - `blurred` (every surface but the column): blurred, saturated and darkened, under 10% to 30% of black.
   * - `sharp` (the column, owner 2026-12-17): the cover nearly sharp and darkened, under a gradient that
   *   strengthens toward the bottom block.
   *
   * The cells come from the one cover reader (`coverCells`), stamped with the cover they were read for:
   * the veil shown is always this cover's, read on this look's grid (`veilShown`), never the last track's
   * nor the other look's. With no cover, or before this one is read, the flat fallback with the gradient
   * shows instead, never a black slab and never the previous cover. A cover that cannot be read is shown
   * with the darkest veil, which passes on any cover; so is one whose cells for a new look (a resize
   * across the column's width) are still being read, for that moment.
   * It takes no pointer, so it is never what a press lands on and carries no drag mark: the containers
   * above it (`data-tauri-drag-region` on the window's empty areas) are what drag the window.
   *
   * `cellsRead` (bindable, for the YouTube mode's `data-player-backdrop`): this very `src` was read, on either grid; a read that failed is not.
   */
  let {
    src,
    aspect,
    look = "blurred",
    cellsRead = $bindable(false),
  }: { src: string | null; aspect: "square" | "16:9"; look?: BackdropLookName; cellsRead?: boolean } = $props();

  /** The cells read for a cover, with the look whose grid they are on; `null` cells when it could not be read. */
  let read = $state<Stamp<{ look: BackdropLookName; cells: RGB[] | null }>>(null);
  let width = $state(0);
  let height = $state(0);
  $effect(() => {
    const cover = src;
    const wanted = look;
    if (cover === null) return;
    let cancelled = false;
    void coverCells(cover, aspect, BACKDROP_LOOKS[wanted].cols).then((cells) => {
      if (cancelled) return;
      read = { key: cover, value: { look: wanted, cells: cells === null ? null : cells.value } };
    });
    return () => {
      cancelled = true;
    };
  });
  $effect(() => {
    cellsRead = (stamped(read, src)?.cells ?? null) !== null;
  });
  /** The cover is shown once it was read for this very `src`, on either grid. */
  const ready = $derived(read !== null && read.key === src);
  const drawn = $derived(BACKDROP_LOOKS[look]);
  /** The veil for these cells at this size, only when they are on this look's grid: a cover that could not be read gets the darkest. */
  const veilRead = $derived.by((): Stamp<number> => {
    if (read === null || read.value.look !== look) return null;
    const cells = read.value.cells;
    return { key: read.key, value: cells === null ? BACKDROP.maxExtra : veilFor(cells, blurInCells(width, height, aspect, drawn), drawn) };
  });
  const veil = $derived(veilShown(veilRead, src));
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
