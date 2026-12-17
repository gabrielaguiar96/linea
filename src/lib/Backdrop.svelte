<script lang="ts">
  import { BACKDROP } from "./look";
  import { type Stamp, stamped } from "./stamp";
  import type { RGB } from "./contrast";
  import { blurInCells, coverCells, veilFor, veilShown } from "./veil";

  /**
   * The window's one background, edge to edge: the cover (on YouTube, the video's thumbnail) blurred,
   * saturated, darkened and enlarged past its edges, under a black veil from 10% at the top to 30% at the
   * bottom, plus the extra black the cover's brightest cell needs (`veilFor`, on the cells blurred as
   * this window's size draws them, `blurInCells`) so white text keeps its floors anywhere on it.
   *
   * The cells come from the one cover reader (`coverCells`), stamped with the cover they were read for:
   * the veil shown is always this cover's (`veilShown`), never the last track's. With no cover, or before
   * this one is read, the flat fallback with the gradient shows instead, never a black slab and never the
   * previous cover. A cover that cannot be read is shown with the darkest veil, which passes on any cover.
   * It takes no pointer, so it is never what a press lands on and carries no drag mark: the containers
   * above it (`data-tauri-drag-region` on the window's empty areas) are what drag the window.
   *
   * `cellsRead` (bindable, for the YouTube mode's `data-player-backdrop`): this very `src` was read.
   */
  let {
    src,
    aspect,
    cellsRead = $bindable(false),
  }: { src: string | null; aspect: "square" | "16:9"; cellsRead?: boolean } = $props();

  /** The cells read for a cover; `null` in the value when it could not be read. */
  let read = $state<Stamp<RGB[] | null>>(null);
  let width = $state(0);
  let height = $state(0);
  $effect(() => {
    const cover = src;
    if (cover === null) return;
    let cancelled = false;
    void coverCells(cover, aspect).then((cells) => {
      if (cancelled) return;
      read = { key: cover, value: cells === null ? null : cells.value };
    });
    return () => {
      cancelled = true;
    };
  });
  $effect(() => {
    cellsRead = stamped(read, src) !== null;
  });
  /** The cover is shown once it was read for this very `src`. */
  const ready = $derived(read !== null && read.key === src);
  /** The veil for these cells at this size: a cover that could not be read gets the darkest. */
  const veilRead = $derived.by((): Stamp<number> => {
    if (read === null) return null;
    const cells = read.value;
    return { key: read.key, value: cells === null ? BACKDROP.maxExtra : veilFor(cells, blurInCells(width, height, aspect)) };
  });
  const veil = $derived(veilShown(veilRead, src));
  const filter = `blur(${BACKDROP.blurPx}px) saturate(${BACKDROP.saturate}) brightness(${BACKDROP.brightness})`;
</script>

<div class="backdrop" style:background={BACKDROP.fallback} data-backdrop-veil={veil} aria-hidden="true" bind:clientWidth={width} bind:clientHeight={height}>
  {#if ready && src}
    <img class="backdrop__art" {src} alt="" style:filter style:transform="scale({BACKDROP.scale})" />
    <div class="backdrop__layer" style:background="rgba(0,0,0,{veil})"></div>
  {/if}
  <div
    class="backdrop__layer"
    style:background="linear-gradient(to bottom, rgba(0,0,0,{BACKDROP.veilTop}), rgba(0,0,0,{BACKDROP.veilBottom}))"
  ></div>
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
