<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (o selo `.ptc__approx` de "tempo aproximado", saído para um componente: o mesmo selo, no mesmo lugar, para a janela comum e o modo YouTube) -->
<script lang="ts">
  /**
   * The small pill over the lyrics: the old "approximate timing" pill (`.ptc__approx`), which also
   * tells what the audio sync is doing (`syncPill`). One look and one place for every surface that
   * shows lyrics: centred at the top of the lyrics' rectangle, in the band (`SYNC_PILL_CLEARANCE`)
   * the lines' scroller starts below while it shows, so it never covers a line, and never catching
   * a click. The parent is the rectangle and is positioned.
   */
  let { text, sync = false }: { text: string; /** A sync status (the e2e reads it by `data-sync-status`). */ sync?: boolean } = $props();
</script>

<span class="pill" data-sync-status={sync ? "" : undefined}>{text}</span>

<style>
  .pill {
    position: absolute;
    top: 10px;
    left: 50%;
    z-index: 2;
    transform: translateX(-50%);
    padding: 5px 10px;
    border-radius: 999px;
    background: rgba(0, 0, 0, 0.28);
    color: rgba(255, 255, 255, 0.55);
    font-size: 11px;
    font-weight: 500;
    white-space: nowrap;
    pointer-events: none;
  }
</style>
