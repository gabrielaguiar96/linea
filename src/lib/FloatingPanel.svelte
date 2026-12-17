<!-- Origem: lyric-overlay-plus 5fa935bc:src/lib/FloatingPanel.svelte (fundo compartilhado do painel, inventário 7.1) -->
<script lang="ts">
  import type { Snippet } from "svelte";

  /**
   * `background`: the surface's own ground, in place of the substrate, under everything the window
   * draws (the idle screen's brand gradient stays under the bar's search when it opens over it).
   */
  let { children, background = undefined }: { children: Snippet; background?: string } = $props();
</script>

<!-- The window stays transparent for its rounded corners and attached mode.
     The floating shell owns the readable substrate, including before playback. -->
<div class="floating-panel" style:background data-tauri-drag-region>
  {@render children()}
</div>

<style>
  .floating-panel {
    position: relative;
    width: 100%;
    height: 100%;
    border-radius: var(--panel-radius);
    overflow: hidden;
    background: var(--surface-base);
    box-shadow: inset 0 0 0 1px var(--surface-border);
    /* The window is transparent, so the panel's corners are the only thing that rounds it. In macOS's
       WKWebView, the panel painted into the page's own layer kept, after the window shrank while the
       surface stayed the same (600 × 600 to the column's 380 × 600, or to the mini-player's 320 × 590),
       the old opaque pixels outside its new corners: WebKit repainted the panel inside its rounded
       edge, never the transparent corners the old, larger frame had painted. The CI captures showed
       them square on the right and bottom, the edges that moved (`panelShape.test.ts`).
       Its own compositing layer (`translateZ(0)`) takes the panel's pixels off the page's layer, and a
       backing that changes size is drawn again whole. The `clip-path` is the same rounded edge,
       applied when the layers are composited (a mask on that layer), so nothing inside it, a
       composited descendant included, ever shows past a corner. */
    transform: translateZ(0);
    clip-path: inset(0 round var(--panel-radius));
  }
</style>
