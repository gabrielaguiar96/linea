<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte (a lista da letra: a linha atual seguida, a rolagem manual que cala o seguir, o karaokê por palavra, as bolinhas do instrumental na linha e o toque na linha que busca; agora no meio em uma coluna e ao início em duas, com a faixa reservada do selo e a linha auxiliar) -->
<script lang="ts" module>
  /** Where lyrics with no timing are being read: the line at the top and how far into it, of the lyrics `key`. It outlives
   *  the list, which the queue, the bar and Home take away: only another song, or other lyrics, begin at the top. */
  const reading: { key: string; line: string | null; part: number } = { key: "", line: null, part: 0 };
  /** Another song plays: the same one, when it comes again, begins at the top too. */
  export const forgetReading = () => void (reading.key = "");
  /** Of a line on the way between two forms: how wide its first row is, at the lyrics' own size, whether it is all there is of
   *  the line, and whether it starts at the right. */
  export type FirstRow = { width: number; whole: boolean; fromRight: boolean };
</script>

<script lang="ts">
  import { tick, untrack } from "svelte";
  import { lineRole } from "./design";
  import { lineLanguage, readingLanguage } from "./lyricLanguage";
  import { t } from "./i18n";
  import { letGo } from "./animations";
  import InstrumentalDots from "./InstrumentalDots.svelte";
  import { isJoined } from "./joined";
  import { type Fade, LINE_STEP, NO_STAGE, type Stage, type Straight, fadeAlong, straight } from "./lineStep";
  import { INSTRUMENTAL_LYRIC_DOTS, type LyricLine, instrumentalEndsAtMs } from "./instrumental";
  import { type BackdropLookName, LYRICS, EVEN, auxLook, cutLines, fadeMask, lineLook, lineMark, lyricFade, openEnd, openHead, wordMark } from "./look";
  import { shouldAutoFollow } from "./playhead";
  import { type RowsWay, breaksOf, cutAt, piecesAt, rowShift } from "./rows";
  import { textRows } from "./textRows";
  import { type AnchorEdge, anchorScrollTop, leadBlank, middleAnchor } from "./playingLayout";
  import { SYNC_PILL_BAND } from "./syncPill";
  import { WORD_TONE_ALPHAS, currentWordIndex, wordPieces } from "./wordHighlight";

  /**
   * The lyrics, as every surface shows them: big, in the middle of one column and, beside the cover or the clip, at
   * each line's own start (`dir="auto"`),
   * the current line white and the others receding by distance (`lineLook`, by the ladder of the backdrop
   * under them: the column's sharp, the others' with the lines two or more away blurred), with no blend
   * or scale, and no shadow but the column's (`shadow`: over its nearly sharp cover, every line carries the soft one of
   * `LYRICS.columnShadow`, whole). A line recedes by its text's colour, not by `opacity`, which would fade
   * its shadow with it (the approved column, `coluna-capa-nitida.png`, keeps the shadow at 0.45 on every
   * line): `--dim` is the line's alpha, its words' and its aux lines' colours are white at it times their
   * own (`--tone`, `--aux`), and it moves (`@property --dim`, tokens.css), so
   * a karaoke line fades in and out with its words. The instrumental row, dots with no text, keeps
   * `opacity`, and so do letters that touch (`isJoined`), whose shadow is made as much stronger (`LYRICS.joinedShadow`). From one line to the next the list slides and the light passes in one step (`lineStep.ts`). The current line's middle (or its top, `anchorEdge`) rests at `anchor` of the
   * scroller's height. The blank before the first line puts it where the line above the current one rests,
   * and the second line at the anchor (`leadBlank`); the blank after the last lets it reach the anchor.
   * Lyrics without timing start near the top (`LYRICS.unsyncedLead` under the band), all at one look and at
   * 85% of the size (`LYRICS.unsyncedScale`).
   *
   * The sync pill is drawn over this by its parent (`Playing.svelte`): while `reserveBand`, the current line rests as
   * if the lyrics started `SYNC_PILL_BAND` below the top whether or not the pill shows, so the lines never jump when it
   * comes or goes, and no line is ever drawn under it: the lines above go up over the empty band and melt at
   * the top, and nothing is drawn in it while the pill is there. The scroller ends `end` px above the parent's bottom (the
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
    centred = false,
    shadow = null,
    backdrop = "blurred",
    anchor = 0.5,
    anchorEdge = "middle",
    pill,
    reserveBand,
    above = 0,
    below = 0,
    moving = false,
    dots = null,
    way = null,
    bare = false,
    end = 0,
    aux = null,
    language = null,
    stage = NO_STAGE,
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
    /** Every row in the middle, as the pill: the column's. */
    centred?: boolean;
    /** The lines' `text-shadow` (the column's, `LYRICS.columnShadow`); `null`, none. */
    shadow?: string | null;
    /** The backdrop under the lines: it picks their ladder (`LINE_LADDERS`). */
    backdrop?: BackdropLookName;
    /** Where the current line rests, as a fraction of the scroller's height. */
    anchor?: number;
    /** The part of the current line at the anchor: its middle, or its top (`AnchorEdge`). */
    anchorEdge?: AnchorEdge;
    /** A pill is in the band: no line is drawn there. */
    pill: boolean;
    reserveBand: boolean;
    /** How much more is drawn over the lyrics' box and under it, on the way from a form that shows more of them: no
     *  line moves for it. */
    above?: number;
    below?: number;
    /** The lyrics are on their way between two forms: what an edge or the other backdrop changes passes (CSS). */
    moving?: boolean;
    /** The current line's dots on the way to the bar's, or from them, and how far under the line's top (`dotsBetween`). */
    dots?: { size: number; gap: number; down: number } | null;
    /** Where the lines' rows are on that way (`cutRows`); `null`, at rest. */
    way?: RowsWay | null;
    /** The ends are drawn whole: who shows the lyrics melts them (`ends`). */
    bare?: boolean;
    /** How far above this parent's bottom the scroller ends, in px (the column's, `columnLyricsEnd`); 0, at it. */
    end?: number;
    aux?: Record<string, string[]> | null;
    /** The lyrics' language, when it is known. */
    language?: string | null;
    /** What a change of line depends on that only the App knows (`straight`). */
    stage?: Stage;
    /** A tap on a timed line seeks to it; absent, the lines are only shown (and drag the window). */
    onSeekLine?: (line: LyricLine) => void;
    /** Whether the lyrics drag the window (`data-tauri-drag-region`). The YouTube mode's panel does not. */
    drag?: boolean;
  } = $props();

  /** The drag attribute's value: on (`""`) where the lyrics drag and the spot does not seek, else absent. */
  const dragRegion = (seekable: boolean) => (drag && !seekable ? "" : undefined);

  let scroller = $state<HTMLDivElement | null>(null);
  /** The lines, inside the scroller: what the step slides. */
  let list = $state<HTMLDivElement | null>(null);
  let viewHeight = $state(0);
  /** The scroller's width: a width-only resize rewraps the lines (the type sits at its cap from ~507 px). */
  let viewWidth = $state(0);
  /** When the lyrics were last scrolled by hand: the follow keeps quiet for a while after it. */
  let manualScrollAt = $state<number | null>(null);

  const band = $derived(reserveBand ? SYNC_PILL_BAND : 0);
  /** How much of the scroller is over where the current line's room starts: the pill's band. */
  const over = $derived(band + above);
  /** How much of it is not drawn: that band, while the pill is in it. */
  const edge = $derived(pill ? over : 0);
  const area = $derived(viewHeight - over - below);
  /** The size the lines are drawn at: lyrics without timing are smaller (`LYRICS.unsyncedScale`). */
  const linePx = $derived(synced ? fontPx : fontPx * LYRICS.unsyncedScale);
  /** The place of a line in the lyrics; `null`, not there. */
  function placeOf(id: string | null): number | null {
    const index = id === null ? -1 : lines.findIndex((line) => line.id === id);
    return index < 0 ? null : index;
  }
  const currentIndex = $derived(placeOf(currentLineId));
  // Lyric time: the track position minus the calibration offset (a line plays at `timestamp + offset`).
  const lyricTimeMs = $derived(positionMs - calibrationOffsetMs);
  const activeWord = $derived(currentWordIndex(lines, currentLineId, lyricTimeMs));
  /**
   * The blank before the first line, measured on the first two lines by the follow (`leadBlank`): the first
   * in the slot above the anchor, the second at it. The blank after the last lets it rest at the anchor.
   * Timed lyrics only.
   */
  let lead = $state(0);
  const trail = $derived(Math.round((1 - anchor) * area) + below);
  /** `anchor`, as a fraction of the whole scroller. */
  const rest = $derived(viewHeight > 0 ? (over + anchor * area) / viewHeight : anchor);

  /**
   * An end of the scroller with a line past it melts, by one mask on every surface: only the row across the edge is
   * undrawn, so no crumb of it shows, and the rest rises evenly from nothing (`openHead` at the top, `openEnd` at the
   * bottom). No letter is ever cut by an edge, still or moving: nothing but the mask ends the text there. An end with
   * nothing past it does not fade: the line there is whole, as side by side and the YouTube
   * mode draw their last line (lote 1, frame 2). On
   * every surface, while the follow leads, the line above the current one melts only where it does not fit. The lengths
   * are on the scroller (`data-fade-*`, from `data-edge` down, and the room the current line keeps at the top,
   * `data-clear-top`, with the anchor, `data-anchor-*`) for the gallery, which measures a line through the mask.
   */
  const middle = $derived(middleAnchor(anchor, anchorEdge, linePx, area));
  const fades = $derived(lyricFade(linePx, area, middle));
  /** How near the top the current line may rest, whether or not the pill is in its band: a fade fits above it. */
  const clearTop = $derived(over + fades.top);
  let more = $state({ above: false, below: false });
  /** Each end's fade as read with the edges: `openHead`'s at the top, `openEnd`'s at the bottom. */
  let topEnd = $state.raw<Fade>({ length: 0, shape: EVEN });
  let bottomEnd = $state.raw<Fade>({ length: 0, shape: EVEN });
  const sameEnd = (a: Fade, b: Fade) => a.length === b.length && a.shape.clear === b.shape.clear && a.shape.power === b.shape.power;
  const fadeTop = $derived(more.above ? topEnd.length : 0);
  const fadeBottom = $derived(more.below ? bottomEnd.length : 0);
  const mask = $derived(bare ? undefined : fadeMask(fadeTop, fadeBottom, topEnd.shape, bottomEnd.shape, edge));
  /**
   * The lines hidden whole because the fade cannot soften them (`cutLines`): a row across an edge, past its
   * clear zone. Read with the edges, after each follow and scroll; the follow never reads it, so it cannot loop.
   */
  let cut = $state<ReadonlySet<string>>(new Set());
  /**
   * A line's rows of text in the scroller's coordinates, as the gallery reads them (`textRows`): `cutLines` takes the
   * line and its aux rows as one unit. A line with no text (the instrumental dots) is its box.
   */
  type Row = { top: number; height: number; aux?: boolean };
  /** What the edges show, as read for where the list rests. */
  type Edges = { more: { above: boolean; below: boolean }; top: Fade; bottom: Fade; cut: ReadonlySet<string> };
  /** Where the lines are laid out from, in the window: the step's slide (`slid`) moves what is drawn, not that. */
  const originOf = (element: HTMLElement) => element.getBoundingClientRect().top / scaleOf(element) - element.scrollTop + slid();
  /** The box's size as it is laid out now, before the page's own observer says it (after the next layout). */
  export function measure() {
    if (scroller !== null) [viewHeight, viewWidth] = [scroller.clientHeight, scroller.clientWidth];
  }
  /** How much bigger than laid out it is drawn, on the way between two forms: what the screen's boxes are divided by. */
  const scaleOf = (element: HTMLElement) => (element.offsetWidth > 0 ? element.getBoundingClientRect().width / element.offsetWidth : 1);
  /** Where the current line's top rests, from the lyrics' own top, as laid out; the box's top with none. The list may
   *  still slide to it (`slid`). */
  export function lineTop(): number {
    const row = scroller?.querySelector<HTMLElement>('[data-active="true"]');
    return scroller && row ? scroller.offsetTop + row.offsetTop - scroller.scrollTop : 0;
  }
  /** The mask at rest in numbers, so it goes with the form (`Playing`): from this parent's own edges, as laid out, where
   *  each end starts to be drawn, where it is whole, and its curve. */
  export function ends(): { headFrom: number; headTo: number; headCurve: number; footFrom: number; footTo: number; footCurve: number } {
    const [head, foot] = [(scroller?.offsetTop ?? 0) + edge, end - below];
    return {
      headFrom: head + fadeTop * topEnd.shape.clear,
      headTo: head + fadeTop,
      headCurve: topEnd.shape.power,
      footFrom: foot + fadeBottom * bottomEnd.shape.clear,
      footTo: foot + fadeBottom,
      footCurve: bottomEnd.shape.power,
    };
  }
  /**
   * Between two forms the rows go from the start of the text to its middle, or back, each by its own room, which
   * `text-align` cannot do: every line is drawn as the rows it wraps in, a box each, and `Playing` says how far along
   * they are and how wide the text is there (`way`). `null`, at rest: plain text.
   * By the text they were cut from, so another song's line never wears them.
   */
  let rows = $state.raw<ReadonlyMap<string, readonly number[]> | null>(null);
  /** The lines whose start is the right. */
  let fromRight = $state.raw<ReadonlySet<string>>(new Set());
  const keyOf = (id: string, text: string) => `${id} ${text.trimEnd()}`;
  const breaksIn = (id: string, text: string): readonly number[] | null => rows?.get(keyOf(id, text)) ?? null;
  /** `turns`: the row that turns into the bar's line. */
  const shiftOf = (line: LyricLine, turns = false) => (way === null || rows === null ? undefined : rowShift(way, fromRight.has(line.id), turns));
  /** To the bar the current line becomes the bar's, which is one row and has the next line under it: the other rows go as
   *  that one comes, or both would be read at once. */
  const restOf = (first: boolean) => (first || rows === null ? undefined : way?.rest);
  /** The lines as rows, from how they wrap now; those far out of sight stay as they are. It gives the first row of each, by
   *  the line: any of them may be the current one before the way is over. */
  export function cutRows(): ReadonlyMap<string, FirstRow> {
    if (scroller === null) return new Map();
    const cuts = new Map<string, readonly number[]>();
    const right = new Set<string>();
    const first = new Map<string, FirstRow>();
    const scale = scaleOf(scroller);
    const [from, to] = [scroller.scrollTop - scroller.clientHeight, scroller.scrollTop + 2 * scroller.clientHeight];
    for (const line of scroller.querySelectorAll<HTMLElement>("[data-line]")) {
      if (line.offsetTop + line.offsetHeight < from || line.offsetTop > to) continue;
      const texts = (within: Element) => {
        const nodes: Text[] = [];
        const walker = document.createTreeWalker(within, NodeFilter.SHOW_TEXT);
        for (let node = walker.nextNode(); node; node = walker.nextNode()) if (within !== line || node.parentElement?.closest("[data-aux]") === null) nodes.push(node as Text);
        return nodes;
      };
      const add = (id: string, nodes: Text[]) => {
        const breaks = breaksOf(nodes);
        cuts.set(keyOf(id, nodes.map((node) => node.data).join("")), breaks);
        return breaks;
      };
      const id = line.dataset.line ?? "";
      const whole = add(id, texts(line)).length === 0;
      const fromRight = getComputedStyle(line).direction === "rtl";
      if (fromRight) right.add(id);
      first.set(id, { width: widthOfFirstRow(line) / scale, whole, fromRight });
      line.querySelectorAll("[data-aux]").forEach((span, index) => add(`${line.dataset.line}/${index}`, texts(span)));
    }
    rows = cuts;
    fromRight = right;
    return first;
  }
  function widthOfFirstRow(line: HTMLElement): number {
    const dots = line.querySelector(".instr");
    const range = document.createRange();
    range.selectNodeContents(line);
    const boxes = (dots ? [dots.getBoundingClientRect()] : Array.from(range.getClientRects())).filter((box) => box.width > 0);
    const top = boxes.reduce((least, box) => (box.top < least.top ? box : least), boxes[0]);
    const row = boxes.filter((box) => box.top < top.top + top.height / 2);
    return row.length === 0 ? 0 : Math.max(...row.map((box) => box.right)) - Math.min(...row.map((box) => box.left));
  }
  /** The lines as plain text again: at rest, and before they are cut anew. */
  export function wholeRows() {
    rows = null;
  }
  function rowsOf(line: HTMLElement, element: HTMLElement): Row[] {
    const origin = originOf(element);
    const scale = scaleOf(element);
    const rows = textRows(line, scale).map(({ top, bottom, aux }) => ({ top: top / scale - origin, height: (bottom - top) / scale, aux }));
    return rows.length === 0 ? [{ top: line.offsetTop, height: line.offsetHeight }] : rows;
  }
  function edgesOf(element: HTMLElement): Edges {
    const rows = Array.from(element.querySelectorAll<HTMLElement>("[data-line]"));
    // The layout is read once for all the rules below: each line's box, and the rows of the few lines they ask about.
    const boxes: Row[] = rows.map((row) => ({ top: row.offsetTop, height: row.offsetHeight }));
    const read = new Map<number, Row[]>();
    const rowsAt = (index: number): Row[] => {
      const known = read.get(index) ?? rowsOf(rows[index], element);
      read.set(index, known);
      return known;
    };
    const first = boxes[0];
    const last = boxes[boxes.length - 1];
    const view = { top: element.scrollTop + edge, height: element.clientHeight - edge };
    const end = view.top + view.height;
    const currentId = currentIndex === null ? null : (lines[currentIndex]?.id ?? null);
    const current = rows.findIndex((row) => row.dataset.line === currentId);
    // While the follow leads (a hand scroll keeps the default rules): the line above the current one, read by its rows
    // (`openHead`).
    const following = synced && untrack(() => shouldAutoFollow(manualScrollAt, Date.now()));
    const up = following && current > 0 ? current - 1 : -1;
    /** The current line, while the lyrics follow it: it never melts at an end, however long (`openEnd`). */
    const held = following && current >= 0 ? boxes[current] : null;
    /** The rows across the scroller's `at`, but the held line's: how much shows inside it, and whose they are. */
    const crossing = (at: number, inside: (row: Row) => number) =>
      boxes
        .flatMap((box, index) => (box !== held && box.top < at && box.top + box.height > at ? rowsAt(index).map((one) => ({ one, index })) : []))
        .filter(({ one }) => one.top < at - 0.5 && one.top + one.height > at + 0.5)
        .map(({ one, index }) => ({ inside: inside(one), index }))
        .reduce((most, one) => (one.inside > most.inside ? one : most), { inside: 0, index: -1 });
    const lineBox = linePx * LYRICS.lineHeight;
    const head = crossing(view.top, (row) => row.top + row.height - view.top);
    // The first row of the line above that starts inside.
    const above = up < 0 ? undefined : rowsAt(up).find((row) => row.top >= view.top - 0.5);
    const headEnd: Fade = openHead(
      following
        ? {
            crossing: head.inside,
            melts: head.index === up ? (above?.height ?? lineBox) : 0,
            above: above === undefined ? Infinity : above.top - view.top,
            current: held === null ? Infinity : held.top - view.top,
          }
        : null,
      lineBox,
      view.height,
    );
    const footEnd: Fade = openEnd(crossing(end, (row) => end - row.top).inside, fades.bottom, lineBox, held === null ? Infinity : end - held.top - held.height);
    const length = footEnd.length;
    const pastTop = first !== undefined && first.top < view.top - 0.5;
    const below = last !== undefined && last.top + last.height > end + 0.5;
    const fade = { top: pastTop ? headEnd.length : 0, bottom: below ? length : 0, ...headEnd.shape, end: footEnd.shape };
    // Only a line across an edge can be cut, and only a line with aux rows reaching into a fade (or past
    // an edge) can be faded out under them: their rows are read; any other is its box, whole inside or out.
    const across = (box: Row) => [view.top, end].some((edge) => box.top < edge && box.top + box.height > edge);
    const nearAnEdge = (box: Row, index: number) =>
      aux !== null &&
      (box.top < view.top + fade.top || box.top + box.height > end - fade.bottom) &&
      rows[index].querySelector("[data-aux]") !== null;
    const rowsFor = (box: Row, index: number): Row[] => (across(box) || nearAnEdge(box, index) ? rowsAt(index) : [box]);
    // The line above melts at the top however little of it is left, its aux rows too.
    const hidden = cutLines(boxes.map(rowsFor), view, fade, current < 0 ? null : current).filter((index) => index !== up);
    const ids = hidden.map((index) => rows[index].dataset.line ?? "");
    return {
      more: { above: pastTop, below },
      top: headEnd,
      bottom: footEnd,
      cut: new Set(ids),
    };
  }
  function showFades(above: boolean, below: boolean, top: Fade, bottom: Fade) {
    if (above !== more.above || below !== more.below) more = { above, below };
    if (!sameEnd(bottom, bottomEnd)) bottomEnd = bottom;
    if (!sameEnd(top, topEnd)) topEnd = top;
  }
  /** Where the lyrics were scrolled to when the edges were last read: the event of our own scroll has nothing to read. */
  let readAt = -1;
  /** Reads the edges and shows them. During a step they are where it ends: the lines the edges hide or let go fade
   *  with it (CSS), and so do the fades (`stepFades`). */
  function readEdges() {
    if (scroller === null) return;
    readAt = scroller.scrollTop;
    const edges = edgesOf(scroller);
    if (edges.cut.size !== cut.size || [...edges.cut].some((id) => !cut.has(id))) cut = edges.cut;
    if (step !== null) {
      step.to = { top: edges.more.above ? edges.top : { ...edges.top, length: 0 }, bottom: edges.more.below ? edges.bottom : { ...edges.bottom, length: 0 } };
      stepFades();
    } else showFades(edges.more.above, edges.more.below, edges.top, edges.bottom);
  }

  /** The step going on: the list's slide, the frame that asks for the next one, and the fades from it and to it. */
  type Ends = { top: Fade; bottom: Fade };
  let step: { slide: Animation; frame: number; away: number; from: Ends; to: Ends } | null = null;
  /** The change of line is a step: the list slides, the light passes and what an edge hides or lets go fades, and
   *  nothing of it ever does otherwise. Said before the change is drawn (`straight`); what only the new layout says
   *  takes it back before any frame (the follow). */
  let stepping = $state(false);
  /** Why the last change of line went straight there, or `slid`; for the e2e (`data-step`). */
  let went = $state<Straight | "slid">("first");

  /** How far under its place the list is drawn. */
  export const slid = () => (step === null || list === null ? 0 : new DOMMatrixReadOnly(getComputedStyle(list).transform).m42);

  /** On the way between two forms the step goes by that way's clock, `ms` more of it: by its own, a frame held up left what
   *  goes along with the list (the bar's line) behind it, 19 px on a slow Mac. How far under its place it is drawn then. */
  export function slideOn(ms: number): number {
    if (step === null) return 0;
    const { slide } = step;
    slide.pause();
    const at = Number(slide.currentTime ?? 0) + ms;
    if (at < LINE_STEP.durationS * 1_000) slide.currentTime = at;
    else slide.finish();
    return slid();
  }
  /** That way is over: the step goes on by itself. */
  export function slideAlone() {
    if (step?.slide.playState === "paused") step.slide.play();
  }

  function stepFades() {
    if (step === null) return;
    const at = step.slide.effect?.getComputedTiming().progress ?? 0;
    const away = step.away;
    const between = (from: Fade, to: Fade) => (from.length > 0 || to.length > 0 ? fadeAlong(from, to, at, away, linePx) : to);
    const [top, bottom] = [between(step.from.top, step.to.top), between(step.from.bottom, step.to.bottom)];
    showFades(top.length > 0, bottom.length > 0, top, bottom);
  }

  /** The list goes to `top` from where it is drawn, a step in progress included, with the light. The scroll is there at
   *  once, whatever frames the page has, and what slides back to it is only drawn. */
  function slideTo(element: HTMLElement, moving: HTMLElement, top: number, drawnAt: number) {
    const none = (fade: Fade, shown: boolean): Fade => (shown ? fade : { ...fade, length: 0 });
    const from: Ends = { top: none(topEnd, more.above), bottom: none(bottomEnd, more.below) };
    stopSlide();
    element.scrollTop = top;
    const slide = moving.animate([{ transform: `translateY(${element.scrollTop - drawnAt}px)` }, { transform: "translateY(0)" }], {
      duration: LINE_STEP.durationS * 1_000,
      easing: LINE_STEP.css,
    });
    step = { slide, frame: 0, away: Math.abs(element.scrollTop - drawnAt), from, to: from };
    slide.onfinish = () => {
      if (step?.slide !== slide) return;
      endStep();
      readEdges();
    };
    const onFrame = () => {
      if (step?.slide !== slide) return;
      stepFades();
      step.frame = requestAnimationFrame(onFrame);
    };
    step.frame = requestAnimationFrame(onFrame);
  }

  /** The list is drawn where it is scrolled to, and the light is on its line. */
  function endStep() {
    if (step === null && !stepping) return;
    stopSlide();
    stepping = false;
  }

  function stopSlide() {
    if (step === null) return;
    const { slide, frame } = step;
    step = null;
    cancelAnimationFrame(frame);
    letGo(slide);
  }

  /** The person's own scroll: it goes on from where the list is drawn. */
  function byHand() {
    manualScrollAt = Date.now();
    if (step === null || scroller === null) return;
    const drawnAt = scroller.scrollTop - slid();
    endStep();
    scroller.scrollTop = drawnAt;
    readEdges();
  }

  // Before the change of line is drawn: whether it is a step (`straight`), for the list and for the light.
  let drawn: { id: string | null; track: string; seeks: number } | null = null;
  $effect.pre(() => {
    // Without timing there is no line to come from.
    const now = synced ? { id: currentLineId, track: stage.track, seeks: stage.seeks } : null;
    untrack(() => {
      const before = drawn;
      drawn = now;
      if (before !== null && now !== null && before.id === now.id) return;
      const why = straight({
        // `null` is before the first line; a line these lyrics do not have, `null` for `straight`.
        from: before === null || before.track !== now?.track ? null : before.id === null ? -1 : (placeOf(before.id) ?? null),
        to: currentIndex ?? -1,
        sought: before?.seeks !== now?.seeks,
        byHand: !shouldAutoFollow(manualScrollAt, Date.now()),
        hidden: stage.hidden,
        reduced: matchMedia("(prefers-reduced-motion: reduce)").matches,
      });
      stepping = why === null;
      went = why ?? "slid";
    });
  });

  // Out of sight a step has no frames to end with.
  $effect(() => {
    if (!stage.hidden) return;
    untrack(() => {
      if (step === null) return;
      endStep();
      readEdges();
    });
  });
  $effect(() => endStep);

  // `font-display: block` keeps the system font's metrics until Inter arrives, and the lines wrap again when
  // it does: the follow runs once more then, or the current line would rest where the old wrap put it.
  let fontsLoaded = $state(0);
  $effect(() => {
    const onLoaded = () => fontsLoaded++;
    document.fonts.addEventListener("loadingdone", onLoaded);
    return () => document.fonts.removeEventListener("loadingdone", onLoaded);
  });

  /** Whose lyrics these are, and which: the song, and its text with no timing or with it. */
  const lyricsKey = $derived([stage.track, String(synced), ...lines.filter((line) => !line.isInstrumental).map((line) => line.text)].join("\n"));
  // Another song's lyrics, or other ones for this song, owe nothing to the scroll by hand of those before.
  let scrolledIn: string | null = null;
  $effect.pre(() => {
    if (scrolledIn === lyricsKey) return;
    scrolledIn = lyricsKey;
    untrack(() => (manualScrollAt = null));
  });
  /** The line at the top of lyrics with no timing, as they were scrolled. */
  function noteReading(element: HTMLElement) {
    const line = Array.from(element.querySelectorAll<HTMLElement>("[data-line]")).find((row) => row.offsetTop + row.offsetHeight > element.scrollTop + over);
    const at = element.scrollTop <= 0 || !line ? null : line;
    Object.assign(reading, { key: lyricsKey, line: at?.dataset.line ?? null, part: at ? (element.scrollTop + over - at.offsetTop) / at.offsetHeight : 0 });
  }
  /** Where they are scrolled to for that line to be there again. */
  function readingTop(element: HTMLElement): number {
    if (reading.key !== lyricsKey) Object.assign(reading, { key: lyricsKey, line: null, part: 0 });
    const line = reading.line === null ? null : element.querySelector<HTMLElement>(`[data-line="${CSS.escape(reading.line)}"]`);
    return line === null ? 0 : line.offsetTop + reading.part * line.offsetHeight - over;
  }

  // The current line at the anchor; with none, the top, again whenever the scroller's size or the lines'
  // wrap changes (the width rewraps the lines even at the same type). `tick()`, never `requestAnimationFrame`, which
  // stops in a hidden window (measured live 2026-09-06: the lyrics stayed on the first line). The scroll is
  // computed, not `scrollIntoView`, so the anchor can be any fraction and nothing outside scrolls. A step (`stepping`)
  // slides there; anything else is there at once. Lyrics with no timing have no line to follow: they begin at the top and
  // stay where they are being read.
  /** The line last put at the anchor, and where the list was scrolled to for it. */
  let followed: { id: string | null; top: number } | null = null;
  $effect(() => {
    const id = currentIndex === null ? null : lines[currentIndex].id;
    void linePx;
    void fontsLoaded;
    void fades;
    void viewHeight;
    void viewWidth;
    void rest;
    void lead;
    void anchorEdge;
    void synced;
    void lines;
    void aux; // turned on or off, the lines above take another height
    void lyricsKey;
    const element = scroller;
    if (element === null) return;
    // A hand scroll rules while its window lasts. `untrack`: a guard, not a dependency.
    if (synced && !shouldAutoFollow(untrack(() => manualScrollAt), Date.now())) return;
    let cancelled = false;
    void tick().then(() => {
      if (cancelled) return;
      // The blank before the first line, from the first two lines as they wrap now: a change lays the list
      // out again, and this effect runs once more on it (it reads `lead`) before it scrolls.
      if (synced) {
        const [first, second] = element.querySelectorAll<HTMLElement>("[data-line]");
        const want = leadBlank(first ?? null, second ?? null, lead, rest, element.clientHeight, clearTop, anchorEdge);
        if (want !== lead) {
          lead = want;
          return;
        }
      }
      if (!synced) {
        followed = null;
        endStep();
        element.scrollTop = readingTop(element);
        readEdges();
        return;
      }
      const restOf = (line: string | null) =>
        anchorScrollTop(line === null ? null : element.querySelector<HTMLElement>(`[data-line="${CSS.escape(line)}"]`), rest, element.clientHeight, clearTop, anchorEdge, over);
      const top = restOf(id);
      const before = followed;
      followed = { id, top };
      const drawnAt = element.scrollTop - slid();
      // The line before would rest elsewhere now: the lyrics are laid out anew, by whatever it was.
      const anew = before === null || Math.abs(restOf(before.id) - before.top) >= 1;
      const why = anew ? "layout" : Math.abs(top - drawnAt) > element.clientHeight ? "far" : null;
      if (stepping && why === null && list !== null) {
        // The same line, asked again: its step goes on.
        if (before?.id !== id) slideTo(element, list, top, drawnAt);
      } else {
        if (stepping && why !== null) went = why;
        endStep();
        element.scrollTop = top;
      }
      readEdges();
    });
    return () => {
      cancelled = true;
    };
  });

  // A resize rewraps the lines, and the pill takes its band or frees it: the edges and the lines they hide are
  // read again even while a hand scroll keeps the follow quiet (the follow reads them too when it runs). `tick()`,
  // after the new wrap.
  $effect(() => {
    void viewWidth;
    void viewHeight;
    void edge;
    void aux;
    let cancelled = false;
    void tick().then(() => {
      if (!cancelled) readEdges();
    });
    return () => {
      cancelled = true;
    };
  });

  function scrolled() {
    if (scroller === null || scroller.scrollTop === readAt) return;
    if (!synced) noteReading(scroller);
    readEdges();
  }

  const seeks = (line: LyricLine) => onSeekLine !== undefined && line.timestampMs != null;
  function seek(line: LyricLine) {
    if (seeks(line)) onSeekLine?.(line);
  }

  /** The line the keyboard is on. */
  let focused = $state<string | null>(null);
  /** The one line Tab stops at: that one, else the current, else the first. The arrows go from it to the others. */
  const tabStop = $derived.by(() => {
    const stops = [focused, currentLineId].map((id) => lines.find((line) => line.id === id && seeks(line)));
    return (stops[0] ?? stops[1] ?? lines.find(seeks))?.id ?? null;
  });
  const SCROLL_KEYS = ["ArrowDown", "ArrowUp", "PageDown", "PageUp", "Home", "End"];
  /** The arrows go from line to line, each where the current one rests, and are a scroll by hand as the wheel is. */
  async function onLineKey(event: KeyboardEvent, line: LyricLine) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      seek(line);
      return;
    }
    const stops = lines.filter(seeks);
    const at = stops.indexOf(line);
    const to = { ArrowDown: stops[at + 1], ArrowUp: stops[at - 1], Home: stops[0], End: stops.at(-1) }[event.key];
    if (to === undefined || scroller === null) return;
    event.preventDefault();
    byHand();
    const row = scroller.querySelector<HTMLElement>(`[data-line="${CSS.escape(to.id)}"]`);
    scroller.scrollTop = anchorScrollTop(row, rest, scroller.clientHeight, clearTop, anchorEdge, over);
    readEdges();
    // A line hidden at an edge takes no focus: once it is drawn.
    await tick();
    row?.focus({ preventScroll: true });
  }
