<!-- Origem: lyric-overlay-plus 5fa935bc:src/lib/FloatingPanel.svelte (fundo compartilhado do painel, inventário 7.1) -->
<script lang="ts">
  import type { Snippet } from "svelte";

  /**
   * `background`: the surface's own ground, in place of the substrate, under everything the window
   * draws (the idle screen's brand gradient stays under the bar's search when it opens over it).
   * `inert`: something is over it all.
   */
  let { children, background = undefined, inert = false }: { children: Snippet; background?: string; inert?: boolean } = $props();
</script>

<!-- The window stays transparent for its rounded corners and attached mode.
     The floating shell owns the readable substrate, including before playback. -->
<div class="floating-panel window-shape" style:background {inert} data-tauri-drag-region>
  {@render children()}
</div>

<style>
  .floating-panel {
    position: relative;
    width: 100%;
    height: 100%;
    /* The rounded edge, its own layer and its clip: `.window-shape` (tokens.css). No rim: the drawings
       have none (lote 1, frame 4: the idle body runs to the edge). */
    background: var(--surface-base);
  }
</style>
