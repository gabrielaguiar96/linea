<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/QueueRow.svelte (miniatura de 48 → 128 × 72, a do YouTube; a linha toca o item; ↑ ↓ ✕ ficam em todos, também no atual, que só ganha o realce e o equalizador; o motivo de um item que não toca numa terceira linha; sem cartão, vidro nem pílula: a linha é solta sobre o fundo) -->
<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { artworkDataUrl } from "../lib/artwork";
  import { t } from "../lib/i18n";
  import { INACTIVE_FLOOR, LIST } from "../lib/look";
  import { fitText } from "./ellipsize";
  import { THUMB } from "./thumb";

  /**
   * One row of Linea's local queue, loose on the window's background: no card, no glass, no pill. The
   * YouTube thumbnail is 128 × 72, and pressing the row plays the item (a thumbnail that starts playback
   * is at least 120 × 70, YouTube's rule). Play stays on for an item marked unplayable: playing it on
   * purpose clears the mark and tries again.
   *
   * The current row is lit (`LIST.highlight`) and carries the equalizer before its controls; a row of
   * "Played" is dimmed whole. ↑ ↓ ✕ are always there, white at `LIST.controlAlpha`, and `LIST.disabledAlpha`
   * where they do not apply (↑ on the first, ↓ on the last); each keeps its role for the gallery's
   * measurement (`control`; `inactive` where disabled, and in every dimmed row).
   */
  let {
    title,
    detail,
    length,
    reason,
    thumbnailUrl,
    isCurrent,
    isPlayed,
    unplayable,
    canMoveUp,
    canMoveDown,
    onPlay,
    onMove,
    onRemove,
  }: {
    title: string;
    /** The channel (or, for an item with no title, its id): it gives way to the length in a narrow row. */
    detail: string;
    /** "3:47", kept whole beside the detail. */
    length: string | null;
    reason: string | null;
    thumbnailUrl: string | null;
    isCurrent: boolean;
    /** Before the current item: the "Played" section's rows, dimmed. */
    isPlayed: boolean;
    unplayable: boolean;
    canMoveUp: boolean;
    canMoveDown: boolean;
    onPlay: () => void;
    onMove: (up: boolean) => void;
    onRemove: () => void;
  } = $props();

  /** The row's own numbers (the list's numbers are `LIST`'s). */
  const ROW = { gap: 12, paddingX: 10, paddingY: LIST.queuePadY, thumbRadius: 8, controlSize: LIST.controlBox, controlIcon: 12, nowIcon: 16 } as const;

  let hovering = $state(false);
  let thumb = $state<string | null>(null);

  /** A played row is dimmed whole; the inks below are what is left once it has multiplied them. */
  const rowAlpha = $derived(isPlayed ? LIST.playedAlpha : 1);
  const controlInk = LIST.controlAlpha;
  /** A disabled control is `LIST.disabledAlpha`, and never under the floor once the row is dimmed. */
  const disabledInk = $derived(Math.max(LIST.disabledAlpha, INACTIVE_FLOOR / rowAlpha));
  const lit = $derived(isCurrent || hovering);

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
  class:is-played={isPlayed}
  class:is-unplayable={unplayable}
  style:gap="{ROW.gap}px"
  style:padding="{ROW.paddingY}px {ROW.paddingX}px"
  style:border-radius="{LIST.radius}px"
  style:background={lit ? LIST.highlight : "none"}
  style:opacity={rowAlpha}
  style:--row-pad-y="{ROW.paddingY}px"
  style:--row-text-x="{ROW.paddingX + THUMB.width + ROW.gap}px"
  onmouseenter={() => (hovering = true)}
  onmouseleave={() => (hovering = false)}
>
  <button class="row__main" type="button" style:gap="{ROW.gap}px" aria-label="{t('play')}: {title}" data-action="queuePlay" onclick={onPlay}>
    <span class="row__thumb" style:width="{THUMB.width}px" style:height="{THUMB.height}px" style:border-radius="{ROW.thumbRadius}px" data-thumb>
      {#if thumb}<img src={thumb} alt="" />{/if}
    </span>
    <span class="row__text">
      <span class="row__title" style:font-size="{LIST.titlePx}px" data-contrast="meta" data-content>{title}</span>
      <span
        class="row__detail"
        style:font-size="{LIST.detailPx}px"
        style:color="rgba(255,255,255,{LIST.detailAlpha})"
        data-contrast={isPlayed ? "inactive" : "meta"}
      >
        {#if detail}<span class="row__channel" data-content use:fitText={detail}></span>{/if}{#if length}<span class="row__length" data-content>{detail ? "\u00a0· " : ""}{length}</span>{/if}
      </span>
      {#if reason}
        <span class="row__reason" style:font-size="{LIST.detailPx}px" data-contrast="meta">{reason}</span>
      {/if}
    </span>
  </button>

  <div class="row__controls" style:--control="{ROW.controlSize}px">
    <!-- The equalizer of the current row sits on the controls' line, before ↑ ↓ ✕, so the title never gives up width for it. -->
    {#if isCurrent}
      <span class="row__now" role="img" aria-label={t("nowPlayingItem")} title={t("nowPlayingItem")}>
        <Icon name="equalizer" size={ROW.nowIcon} contrast="meta" />
      </span>
    {/if}
    <button type="button" onclick={() => onMove(true)} disabled={!canMoveUp} style:color="rgba(255,255,255,{canMoveUp ? controlInk : disabledInk})" aria-label={t("moveUp")} data-action="queueUp">
      <Icon name="moveUp" size={ROW.controlIcon} contrast={canMoveUp && !isPlayed ? "control" : "inactive"} />
    </button>
    <button type="button" onclick={() => onMove(false)} disabled={!canMoveDown} style:color="rgba(255,255,255,{canMoveDown ? controlInk : disabledInk})" aria-label={t("moveDown")} data-action="queueDown">
      <Icon name="moveDown" size={ROW.controlIcon} contrast={canMoveDown && !isPlayed ? "control" : "inactive"} />
    </button>
    <button type="button" onclick={onRemove} style:color="rgba(255,255,255,{controlInk})" aria-label={t("remove")} data-action="queueRemove">
      <Icon name="removeRow" size={ROW.controlIcon} contrast={isPlayed ? "inactive" : "control"} />
    </button>
  </div>
</div>

<style>
  .row {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    container-type: inline-size;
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
  /* An item that cannot play: its thumbnail dims and its reason is said under it (the text stays whole,
     so it keeps the role it is measured in). */
  .row.is-unplayable .row__thumb {
    opacity: 0.5;
  }

  .row__text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .row__reason {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* The channel's name gives way ("…"), never the length: "· 3:47" stays whole. */
  .row__detail {
    display: flex;
    min-width: 0;
    white-space: nowrap;
  }
  /* `fitText` cuts the name to its room, "…" and all, so the gap to the length is the same in every row. */
  .row__channel {
    min-width: 0;
    overflow: hidden;
  }
  .row__length {
    flex: none;
  }
  /* Two lines at most: a 320 px panel beside a 128 px thumbnail and the controls. */
  .row__title {
    display: -webkit-box;
    overflow: hidden;
    font-weight: 600;
    color: #fff;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  .row__reason {
    color: #f0a35b;
  }

  .row__now {
    display: inline-flex;
    flex: none;
    margin-right: 4px;
    color: #fff;
  }

  .row__controls {
    display: flex;
    flex: none;
    align-items: center;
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
    cursor: default;
  }
  /* A narrow panel (320 px beside the video): the controls go under the text, so the title keeps the
     whole column next to the thumbnail instead of giving it up to them. */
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
</style>
