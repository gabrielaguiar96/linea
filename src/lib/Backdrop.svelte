<script lang="ts">
  import { untrack } from "svelte";
  import { BACKDROP, BACKDROP_LOOKS, type BackdropLookName, type LookFade, type LookSwitch, backdropFilter, switchLook, veilGradient } from "./look";
  import { type Stamp, stamped } from "./stamp";
  import { type LookCells, blurInCells, lookCells, lookTone, lookVeil } from "./veil";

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
   * A change of look cross-fades (`switchMs`, the window's layout switch, spec 5.2(3)): the new look's
   * layer fades in over the old one, which stays whole under it until the fade ends, so the window never
   * shows the fallback between them. A change back while it runs reverses it from the mix on screen
   * (`switchLook`). Never on the first look the window settles on (`switchMs` is 0 until then, and a change
   * made before the fade was on is instant), and never with `prefers-reduced-motion`. The root says the
   * look asked for (`data-backdrop-look`) and its veil (`data-backdrop-veil`), whatever is still fading;
   * each layer says its look (`data-look`).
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
    cellsRead = Object.values(stamped(read, src)?.grids ?? {}).some((cells) => cells !== null);
  });
  /** The cover is shown once it was read for this very `src`. */
  const ready = $derived(read !== null && read.key === src);
  /** A look's veil for these cells at this size; a grid that could not be read gets the darkest. */
  const veilOf = (name: BackdropLookName) => lookVeil(read, src, name, blurInCells(width, height, stamped(read, src)?.picture ?? null, aspect, BACKDROP_LOOKS[name]));
  const veil = $derived(veilOf(look));
  /** The cover's own colour, as CSS: the blurred look's, the only one with a colour (`tone`). */
  const tone = $derived(lookTone(read, src, "blurred"));
  const toneCss = $derived(tone && `rgb(${[tone.r, tone.g, tone.b].map((channel) => Math.round(channel * 255)).join(" ")})`);

  /** The look asked for and the fade running, if any (`switchLook`). Raw: it only changes whole. */
  let looks = $state.raw<LookSwitch>({ shown: untrack(() => look), fade: null, armed: false });
  /** Each drawn layer by look: a change back mid-fade reads the top one's opacity, the mix on screen. */
  const layerOf: Partial<Record<BackdropLookName, HTMLElement | null>> = {};
  const reducedMotion = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  $effect(() => {
    const next = look;
    const ms = switchMs;
    untrack(() => {
      const top = looks.fade === null ? null : layerOf[looks.fade.top];
      const opacity = top ? Number(getComputedStyle(top).opacity) : 0;
      const after = switchLook(looks, next, ms, reducedMotion(), opacity);
      if (after !== looks) looks = after;
    });
  });
  // The fade ends by the clock, never by an animation event, which a hidden window never fires: then only
  // the look asked for is drawn.
  // (`running`: a derived, so a change of `armed` alone never restarts the clock.)
  const running = $derived(looks.fade);
  $effect(() => {
    const fade = running;
    if (fade === null) return;
    const timer = setTimeout(() => (looks = { ...looks, fade: null }), fade.ms);
    return () => clearTimeout(timer);
  });
  const layers = $derived(looks.fade === null ? [looks.shown] : [looks.fade.bottom, looks.fade.top]);
  /** The fade of the layer drawn as `name`: the top one's while a fade runs; none for the one whole under it. */
  const fadeOf = (name: BackdropLookName): LookFade | null => (looks.fade !== null && looks.fade.top === name ? looks.fade : null);

  /**
   * Runs a layer's fade (Web Animations), from its `from` to its `to`: a new fade on the same layer (a change
   * back) cancels the old one and starts where the mix is, so nothing snaps.
   */
  function fading(node: HTMLElement, fade: LookFade | null) {
    let shown: LookFade | null = null;
    let animation: Animation | null = null;
    // Svelte calls `update` again on any change of `looks`: only a new fade restarts the animation.
    const run = (next: LookFade | null) => {
      if (next === shown) return;
      shown = next;
      animation?.cancel();
      animation = next === null ? null : node.animate([{ opacity: next.from }, { opacity: next.to }], { duration: next.ms, easing: "ease-out", fill: "forwards" });
    };
    run(fade);
    return { update: run, destroy: () => animation?.cancel() };
  }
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
    <div class="backdrop__look" data-look={name} bind:this={layerOf[name]} style:opacity={fadeOf(name)?.from} use:fading={fadeOf(name)}>
      {#if ready && src}
        <img class="backdrop__art" {src} alt="" style:filter={backdropFilter(drawn)} style:transform="scale({drawn.scale})" />
        {#if toneCss && drawn.tone > 0}
          <div class="backdrop__layer backdrop__tone" data-backdrop-tone style:background={toneCss} style:opacity={drawn.tone}></div>
        {/if}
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
  /* Its own blending context: the colour is mixed with this look's cover only, not with a look under it. */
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
