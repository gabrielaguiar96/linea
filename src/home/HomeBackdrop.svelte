<script lang="ts">
  import { untrack } from "svelte";
  import Backdrop from "../lib/Backdrop.svelte";

  /**
   * The Home's background: the window's (`Backdrop`), which passes from a cover to the next one. The next comes over the
   * one there is once it was read, so the bare window is never seen between them, and each keeps its own veil. One passage
   * at a time: what is asked for in the middle of one waits for its end. `waits`: the cover to come is not known yet, and
   * the one there is stays.
   */
  let { src, waits = false }: { src: string | null; waits?: boolean } = $props();

  const PASSAGE_MS = 500;
  type Layer = { id: number; src: string | null };
  let shown = $state.raw<Layer>({ id: 0, src: untrack(() => (waits ? null : src)) });
  let next = $state.raw<Layer | null>(null);
  let last = 0;
  /** The newest one whose cover was read, or could not be: it may be seen. The one under it may be read after it. */
  let settled = $state(0);
  const passes = $derived(next !== null && (next.src === null || settled === next.id));

  $effect(() => {
    if (waits || passes || src === (next ?? shown).src) return;
    next = src === shown.src ? null : { id: ++last, src };
  });
  $effect(() => {
    if (!passes) return;
    const timer = setTimeout(() => ([shown, next] = [next!, null]), matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : PASSAGE_MS);
    return () => clearTimeout(timer);
  });
</script>

{#each next ? [shown, next] : [shown] as layer (layer.id)}
  <div class="layer" class:waits={layer === next && !passes} class:passes={layer === next && passes} style:--passage="{PASSAGE_MS}ms" data-home-backdrop>
    <Backdrop src={layer.src} aspect="square" bind:settled={() => settled === layer.id, (is) => is && (settled = Math.max(settled, layer.id))} />
  </div>
{/each}

<style>
  .layer {
    position: absolute;
    inset: 0;
    pointer-events: none;
    /* On the way here the shelves are drawn smaller, and this fills the window all the same (`App.svelte`). */
    transform: var(--home-fill, none);
    transform-origin: 0 0;
  }
  .waits {
    opacity: 0;
  }
  .passes {
    animation: passes var(--passage) ease-in-out;
  }
  @keyframes passes {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .passes {
      animation: none;
    }
  }
</style>
