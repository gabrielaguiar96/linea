// Where the playing screen puts its pieces: the lyrics' rectangle between the top bar and the bottom
// block, and the block itself. One rule, from the look's numbers (`look.ts`).
import { BOTTOM_BLOCK, LYRICS, PROGRESS, TOP_BAR, WIDE_COVER, bottomBlockHeight } from "./look";
import { SYNC_PILL_BAND } from "./syncPill";

export type Rect = { x: number; y: number; width: number; height: number };

/**
 * The column (one column, the whole window): the lyrics under the 48 px top bar, down to the bottom
 * block, which sits 20 px from the sides and 18 px from the bottom. A window too short for both gives
 * the lyrics no height, never a negative one.
 */
export function columnLayout(width: number, height: number): { lyrics: Rect; block: { x: number; width: number; bottom: number } } {
  const lyricsHeight = height - TOP_BAR.height - BOTTOM_BLOCK.marginBottom - bottomBlockHeight();
  return {
    lyrics: { x: 0, y: TOP_BAR.height, width, height: Math.max(0, lyricsHeight) },
    block: { x: BOTTOM_BLOCK.marginX, width: Math.max(0, width - 2 * BOTTOM_BLOCK.marginX), bottom: BOTTOM_BLOCK.marginBottom },
  };
}

/**
 * How far above the bottom block the column's lyrics end: their scroller stops `gap` px short of the
 * lyrics' rectangle (`LyricLines`' `end`), and its bottom fade (two line boxes, the first 60% of it clear)
 * melts the lines past the next one out before the block, as the approved column draws it: the two lines
 * before the current, the current and the next, then only the darkening background down to the title
 * (`coluna-capa-nitida.png`: ~103 px of air between the next line's ink, 366 px from the window's top, and
 * the title's, 469). At 380 x 600 the scroller ends at 445: the next line (on two rows, to 376) stays whole
 * above the fade's ramp (374 to 402), and the line after it starts inside its clear zone. A column shorter
 * than `room` (the four drawn lines' span at the reference: two rows each for the current and the next,
 * one for each line before) gives the gap back first, so a wide window too low for the cover, which draws
 * the column at 75 px, keeps its whole height.
 */
export const COLUMN_END = { gap: 20, room: 262 } as const;

/** The column's `COLUMN_END` gap for a scroller `height` px tall (under the pill's band): the whole gap, less where the column is short. */
export function columnLyricsEnd(height: number): number {
  return Math.min(COLUMN_END.gap, Math.max(0, height - COLUMN_END.room));
}

/**
 * Where the column rests the current line's middle, as a share of its scroller (the lyrics under the sync
 * pill's band, ending `COLUMN_END.gap` above the bottom block): at 380 x 600, 48 + 42 + 0.4595 x 355 = 253
 * px from the window's top, where `coluna-capa-nitida.png` draws it (its ink's middle at 255, and the ink
 * sits 2 px under the line box's middle, as ours does). The scroller's middle (0.5) put it 24.5 px lower
 * than the drawing.
 */
export const COLUMN_ANCHOR = 0.4595;

/**
 * The part of the current line that rests at the anchor: its `middle` (the column, side by side, the
 * YouTube mode below), or its `top` (the YouTube mode beside, where the line above must stay right under
 * the pill however many rows the current line wraps to).
 */
export type AnchorEdge = "middle" | "top";

/**
 * The scroll that rests the current line's middle (or its top, `edge`) at `anchor` of the scroller's
 * height (`row` measured from the scroller: its `offsetTop` and `offsetHeight`), but never with its top
 * under the top fade (`clearTop` px): a line taller than the room above the anchor (a long one, wrapped on
 * many rows) starts at `clearTop` and runs down instead, or higher where its last row would pass the
 * scroller's end (four rows at 480 × 536): it shows whole whenever it fits the area, which starts `top` px into the
 * scroller. No current line, or one too near the top to reach the anchor, scrolls to the top.
 */
export function anchorScrollTop(
  row: { offsetTop: number; offsetHeight: number } | null,
  anchor: number,
  clientHeight: number,
  clearTop = 0,
  edge: AnchorEdge = "middle",
  top = 0,
): number {
  if (row === null) return 0;
  const atAnchor = row.offsetTop + (edge === "middle" ? row.offsetHeight / 2 : 0) - anchor * clientHeight;
  const start = Math.min(atAnchor, row.offsetTop - clearTop);
  const whole = Math.min(row.offsetTop - top, row.offsetTop + row.offsetHeight - clientHeight);
  return Math.max(0, start, whole);
}

