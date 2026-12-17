<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/PlayingTwoCol.svelte (o "cantinho": título, artista e anterior · tocar · próxima; aqui numa faixa própria sob o vídeo, nunca sobre ele, o artista vira o canal ou o recado do player, e no redesenho a linha de informação leva o transporte compacto e, embaixo, o progresso que só mostra) -->
<script lang="ts">
  import { BOTTOM_BLOCK, STRIP_ALERT } from "../lib/look";
  import ProgressBar from "../lib/ProgressBar.svelte";
  import Transport from "../lib/Transport.svelte";

  /**
   * The info strip right under the video (`playerLayout().strip`), never over it: the old corner of the
   * playing screen, moved under the video because nothing may sit over it.
   *
   * - The info line: the title (14/650) and, under it, the channel at 13 px white 62%, or the player's
   *   note in its place: loading in the channel's own look, as drawn (lote 2, frame 9, left: grey and
   *   regular); failed or the current item's reason it cannot play as an alert (`STRIP_ALERT`, frame 9,
   *   right: white, bold, the title's size or a little over it); the compact transport on the right. The title starts at the strip's left edge and the
   *   transport ends at its right edge; a long title, channel or note ends in an ellipsis before the
   *   transport.
   * - Under it, the progress, display only (no `onSeek`): a seek here would be a behaviour the spec
   *   does not have.
   *
   * The transport drives Linea's player through the commands the lyrics' transport already uses
   * (`control_media`: the router acts on the source that owns the clock); the button shows what
   * `transportPlaying` says. The strip is a drag area; its buttons are not.
   */
  let {
    title,
    detail,
    note = null,
    isPlaying,
    positionMs,
    durationMs,
    onPlayPause,
    onPrevious,
    onNext,
  }: {
    title: string;
    /** The channel. */
    detail: string | null;
    /** The player's state when it says something: it takes the channel's line; `alert`, in white and bold. */
    note?: { text: string; spinner: boolean; alert: boolean } | null;
    isPlaying: boolean;
    positionMs: number;
    durationMs: number;
    onPlayPause: () => void;
    onPrevious: () => void;
    onNext: () => void;
  } = $props();

  const b = BOTTOM_BLOCK;
</script>

<div class="strip" data-tauri-drag-region>
  <div class="strip__line" data-tauri-drag-region>
    <div class="strip__meta" data-tauri-drag-region>
      <span
        class="strip__title"
        style:font-size="{b.titlePx}px"
        style:font-weight={b.titleWeight}
        data-contrast="meta"
        data-content
        data-tauri-drag-region>{title}</span
      >
      {#if note}
        <span
          class="strip__detail strip__detail--note"
          style:font-size="{note.alert ? STRIP_ALERT.px : b.artistPx}px"
          style:font-weight={note.alert ? STRIP_ALERT.weight : undefined}
          style:color={note.alert ? "#fff" : `rgba(255,255,255,${b.artistAlpha})`}
          data-tauri-drag-region
          data-player-note
          data-note-alert={note.alert ? "" : undefined}
        >
          <!-- Decorative: the text beside it says the player is loading. -->
          {#if note.spinner}<span class="strip__spinner" aria-hidden="true"></span>{/if}
          <span class="strip__note-text" data-contrast="meta" data-tauri-drag-region>{note.text}</span>
        </span>
      {:else if detail}
        <span
          class="strip__detail"
          style:font-size="{b.artistPx}px"
          style:color="rgba(255,255,255,{b.artistAlpha})"
          data-contrast="meta"
          data-content
          data-tauri-drag-region>{detail}</span
        >
      {/if}
    </div>
    <Transport {isPlaying} size="compact" {onPrevious} {onPlayPause} {onNext} />
  </div>
  <div class="strip__progress" data-tauri-drag-region>
    <ProgressBar {positionMs} {durationMs} />
  </div>
</div>

<style>
  /* 72 px: the 44 px info line and the 28 px progress with its times under it. */
  .strip {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
  }
  .strip__line {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;
    height: 44px;
  }
  .strip__meta {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .strip__title,
  .strip__detail,
  .strip__note-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .strip__title {
    color: #fff;
    line-height: 1.25;
  }
  .strip__detail {
    line-height: 1.25;
  }
  .strip__detail--note {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .strip__spinner {
    flex: none;
    width: 11px;
    height: 11px;
    box-sizing: border-box;
    border: 1.5px solid rgba(255, 255, 255, 0.25);
    border-top-color: rgba(255, 255, 255, 0.85);
    border-radius: 50%;
    animation: strip-spin 0.9s linear infinite;
  }
  .strip__progress {
    flex: none;
    height: 28px;
    padding-top: 3px;
    box-sizing: border-box;
  }
  @keyframes strip-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .strip__spinner {
      animation: none;
    }
  }
</style>
