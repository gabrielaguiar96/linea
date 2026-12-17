<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (o cantinho: título, artista e o transporte, sempre à vista; agora com a barra de progresso, no bloco de baixo, e sem a miniatura da capa, que é o fundo da coluna desde 2026-12-17) -->
<script lang="ts">
  import { BOTTOM_BLOCK, COLUMN_BLOCK } from "./look";
  import ProgressBar from "./ProgressBar.svelte";
  import Transport from "./Transport.svelte";

  /**
   * The column's block at the bottom of the window, always shown (owner, 2026-12-16): the track row (the
   * title and the artist, at the margin), the progress with its times, and the transport. No thumbnail:
   * the cover is the column's background (owner, 2026-12-17), and the dark end of that background's
   * gradient is what parts the block from the lyrics (`SHARP_BACKDROP`), with nothing of the block's own
   * behind it. The block is the 20/20/18 optical group (`data-optic="bottom-block"`). It sits at the bottom
   * of its positioned parent.
   */
  let {
    title,
    artist,
    positionMs,
    durationMs,
    isPlaying,
    onPlayPause,
    onPrevious,
    onNext,
    onSeek = undefined,
    skipDisabled = false,
  }: {
    title: string;
    artist: string;
    positionMs: number;
    durationMs: number;
    isPlaying: boolean;
    onPlayPause: () => void;
    onPrevious: () => void;
    onNext: () => void;
    onSeek?: (fraction: number) => void;
    /** `isNavigatingTrack`: the skips lock and dim, never hide (R7). */
    skipDisabled?: boolean;
  } = $props();

  const b = BOTTOM_BLOCK;
  const c = COLUMN_BLOCK;
</script>

<div class="npb" data-tauri-drag-region>
  <div class="npb__block" style:margin="0 {b.marginX}px {b.marginBottom}px" data-optic="bottom-block" data-tauri-drag-region>
    <div class="npb__track" style:height="{b.row}px" data-tauri-drag-region>
      <div class="npb__meta" data-tauri-drag-region>
        <span
          class="npb__title"
          style:font-size="{c.titlePx}px"
          style:font-weight={c.titleWeight}
          style:line-height={c.lineHeight}
          data-contrast="meta"
          data-content
          data-tauri-drag-region>{title}</span
        >
        {#if artist}
          <span
            class="npb__artist"
            style:font-size="{c.artistPx}px"
            style:line-height={c.lineHeight}
            style:color="rgba(255,255,255,{c.artistAlpha})"
            data-contrast="meta"
            data-content
            data-tauri-drag-region>{artist}</span
          >
        {/if}
      </div>
    </div>
    <div style:margin-top="{b.rowGap}px">
      <ProgressBar {positionMs} {durationMs} {onSeek} look={c.progress} />
    </div>
    <div class="npb__transport" style:margin-top="{b.transportGap}px" style:height="{b.transportRow}px" data-tauri-drag-region>
      <Transport {isPlaying} size="regular" {onPrevious} {onPlayPause} {onNext} {skipDisabled} />
    </div>
  </div>
</div>

<style>
  .npb {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
  }
  .npb__block {
    position: relative;
    display: flex;
    flex-direction: column;
  }
  .npb__track {
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .npb__meta {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .npb__title,
  .npb__artist {
    overflow: hidden;
    color: #fff;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .npb__transport {
    display: flex;
    justify-content: center;
  }
  .npb__transport > :global(.transport) {
    height: 100%;
  }
</style>