/**
 * The blank before the first row of timed lyrics, on every surface (the owner's, 2026-12-17: the first line
 * rested at the anchor with an empty room above it, as tall as the anchor's, so the lyrics looked dropped).
 * The first row (the first line, or the instrumental intro's dots) rests in the slot where the line above the
 * current one rests, and the row after it at the anchor: while the first row is current (or nothing is yet,
 * the first line waiting as the next), the start draws a line above the anchor as every other line does, and
 * the second row becomes current where it already is, with no scroll. From the second row on the follow
 * scrolls as before. Never less than `clearTop` (the top fade's length, `anchorScrollTop`'s): a first row too
 * tall for the slot starts there, clear of the fade, and the second one comes to the anchor by the follow's
 * scroll, as any other line. `first` and `second` are the first two rows as the scroller lays them out
 * (`offsetTop`, `offsetHeight`) under a blank of `blank` px: the first row starts the scroller's gap under
 * the blank, and the blank returned puts the row's top, not the blank's end, in the slot. With no second
 * row, the first rests at the anchor; with none at all, the anchor's room, as before. Rounded down, so the
 * second row's scroll is never above 0 (a jump of a fraction of a pixel).
 */
export function leadBlank(
  first: { offsetTop: number; offsetHeight: number } | null,
  second: { offsetTop: number; offsetHeight: number } | null,
  blank: number,
  anchor: number,
  clientHeight: number,
  clearTop: number,
  edge: AnchorEdge = "middle",
): number {
  const at = anchor * clientHeight;
  if (first === null) return Math.round(at);
  const restsAt = (row: { offsetHeight: number }) => at - (edge === "middle" ? row.offsetHeight / 2 : 0);
  const top = second === null ? restsAt(first) : restsAt(second) - (second.offsetTop - first.offsetTop);
  const under = first.offsetTop - blank;
  return Math.max(0, Math.max(Math.ceil(clearTop), Math.floor(top)) - under);
}

/**
 * The anchor as the middle of a one-row current line, for the fades (`lyricFade`), which size the room
 * around that middle: a `top` anchor sits half a line box above it.
 */
export function middleAnchor(anchor: number, edge: AnchorEdge, linePx: number, height: number): number {
  if (edge === "middle" || height <= 0) return anchor;
  return anchor + (linePx * LYRICS.lineHeight) / 2 / height;
}

/** The least cover side by side: under it the window draws the column instead (it has the bottom block). */
export const WIDE_MIN_COVER = 96;

/**
 * What side by side keeps around the cover. Each pair of margins is the narrow window's (700 px and under,
 * `lote3-outras-telas.png`) and the wide one's (820 and over, lote 1, frame 2), and in between it grows with
 * the width: from the left, between the cover and the lyrics, on the right. Under the top bar, at least 16
 * px to the cover; 21 from the cover to the title's line box (24 to its ink, the drawing's 23.5), and 119
 * the title, the artist, the progress and the transport (`WIDE_META`).
 */
const WIDE = {
  coverX: [36, 48],
  gap: [36, 64],
  right: [24, 40],
  narrow: 700,
  full: 820,
  aboveCover: 16,
  lyricsTop: 48,
  lyricsBottom: 24,
  metaGap: 21,
  belowCover: 260,
  widthShare: 0.366,
  /** The cover's most, so the lyrics keep the room of a line. */
  widthShareMax: 0.44,
  scaleMax: 1.25,
  anchorShare: 0.48,
} as const;

/**
 * The least width of a list (the search, the queue) beside the cover: its rows are then 264 px, where a title
 * keeps 122 beside the 128 px thumbnail (YouTube's rule), with the ＋ under it.
 */
export const WIDE_LIST_MIN = 288;
/** What a list keeps from the window's edge and from the cover when it takes more than the lyrics' room. */
const WIDE_LIST_EDGE = 14;
const WIDE_LIST_COVER = 16;

/**
 * Where the search or the queue goes side by side: the lyrics' rectangle, widened to `WIDE_LIST_MIN` in the
 * narrow windows (640 to about 680 px), first toward the window's edge, then toward the cover.
 */
