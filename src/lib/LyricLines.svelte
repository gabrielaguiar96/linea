<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (a lista da letra: a linha atual seguida, a rolagem manual que cala o seguir, o karaokê por palavra, as bolinhas do instrumental na linha e o toque na linha que busca; agora alinhada ao início, com a faixa reservada do selo e a linha auxiliar) -->
<script lang="ts">
  import { tick, untrack } from "svelte";
  import { lineRole } from "./design";
  import { t } from "./i18n";
  import InstrumentalDots from "./InstrumentalDots.svelte";
  import { INSTRUMENTAL_LYRIC_DOTS, type LyricLine, instrumentalEndsAtMs } from "./instrumental";
  import { type BackdropLookName, FADE, type FadeShape, LYRICS, PILL, auxLook, columnBottom, cutLines, fadeMask, lineLook, lineMark, linesAbove, lyricFade, openBottom, wordMark } from "./look";
  import { shouldAutoFollow } from "./playhead";
  import { type AnchorEdge, anchorScrollTop, leadBlank, middleAnchor } from "./playingLayout";
  import SyncPill from "./SyncPill.svelte";
  import { SYNC_PILL_BAND } from "./syncPill";
  import { WORD_TONE_ALPHAS, currentWordIndex, wordPieces } from "./wordHighlight";

  /**
   * The lyrics, as every surface shows them: big, left-aligned (each line at its own start, `dir="auto"`),
   * the current line white and the others receding by distance (`lineLook`, by the ladder of the backdrop
   * under them: the column's sharp, the others' with the lines two or more below blurred), with no blend
   * or scale, and no shadow but the column's (`shadow`: over its nearly sharp cover, every line carries the soft one of
   * `LYRICS.columnShadow`, whole). A line recedes by its text's colour, not by `opacity`, which would fade
   * its shadow with it (the approved column, `coluna-capa-nitida.png`, keeps the shadow at 0.45 on every
   * line): `--dim` is the line's alpha, its words' and its aux lines' colours are white at it times their
   * own (`--tone`, `--aux`), and it moves over 0.25 s as the opacity did (`@property --dim`, tokens.css), so
   * a karaoke line fades in and out with its words as before. The instrumental row, dots with no text, keeps
   * `opacity`. The current line's middle (or its top, `anchorEdge`) rests at `anchor` of the
   * scroller's height. The blank before the first line puts it where the line above the current one rests,
   * and the second line at the anchor (`leadBlank`); the blank after the last lets it reach the anchor.
   * Lyrics without timing start near the top (`LYRICS.unsyncedLead` under the band), all at one look and at
   * 85% of the size (`LYRICS.unsyncedScale`).
   *
   * The sync pill and the scroller are siblings in this one parent: while `reserveBand`, the scroller starts
   * `SYNC_PILL_BAND` below the top whether or not the pill shows, so no line is ever under the pill and the
   * lines never jump when it comes or goes. The scroller ends `end` px above the parent's bottom (the
   * column's air above its bottom block, `columnLyricsEnd`).
   *
   * A line's auxiliary lines (`aux[line.id]`: the romanization and the translation, plan 6) stack under
   * its text, smaller and lighter (`auxLook`), with no karaoke. Lines and auxiliaries are content
   * (`data-content`), not interface text.
   */
  let {
    lines,
    currentLineId,
    synced,
    positionMs,
    calibrationOffsetMs,
    fontPx,
    padX,
    indent = 0,
    shadow = null,
    backdrop = "blurred",
    anchor = 0.5,
    anchorEdge = "middle",
    pill,
    pillTop = PILL.top,
    reserveBand,
    end = 0,
    keepNext = false,
    fillAbove = false,
    aux = null,
    onSeekLine = undefined,
    drag = true,
  }: {
    /** With the instrumental rows (`instrumentalDisplayLines`): the current line is resolved on them. */
    lines: LyricLine[];
    currentLineId: string | null;
    synced: boolean;
    positionMs: number;
    calibrationOffsetMs: number;
    fontPx: number;
    /** The lyrics' inset from the sides; the pill lines up with it. */
    padX: number;
    /** More inset at each line's start (its own, by `dir="auto"`) and the pill's; the column's. */
    indent?: number;
    /** The lines' `text-shadow` (the column's, `LYRICS.columnShadow`); `null`, none. */
    shadow?: string | null;
    /** The backdrop under the lines: it picks their ladder (`LINE_LADDERS`). */
    backdrop?: BackdropLookName;
    /** Where the current line rests, as a fraction of the scroller's height. */
    anchor?: number;
    /** The part of the current line at the anchor: its middle, or its top (`AnchorEdge`). */
    anchorEdge?: AnchorEdge;
    /** `sync: false` for a pill that is not the audio sync's (the e2e reads only the sync's). */
    /** `label`: the whole sentence `text` stands for (`syncPillLabel`); `percent`: the ring's (`syncPillPercent`). */
    pill: { text: string; kind: "working" | "done" | "plain"; sync?: boolean; label?: string | null; percent?: number | null } | null;
    /** The pill's top in the band (`PILL.top`; the YouTube mode beside has its own, `pillTopOf`). */
    pillTop?: number;
    reserveBand: boolean;
    /** How far above this parent's bottom the scroller ends, in px (the column's, `columnLyricsEnd`); 0, at it. */
    end?: number;
    /**
     * The column's bottom (`columnBottom`): the next line whole, the fade shortened under it, the lines after
     * it whole or gone, and a last timed line that only reaches into the bottom fade fades too. Else the
     * bottom fades only with a line past the edge.
     */
    keepNext?: boolean;
    /**
     * Every line above the current one that fits whole shows whole, and the first that does not is gone
     * (`linesAbove`), so no line melts half cut at the top: side by side and the YouTube mode. Without it (the
     * column) only the nearest one is kept whole and the ones before it melt, as its sheet draws them.
     */
    fillAbove?: boolean;
    aux?: Record<string, string[]> | null;
    /** A tap on a timed line seeks to it; absent, the lines are only shown (and drag the window). */
    onSeekLine?: (line: LyricLine) => void;
    /** Whether the lyrics drag the window (`data-tauri-drag-region`). The YouTube mode's panel does not. */
    drag?: boolean;
  } = $props();

  /** The drag attribute's value: on (`""`) where the lyrics drag and the spot does not seek, else absent. */
  const dragRegion = (seekable: boolean) => (drag && !seekable ? "" : undefined);

  let scroller = $state<HTMLDivElement | null>(null);
  let viewHeight = $state(0);
  /** The scroller's width: a width-only resize rewraps the lines (the type sits at its cap from ~507 px). */
  let viewWidth = $state(0);
  /** When the lyrics were last scrolled by hand: the follow keeps quiet for a while after it. */
  let manualScrollAt = $state<number | null>(null);

  const band = $derived(reserveBand ? SYNC_PILL_BAND : 0);
  /** The size the lines are drawn at: lyrics without timing are smaller (`LYRICS.unsyncedScale`). */
  const linePx = $derived(synced ? fontPx : fontPx * LYRICS.unsyncedScale);
  const currentIndex = $derived.by(() => {
    if (currentLineId === null) return null;
    const index = lines.findIndex((line) => line.id === currentLineId);
    return index < 0 ? null : index;
  });
  // Lyric time: the track position minus the calibration offset (a line plays at `timestamp + offset`).
  const lyricTimeMs = $derived(positionMs - calibrationOffsetMs);
  const activeWord = $derived(currentWordIndex(lines, currentLineId, lyricTimeMs));
  /**
   * The blank before the first line, measured on the first two lines by the follow (`leadBlank`): the first
   * in the slot above the anchor, the second at it. The blank after the last lets it rest at the anchor.
   * Timed lyrics only.
   */
  let lead = $state(0);
  const trail = $derived(Math.round((1 - anchor) * viewHeight));

  /**
   * An end of the scroller with a line cut past it fades (`lyricFade`: as long as the room allows, `look.ts`).
   * The fade is clear for its first 0.6 and then rises along a cubic ease-in, so no row cut by the edge shows a
   * sliver; at the bottom, but in the column, only what crosses the edge is undrawn and the rest melts evenly, so
   * the lyrics run down to the end of their area (`openBottom`). An end with nothing cut does not fade: the line there is whole, as side by side and the YouTube
   * mode draw their last line (lote 1, frame 2). With `keepNext` (the column, which leaves air above its
   * bottom block, `coluna-capa-nitida.png`), while the follow leads, timed lyrics keep their next line out
   * of the fade and show the lines after it whole or not at all (`columnBottom`: the fade shortens under a
   * tall next line, its aux rows past the end are hidden), and the bottom fades even when the last line only
   * reaches into it. Untimed lyrics have no blank to scroll a line up into, so theirs keep the old rule. On
   * every surface, while the follow leads, the line above the current one never vanishes nor melts: its
   * rows that start above the scroller's top are clipped whole, the rest show, and the top fade ends where
   * they start (`linesAbove`, which with `fillAbove` keeps every line that fits whole). The lengths are on the scroller (`data-fade-*`, and the default top one,
   * `data-clear-top`, with the anchor, `data-anchor-*`) for the gallery, which measures a line through the
   * mask.
   */
  const fades = $derived(lyricFade(linePx, viewHeight, middleAnchor(anchor, anchorEdge, linePx, viewHeight)));
  let more = $state({ above: false, below: false });
  /** The bottom fade's length as read with the edges: the column's (`columnBottom`), or the open one (`openBottom`). */
  let bottomLength = $state(0);
  /** The top fade's length as read with the edges: `fades.top`, or the shorter one over the line above (`lineAbove`). */
  let topLength = $state(0);
  /** The bottom fade's own shape, as read with the edges: what crosses the end is undrawn and the rest melts evenly (`openBottom`); the column keeps the default. */
  let bottomShape = $state.raw<FadeShape>(FADE.shape);
  const fadeTop = $derived(more.above ? topLength : 0);
  const fadeBottom = $derived(more.below ? bottomLength : 0);
  /**
   * The lines hidden whole because the fade cannot soften them (`cutLines`): a row across an edge, past its
   * clear zone. Read with the edges, after each follow and scroll; the follow never reads it, so it cannot loop.
   */
  let cut = $state<ReadonlySet<string>>(new Set());
  /** The column's next line, by id, and how many of its aux rows it keeps (`columnBottom`): the rest are hidden. */
  let auxKept = $state<{ id: string; count: number } | null>(null);
  /**
   * The line above the current one, by id, and how far into its box its rows are hidden (`lineAbove`: its
   * rows above the scroller's top), a clip on the line: the rows under it show whole.
   */
  let clipAbove = $state<{ id: string; px: number } | null>(null);
  /**
   * A line's rows of text in the scroller's coordinates, as the gallery reads them (`measure.ts`): its text
   * rects, each trimmed to its line box, merged by row. Its own text and its aux rows (`[data-aux]`) are
   * merged apart, and an aux row says so (`aux: true`): `cutLines` takes the line and its aux as one unit.
   * A line with no text (the instrumental dots) is its box.
   */
  type Row = { top: number; height: number; aux?: boolean };
  function rowsOf(line: HTMLElement, element: HTMLElement): Row[] {
    const origin = element.getBoundingClientRect().top - element.scrollTop;
    const rects: { top: number; bottom: number; aux: boolean }[] = [];
    const walker = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      if (!node.textContent?.trim() || !node.parentElement) continue;
      const aux = node.parentElement.closest("[data-aux]") !== null;
      const lineHeight = parseFloat(getComputedStyle(node.parentElement).lineHeight);
      const range = document.createRange();
      range.selectNodeContents(node);
      for (const r of range.getClientRects()) {
        if (r.width === 0 || r.height === 0) continue;
        const trim = lineHeight < r.height ? (r.height - lineHeight) / 2 : 0;
        rects.push({ top: r.top + trim - origin, bottom: r.bottom - trim - origin, aux });
      }
    }
    rects.sort((a, b) => a.top - b.top);
    const rows: { top: number; bottom: number; aux: boolean }[] = [];
    for (const r of rects) {
      let last: (typeof rows)[number] | undefined;
      for (const row of rows) if (row.aux === r.aux) last = row;
      if (last && (r.top + r.bottom) / 2 < last.bottom) last.bottom = Math.max(last.bottom, r.bottom);
      else rows.push({ ...r });
    }
    if (rows.length === 0) return [{ top: line.offsetTop, height: line.offsetHeight }];
    return rows.map((r) => (r.aux ? { top: r.top, height: r.bottom - r.top, aux: true } : { top: r.top, height: r.bottom - r.top }));
  }
  function readEdges() {
    const element = scroller;
    if (element === null) return;
    const rows = Array.from(element.querySelectorAll<HTMLElement>("[data-line]"));
    const first = rows[0];
    const last = rows[rows.length - 1];
    const view = { top: element.scrollTop, height: element.clientHeight };
    const end = view.top + view.height;
    const currentId = currentIndex === null ? null : (lines[currentIndex]?.id ?? null);
    const current = rows.findIndex((row) => row.dataset.line === currentId);
    const boxOf = (row: HTMLElement): Row[] => [{ top: row.offsetTop, height: row.offsetHeight }];
    /** A line's own rows, then one box per aux line (its span, whole), in order: what `columnBottom` keeps or hides. */
    const unitsOf = (row: HTMLElement): Row[] => {
      const origin = element.getBoundingClientRect().top - element.scrollTop;
      const spans = Array.from(row.querySelectorAll<HTMLElement>("[data-aux]"), (span) => {
        const box = span.getBoundingClientRect();
        return { top: box.top - origin, height: box.height, aux: true };
      });
      return [...rowsOf(row, element).filter((one) => !one.aux), ...spans];
    };
    // While the follow leads (a hand scroll keeps the default rules): the line above the current one, on
    // every surface, read by its rows (`linesAbove`); and the column's bottom, the next line (the first,
    // before any) and the lines in view after it, read by their rows (`columnBottom`).
    const next = current < 0 ? 0 : current + 1;
    const following = synced && untrack(() => shouldAutoFollow(manualScrollAt, Date.now()));
    const leads = keepNext && following;
    const up = following && current > 0 ? current - 1 : -1;
    const inView = (row: HTMLElement) => row.offsetTop + row.offsetHeight > view.top;
    const nearest = up >= 0 ? rows.slice(0, up + 1).reverse().filter((row, distance) => distance === 0 || (fillAbove && inView(row))) : [];
    const top = nearest.length > 0 ? linesAbove(nearest.map((row) => rowsOf(row, element)), view, fades.top) : null;
    const column = leads ? columnBottom(rows.map((row, index) => (index >= next && row.offsetTop < end ? unitsOf(row) : boxOf(row))), view, fades.bottom, next) : null;
    /** The current line, while the lyrics follow it: it never melts at an end, however long (`openBottom`). */
    const held = following && current >= 0 ? rows[current] : null;
    /** How much of a row across the scroller's end shows inside it, the held line's aside; 0 with none there. */
    const crossing = Math.max(
      0,
      ...rows.flatMap((row) => (row !== held && row.offsetTop < end && row.offsetTop + row.offsetHeight > end ? rowsOf(row, element) : [])).map((one) => (one.top < end - 0.5 && one.top + one.height > end + 0.5 ? end - one.top : 0)),
    );
    const open = keepNext ? { bottom: column?.bottom ?? fades.bottom, end: FADE.shape } : openBottom(crossing, fades.bottom, linePx * LYRICS.lineHeight, held === null ? Infinity : end - held.offsetTop - held.offsetHeight);
    const length = open.bottom;
    const fadeTop = top !== null && top !== "gone" ? top.top : fades.top;
    // Nor at the top, where a line that fills the area starts at its very edge.
    const lengthTop = held === null ? fadeTop : Math.min(fadeTop, Math.max(0, held.offsetTop - view.top));
    const pastTop = first !== undefined && first.offsetTop < view.top - 0.5;
    const reach = keepNext && synced ? length : 0;
    const below = last !== undefined && last.offsetTop + last.offsetHeight > end - reach + 0.5;
    if (pastTop !== more.above || below !== more.below) more = { above: pastTop, below };
    if (length !== bottomLength) bottomLength = length;
    if (open.end.clear !== bottomShape.clear || open.end.power !== bottomShape.power) bottomShape = open.end;
    if (lengthTop !== topLength) topLength = lengthTop;
    const fade = { top: pastTop ? lengthTop : 0, bottom: below ? length : 0, clear: fades.clear, power: fades.power, end: open.end };
    // Only a line across an edge can be cut, and only a line with aux rows reaching into a fade (or past
    // an edge) can be faded out under them: their rows are read; any other is its box, whole inside or out.
    // The column's next line counts by the rows it keeps.
    const across = (row: HTMLElement) =>
      [view.top, view.top + view.height].some((edge) => row.offsetTop < edge && row.offsetTop + row.offsetHeight > edge);
    const nearAnEdge = (row: HTMLElement) =>
      row.querySelector("[data-aux]") !== null &&
      (row.offsetTop < view.top + fade.top || row.offsetTop + row.offsetHeight > view.top + view.height - fade.bottom);
    // The line above counts by the rows it keeps (those under its clip).
    const cutAt = top !== null && top !== "gone" ? top.cut : null;
    const rowsFor = (row: HTMLElement, index: number): Row[] => {
      if (column !== null && index === next) {
        let aux = 0;
        return unitsOf(row).filter((one) => !one.aux || aux++ < column.aux);
      }
      if (index === up && cutAt !== null) return rowsOf(row, element).filter((one) => one.top >= cutAt - 0.5);
      return across(row) || nearAnEdge(row) ? rowsOf(row, element) : boxOf(row);
    };
    // The lines before those that show whole are gone, never melting.
    const before = fillAbove && top !== null && top !== "gone" ? rows.flatMap((_, index) => (index <= up - top.whole ? [index] : [])) : [];
    const hidden = new Set([...cutLines(rows.map(rowsFor), view, fade, current < 0 ? null : current), ...(column?.hidden ?? []), ...(top === "gone" ? [up] : []), ...before]);
    const ids = [...hidden].map((index) => rows[index].dataset.line ?? "");
    if (ids.length !== cut.size || ids.some((id) => !cut.has(id))) cut = new Set(ids);
    const nextId = rows[next]?.dataset.line ?? null;
    const kept = column !== null && nextId !== null && !hidden.has(next) ? { id: nextId, count: column.aux } : null;
    if (kept?.id !== auxKept?.id || kept?.count !== auxKept?.count) auxKept = kept;
    const upId = rows[up]?.dataset.line ?? null;
    const clip = cutAt !== null && upId !== null && !hidden.has(up) ? { id: upId, px: Math.round((cutAt - rows[up].offsetTop) * 100) / 100 } : null;
    if (clip?.id !== clipAbove?.id || clip?.px !== clipAbove?.px) clipAbove = clip;
  }

  // `font-display: block` keeps the system font's metrics until Inter arrives, and the lines wrap again when
  // it does: the follow runs once more then, or the current line would rest where the old wrap put it.
  let fontsLoaded = $state(0);
  $effect(() => {
    const onLoaded = () => fontsLoaded++;
    document.fonts.addEventListener("loadingdone", onLoaded);
    return () => document.fonts.removeEventListener("loadingdone", onLoaded);
  });

  // The current line at the anchor; with none, the top, again whenever the scroller's size or the lines'
  // wrap changes (the width rewraps the lines even at the same type). `tick()`, never `requestAnimationFrame`, which
  // stops in a hidden window (measured live 2026-09-06: the lyrics stayed on the first line). The scroll is
  // computed, not `scrollIntoView`, so the anchor can be any fraction and nothing outside scrolls.
  $effect(() => {
    const id = currentIndex === null ? null : lines[currentIndex].id;
    void linePx;
    void fontsLoaded;
    void fades;
    void viewHeight;
    void viewWidth;
    void band;
    void lead;
    void anchorEdge;
    void fillAbove;
    void synced;
    void lines;
    const element = scroller;
    if (element === null) return;
    // A hand scroll rules while its window lasts. `untrack`: a guard, not a dependency.
    if (!shouldAutoFollow(untrack(() => manualScrollAt), Date.now())) return;
    let cancelled = false;
    void tick().then(() => {
      if (cancelled) return;
      // The blank before the first line, from the first two lines as they wrap now: a change lays the list
      // out again, and this effect runs once more on it (it reads `lead`) before it scrolls.
      if (synced) {
        const [first, second] = element.querySelectorAll<HTMLElement>("[data-line]");
        const want = leadBlank(first ?? null, second ?? null, lead, anchor, element.clientHeight, fades.top, anchorEdge);
        if (want !== lead) {
          lead = want;
          return;
        }
      }
      const row = id === null ? null : element.querySelector<HTMLElement>(`[data-line="${CSS.escape(id)}"]`);
      element.scrollTop = anchorScrollTop(row, anchor, element.clientHeight, fades.top, anchorEdge);
      readEdges();
    });
    return () => {
      cancelled = true;
    };
  });

  // A resize rewraps the lines: the edges and the lines they hide are read again even while a hand scroll
  // keeps the follow quiet (the follow reads them too when it runs). `tick()`, after the new wrap.
  $effect(() => {
    void viewWidth;
    void viewHeight;
    let cancelled = false;
    void tick().then(() => {
      if (!cancelled) readEdges();
    });
    return () => {
      cancelled = true;
    };
  });

  function seek(line: LyricLine) {
    if (line.timestampMs !== null && line.timestampMs !== undefined) onSeekLine?.(line);
  }
