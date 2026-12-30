<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/QueueRow.svelte (miniatura de 48 → 56, quadrada na música e 16:9 no vídeo; a linha toca o item; ↑ ↓ ✕ ficam nas outras linhas, e a atual só tem o realce e o equalizador, como no desenho; o título numa linha só; o motivo de um item que não toca numa terceira linha; sem cartão, vidro nem pílula: a linha é solta sobre o fundo) -->
<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { artworkFor } from "../lib/artwork";
  import { named, t } from "../lib/i18n";
  import { LIST, type LitRole, REASON_COLOR, disabledInk as disabledInkIn } from "../lib/look";
  import { nearView } from "../lib/nearView";
  import { fitText } from "./ellipsize";
  import { THUMB, THUMB_COLUMN, pictureAt, pictureKind } from "./thumb";

  /**
   * One row of Linea's local queue, loose on the window's background: no card, no glass, no pill. A
   * song's picture is its square art and a video's a 16:9 still, both whole (`thumb.ts`), and pressing the row
   * plays the item. Play stays on for an item marked unplayable: playing it on
   * purpose clears the mark and tries again. Such a row, the current one too, has one button, "Remove", in words, as wide
   * as the three it takes the place of: where it is in the queue changes nothing.
   *
   * The title is one line, cut with "…" by graphemes (`fitText`, which keeps the whole title as the node's
   * name and `title`); the row's play button is named with it too.
   *
   * The current row is lit (`LIST.highlight`) and carries only the equalizer, in the ✕'s place, as drawn
   * (lote 2, frame 6). Every other row has ↑ ↓ ✕ ("Played" ones too, dimmed whole with their row), white at
   * `LIST.controlAlpha`, and `LIST.disabledAlpha` where they do not apply (↑ on the first, ↓ on the last);
   * each keeps its role for the gallery's measurement (`control`; `inactive` where disabled, and in every
   * dimmed row).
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
    /** The channel, or "": it gives way to the length in a narrow row. */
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
  const ROW = { gap: 12, paddingX: 10, paddingY: LIST.rowPadY, controlSize: LIST.controlBox, controlIcon: 12, nowIcon: 16 } as const;

  /** The row's whole text: a narrow row shows its title and its channel cut. */
  const whole = $derived([title, detail].filter(Boolean).join(" · "));
  const kind = $derived(pictureKind(thumbnailUrl));
  let hovering = $state(false);
  let thumb = $state<string | null>(null);
  /** The row is on the screen or about to be: its picture is asked for then (`nearView`). */
  let near = $state(false);

  /** A played row is dimmed whole; the inks below are what is left once it has multiplied them. */
  const rowAlpha = $derived(isPlayed ? LIST.playedAlpha : 1);
  const lit = $derived(isCurrent || hovering);
  /**
   * A lit row keeps the drawn inks over its highlight, and its text is measured as lit (`LitRole`), by a
   * floor derived from its role's over the highlight.
   */
  const role = (base: "meta" | "control" | "inactive"): typeof base | LitRole => (lit ? `lit-${base}` : base);
  /** A disabled control is `LIST.disabledAlpha`, and never under the floor once the row is dimmed. */
  const disabledInk = $derived(disabledInkIn(rowAlpha));

  // Thumbnails as `data:`, in the page's memory only (the command keeps i.ytimg.com off the disk).
  $effect(() => {
    if (!near) return;
    const url = pictureAt(thumbnailUrl, THUMB_COLUMN);
    thumb = null;
    return artworkFor(url, (dataUrl) => (thumb = dataUrl));
  });
</script>