export function wideList(cover: { x: number; size: number }, lyrics: Rect, width: number): Rect {
  const short = WIDE_LIST_MIN - lyrics.width;
  if (short <= 0) return lyrics;
  const right = Math.min(short, Math.max(0, width - WIDE_LIST_EDGE - (lyrics.x + lyrics.width)));
  const left = Math.min(short - right, Math.max(0, lyrics.x - (cover.x + cover.size + WIDE_LIST_COVER)));
  return { ...lyrics, x: lyrics.x - left, width: lyrics.width + left + right };
}

/** The title, the artist, the progress and the transport under the cover, at scale 1 (`PlayingTwoCol`'s, from `WIDE_COVER` and `BOTTOM_BLOCK`). */
export const WIDE_META =
  WIDE_COVER.titlePx * WIDE_COVER.lineHeight +
  WIDE_COVER.artistGap +
  WIDE_COVER.artistPx * WIDE_COVER.lineHeight +
  WIDE_COVER.progressGap +
  PROGRESS.height +
  BOTTOM_BLOCK.timeGap +
  BOTTOM_BLOCK.timeRow +
  BOTTOM_BLOCK.transportGap +
  BOTTOM_BLOCK.transportRow;

/** No empty band over the cover or under the transport is taller than this share of the window (spec 10.3). */
export const WIDE_BAND_MAX = 0.1;
/** Past this much left over in all, the cover grows, then the text and the controls: a third over the cover, two thirds under. */
const WIDE_SPARE = 0.15;

/**
 * Side by side (the wide window): a sharp cover at the left, its meta, progress and transport under it,
 * and the lyrics at its right, down to 24 px from the bottom. The cover is as big as the height and 36.6%
 * of the width allow. Where that leaves more than 15% of the height empty, the cover grows, up to 44% of the
 * width, and then the text and the controls under it (`scale`, up to 1.25); what is left goes 16 px over
 * the cover and the rest under the transport, never more than 10% of the height there, with the excess back
 * over the cover. The anchor puts the current line's middle at 48% of the window's height, as the drawing
 * (lote 1, frame 2) does: two lines above it and two below, where the cover's middle left room for only one above.
 *
 * `null`, and the caller draws the column, whose cover fills any window: too short for the least cover (a
 * wide, low window), or so tall for its width that a band would still be over 10%. No measure is ever negative.
 */
export function wideLayout(
  width: number,
  height: number,
): {
  cover: { x: number; y: number; size: number };
  meta: { x: number; y: number; width: number; scale: number };
  lyrics: Rect;
  anchor: number;
} | null {
  let size = Math.min(height - WIDE.belowCover, Math.round(WIDE.widthShare * width));
  if (size < WIDE_MIN_COVER) return null;
  const under = WIDE.metaGap + WIDE_META;
  /** What the cover and its block leave under the top bar. */
  const left = (cover: number, scale: number) => height - TOP_BAR.height - cover - under * scale;
  const spare = WIDE_SPARE * height;
  if (left(size, 1) > spare) size = Math.max(size, Math.min(Math.round(WIDE.widthShareMax * width), Math.round(left(0, 1) - spare)));
  const scale = Math.min(WIDE.scaleMax, Math.max(1, (left(size, 0) - spare) / under));
  const rest = left(size, scale);
  const band = WIDE_BAND_MAX * height;
  if (rest > 2 * band) return null;
  const y = TOP_BAR.height + Math.round(Math.max(WIDE.aboveCover, rest - band));
  const t = Math.min(1, Math.max(0, (width - WIDE.narrow) / (WIDE.full - WIDE.narrow)));
  const margin = ([least, most]: readonly [number, number]) => Math.round(least + (most - least) * t);
  const x = margin(WIDE.coverX);
  const right = margin(WIDE.right);
  const lyricsX = x + size + margin(WIDE.gap);
  const lyrics: Rect = {
    x: lyricsX,
    y: WIDE.lyricsTop,
    width: Math.max(0, width - lyricsX - right),
    height: Math.max(0, height - WIDE.lyricsTop - WIDE.lyricsBottom),
  };
  const scroller = lyrics.height - SYNC_PILL_BAND;
  const raw = scroller > 0 ? (WIDE.anchorShare * height - (WIDE.lyricsTop + SYNC_PILL_BAND)) / scroller : 0.5;
  return {
    cover: { x, y, size },
    meta: { x, y: y + size + Math.round(WIDE.metaGap * scale), width: size, scale },
    lyrics,
    anchor: Math.min(1, Math.max(0, raw)),
  };
}
