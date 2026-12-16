<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/SearchResultRow.svelte (miniatura de 48 → 128 × 72, a do YouTube, com a capa quadrada da música inteira no centro sobre a própria capa desfocada; o cartão toca e um ＋ ao lado põe na fila, só onde há fila; o tipo diz "Música" ou "Vídeo" na linha de detalhe, como no YouTube Music, sem pílula; a linha é solta sobre o fundo, sem cartão; sem álbum, spinner de navegação nem seleção por teclado) -->
<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { artworkDataUrl } from "../lib/artwork";
  import { formatTime } from "../lib/design";
  import { t } from "../lib/i18n";
  import { LIST, SEARCH } from "../lib/look";
  import type { SearchResult } from "../lib/state";
  import { fitText } from "./ellipsize";
  import { RESULT_CARD_PADDING_Y } from "./searchFit";
  import { songBackdropOf } from "./songArt";
  import { THUMB } from "./thumb";

  /**
   * One search result, a loose row on the window's background (no card, no glass: the hover lights it
   * with `LIST.highlight`). Pressing the row plays the video (added next, and played); the ＋ at the
   * row's right, on the title's row, adds it to the end of the queue, and is left out where no queue
   * is shown (`onAdd` absent: the regular window). The ＋ stays there at every width the mode allows
   * (the narrowest row is the 320 px panel beside the video, `PANEL_MIN`): the title gives way
   * beside it, and the detail line (kind, channel, length) takes the text's whole width under both.
   * The play button is an empty button that covers the whole row, laid under the row's content
   * (the content lets the pointer through to it), because a button cannot hold another button, the
   * ＋. The thumbnail, which also starts playback, is 128 × 72 (YouTube's rule: at least 120 × 70).
   * A song's art is square: it is shown whole, centred, over a blurred copy of itself
   * that fills the plate, so neither the cover is cropped nor the row gets bars. The detail says
   * which of the two it is, as YouTube Music does ("Song" / "Video"), as plain text.
   */
  let { result, onPlay, onAdd }: { result: SearchResult; onPlay: () => void; onAdd?: () => void } = $props();

  /** The row's own numbers (the list's are `LIST`'s and `SEARCH`'s): the 10 px sides and the 9 px above and below make its 90. */
  const ROW = { thumbRadius: 8, gap: 12, paddingX: 10, paddingY: RESULT_CARD_PADDING_Y, addIcon: 12 } as const;

  let hovering = $state(false);
  let thumb = $state<string | null>(null);
  /** A song's blurred copy, blurred on a canvas (`songArt.ts` says why never by a CSS `filter`). */
  let backdrop = $state<string | null>(null);

  // Thumbnails as `data:`, in the page's memory only (the command keeps i.ytimg.com off the disk).
  $effect(() => {
    const url = result.thumbnailUrl;
    const song = result.kind === "song";
    let cancelled = false;
    thumb = null;
    backdrop = null;
    void artworkDataUrl(url).then(async (dataUrl) => {
      if (cancelled) return;
      thumb = dataUrl;
      if (!song || dataUrl === null) return;
      const blurred = await songBackdropOf(dataUrl);
      if (!cancelled) backdrop = blurred;
    });
    return () => {
      cancelled = true;
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="row"
  style:gap="{ROW.gap}px"
  style:padding="{ROW.paddingY}px {ROW.paddingX}px"
  style:border-radius="{LIST.radius}px"
  style:background={hovering ? LIST.highlight : "none"}
  onmouseenter={() => (hovering = true)}
  onmouseleave={() => (hovering = false)}
>
  <button class="row__play" type="button" aria-label="{t('play')}: {result.title}" data-action="resultPlay" onclick={onPlay}></button>
  <span class="row__body" style:gap="{ROW.gap}px">
    <span class="row__thumb" style:width="{THUMB.width}px" style:height="{THUMB.height}px" style:border-radius="{ROW.thumbRadius}px" data-thumb>
      {#if thumb && result.kind === "song"}
        {#if backdrop}<img class="row__backdrop" src={backdrop} alt="" data-song-backdrop />{/if}
        <img class="row__square" src={thumb} alt="" data-square />
      {:else if thumb}
        <img src={thumb} alt="" />
      {/if}
    </span>
    <span class="row__text">
      <span class="row__head">
        <span class="row__title" style:font-size="{LIST.titlePx}px" data-contrast="meta" data-content data-title>{result.title}</span>
        {#if onAdd}
          <button
            class="row__add"
            type="button"
            style:width="{SEARCH.add}px"
            style:height="{SEARCH.add}px"
            style:background={SEARCH.addFill}
            aria-label={t("addToQueue")}
            title={t("addToQueue")}
            data-action="resultAdd"
            onclick={onAdd}
          >
            <Icon name="plus" size={ROW.addIcon} contrast="control" />
          </button>
        {/if}
      </span>
      <!-- The kind opens the detail line, as plain text; the channel gives way, never the length: a
           narrow row cuts the channel's name to "…" and keeps "· 3:45" whole. -->
      <span class="row__detail" style:font-size="{LIST.detailPx}px" style:color="rgba(255,255,255,{LIST.detailAlpha})" data-contrast="meta">
        <span class="row__kind" data-kind={result.kind}>{t(result.kind === "song" ? "songBadge" : "videoBadge")}</span>&nbsp;·&nbsp;<span class="row__meta"><span class="row__channel" data-channel data-content use:fitText={result.channel}></span><span class="row__duration" data-duration>&nbsp;· {formatTime(result.durationMs)}</span></span>
      </span>
    </span>
  </span>
</div>

<style>
  .row {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
  }

  /* The whole row plays: a button under the content, which lets pointers through to it (only the
     ＋ takes its own). */
  .row__play {
    position: absolute;
    inset: 0;
    padding: 0;
    border: 0;
    border-radius: inherit;
    background: none;
    cursor: pointer;
  }
  .row__play:focus-visible {
    outline: 2px solid rgba(255, 255, 255, 0.7);
    outline-offset: -2px;
  }
  .row__body {
    position: relative;
    display: flex;
    flex: 1;
    align-items: center;
    min-width: 0;
    pointer-events: none;
  }

  /* YouTube's rule for a thumbnail that starts playback: at least 120 × 70. Linea uses 128 × 72. */
  .row__thumb {
    position: relative;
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
  /* A song: its square cover, whole, on its own blur. */
  .row__thumb .row__backdrop {
    position: absolute;
    inset: 0;
    object-fit: cover;
  }
  .row__thumb .row__square {
    position: relative;
    object-fit: contain;
  }

  .row__text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  /* The title and the ＋ share a row; the ＋ is centred on it and the title gives way. */
  .row__head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .row__title {
    flex: 1;
    min-width: 0;
    display: -webkit-box;
    overflow: hidden;
    font-weight: 600;
    color: #fff;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }
  .row__detail {
    display: flex;
    align-items: center;
    min-width: 0;
    white-space: nowrap;
  }
  .row__kind {
    flex: none;
  }
  .row__meta {
    display: flex;
    min-width: 0;
  }
  /* `fitText` cuts the name to its room, "…" and all, so the gap to the length is the same in every row. */
  .row__channel {
    min-width: 0;
    overflow: hidden;
  }
  .row__duration {
    flex: none;
  }

  /* The ＋: white on the 14% disc, taking its own pointer. */
  .row__add {
    display: grid;
    flex: none;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: #fff;
    cursor: pointer;
    pointer-events: auto;
  }
</style>