<!-- Measured to its room only near the view: a long queue would lay itself out over and over for rows no one sees. -->
{#snippet cut(text: string)}
  {#if near}<span class="row__cut" use:fitText={text}></span>{:else}<span class="row__cut">{text}</span>{/if}
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="row"
  use:nearView={() => (near = true)}
  class:is-current={isCurrent}
  class:is-played={isPlayed}
  class:is-unplayable={unplayable}
  style:gap="{ROW.gap}px"
  style:padding="{ROW.paddingY}px {ROW.paddingX}px"
  style:border-radius="{LIST.radius}px"
  style:background={lit ? LIST.highlight : "none"}
  style:opacity={rowAlpha}
  style:--row-pad-y="{ROW.paddingY}px"
  style:--row-text-x="{ROW.paddingX + THUMB_COLUMN + ROW.gap}px"
  onmouseenter={() => (hovering = true)}
  onmouseleave={() => (hovering = false)}
>
  <button class="row__main" type="button" style:--gap="{ROW.gap}px" style:min-height="{THUMB.song.height}px" aria-label="{t('play')}: {whole}" title={whole} data-action="queuePlay" onclick={onPlay}>
    <span class="row__thumb" style:width="{THUMB[kind].width}px" style:height="{THUMB[kind].height}px" style:border-radius="{LIST.thumbRadius}px" data-thumb={kind}>
      {#if thumb}<img src={thumb} alt="" />{/if}
    </span>
    <span class="row__text">
      <span class="row__title" style:font-size="{LIST.titlePx}px" style:line-height="{LIST.titleLine}px" data-contrast={role("meta")} data-content>{@render cut(title)}</span>
      <span
        class="row__detail"
        style:font-size="{LIST.detailPx}px"
        style:line-height="{LIST.detailLine}px"
        style:color="rgba(255,255,255,{LIST.detailAlpha})"
        data-contrast={role(isPlayed ? "inactive" : "meta")}
      >
        {#if detail}<span class="row__channel" data-channel data-content>{@render cut(detail)}</span>{/if}{#if length}<span class="row__length" data-content>{#if detail}<span class="row__before">&nbsp;·{" "}</span>{/if}{length}</span>{/if}
      </span>
      {#if reason}
        <!-- In its own orange (`REASON_COLOR`, held by the veil at the meta floor, and over a lit row's highlight); dimmed with a played row, it recedes as the detail does. -->
        <span
          class="row__reason"
          title={reason}
          style:font-size="{LIST.detailPx}px"
          style:line-height="{LIST.detailLine}px"
          style:color={REASON_COLOR}
          data-contrast={role(isPlayed ? "inactive" : "meta")}>{reason}</span
        >
      {/if}
    </span>
  </button>

  <div class="row__controls" style:--control="{ROW.controlSize}px" style:--picture="{THUMB.song.height}px" style:--bleed="{(ROW.controlSize - ROW.controlIcon) / 2}px">
    {#if unplayable}
      <button class="row__remove" type="button" aria-label={named("removeSong", title)} onclick={onRemove} data-action="queueRemove">
        <span data-contrast={role(isPlayed ? "inactive" : "control")}>{t("remove")}</span>
      </button>
    <!-- The current row: the equalizer alone, in a control's box, so it sits where the other rows' ✕ does. -->
    {:else if isCurrent}
      <span class="row__now" role="img" aria-label={t("nowPlayingItem")} title={t("nowPlayingItem")}>
        <Icon name="equalizer" size={ROW.nowIcon} contrast={role("meta")} />
      </span>
    {:else}
      <button type="button" onclick={() => onMove(true)} disabled={!canMoveUp} style:color="rgba(255,255,255,{canMoveUp ? LIST.controlAlpha : disabledInk})" aria-label={named("moveSongUp", title)} data-action="queueUp">
        <Icon name="moveUp" size={ROW.controlIcon} contrast={role(canMoveUp && !isPlayed ? "control" : "inactive")} />
      </button>
      <button type="button" onclick={() => onMove(false)} disabled={!canMoveDown} style:color="rgba(255,255,255,{canMoveDown ? LIST.controlAlpha : disabledInk})" aria-label={named("moveSongDown", title)} data-action="queueDown">
        <Icon name="moveDown" size={ROW.controlIcon} contrast={role(canMoveDown && !isPlayed ? "control" : "inactive")} />
      </button>
      <button type="button" onclick={onRemove} style:color="rgba(255,255,255,{LIST.controlAlpha})" aria-label={named("removeSong", title)} data-action="queueRemove">
        <Icon name="removeRow" size={ROW.controlIcon} contrast={role(isPlayed ? "inactive" : "control")} />
      </button>
    {/if}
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
    gap: var(--gap);
    flex: 1;
    align-items: center;
    min-width: 0;
    padding: 0;
    border: 0;
    font-family: inherit;
    color: inherit;
    text-align: left;
    background: none;
    border-radius: 6px;
    cursor: pointer;
  }

  .row__thumb {
    flex: none;
    overflow: hidden;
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

  /* The whole room, not the text's own width: a title cut in a narrow row grows back in a wide one (`fitText`
     watches the title's box). */
  .row__text {
    display: flex;
    flex: 1;
    flex-direction: column;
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
  .row__cut {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row__length {
    flex: none;
  }
  /* One line: `fitText` cuts it to its room by graphemes, "…" and all. */
  .row__title {
    overflow: hidden;
    white-space: nowrap;
    font-weight: 600;
    color: #fff;
  }

  .row__now {
    display: grid;
    flex: none;
    place-items: center;
    width: var(--control);
    height: var(--tall);
    color: #fff;
  }

  /* The buttons are bigger than their glyphs, which are what lines up with the row's side: the rest is over the row's own
     gap and side, and takes nothing from the text. */
  .row__controls {
    --tall: var(--picture);
    display: flex;
    flex: none;
    align-items: center;
    margin-inline: calc(-1 * var(--bleed));
  }
  .row.is-unplayable .row__controls {
    margin-inline: 0;
  }
  .row__controls button {
    display: grid;
    place-items: center;
    width: var(--control);
    height: var(--tall);
    padding: 0;
    border: 0;
    border-radius: 7px;
    color: inherit;
    background: none;
    cursor: pointer;
  }
  .row__controls button:disabled {
    cursor: default;
  }
  .row__controls .row__remove {
    width: auto;
    height: var(--control);
    min-width: 72px;
    padding: 0 10px;
    border-radius: 999px;
    color: #fff;
    background: rgba(255, 255, 255, 0.14);
    font-family: inherit;
    font-size: 12px;
    font-weight: 600;
    line-height: 1;
  }
  .row__controls button:focus-visible {
    outline-offset: -2px;
  }
  /* A narrow panel (beside the smallest video, 248 px): where the text would have under 102 px beside them, ↑ ↓ ✕, or the
     current row's equalizer, go under it, so the title and the detail keep the whole column next to the picture.
     The two lines and the controls are together as tall as the square, so the row keeps its height. */
  @container (max-width: 249px) {
    .row__text {
      padding-bottom: 23px;
    }
    .row__controls {
      position: absolute;
      bottom: var(--row-pad-y);
      left: var(--row-text-x);
      --tall: 24px;
    }
  }
  /* "Remove" goes under while the longest reason why the song does not play ("Só toca no YouTube", 123 px) would be cut
     beside it: the reason is what the row is there to say. It has an edge of its own: on the text's, and off the line above. */
  @container (max-width: 295px) {
    .row.is-unplayable .row__text {
      padding-bottom: 34px;
    }
    .row.is-unplayable .row__controls {
      position: absolute;
      bottom: var(--row-pad-y);
      left: var(--row-text-x);
    }
  }
</style>
