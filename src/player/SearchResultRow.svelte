<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/SearchResultRow.svelte (miniatura de 48 → 128 × 72, a do YouTube, com a capa quadrada da música inteira no centro sobre a própria capa desfocada; o cartão toca e um ＋ ao lado põe na fila, só onde há fila; a etiqueta diz "Música" ou "Vídeo", como no YouTube Music; sem álbum, spinner de navegação nem seleção por teclado) -->
<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { artworkDataUrl } from "../lib/artwork";
  import { QUEUE_ROW_OPACITY, formatTime } from "../lib/design";
  import { t } from "../lib/i18n";
  import type { SearchResult } from "../lib/state";
  import { RESULT_CARD_PADDING_Y } from "./searchFit";
  import { songBackdropOf } from "./songArt";
  import { THUMB } from "./thumb";

  /**
   * One search result: the same glass card as the queue's row (in the old app both lists were the
   * same row design). Pressing the card plays the video (added next, and played); the ＋ at the
   * card's right, on the title's row, adds it to the end of the queue, and is left out where no queue
   * is shown (`onAdd` absent: the regular window). The ＋ stays there at every width the mode allows
   * (the narrowest card is the 320 px panel beside the video, `PANEL_MIN`): the title gives way
   * beside it, and the subtitle (badge, channel, length) takes the text's whole width under both.
   * The play button is an empty button that covers the whole card, laid under the card's content
   * (the content lets the pointer through to it), because a button cannot hold another button, the
   * ＋. The thumbnail, which also starts playback, is 128 × 72 (YouTube's rule: at least 120 × 70).
   * A song's art is square: it is shown whole, centred, over a blurred copy of itself
   * that fills the plate, so neither the cover is cropped nor the card gets bars. The badge says
   * which of the two it is, as YouTube Music does ("Song" / "Video").
   */
  let { result, onPlay, onAdd }: { result: SearchResult; onPlay: () => void; onAdd?: () => void } = $props();

  /** `SearchResultsList.swift` in the `fullBleed` branch. */
  const ROW = {
    thumbRadius: 8,
    cardRadius: 12,
    gap: 12,
    paddingX: 10,
    paddingY: RESULT_CARD_PADDING_Y,
    titleSize: 15,
    subtitleSize: 12.5,
    subtitleOpacity: 0.62,
  } as const;

  let hovering = $state(false);
  let thumb = $state<string | null>(null);
  /** A song's blurred copy, blurred on a canvas (`songArt.ts` says why never by a CSS `filter`). */
  let backdrop = $state<string | null>(null);

  /** `rowGlass`: `emphasized ? min(1, base + 0.06) : base`. */
  const fill = $derived(hovering ? Math.min(1, QUEUE_ROW_OPACITY + 0.06) : QUEUE_ROW_OPACITY);
  const strokeTop = $derived(hovering ? 0.32 : 0.18);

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
  style:border-radius="{ROW.cardRadius}px"
  style:--row-fill="rgba(255,255,255,{fill})"
  style:--row-stroke-top="rgba(255,255,255,{strokeTop})"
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
        <span class="row__title" style:font-size="{ROW.titleSize}px" data-title>{result.title}</span>
        {#if onAdd}
          <button class="row__add" type="button" aria-label={t("addToQueue")} title={t("addToQueue")} data-action="resultAdd" onclick={onAdd}>
            <Icon name="plus" size={13} />
          </button>
        {/if}
      </span>
      <span class="row__subtitle" style:font-size="{ROW.subtitleSize}px" style:color="rgba(255,255,255,{ROW.subtitleOpacity})">
        <!-- In the old card the badge sat at the right end; beside a 128 px thumbnail and the ＋, a
             320 px panel has no room left there, so it opens the subtitle line, under the ＋. -->
        <span class="row__badge" data-kind={result.kind}>{t(result.kind === "song" ? "songBadge" : "videoBadge")}</span>
        <!-- The channel gives way, never the length: a narrow card cuts the channel's name to "…" and
             keeps "· 3:45" whole. -->
        <span class="row__meta"><span class="row__channel" data-channel>{result.channel}</span><span class="row__duration" data-duration>&nbsp;· {formatTime(result.durationMs)}</span></span>
      </span>
    </span>
  </span>
</div>

<style>
  /* `AlbumGlassSurface.rowGlass`, the same as the queue's row. */
  .row {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    background: var(--row-fill);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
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

  /* The whole card plays: a button under the content, which lets pointers through to it (only the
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
  .row__subtitle {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .row__meta {
    display: flex;
    min-width: 0;
    white-space: nowrap;
  }
  .row__channel {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row__duration {
    flex: none;
  }

  /* `.caption2`: ~11 px regular, the old "vídeo" badge. */
  .row__badge {
    flex: none;
    padding: 1px 5px;
    border-radius: 999px;
    font-size: 11px;
    color: rgba(255, 255, 255, 0.65);
    white-space: nowrap;
    background: rgba(255, 255, 255, 0.1);
  }

  /* The old queue row's control capsule, with one button. */
  .row__add {
    display: grid;
    flex: none;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: rgba(255, 255, 255, 0.75);
    background: rgba(255, 255, 255, 0.08);
    cursor: pointer;
    pointer-events: auto;
  }
  .row__add:hover {
    color: #fff;
    background: rgba(255, 255, 255, 0.16);
  }
</style>
