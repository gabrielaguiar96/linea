<!-- Origem: lyric-overlay-plus 5fa935bc:src/lib/FloatingPanel.svelte (fundo compartilhado do painel, inventário 7.1) -->
<script lang="ts">
  import type { Snippet } from "svelte";

  let { children }: { children: Snippet } = $props();
</script>

<!-- The window stays transparent for its rounded corners and attached mode.
     The floating shell owns the readable substrate, including before playback. -->
<div class="floating-panel" data-tauri-drag-region>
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
  }
</style>
