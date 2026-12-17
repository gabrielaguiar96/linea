<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (o selo `.ptc__approx` de "tempo aproximado", saído para um componente: o mesmo selo, no mesmo lugar, para a janela comum e o modo YouTube) -->
<script lang="ts">
  import Icon from "./Icon.svelte";
  import { PILL } from "./look";

  /**
   * The small pill over the lyrics: the old "approximate timing" pill (`.ptc__approx`), which also tells
   * what the audio sync is doing (`syncPill`). One look and one place for every surface that shows lyrics:
   * a 26 px pill at the start of the lyrics (`left`, their own inset), in the band reserved above them
   * (`SYNC_PILL_BAND`), so it never covers a line and the lines never jump when it comes or goes. A ring
   * spins before the text while a sync works; a check shows once it is done. Never catches a click. The
   * parent is the lyrics' rectangle and is positioned.
   */
  let {
    text,
    kind = "plain",
    left,
    right = left,
    sync = false,
  }: {
    text: string;
    kind?: "working" | "done" | "plain";
    /** Where the lyrics start, so the pill lines up with them. */
    left: number;
    /** Where the lyrics end: the pill is never wider than the room between. */
    right?: number;
    /** A sync status (the e2e reads it by `data-sync-status`). */
    sync?: boolean;
  } = $props();
</script>

<span
  class="pill"
  style:top="{PILL.top}px"
  style:inset-inline-start="{left}px"
  style:max-width="calc(100% - {left + right}px)"
  style:height="{PILL.height}px"
  style:background={PILL.fill}
  style:color={PILL.text}
  style:font-size="{PILL.textPx}px"
  style:font-weight={PILL.weight}
  data-sync-status={sync ? "" : undefined}
>
  {#if kind === "working"}
    <span class="pill__ring" aria-hidden="true"></span>
  {:else if kind === "done"}
    <Icon name="check" size={12} />
  {/if}
  <span class="pill__text" data-contrast="meta">{text}</span>
</span>

<style>
  .pill {
    position: absolute;
    z-index: 2;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    box-sizing: border-box;
    padding: 0 10px;
    border-radius: 999px;
    white-space: nowrap;
    pointer-events: none;
  }
  .pill__text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pill__ring {
    flex: none;
    width: 12px;
    height: 12px;
    box-sizing: border-box;
    border: 1.5px solid rgba(255, 255, 255, 0.3);
    border-top-color: rgba(255, 255, 255, 0.9);
    border-radius: 50%;
    animation: pill-spin 0.9s linear infinite;
  }
  @keyframes pill-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pill__ring {
      animation: none;
    }
  }
</style>