</script>

<div class="ll">
  {#if pill}
    <SyncPill text={pill.text} label={pill.label ?? null} percent={pill.percent ?? null} kind={pill.kind} top={pillTop} left={padX + indent} right={padX} sync={pill.sync ?? true} />
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions: the wheel and the touch only note a hand scroll, which quiets the follow -->
  <div
    class="ll__scroller"
    data-lyrics-scroller
    bind:this={scroller}
    bind:clientHeight={viewHeight}
    bind:clientWidth={viewWidth}
    onwheel={() => (manualScrollAt = Date.now())}
    ontouchmove={() => (manualScrollAt = Date.now())}
    onscroll={readEdges}
    style:margin-top="{band}px"
    style:margin-bottom="{end}px"
    style:padding="{synced ? 0 : LYRICS.unsyncedLead}px {padX}px 0"
    style:font-size="{linePx}px"
    style:font-weight={LYRICS.weight}
    style:letter-spacing={LYRICS.tracking}
    style:line-height={LYRICS.lineHeight}
    style:gap="{LYRICS.gapEm}em"
    style:text-shadow={shadow ?? undefined}
    style:mask-image={fadeMask(fadeTop, fadeBottom, fades, bottomShape)}
    style:-webkit-mask-image={fadeMask(fadeTop, fadeBottom, fades, bottomShape)}
    data-fade-top={fadeTop}
    data-fade-bottom={fadeBottom}
    data-fade-clear={fades.clear}
    data-fade-power={fades.power}
    data-fade-end-clear={bottomShape.clear}
    data-fade-end-power={bottomShape.power}
    data-clear-top={fades.top}
    data-anchor-at={Math.round(anchor * viewHeight * 100) / 100}
    data-anchor-edge={anchorEdge}
    data-tauri-drag-region={dragRegion(false)}
  >
    <!-- Only timed lyrics have the blank (a flex gap would still part an empty one from the first line). -->
    {#if synced}<div class="ll__space" style:height="{lead}px" aria-hidden="true" data-tauri-drag-region={dragRegion(false)}></div>{/if}
    {#each lines as line, index (line.id)}
      {@const look = lineLook(index, currentIndex, synced, backdrop)}
      {@const auxShown = auxLook(look)}
      {@const words = line.words ?? []}
      {@const seekable = onSeekLine !== undefined && line.timestampMs != null}
      {@const auxLines = aux?.[line.id] ?? []}
      {@const kind = line.isInstrumental ? "instrumental" : words.length > 0 ? "words" : "text"}
      <!-- `data-tauri-drag-region` only when the line does not seek: the bare attribute is "direct click"
           in Tauri, so a seekable line keeping it would drag the window and swallow the tap. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex: the line only takes a tabindex when it is role=button (seekable) -->
      <div
        class="line"
        class:is-seekable={seekable}
        dir="auto"
        data-line={line.id}
        data-active={look.role === "current" ? "true" : "false"}
        data-cut={cut.has(line.id) ? "true" : undefined}
        data-clip-top={clipAbove?.id === line.id ? clipAbove.px : undefined}
        data-contrast={lineMark(look.role, kind)}
        data-content
        style:--dim={line.isInstrumental ? 1 : look.opacity}
        style:opacity={line.isInstrumental ? look.opacity : undefined}
        style:filter={look.blurPx ? `blur(${look.blurPx}px)` : undefined}
        style:clip-path={clipAbove?.id === line.id ? `inset(${clipAbove.px}px -100vmax -100vmax -100vmax)` : undefined}
        style:padding-inline-start={indent ? `${indent}px` : undefined}
        data-tauri-drag-region={dragRegion(seekable)}
        role={seekable ? "button" : undefined}
        tabindex={seekable ? -1 : undefined}
        aria-label={seekable && !line.isInstrumental ? `${t("goToLine")}: ${line.text}` : undefined}
        onclick={() => seekable && seek(line)}
        onkeydown={(event) => {
          if (seekable && (event.key === "Enter" || event.key === " ")) {
            event.preventDefault();
            seek(line);
          }
        }}
      >
        {#if line.isInstrumental}
          <!-- The dots take the text's place, in the same row of the list: that is how they share the
               look and the scroll with no parallel path. The gap's end comes from the AUGMENTED list. -->
          <InstrumentalDots
            startMs={line.timestampMs ?? 0}
            endsAtMs={instrumentalEndsAtMs(lines, index)}
            positionMs={lyricTimeMs}
            size={INSTRUMENTAL_LYRIC_DOTS.size}
            gap={INSTRUMENTAL_LYRIC_DOTS.gap}
            track={INSTRUMENTAL_LYRIC_DOTS.track}
          />
        {:else if words.length > 0}
          <!-- Karaoke: marked by colour only (anything that changes the advance width reflows the line), its
               tone's alpha times the line's (`--dim`). The joiner is inside each piece, so the spans stay
               glued. Each span keeps the drag region: a bare text node is no event target, and wrapping
               words would otherwise kill the drag. -->
          {#each wordPieces(words, look.role === "current" ? activeWord : null, lineRole(index, currentIndex, synced)) as piece, wordIndex (wordIndex)}<span
              class="line__word"
              style:--tone={WORD_TONE_ALPHAS[piece.tone]}
              data-contrast={wordMark(look.role, piece.tone)}
              data-tauri-drag-region={dragRegion(seekable)}>{piece.text}</span
            >{/each}
        {:else}
          {line.text}
        {/if}
        {#each auxLines as text, auxIndex (auxIndex)}
          <!-- Inside the line, whose alpha (`--dim`) it takes: its own is the ratio, so it shows at `auxLook`'s. -->
          <span
            class="line__aux"
            data-aux
            data-cut={auxKept?.id === line.id && auxIndex >= auxKept.count ? "true" : undefined}
            data-contrast={auxShown.role}
            data-content
            style:font-size="{auxShown.sizeRatio}em"
            style:font-weight={auxShown.weight}
            style:--aux={auxShown.opacity / look.opacity}
            data-tauri-drag-region={dragRegion(seekable)}>{text}</span
          >
        {/each}
      </div>
    {/each}
    {#if synced}<div class="ll__space" style:height="{trail}px" aria-hidden="true" data-tauri-drag-region={dragRegion(false)}></div>{/if}
  </div>
</div>

<style>
  /* A flex column, so the scroller's band (its top margin) stays inside: in a block it would collapse
     through this parent and push the pill down with it. */
  .ll {
    position: relative;
    display: flex;
    flex-direction: column;
    width: 100%;
    height: 100%;
  }
  /* Positioned, so a line's `offsetTop` is measured from here (the follow's arithmetic). */
  .ll__scroller {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    overflow-y: auto;
    scrollbar-width: none;
    color: #fff;
    text-align: start;
  }
  .ll__scroller::-webkit-scrollbar {
    display: none;
  }
  .ll__space {
    flex: none;
  }
  /* The line's text at its alpha (`--dim`, registered in tokens.css so it moves): its shadow stays whole. */
  .line {
    flex: none;
    margin: 0;
    overflow-wrap: anywhere;
    color: rgba(255, 255, 255, var(--dim));
    transition:
      --dim 0.25s ease-out,
      opacity 0.25s ease-out,
      filter 0.25s ease-out;
  }
  .line__word {
    color: rgba(255, 255, 255, calc(var(--dim) * var(--tone)));
  }
  /* Across an edge where the fade cannot melt it (`cutLines`), or past the column's end (`columnBottom`):
     hidden whole, never cut hard. The line above's rows above the scroller's top go by a clip at a row's
     edge (`clipAbove`), its other rows whole. */
  .line[data-cut],
  .line__aux[data-cut] {
    visibility: hidden;
  }
  .line.is-seekable {
    cursor: pointer;
  }
  /* The dots start where the line's text would: at the line's start, not centred. */
  .ll .line :global(.instr) {
    margin-inline: 0 auto;
  }
  .line__aux {
    display: block;
    color: rgba(255, 255, 255, calc(var(--dim) * var(--aux)));
    margin-top: 0.2em;
    line-height: 1.25;
    letter-spacing: 0;
  }
  @media (prefers-reduced-motion: reduce) {
    .line {
      transition: none;
    }
  }
</style>
