<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/SearchResultRow.svelte (miniatura de 48 → 56, quadrada na música e 16:9 no vídeo; o cartão toca e um ＋ ao lado põe na fila, nas duas janelas; o tipo diz "Música" ou "Vídeo" na linha de detalhe, como no YouTube Music, sem pílula; a linha é solta sobre o fundo, sem cartão; sem álbum, spinner de navegação nem seleção por teclado) -->
<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { artworkDataUrl } from "../lib/artwork";
  import { formatTime } from "../lib/design";
  import { t } from "../lib/i18n";
  import { LIST, SEARCH } from "../lib/look";
  import { nearView } from "../lib/nearView";
  import type { SearchResult } from "../lib/state";
  import { addButton } from "./addButton";
  import { fitText } from "./ellipsize";
  import { THUMB, THUMB_COLUMN, pictureAt } from "./thumb";

  /**
   * One search result, a loose row on the window's background (no card, no glass: the hover lights it
   * with `LIST.highlight`). Pressing the row plays the video (added next, and played); the ＋ adds it to the
   * end of the queue, in both windows (the regular window's queue is the one the YouTube mode shows under
   * "Up next"), and shows ✓ for `SEARCH.addedMs` once the queue has it; a press while the add is in flight
   * or while ✓ shows is ignored (`addButton`). The title is one line, or two in a narrow row, cut with "…"
   * by graphemes (`fitText`, which keeps the whole title as the node's name and `title`); the row's play
   * button is named with it too.
   *
   * Where the ＋ sits is one rule, by the row's width (`SEARCH.addBesideMin`, 302 px): in a row that wide or
   * wider (the column's 356 px; the panel below the video; beside it from 326 px) it is centred on the row at
   * its right, as drawn (lote 2, frame 7), and both lines give way beside it; in a narrower one (the panel
   * beside the video, 248 to 325 px; the 320 px windows, whose rows are 296) it sits on the title's row, the
   * title gives way beside it and goes on in a second line when it needs one (the narrowest row has 100 px
   * for it), and the detail line (kind, channel, length) takes the text's whole width under
   * both. The three lines fit in the picture's height, so every row is as tall. There the ＋ never sets the title
   * row's height, so the baselines are 16 px apart as drawn: over a title of one line (`LIST.titleLine`) it hangs,
   * lifted `SEARCH.addLift` so it clears the detail's ink; beside one of two it is centred.
   *
   * The play button is an empty button that covers the whole row, laid under the row's content (the content
   * lets the pointer through to it), because a button cannot hold another button, the ＋. A song's picture is
   * its square art and a video's a 16:9 still, both whole (`thumb.ts`). The detail says which of the two it
   * is, as YouTube Music does ("Song" / "Video"), as plain text.
   */
  let { result, onPlay, onAdd }: { result: SearchResult; onPlay: () => void; onAdd?: () => Promise<unknown> } = $props();

  /** The row's own numbers (the lists' are `LIST`'s and `SEARCH`'s): the 10 px sides and the 6 px above and below make its 68. */
  const ROW = { gap: 12, paddingX: 10, paddingY: LIST.rowPadY, addGap: 8, addIcon: 12 } as const;

  /** The row's whole text, cut or not: a narrow row shows a cut title, and the narrowest no channel. */
  const whole = $derived([result.title, result.channel].filter(Boolean).join(" · "));
  let hovering = $state(false);
  let thumb = $state<string | null>(null);
  /** The row is on the screen or about to be: its picture is asked for then (`nearView`). */
  let near = $state(false);
  /** The ＋ shows ✓: the queue took this result a moment ago. */
  let added = $state(false);
  /** How tall the title is: one line or two. */
  let titleHeight = $state(0);
  /** The ＋'s rule (`addButton`): one add per press, none while one is in flight or ✓ shows. */
  const adder = addButton((value) => (added = value));

  // Thumbnails as `data:`, in the page's memory only (the command keeps i.ytimg.com off the disk).
  $effect(() => {
    if (!near) return;
    const url = pictureAt(result.thumbnailUrl, THUMB_COLUMN);
    let cancelled = false;
    thumb = null;
    void artworkDataUrl(url).then((dataUrl) => {
      if (!cancelled) thumb = dataUrl;
    });
    return () => {
      cancelled = true;
    };
  });

  // The row unmounted: ✓ is never shown nor reverted on it again, even by an add still in flight.
  $effect(() => () => adder.dispose());

  /** Adds the result; ✓ only once the queue has it (a refused add shows nothing). */
  function add() {
    if (onAdd) adder.press(onAdd);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="row"
  use:nearView={() => (near = true)}
  class:has-add={onAdd !== undefined}
  style:padding="{ROW.paddingY}px {ROW.paddingX}px"
  style:border-radius="{LIST.radius}px"
  style:background={hovering ? LIST.highlight : "none"}
  style:--gap="{ROW.gap}px"
  style:--add="{SEARCH.add}px"
  style:--add-gap="{ROW.addGap}px"
  style:--add-lift="{titleHeight > LIST.titleLine ? 0 : SEARCH.addLift}px"
  style:--title-line="{LIST.titleLine}px"
  onmouseenter={() => (hovering = true)}
  onmouseleave={() => (hovering = false)}
>
  <button class="row__play" type="button" aria-label="{t('play')}: {whole}" title={whole} data-action="resultPlay" onclick={onPlay}></button>
  <span class="row__body" style:min-height="{THUMB.song.height}px">
    <span class="row__thumb" style:width="{THUMB[result.kind].width}px" style:height="{THUMB[result.kind].height}px" style:border-radius="{LIST.thumbRadius}px" data-thumb={result.kind}>
      {#if thumb}<img src={thumb} alt="" />{/if}
    </span>
    <span class="row__text">
      <span class="row__head">
        <span
          class="row__title"
          style:font-size="{LIST.titlePx}px"
          style:line-height="{LIST.titleLine}px"
          data-contrast={hovering ? "lit-meta" : "meta"}
          data-content
          data-title
          bind:clientHeight={titleHeight}
          use:fitText={result.title}
        ></span>
        {#if onAdd}
          <button
            class="row__add"
            type="button"
            style:background={SEARCH.addFill}
            aria-label={t(added ? "addedToQueue" : "addToQueue")}
            title={t(added ? "addedToQueue" : "addToQueue")}
            data-action="resultAdd"
            data-added={added ? "" : undefined}
            onclick={add}
          >
            <Icon name={added ? "check" : "plus"} size={ROW.addIcon} contrast={hovering ? "lit-control" : "control"} />
          </button>
        {/if}
      </span>
      <!-- The kind opens the detail line, as plain text; the channel gives way, never the length: a
           narrow row cuts the channel's name to "…" and keeps "· 3:45" whole. -->
      <span
        class="row__detail"
        style:font-size="{SEARCH.detailPx}px"
        style:line-height="{SEARCH.detailLine}px"
        style:color="rgba(255,255,255,{LIST.detailAlpha})"
        data-contrast={hovering ? "lit-meta" : "meta"}
      >
        <span class="row__kind" data-kind={result.kind}>{t(result.kind === "song" ? "songBadge" : "videoBadge")}</span>&nbsp;·&nbsp;<span class="row__meta"><span class="row__channel" data-channel data-content use:fitText={result.channel}></span><span class="row__duration" data-duration><span class="row__before">&nbsp;·{" "}</span>{formatTime(result.durationMs)}</span></span>
      </span>
    </span>
  </span>
</div>

<style>
  /* The row's width picks where the ＋ sits (`SEARCH.addBesideMin`). */
  .row {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    container-type: inline-size;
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
    gap: var(--gap);
    align-items: center;
    min-width: 0;
    pointer-events: none;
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

  .row__text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  /* The title and, in a narrow row, the ＋ share a row, as tall as the title: the ＋ is centred on it,
     lifted a little over a title of one line (`--add-lift`), and hangs over its edges; the title gives way beside it. */
  .row__head {
    display: flex;
    max-height: calc(2 * var(--title-line));
    align-items: center;
    gap: var(--add-gap);
    min-width: 0;
  }
  /* Up to two lines: `fitText` cuts it to its room by graphemes, "…" and all. */
  .row__title {
    flex: 1;
    min-width: 0;
    max-height: calc(2 * var(--title-line));
    overflow: hidden;
    overflow-wrap: anywhere;
    font-weight: 600;
    color: #fff;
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
    width: var(--add);
    height: var(--add);
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: #fff;
    cursor: pointer;
    pointer-events: auto;
    position: relative;
    top: calc(-1 * var(--add-lift));
    /* No taller than one line for the row it is in. */
    margin-block: calc((var(--title-line) - var(--add)) / 2);
  }

  /* A row wide enough (`SEARCH.addBesideMin`, 302 px; the query reads the row's content box, the 302 less
     its 10 px sides): the ＋ centred on the row at its right, as drawn, and both lines, one each, giving way beside it. */
  @container (min-width: 282px) {
    .row__title {
      white-space: nowrap;
    }
    .has-add .row__text {
      padding-right: calc(var(--add) + var(--add-gap));
    }
    .row__add {
      position: absolute;
      top: 50%;
      right: 0;
      margin-block: 0;
      transform: translateY(-50%);
    }
  }
</style>
