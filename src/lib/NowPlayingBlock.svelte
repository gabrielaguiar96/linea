<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (o cantinho: título, artista e o transporte, sempre à vista; agora com a miniatura da capa e a barra de progresso, no bloco de baixo) -->
<script lang="ts">
  import { BOTTOM_BLOCK } from "./look";
  import ProgressBar from "./ProgressBar.svelte";
  import StrokeIcon from "./StrokeIcon.svelte";
  import Transport from "./Transport.svelte";

  /**
   * The block at the bottom of the window, always shown (owner, 2026-12-16): the track row (the cover's
   * thumbnail, the title and the artist), the progress with its times, and the transport. A 190 px dark
   * gradient behind it, across the whole width, parts it from the lyrics. The block itself is the
   * 20/20/18 optical group (`data-optic="bottom-block"`); the gradient is its sibling, so it never widens
   * the measured box. It sits at the bottom of its positioned parent.
   */
  let {
    title,
    artist,
    cover,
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
    cover: string | null;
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
</script>

<div class="npb" data-tauri-drag-region>
  <div class="npb__scrim" style:height="{b.scrim}px" style:--scrim-alpha={b.scrimAlpha} aria-hidden="true"></div>
  <div class="npb__block" style:margin="0 {b.marginX}px {b.marginBottom}px" data-optic="bottom-block" data-tauri-drag-region>
    <div class="npb__track" style:height="{b.row}px" data-tauri-drag-region>
      <div class="npb__thumb" style:width="{b.thumb}px" style:height="{b.thumb}px" style:border-radius="{b.thumbRadius}px" data-tauri-drag-region>
        {#if cover}
          <img src={cover} alt="" data-tauri-drag-region />
        {:else}
          <StrokeIcon name="note" size={18} />
        {/if}
      </div>
      <div class="npb__meta" data-tauri-drag-region>
        <span
          class="npb__title"
          style:font-size="{b.titlePx}px"
          style:font-weight={b.titleWeight}
          data-contrast="meta"
          data-content
          data-tauri-drag-region>{title}</span
        >
        {#if artist}
          <span
            class="npb__artist"
            style:font-size="{b.artistPx}px"
            style:color="rgba(255,255,255,{b.artistAlpha})"
            data-contrast="meta"
            data-content
            data-tauri-drag-region>{artist}</span
          >
        {/if}
      </div>
    </div>
    <div style:margin-top="{b.rowGap}px">
      <ProgressBar {positionMs} {durationMs} {onSeek} />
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
  /* The dark gradient behind the block, across the window: it parts the block from the lyrics. */
  .npb__scrim {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    background: linear-gradient(to bottom, rgba(0, 0, 0, 0), rgba(0, 0, 0, var(--scrim-alpha)));
    pointer-events: none;
  }
  .npb__block {
    position: relative;
    display: flex;
    flex-direction: column;
  }
  .npb__track {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .npb__thumb {
    display: grid;
    flex: none;
    place-items: center;
    overflow: hidden;
    color: rgba(255, 255, 255, 0.6);
    background: rgba(255, 255, 255, 0.12);
  }
  .npb__thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .npb__meta {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .npb__title,
  .npb__artist {
    overflow: hidden;
    color: #fff;
    line-height: 1.25;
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
