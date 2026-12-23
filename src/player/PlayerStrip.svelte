<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/PlayingTwoCol.svelte (o "cantinho": título, artista e anterior · tocar · próxima; aqui numa faixa própria sob o vídeo, nunca sobre ele, o artista vira o canal ou o recado do player, e no redesenho a linha de informação leva o transporte compacto e, embaixo, o progresso que só mostra) -->
<script lang="ts">
  import { BOTTOM_BLOCK, PROGRESS, STRIP_ALERT, WIDE_COVER } from "../lib/look";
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
   * - `stack`, in a window taller than its content that cannot change (spec 10.1): side by side's meta
   *   (title 17, artist 15), the progress and, centred under it, the regular transport, all times `scale`.
   *   The note takes the artist's line there too, no smaller than it.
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
    shape = "row",
    scale = 1,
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
    /** `playerLayout().stripShape` and `.scale`. */
    shape?: "row" | "stack";
    scale?: number;
    onPlayPause: () => void;
    onPrevious: () => void;
    onNext: () => void;
  } = $props();

  const b = BOTTOM_BLOCK;
  const stack = $derived(shape === "stack");
  const titlePx = $derived(stack ? WIDE_COVER.titlePx * scale : b.titlePx);
  const detailPx = $derived(stack ? WIDE_COVER.artistPx * scale : b.artistPx);
  const alertPx = $derived(stack ? detailPx : STRIP_ALERT.px);
</script>

{#snippet meta()}
    <div class="strip__meta" style:gap="{stack ? WIDE_COVER.artistGap * scale : 2}px" data-tauri-drag-region>
      <span
        class="strip__title"
        style:font-size="{titlePx}px"
        style:font-weight={b.titleWeight}
        data-contrast="meta"
        data-content
        data-tauri-drag-region>{title}</span
      >
      {#if note}
        <span
          class="strip__detail strip__detail--note"
          style:font-size="{note.alert ? alertPx : detailPx}px"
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
          style:font-size="{detailPx}px"
          style:color="rgba(255,255,255,{b.artistAlpha})"
          data-contrast="meta"
          data-content
          data-tauri-drag-region>{detail}</span
        >
      {:else if stack}
        <!-- No channel: its line stays, so the progress does not move. -->
        <span class="strip__detail" style:font-size="{detailPx}px" aria-hidden="true" data-tauri-drag-region>&nbsp;</span>
      {/if}
    </div>
{/snippet}

{#if stack}
  <div class="strip" data-strip-shape="stack" data-tauri-drag-region>
    {@render meta()}
    <div style:margin-top="{WIDE_COVER.progressGap * scale}px" data-tauri-drag-region>
      <ProgressBar {positionMs} {durationMs} {scale} height={PROGRESS.height * scale} />
    </div>
    <div class="strip__transport" style:margin-top="{b.transportGap * scale}px" style:height="{b.transportRow * scale}px" data-tauri-drag-region>
      <Transport {isPlaying} size="regular" {scale} {onPrevious} {onPlayPause} {onNext} />
    </div>
  </div>
{:else}
  <div class="strip" data-strip-shape="row" data-tauri-drag-region>
    <div class="strip__line" data-tauri-drag-region>
      {@render meta()}
      <Transport {isPlaying} size="compact" {onPrevious} {onPlayPause} {onNext} />
    </div>
    <div class="strip__progress" data-tauri-drag-region>
      <ProgressBar {positionMs} {durationMs} />
    </div>
  </div>
{/if}

<style>
  /* A row, 72 px: the 44 px info line and the 28 px progress with its times under it. */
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
  .strip__line > .strip__meta {
    flex: 1;
  }
  .strip__transport {
    display: flex;
    flex: none;
    justify-content: center;
  }
  .strip__transport > :global(.transport) {
    height: 100%;
  }
  .strip__meta {
    display: flex;
    flex: none;
    flex-direction: column;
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
