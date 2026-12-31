<script module lang="ts">
  /** The image of each blurred picture, once decoded: while it is kept, an element given its `src` has it in that same turn. */
  const images = new WeakMap<Blurred, HTMLImageElement>();
</script>

<script lang="ts">
  import { type Blurred, type CoverPicture, blurredOnce } from "./blurred";
  import { BACKDROP, BACKDROP_LOOKS, type BackdropLookName, backdropFilter, veilGradient } from "./look";
  import { type Stamp, stamped } from "./stamp";
  import { type LookCells, blurInCells, coverPicture, lookCells, lookTone, lookVeil } from "./veil";

  /**
   * The window's one background, edge to edge: the cover (on YouTube, the video's thumbnail) drawn by its
   * `look` (`BACKDROP_LOOKS`), enlarged past its edges, under the look's black gradient, plus the extra
   * black the cover's brightest cell needs (`veilFor`, on the look's grid blurred as this window's size
   * draws the picture read, at its own shape, `blurInCells`) so white text keeps its floors anywhere on it.
   * - `blurred` (every surface but the column): blurred, saturated and darkened, with the cover's own colour
   *   mixed over it (`lookTone`, a layer in the `color` blend mode, so its white and grey parts take that
   *   colour; none on a cover with no colour), under 10% to 30% of black.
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
   * The blur is a picture made once for the cover and the window's size (`blurredOnce`), never the page's own filter, which
   * it would work out again at every change of anything over it (without a graphics card, most of what the window cost). A
   * canvas shows it in the turn that makes it, and an image of the same pixels takes its place once decoded, some
   * milliseconds later: Windows, with no graphics card, stretches a canvas anew at each frame of a change of form, and lost
   * a frame in five for it. The
   * page's filter draws the sharp look, whose blur is next to nothing, and a cover no canvas can read.
   *
   * A change of look is direct: on the way between two forms the cover itself is over it (`Playing`), and a border dragged
   * past the limit changes form at once. The root says the look (`data-backdrop-look`) and its veil (`data-backdrop-veil`).
   *
   * It takes no pointer, so it is never what a press lands on and carries no drag mark: the containers
   * above it (`data-tauri-drag-region` on the window's empty areas) are what drag the window.
   *
   * `cellsRead` (bindable, for the YouTube mode's `data-player-backdrop`): this very `src` was read, on a grid at least; a read that failed is not.
   * `covered`: the cover itself is over all of this, sharp: what is under it is the blurred look's picture, there already
   * for the change to it, and never a second sharp one, which nobody sees.
   * `settled` (bindable, for the Home's passage from one cover to the next): this very `src` is shown, read or not.
   */
  let {
    src,
    aspect,
    look = "blurred",
    covered = false,
    cellsRead = $bindable(false),
    settled = $bindable(false),
  }: { src: string | null; aspect: "square" | "16:9"; look?: BackdropLookName; covered?: boolean; cellsRead?: boolean; settled?: boolean } = $props();

  /** The cells read for a cover; a grid's cells `null` when it could not be read. The look is not read here: a change of look reads nothing. */
  let read = $state.raw<Stamp<LookCells>>(null);
  /** The same cover, to be blurred; `null` when it could not be read. It comes with the cells, never before nor after. */
  let picture = $state.raw<CoverPicture | null>(null);
  let width = $state(0);
  let height = $state(0);
  // The read depends on the cover and its aspect only (`Backdrop.test.ts` holds it to that).
  $effect(() => {
    const cover = src;
    if (cover === null) return;
    let cancelled = false;
    void Promise.all([lookCells(cover, aspect), coverPicture(cover)]).then(([cells, whole]) => {
      if (!cancelled) [read, picture] = [cells, whole];
    });
    return () => {
      cancelled = true;
    };
  });
  $effect(() => {
    cellsRead = Object.values(stamped(read, src)?.grids ?? {}).some((cells) => cells !== null);
  });
  /** The cover is shown once it was read for this very `src`. */
  const ready = $derived(read !== null && read.key === src);
  $effect(() => {
    settled = ready;
  });
  /** The look's veil for these cells at this size; a grid that could not be read gets the darkest. */
  const veil = $derived(lookVeil(read, src, look, blurInCells(width, height, stamped(read, src)?.picture ?? null, aspect, BACKDROP_LOOKS[look])));
  /** The cover's own colour, as CSS: the blurred look's, the only one with a colour (`tone`). */
  const tone = $derived(lookTone(read, src, "blurred"));
  const toneCss = $derived(tone && `rgb(${[tone.r, tone.g, tone.b].map((channel) => Math.round(channel * 255)).join(" ")})`);

  const drawn = $derived(BACKDROP_LOOKS[look]);
  const blurred = $derived(ready && (look === "blurred" || covered) && picture !== null && width > 0 && height > 0 ? blurredOnce(picture, width, height, BACKDROP) : null);
  /** The last one whose image came while it was shown (`images` tells the page nothing by itself). */
  let decoded = $state.raw<Blurred | null>(null);
  const image = $derived(blurred && (blurred === decoded || images.has(blurred)) ? images.get(blurred)!.src : null);
  /** Drawn in the turn that gives it, before the page is; and its image asked for. One that does not come leaves the canvas. */
  const put = (picture: Blurred) => (canvas: HTMLCanvasElement) => {
    [canvas.width, canvas.height] = [picture.cols, picture.rows];
    canvas.getContext("2d", { willReadFrequently: true })?.putImageData(new ImageData(picture.data, picture.cols, picture.rows), 0, 0);
    const own = new Image();
    own.src = canvas.toDataURL();
    own.decode().then(
      () => {
        images.set(picture, own);
        decoded = picture;
      },
      () => {},
    );
  };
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
  <div class="backdrop__look">
    {#if ready && src}
      {#if image}
        <img class="backdrop__art" src={image} alt="" decoding="sync" style:transform="scale({BACKDROP.scale})" />
      {:else if blurred}
        <canvas class="backdrop__art" style:transform="scale({BACKDROP.scale})" {@attach put(blurred)}></canvas>
      {:else}
        <img class="backdrop__art" {src} alt="" style:filter={backdropFilter(drawn)} style:transform="scale({drawn.scale})" />
      {/if}
      {#if toneCss && drawn.tone > 0}
        <div class="backdrop__layer backdrop__tone" data-backdrop-tone style:background={toneCss} style:opacity={drawn.tone}></div>
      {/if}
      <div class="backdrop__layer" style:background="rgba(0,0,0,{veil})"></div>
    {/if}
    <div class="backdrop__layer" style:background={veilGradient(drawn)}></div>
  </div>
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
  /* Its own blending context: the colour is mixed with the cover only, not with what is under it. */
  .backdrop__look {
    overflow: hidden;
    isolation: isolate;
  }
  .backdrop__tone {
    mix-blend-mode: color;
  }
  .backdrop__art {
    object-fit: cover;
  }
</style>
