<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/QueueRow.svelte (miniatura de 48 → 128 × 72, a do YouTube; o cartão toca o item; a pílula ↑ ↓ | ✕ fica em todos, também no atual, que só ganha o realce e o selo "Tocando"; o motivo de um item que não toca numa terceira linha) -->
<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { artworkDataUrl } from "../lib/artwork";
  import { QUEUE_ROW, QUEUE_ROW_OPACITY } from "../lib/design";
  import { t } from "../lib/i18n";
  import { THUMB } from "./thumb";

  /**
   * One row of Linea's local queue: the old glass card (`AlbumGlassSurface.rowGlass`), with the
   * YouTube thumbnail at 128 × 72. Pressing the card plays the item (a thumbnail that starts
   * playback is at least 120 × 70, YouTube's rule). Play stays on for an item marked unplayable:
   * playing it on purpose clears the mark and tries again.
   *
   * The ↑ ↓ | ✕ pill is always there (the hover only lights it). The current item is lit and marked
   * "Playing", and keeps its controls: in a local queue it can still be moved or removed.
   */
  let {
    title,
    detail,
    reason,
    thumbnailUrl,
    isCurrent,
    unplayable,
    canMoveUp,
    canMoveDown,
    onPlay,
    onMove,
    onRemove,
  }: {
    title: string;
    detail: string;
    reason: string | null;
    thumbnailUrl: string | null;
    isCurrent: boolean;
    unplayable: boolean;
    canMoveUp: boolean;
    canMoveDown: boolean;
    onPlay: () => void;
    onMove: (up: boolean) => void;
    onRemove: () => void;
  } = $props();

  let hovering = $state(false);
  let thumb = $state<string | null>(null);

  const emphasized = $derived(isCurrent || hovering);
  /** `rowGlass`: `emphasized ? min(1, base + 0.06) : base`. */
  const fill = $derived(emphasized ? Math.min(1, QUEUE_ROW_OPACITY + 0.06) : QUEUE_ROW_OPACITY);
  const strokeTop = $derived(emphasized ? 0.32 : 0.18);

  // Thumbnails as `data:`, in the page's memory only (the command keeps i.ytimg.com off the disk).
  $effect(() => {
    const url = thumbnailUrl;
    let cancelled = false;
    thumb = null;
    void artworkDataUrl(url).then((dataUrl) => {
      if (!cancelled) thumb = dataUrl;
    });
    return () => {
      cancelled = true;
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="row"
  class:is-current={isCurrent}
  class:is-unplayable={unplayable}
  style:gap="{QUEUE_ROW.gap}px"
  style:padding="{QUEUE_ROW.paddingY}px {QUEUE_ROW.paddingX}px"
  style:border-radius="{QUEUE_ROW.cardRadius}px"
  style:--row-fill="rgba(255,255,255,{fill})"
  style:--row-stroke-top="rgba(255,255,255,{strokeTop})"
  style:--row-pad-y="{QUEUE_ROW.paddingY}px"
  style:--row-text-x="{QUEUE_ROW.paddingX + THUMB.width + QUEUE_ROW.gap}px"
  onmouseenter={() => (hovering = true)}
  onmouseleave={() => (hovering = false)}
>
  <button class="row__main" type="button" style:gap="{QUEUE_ROW.gap}px" aria-label="{t('play')}: {title}" data-action="queuePlay" onclick={onPlay}>
    <span class="row__thumb" style:width="{THUMB.width}px" style:height="{THUMB.height}px" style:border-radius="{QUEUE_ROW.thumbRadius}px" data-thumb>
      {#if thumb}<img src={thumb} alt="" />{/if}
    </span>
    <span class="row__text">
      <span class="row__title" style:font-size="{QUEUE_ROW.titleSize}px">{title}</span>
      <span class="row__detail" style:font-size="{QUEUE_ROW.artistSize}px" style:color="rgba(255,255,255,{QUEUE_ROW.artistOpacity})">
        <!-- The old row's "now playing" glyph (the glyph alone, as there; the lit card says it too):
             it opens the line under the title, so a narrow panel never gives the title up for it. -->
        {#if isCurrent}<span class="row__now" role="img" aria-label={t("nowPlayingItem")} title={t("nowPlayingItem")}><Icon name="nowPlaying" size={12} /></span>{/if}
        {detail}
      </span>
      {#if reason}
        <span class="row__reason" style:font-size="{QUEUE_ROW.artistSize}px">{reason}</span>
      {/if}
    </span>
  </button>

  <div class="row__controls" class:is-hovering={hovering} style:color="rgba(255,255,255,{QUEUE_ROW.controlOpacity})" style:--control="{QUEUE_ROW.controlSize}px">
    <button type="button" onclick={() => onMove(true)} disabled={!canMoveUp} aria-label={t("moveUp")} data-action="queueUp">
      <Icon name="moveUp" size={12} />
    </button>
    <button type="button" onclick={() => onMove(false)} disabled={!canMoveDown} aria-label={t("moveDown")} data-action="queueDown">
      <Icon name="moveDown" size={12} />
    </button>
    <span class="row__divider"></span>
    <button type="button" onclick={onRemove} aria-label={t("remove")} data-action="queueRemove">
      <Icon name="removeRow" size={12} />
    </button>
  </div>
</div>

<style>
  /* `AlbumGlassSurface.rowGlass`: glass, the weak white fill and the border that lightens at the top. */
  .row {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    background: var(--row-fill);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    container-type: inline-size;
  }
  .row::before {
    content: "";
    position: absolute;
    inset: 0;
    border: 1px solid transparent;
    border-radius: inherit;
    background: linear-gradient(to bottom, var(--row-stroke-top), rgba(255, 255, 255, 0.05)) border-box;
    mask:
      linear-gradient(#000 0 0) content-box,
      linear-gradient(#000 0 0);
    -webkit-mask:
      linear-gradient(#000 0 0) content-box,
      linear-gradient(#000 0 0);
    mask-composite: exclude;
    -webkit-mask-composite: xor;
    pointer-events: none;
  }

  .row__main {
    display: flex;
    flex: 1;
    align-items: center;
    min-width: 0;
    padding: 0;
    border: 0;
    font-family: inherit;
    color: inherit;
    text-align: left;
    background: none;
    cursor: pointer;
  }

  /* YouTube's rule for a thumbnail that starts playback: at least 120 × 70. Linea uses 128 × 72. */
  .row__thumb {
    flex: none;
    overflow: hidden;
    min-width: 120px;
    min-height: 70px;
    background: rgba(255, 255, 255, 0.08);
  }
  .row__thumb img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .row.is-unplayable .row__thumb,
  .row.is-unplayable .row__title,
  .row.is-unplayable .row__detail {
    opacity: 0.5;
  }

  .row__text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .row__detail,
  .row__reason {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* Two lines, as the search's card: a 320 px panel beside a 128 px thumbnail and the pill. */
  .row__title {
    display: -webkit-box;
    overflow: hidden;
    font-weight: 600;
    color: #fff;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  .row__now {
    display: inline-flex;
    margin-right: 6px;
    color: rgba(255, 255, 255, 0.85);
    vertical-align: -1px;
  }
  .row__reason {
    color: #f0a35b;
  }

  /* The capsule grouping ↑ ↓ | ×, always visible (the hover only lights it). */
  .row__controls {
    display: flex;
    flex: none;
    align-items: center;
    padding: 2px 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    opacity: 0.88;
    transition: opacity 120ms ease-out;
  }
  .row__controls.is-hovering {
    background: rgba(255, 255, 255, 0.14);
    opacity: 1;
  }
  .row__controls button {
    display: grid;
    place-items: center;
    width: var(--control);
    height: var(--control);
    padding: 0;
    border: 0;
    color: inherit;
    background: none;
    cursor: pointer;
  }
  .row__controls button:disabled {
    opacity: 0.3;
    cursor: default;
  }
  /* A narrow panel (320 px beside the video): the pill goes under the text, so the title keeps the
     whole column next to the thumbnail instead of giving it up to the pill. */
  @container (max-width: 330px) {
    .row__text {
      padding-bottom: 30px;
    }
    .row__controls {
      position: absolute;
      bottom: var(--row-pad-y);
      left: var(--row-text-x);
    }
  }
  .row__divider {
    width: 1px;
    height: 14px;
    margin: 0 2px;
    background: rgba(255, 255, 255, 0.14);
  }
</style>