</script>

{#snippet inRows(text: string, breaks: readonly number[] | null, seekable: boolean, line: LyricLine, current: boolean)}{#if breaks === null}{text}{:else}{#each cutAt(text, breaks) as row, index (index)}<span class="row" style:transform={shiftOf(line, current && index === 0)} style:opacity={restOf(current && index === 0)} data-tauri-drag-region={dragRegion(seekable)}>{row}</span>{/each}{/if}{/snippet}

<div class="ll">
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions: the wheel, the touch and the keys only note a hand scroll, which quiets the follow -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex: with no line to stop at, Tab stops here, for the keys to scroll it -->
  <div
    class="ll__scroller"
    data-lyrics-scroller
    bind:this={scroller}
    bind:clientHeight={viewHeight}
    bind:clientWidth={viewWidth}
    onwheel={byHand}
    ontouchmove={byHand}
    onscroll={scrolled}
    onkeydown={(event) => event.target === scroller && SCROLL_KEYS.includes(event.key) && byHand()}
    onfocusin={(event) => (focused = (event.target as Element).closest<HTMLElement>("[data-line]")?.dataset.line ?? null)}
    onfocusout={() => (focused = null)}
    role="region"
    aria-label={t("lyrics")}
    tabindex={tabStop === null ? 0 : undefined}
    style:margin-top="{band - over}px"
    style:margin-bottom="{end - below}px"
    style:padding="{synced ? 0 : over + LYRICS.unsyncedLead}px {padX}px 0"
    style:font-size="{linePx}px"
    style:font-weight={LYRICS.weight}
    style:letter-spacing={LYRICS.tracking}
    style:line-height={LYRICS.lineHeight}
    style:text-shadow={shadow ?? undefined}
    style:--step="{LINE_STEP.durationS}s"
    style:--curve={LINE_STEP.css}
    style:mask-image={mask}
    style:-webkit-mask-image={mask}
    data-centred={centred ? "" : undefined}
    data-rows={rows === null ? undefined : ""}
    data-stepping={stepping ? "true" : undefined}
    data-moving={moving ? "true" : undefined}
    data-step={went}
    data-edge={edge}
    data-fade-top={fadeTop}
    data-fade-bottom={fadeBottom}
    data-fade-clear={topEnd.shape.clear}
    data-fade-power={topEnd.shape.power}
    data-fade-end-clear={bottomEnd.shape.clear}
    data-fade-end-power={bottomEnd.shape.power}
    data-clear-top={clearTop}
    data-anchor-at={Math.round(rest * viewHeight * 100) / 100}
    data-anchor-edge={anchorEdge}
    data-tauri-drag-region={dragRegion(false)}
  >
    <div class="ll__list" bind:this={list} style:gap="{LYRICS.gapEm}em" data-tauri-drag-region={dragRegion(false)}>
      <!-- Only timed lyrics have the blank (a flex gap would still part an empty one from the first line). -->
      {#if synced}<div class="ll__space" style:height="{lead}px" aria-hidden="true" data-tauri-drag-region={dragRegion(false)}></div>{/if}
      {#each lines as line, index (line.id)}
        {@const look = lineLook(index, currentIndex, synced, backdrop)}
        {@const auxShown = auxLook(look)}
        {@const words = line.words ?? []}
        {@const seekable = seeks(line)}
        {@const joined = !line.isInstrumental && isJoined(line.text)}
        {@const lang = line.isInstrumental ? undefined : lineLanguage(language, line.text)}
        {@const shade = joined && shadow !== null ? LYRICS.joinedShadow : undefined}
        {@const auxLines = aux?.[line.id] ?? []}
        {@const own = line.isInstrumental && look.role === "current" && dots !== null ? dots : { ...INSTRUMENTAL_LYRIC_DOTS, down: 0 }}
        {@const kind = line.isInstrumental ? "instrumental" : words.length > 0 ? "words" : "text"}
        <!-- `data-tauri-drag-region` only when the line does not seek: the bare attribute is "direct click"
             in Tauri, so a seekable line keeping it would drag the window and swallow the tap. -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex: the line only takes a tabindex when it is role=button (seekable) -->
        <div
          class="line"
          class:is-seekable={seekable}
          class:is-joined={joined}
          dir="auto"
          {lang}
          data-line={line.id}
          data-active={look.role === "current" ? "true" : "false"}
          data-cut={cut.has(line.id) ? "true" : undefined}
          data-contrast={lineMark(look.role, kind)}
          data-content
          style:--dim={line.isInstrumental ? 1 : look.opacity}
          style:opacity={line.isInstrumental || joined ? look.opacity : undefined}
          style:text-shadow={shade}
          style:--down={line.isInstrumental ? `${own.down}px` : undefined}
          style:--under={line.isInstrumental ? `${INSTRUMENTAL_LYRIC_DOTS.size - own.size - own.down}px` : undefined}
          style:filter={look.blurPx ? `blur(${look.blurPx}px)` : undefined}
          data-tauri-drag-region={dragRegion(seekable)}
          role={seekable ? "button" : undefined}
          tabindex={seekable ? (line.id === tabStop ? 0 : -1) : undefined}
          aria-label={seekable ? `${t("goToLine")}: ${line.isInstrumental ? t("instrumental") : line.text}` : undefined}
          onclick={() => seekable && seek(line)}
          onkeydown={(event) => seekable && void onLineKey(event, line)}
        >
          {#if line.isInstrumental}
            <!-- The dots take the text's place, in the same row of the list: that is how they share the
                 look and the scroll with no parallel path. The gap's end comes from the AUGMENTED list. -->
            <InstrumentalDots
              startMs={line.timestampMs ?? 0}
              endsAtMs={instrumentalEndsAtMs(lines, index)}
              positionMs={lyricTimeMs}
              size={own.size}
              gap={own.gap}
              track={INSTRUMENTAL_LYRIC_DOTS.track}
              drag={drag && !seekable}
              shift={shiftOf(line)}
            />
          {:else if words.length > 0}
            <!-- Karaoke: marked by colour only (anything that changes the advance width reflows the line), its
                 tone's alpha times the line's (`--dim`). The joiner is inside each piece, so the spans stay
                 glued. Each span keeps the drag region: a bare text node is no event target, and wrapping
                 words would otherwise kill the drag. -->
            {@const pieces = wordPieces(words, look.role === "current" ? activeWord : null, lineRole(index, currentIndex, synced))}
            {@const breaks = breaksIn(line.id, pieces.map((piece) => piece.text).join(""))}
            {#snippet word(piece: (typeof pieces)[number], text: string)}<span
                class="line__word"
                style:--tone={WORD_TONE_ALPHAS[piece.tone]}
                style:text-shadow={shade}
                data-contrast={wordMark(look.role, piece.tone)}
                data-tauri-drag-region={dragRegion(seekable)}>{text}</span
              >{/snippet}
            {#if breaks === null}{#each pieces as piece, wordIndex (wordIndex)}{@render word(piece, piece.text)}{/each}{:else}{#each piecesAt(pieces, breaks) as row, rowIndex (rowIndex)}<span class="row" style:transform={shiftOf(line, look.role === "current" && rowIndex === 0)} style:opacity={restOf(look.role === "current" && rowIndex === 0)} data-tauri-drag-region={dragRegion(seekable)}
                  >{#each row as part (part.index)}{@render word(part.piece, part.text)}{/each}</span
                >{/each}{/if}
          {:else}
            {@render inRows(line.text, breaksIn(line.id, line.text), seekable, line, look.role === "current")}
          {/if}
          {#each auxLines as text, auxIndex (auxIndex)}
            <!-- Inside the line, whose alpha (`--dim`) it takes: its own is the ratio, so it shows at `auxLook`'s. On the
                 line's side, and read in its own direction (`bdi`): a translation may be in the other one. -->
            <span
              class="line__aux"
              lang={readingLanguage(lang ?? "")}
              data-aux
              data-contrast={auxShown.role}
              data-content
              style:font-size="{auxShown.sizeRatio}em"
              style:font-weight={auxShown.weight}
              style:--aux={auxShown.opacity / look.opacity}
              style:text-shadow={shade}
              data-tauri-drag-region={dragRegion(seekable)}><bdi data-tauri-drag-region={dragRegion(seekable)}>{@render inRows(text, breaksIn(`${line.id}/${auxIndex}`, text), seekable, line, false)}</bdi></span
            >
          {/each}
        </div>
      {/each}
      {#if synced}<div class="ll__space" style:height="{trail}px" aria-hidden="true" data-tauri-drag-region={dragRegion(false)}></div>{/if}
    </div>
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
    /* The follow alone scrolls: the browser, holding a line in its place by itself, took the list 49 px away in the middle of a step (macOS). */
    overflow-anchor: none;
    scrollbar-width: none;
    color: #fff;
    text-align: start;
  }
  .ll__scroller::-webkit-scrollbar {
    display: none;
  }
  .ll__list {
    flex: none;
    display: flex;
    flex-direction: column;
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
    transition: none;
  }
  /* The light passes with the list, and what an edge hides or lets go fades with them: only during a step. At any other
     time (a scroll by hand, a resize, a jump) all of it is there at once: `none` is said, for with nothing said (`all 0s`) a
     transition under way runs to its end. */
  [data-stepping] .line {
    transition:
      --dim var(--step) var(--curve),
      opacity var(--step) var(--curve),
      filter var(--step) var(--curve),
      visibility var(--step) var(--curve);
  }
  /* Between two forms: the backdrop's ladder and what the edges hide pass while the lyrics go. */
  [data-moving]:not([data-stepping]) .line {
    transition:
      --dim 0.35s ease-out,
      opacity 0.35s ease-out,
      filter 0.35s ease-out,
      visibility 0.35s ease-out;
  }
  @media (prefers-reduced-motion: reduce) {
    [data-moving] .line,
    [data-stepping] .line {
      transition: none;
    }
  }
  .line__word {
    color: rgba(255, 255, 255, calc(var(--dim) * var(--tone)));
  }
  /* Letters that touch: opaque, and what they are in fades whole, so that nothing is laid twice where two of them meet. */
  .is-joined,
  .is-joined .line__word,
  .is-joined .line__aux {
    color: #fff;
  }
  .is-joined .line__word {
    opacity: var(--tone);
  }
  .is-joined .line__aux {
    opacity: var(--aux);
  }
  /* Across an edge where the fade cannot melt it (`cutLines`):
     hidden whole, never cut hard. */
  .line[data-cut] {
    visibility: hidden;
  }
  .line[data-cut] {
    opacity: 0 !important;
  }
  .line.is-seekable {
    cursor: pointer;
  }
  .ll__scroller[data-centred] {
    text-align: center;
  }
  /* The dots are where the line's text would be, and the line is as tall whatever their size on the way to the bar's. */
  .ll .line :global(.instr) {
    margin-block: var(--down) var(--under);
    margin-inline: 0 auto;
  }
  .ll [data-centred] .line :global(.instr) {
    margin-inline: auto;
  }
  .line:focus-visible {
    border-radius: 6px;
    outline-offset: 4px;
  }
  .ll__scroller:focus-visible {
    outline-offset: -2px;
  }
  /* A row between two forms, laid out at its start: what it is moved by is its own (`shiftOf`). */
  .row,
  .ll [data-rows] .line :global(.instr) {
    width: max-content;
    margin-inline: 0;
    transform-origin: 0 0;
  }
  .row {
    display: block;
    white-space: nowrap;
  }
  .line__aux {
    display: block;
    color: rgba(255, 255, 255, calc(var(--dim) * var(--aux)));
    margin-top: 0.2em;
    line-height: 1.25;
    letter-spacing: 0;
  }
</style>
