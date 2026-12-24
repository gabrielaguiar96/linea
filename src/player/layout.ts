// Where the YouTube surface puts its pieces: the 48 px top bar across the window, the video under it,
// the info strip (title, transport, progress) right under the video, and the panel (lyrics, queue,
// search). One rule, with no empty space left over (spec 10.1): the window hugs its content
// (`besideHeight`, `belowMinHeight`, applied by `fit.ts`), and a window that cannot change is filled.
// Nothing ever overlaps the video (YouTube's Required Minimum Functionality), and the video is never below
// 480 × 270 inside the mode's 480 × 423 minimum window. The window's one background (the thumbnail,
// blurred, `Backdrop`) is behind all of it; there is no area of its own for it here.
import { BOTTOM_BLOCK, LYRICS, PILL, PROGRESS, TOP_BAR, WIDE_COVER, besideFontPx, lyricFontPx } from "../lib/look";
import type { AnchorEdge } from "../lib/playingLayout";
import { SYNC_PILL_BAND } from "../lib/syncPill";

export type Rect = { x: number; y: number; width: number; height: number };

export type PlayerLayout = {
  mode: "beside" | "below";
  header: Rect;
  video: Rect;
  strip: Rect;
  /**
   * The strip's shape: `stack`, as with the cover in two columns, the title, the artist, the progress and the transport
   * centred under it; `row`, where the height has no room for that, the title and the transport on one line over the
   * progress.
   */
  stripShape: "row" | "stack";
  /** How much the stack's type and controls grow with the video, 1 to `STACK_SCALE_MAX`; 1 in a row. */
  scale: number;
  /** The strip's own top before its title: the drawn gap between the video and the title (`STRIP_GAP`). */
  stripGap: number;
  /**
   * Where the strip's text starts and its transport ends, in the window's x: the video's own edges, or 16
   * px from the window's side where the video reaches it (`stripTextOf`).
   */
  text: { left: number; right: number };
  panel: Rect;
  /** What the 16:9 video leaves of its column under the bar, around the video and the strip: top, bottom,
   *  left and right, only the non-empty ones. They drag the window, as the bar and the strip do. None of
   *  them holds any of the video, so the video never drags. */
  bands: Rect[];
};

/**
 * `area` minus the video and the strip under it, top, bottom, left and right, only the non-empty ones: the
 * top and bottom bands span the area, the side ones the video's and the strip's height.
 */
function bandsOf(area: Rect, video: Rect, strip: Rect): Rect[] {
  const areaBottom = area.y + area.height;
  const areaRight = area.x + area.width;
  const stripBottom = strip.y + strip.height;
  const right = video.x + video.width;
  return [
    { x: area.x, y: area.y, width: area.width, height: video.y - area.y },
    { x: area.x, y: stripBottom, width: area.width, height: areaBottom - stripBottom },
    { x: area.x, y: video.y, width: video.x - area.x, height: stripBottom - video.y },
    { x: right, y: video.y, width: areaRight - right, height: stripBottom - video.y },
  ].filter((r) => r.width > 0 && r.height > 0);
}

/** The info strip under the video: the 44 px line (title and artist or the player's note, and the
 *  compact transport) and the 28 px progress with its times. Its gap above (`STRIP_GAP`) comes on top. */
export const STRIP_HEIGHT = 72;

/**
 * The strip's top, above its title: the gap from the video as drawn. In a row, lote 2, frames 5 and 6: the
 * title's ink 20.8 px under the video beside it, 14.8 under it, where the line alone puts it about 7 under.
 * In the stack, lote 3, B: 20 px to the title's caps, 16 to its line box. Below, the panel's 146 px floor
 * and the video's 270 come first: the gap takes only what the height leaves over them, none at 536 tall.
 */
export const STRIP_GAP = { beside: 13, below: 8, stack: 16 } as const;

/**
 * The stack under its gap, at scale 1: side by side's meta (`WIDE_COVER`), the progress with its times and the
 * transport's row. 119 px and, with the gap, 135.
 */
export const STACK_HEIGHT =
  (WIDE_COVER.titlePx + WIDE_COVER.artistPx) * 1.25 +
  WIDE_COVER.artistGap +
  WIDE_COVER.progressGap +
  PROGRESS.height +
  BOTTOM_BLOCK.timeGap +
  BOTTOM_BLOCK.timeRow +
  BOTTOM_BLOCK.transportGap +
  BOTTOM_BLOCK.transportRow;
/** The stack at scale 1 goes under a video this wide (960 × 600's) and grows with it, up to `STACK_SCALE_MAX`. */
export const STACK_VIDEO_REF = 608;
export const STACK_SCALE_MAX = 1.25;

/** Beside from this width, and this many times wider than tall (`isBeside`). */
export const BESIDE_MIN_WIDTH = 760;
export const BESIDE_RATIO = 1.3;
/** What stays under the strip beside the video, at the window's bottom. */
export const BESIDE_BOTTOM = 20;
/** The most of the window's height an empty band above or below the content takes (spec 10.3). */
export const EMPTY_BAND_MAX = 0.1;

/** The mode's smallest window where it follows its content after a drag: 480 wide, and the shortest one beside
 *  the video at `BESIDE_MIN_WIDTH` with its controls in a row (the window grows to `besideHeight` as the border is let go). Below the video the height goes back to `belowMinHeight` when the border is
 *  released (`fit.ts`). */
export const PLAYER_MIN_SIZE = { width: 480, height: 423 } as const;
/** The mode's first size, until the owner resizes it (`lastPlayerSize`): it hugs its content. */
export const PLAYER_DEFAULT_SIZE = { width: 960, height: 530 } as const;

/** The smallest video the mode shows (YouTube's minimum embed size). */
export const VIDEO_MIN = { width: 480, height: 270 } as const;

/**
 * How far the video stays in from its column's sides where the column has room for it on both sides of
 * the 480 px video; with less room it stays in 0 and spans the column. The strip's text keeps this from the
 * window's side when the video reaches it.
 */
export const VIDEO_INSET_MAX = 16;

/** The window's rounded corners (`--panel-radius`): the video never reaches one. */
export const WINDOW_RADIUS = 18;

/** The video's own rounded corners, a clip on its box (lote 2, frames 5 and 6: 10 px). */
export const VIDEO_RADIUS = 10;

/** The video box is at least 480 × 270: before that (the page not laid out yet, the window still
 *  on its way to the mode's size), the player is not loaded at all. */
export function videoFits(video: Rect): boolean {
  return video.width >= VIDEO_MIN.width && video.height >= VIDEO_MIN.height;
}

/** The panel's height below the strip: 536 − 48 − 270 − 72 = 146 at the shortest fitted window. It holds the
 *  search field (compact, `searchFit.ts`) and one whole result card, or the queue's header and one row. A
 *  window shorter than `belowMinHeight` (dragged, before the border is released) gives less, so the video
 *  keeps its 480 × 270. */
export const BELOW_PANEL_MIN = 146;
/**
 * The panel beside the video: 36% of the window, 320 to 440.
 * It gives way to 320 for the height to be filled, and to 248 where 320 would still leave an empty band.
 */
const PANEL_SHARE = 0.36;
const PANEL_MIN = 320;
const PANEL_MAX = 440;
const PANEL_FLOOR = 248;

const clamp = (value: number, min: number, max: number) => Math.min(max, Math.max(min, value));

/** The largest 16:9 box that fits `width × height`, as whole pixels. */
function fit16x9(width: number, height: number): { width: number; height: number } {
  const w = Math.max(0, Math.floor(width));
  const h = Math.max(0, Math.floor(height));
  const heightAtFullWidth = Math.round((w * 9) / 16);
  if (heightAtFullWidth <= h) return { width: w, height: heightAtFullWidth };
  return { width: Math.min(w, Math.round((h * 16) / 9)), height: h };
}

/**
 * The strip's text, by one rule: it starts at the video's left edge and the transport ends at its right
 * edge; where the video reaches the window's side (x 0, or its right edge at the window's), that end keeps
 * 16 px from the window's side instead. With the inset of `playerLayout` (16 or 0), that is, per layout:
 * - **beside**, always (its area is at least 512), and **below**, 512 and up: the video is 16 px in, or
 *   more where the height holds it, and the text shares both its edges;
 * - **below**, 480 to 511, 480 × 536 included: the video is at x 0. Where the width holds it,
 *   it spans the window and the text keeps 16 on both sides; where the height does (481 to 511 by 536 to
 *   560: 480 × 270 to 508 × 286 over the strip's gap and the 146 px panel) it starts at x 0, the text starts
 *   16 in and ends at the video's right edge, and the right band fills the 1 to 31 px left.
 * So the video's edge and the text are never 1 to 15 px apart, and the video's left edge is never 1 to 15
 * px in. Its right edge still is, where the height bounds it below: 1 to 15 px from the window's side at
 * 481 to 511 by 536 to 560 (the transport ends there with it), since the full width would take height
 * from the 146 px panel.
 */
function stripTextOf(video: Rect, windowWidth: number): { left: number; right: number } {
  const right = video.x + video.width;
  return {
    left: video.x === 0 ? VIDEO_INSET_MAX : video.x,
    right: right >= windowWidth ? windowWidth - VIDEO_INSET_MAX : right,
  };
}

const video16x9 = (width: number) => Math.round((width * 9) / 16);

/** The panel's most, beside: the video keeps its 480 and 16 px on each side. */
const panelRoom = (width: number) => width - VIDEO_MIN.width - 2 * VIDEO_INSET_MAX;

const panelShare = (width: number) =>
  Math.min(clamp(Math.round(width * PANEL_SHARE), PANEL_MIN, PANEL_MAX), panelRoom(width));

/** Below the video, 16 px on each side of it where the window has room for them and the 480. */
const insetBelow = (width: number) => (width - VIDEO_MIN.width >= 2 * VIDEO_INSET_MAX ? VIDEO_INSET_MAX : 0);

/** The stack at `scale`: its gap and its block, in whole pixels. */
function stackAt(scale: number): { gap: number; height: number } {
  const gap = Math.round(STRIP_GAP.stack * scale);
  return { gap, height: gap + Math.ceil(STACK_HEIGHT * scale) };
}
/** The scale of the stack under a video this wide, where the height holds it. */
const stackScale = (videoWidth: number) => clamp(Math.floor((videoWidth / STACK_VIDEO_REF) * 100) / 100, 1, STACK_SCALE_MAX);

/** The height that hugs the content beside the video: bar, video, the whole stack and 20 px. 530 at 960 wide. */
export function besideHeight(width: number): number {
  const video = width - panelShare(width) - 2 * VIDEO_INSET_MAX;
  return TOP_BAR.height + video16x9(video) + stackAt(stackScale(video)).height + BESIDE_BOTTOM;
}

/**
 * The least height below the video that gives it the window's whole width (less the 16 px insets), its strip
 * and the panel's 146. The strip's gap counts, except at the 270 px video, whose shortest window (536) has none.
 */
export function belowMinHeight(width: number): number {
  const video = Math.max(VIDEO_MIN.height, video16x9(width - 2 * insetBelow(width)));
  const gap = video > VIDEO_MIN.height ? STRIP_GAP.below : 0;
  return TOP_BAR.height + video + gap + STRIP_HEIGHT + BELOW_PANEL_MIN;
}

/**
 * The mode's smallest window. Where nothing says when a drag ended (Wayland, `window_now`'s `follows`), the
 * window keeps whatever size it was dragged to, so its minimum is already the shortest one with a whole panel
 * below the video (`belowMinHeight(480)`, 536): at 423 the panel would have 33 px, for good.
 */
export function playerMinSize(follows: boolean): { width: number; height: number } {
  return follows ? { ...PLAYER_MIN_SIZE } : { width: PLAYER_MIN_SIZE.width, height: belowMinHeight(PLAYER_MIN_SIZE.width) };
}

/**
 * The panel goes beside the video from 760 wide, 1.3 times wider than tall, unless the whole layout below
 * fits at the window's full width (`belowMinHeight`): only windows over 1250 wide at almost 4:3, where the
 * panel beside would leave more than `EMPTY_BAND_MAX` empty however much it gave way.
 */
export function isBeside(width: number, height: number): boolean {
  return width >= BESIDE_MIN_WIDTH && width / Math.max(1, height) >= BESIDE_RATIO && height < belowMinHeight(width);
}

type Beside = { panel: number; video: { width: number; height: number }; shape: "row" | "stack"; scale: number; gap: number; strip: number };

/**
 * Beside the video, for `free` px under the bar of a window `height` tall. One order:
 * - `stack`, at the window's fitted height and above, the panel at 36%: the scale goes with the video
 *   (`STACK_VIDEO_REF`), no more than fits;
 * - `row`, under it, where the stack does not fit: the height bounds the video and the panel takes the width it leaves;
 *   with some to spare the panel gives way, to 320, and the video grows into it;
 * - where a stack still leaves more than a third above and two thirds below within `EMPTY_BAND_MAX`, and only
 *   as far as that asks: the panel gives way to 320, then the scale goes to 1.25, then the panel to 248,
 *   and the last few px (at most 12, at about 1250 × 955) go to the gap between the video and the title.
 */
function besideParts(width: number, height: number, free: number): Beside {
  const widthOf = (panel: number) => width - panel - 2 * VIDEO_INSET_MAX;
  const at = (panel: number) => ({ width: widthOf(panel), height: video16x9(widthOf(panel)) });
  /** The panel that leaves a video at least `videoHeight` tall, no narrower than `floor`. */
  const yieldTo = (panel: number, floor: number, videoHeight: number) =>
    Math.max(Math.min(floor, panel), Math.min(panel, width - 2 * VIDEO_INSET_MAX - Math.ceil((videoHeight * 16) / 9)));

  let panel = panelShare(width);
  if (free >= at(panel).height + stackAt(1).height + BESIDE_BOTTOM) {
    const left = free - BESIDE_BOTTOM - at(panel).height;
    const wanted = stackScale(at(panel).width);
    let scale = stackAt(wanted).height <= left ? wanted : Math.max(1, Math.floor((left / (STRIP_GAP.stack + STACK_HEIGHT)) * 100) / 100);
    // The content's least height for the leftover, a third above and two thirds below, to stay in the limit.
    const least = Math.ceil(free - 1.5 * EMPTY_BAND_MAX * height);
    panel = yieldTo(panel, PANEL_MIN, least - stackAt(scale).height);
    if (at(panel).height + stackAt(scale).height < least) {
      scale = clamp((least - at(panel).height) / (STRIP_GAP.stack + STACK_HEIGHT), scale, STACK_SCALE_MAX);
      panel = yieldTo(panel, PANEL_FLOOR, least - stackAt(scale).height);
    }
    const stack = stackAt(scale);
    const rest = Math.max(0, free - 2 * Math.floor(EMPTY_BAND_MAX * height) - at(panel).height - stack.height);
    return { panel, video: at(panel), shape: "stack", scale, gap: stack.gap + rest, strip: stack.height + rest };
  }

  const strip = Math.min(STRIP_HEIGHT, free);
  const gap = clamp(free - strip - VIDEO_MIN.height, 0, STRIP_GAP.beside);
  const bottom = clamp(free - strip - gap - VIDEO_MIN.height, 0, BESIDE_BOTTOM);
  const room = Math.max(0, free - strip - gap - bottom);
  const row = { shape: "row" as const, scale: 1, gap, strip: strip + gap };
  if (at(panel).height > room) {
    const video = fit16x9(widthOf(panel), room);
    return { ...row, panel: width - 2 * VIDEO_INSET_MAX - video.width, video };
  }
  if (at(panel).height < room) {
    panel = Math.max(Math.min(PANEL_MIN, panel), Math.min(panel, width - 2 * VIDEO_INSET_MAX - Math.floor((room * 16) / 9)));
  }
  return { ...row, panel, video: at(panel) };
}

/**
 * How far under the bar the content starts, with `leftover` px under the bar outside it: a third of it,
 * keeping `BESIDE_BOTTOM` below first (0 in a fitted window), and more only where two thirds below would
 * be over `EMPTY_BAND_MAX` of the window.
 */
function besideTop(leftover: number, height: number): number {
  const third = Math.min(Math.floor(leftover / 3), leftover - BESIDE_BOTTOM);
  return Math.max(0, third, leftover - Math.floor(EMPTY_BAND_MAX * height));
}

/**
 * - the bar is `{ 0, 0, w, 48 }` in both modes;
 * - **beside** (`isBeside`): the panel on the right, from the bar to the window's bottom; the video 16 px in,
 *   with 16 px between it and the panel, the strip right under it, in the shape and at the sizes of
 *   `besideParts`; what a window that cannot change leaves over goes a third above, two thirds below
 *   (`besideTop`). At `besideHeight(w)` nothing is left but the 20 px at the bottom;
 * - **below** otherwise: the video right under the bar, the largest 16:9 of the width less `insetBelow` by the
 *   height less the strip, its gap and the panel's 146, never under 480 × 270 (a shorter panel first), centred
 *   with the inset of 16, at x 0 with none (never 1 to 15 px in, `stripTextOf`); the strip right under it, and
 *   the panel takes the rest. From `belowMinHeight(w)` up the video has the whole width;
 * - the strip has the video's x and width; its text starts and ends where `stripTextOf` says;
 * - what is left over in the video's column (`bands`) is the window's one background.
 */
export function playerLayout(width: number, height: number): PlayerLayout {
  const w = Math.max(0, Math.floor(width));
  const h = Math.max(0, Math.floor(height));
  const top = Math.min(TOP_BAR.height, h);
  const free = h - top;
  const header = { x: 0, y: 0, width: w, height: top };

  if (isBeside(w, h)) {
    const parts = besideParts(w, h, free);
    const leftover = Math.max(0, free - parts.video.height - parts.strip);
    const video = { x: VIDEO_INSET_MAX, y: top + besideTop(leftover, h), ...parts.video };
    const strip = { x: video.x, y: video.y + video.height, width: video.width, height: parts.strip };
    const area = w - parts.panel;
    return {
      mode: "beside",
      header,
      video,
      strip,
      stripShape: parts.shape,
      scale: parts.scale,
      stripGap: parts.gap,
      text: stripTextOf(video, w),
      panel: { x: area, y: top, width: parts.panel, height: free },
      bands: bandsOf({ x: 0, y: top, width: area, height: free }, video, strip),
    };
  }

  const line = Math.min(STRIP_HEIGHT, free);
  const inset = insetBelow(w);
  const gap = clamp(free - line - BELOW_PANEL_MIN - VIDEO_MIN.height, 0, STRIP_GAP.below);
  const room = Math.max(free - line - gap - BELOW_PANEL_MIN, Math.min(VIDEO_MIN.height, free - line));
  const size = fit16x9(w - 2 * inset, room);
  const video = { x: inset === 0 ? 0 : Math.floor((w - size.width) / 2), y: top, ...size };
  const strip = { x: video.x, y: top + video.height, width: video.width, height: line + gap };
  const stripBottom = strip.y + strip.height;
  return {
    mode: "below",
    header,
    video,
    strip,
    stripShape: "row",
    scale: 1,
    stripGap: gap,
    text: stripTextOf(video, w),
    panel: { x: 0, y: stripBottom, width: w, height: Math.max(0, h - stripBottom) },
    bands: bandsOf({ x: 0, y: top, width: w, height: stripBottom - top }, video, strip),
  };
}

/**
 * Beside the video, the current line's **top** rests under the pill's band by the larger of two (lote 3):
 * - 3.5 em, two one-row lines and their gaps (2 × 1.73): what 960 × 480 draws, the current line at 186 px
 *   from the window's top (182 in the drawing), however many rows it wraps to;
 * - 45% of the lyrics' area less 3 em: in a taller window the lines above wrap and there is room for both, as
 *   960 × 600 and 1440 × 900 draw (231 and 369 px; here 234 and 341).
 *
 * In a panel under 320 px the lines wrap: the 3.5 em grow evenly to 6.2 at 248 px, two lines on two rows each. At
 * 799 × 423 that is a one-row line and a wrapped one (4.64 em, with a little air), as drawn ("janela média").
 */
export const BESIDE_TOP = { minEm: 3.5, narrowEm: 6.2, share: 0.45, lessEm: 3 } as const;

/** `BESIDE_TOP`'s least room above the current line, in em, for a panel this wide. */
export function besideTopEm(panelWidth: number): number {
  const narrow = clamp((PANEL_MIN - panelWidth) / (PANEL_MIN - PANEL_FLOOR), 0, 1);
  return BESIDE_TOP.minEm + narrow * (BESIDE_TOP.narrowEm - BESIDE_TOP.minEm);
}

/**
 * The pill's top beside the video, in its band (from the panel's top, the bar's foot): 15, as drawn (lote 2,
 * frame 5: the pill's box at 63 to 89 from the window's top). It still ends inside the reserved band
 * (15 + 26 = 41 of `SYNC_PILL_BAND`'s 42), so no line is ever under it. Elsewhere it is `PILL.top`.
 */
export const BESIDE_PILL_TOP = 15;

/**
 * Where the lyrics' current line rests in the panel's scroller (`LyricLines`' `anchor`): beside, its top
 * at `BESIDE_TOP` (`lyricsAnchorEdge`); below, its middle mid-panel, as in the column. The scroller starts
 * under the pill's reserved band.
 */
export function lyricsAnchor(layout: PlayerLayout): number {
  if (layout.mode === "below") return 0.5;
  const scroller = layout.panel.height - SYNC_PILL_BAND;
  if (scroller <= 0) return 0.5;
  const { fontPx } = lyricsText(layout);
  const top = Math.max(besideTopEm(layout.panel.width) * fontPx, BESIDE_TOP.share * scroller - BESIDE_TOP.lessEm * fontPx);
  return clamp(top / scroller, 0, 1);
}

/** The part of the current line at `lyricsAnchor`: its top beside the video, its middle below. */
export function lyricsAnchorEdge(layout: PlayerLayout): AnchorEdge {
  return layout.mode === "beside" ? "top" : "middle";
}

/** The pill's top in its band: `BESIDE_PILL_TOP` beside the video, `PILL.top` below it. */
export function pillTopOf(layout: PlayerLayout): number {
  return layout.mode === "beside" ? BESIDE_PILL_TOP : PILL.top;
}

/**
 * The type below the video, in a window at the height it fits (`belowMinHeight`: the panel's 146 px, 104 of them
 * for the lyrics): three one-row lines and the gaps between them, with a little air (4.64 em, 4.7 here), or
 * the current line alone was left in the middle of an empty panel. Never under 22 px, which is what
 * those 104 px hold.
 */
export const BELOW_TYPE = { linesEm: 4.7, minPx: 22 } as const;

/**
 * The lyrics' side padding and type. Beside, `LYRICS.youtubePadX` into the panel (with the video's 16 px
 * band, their ink 33 from the video, as drawn), the type from the panel's width.
 * Below, the lyrics start where the strip's text does (`text.left`) and end as far from the right, so the
 * title and the lyrics share one left edge, the video's where they share it (`stripTextOf`); the type comes
 * from the window's width (R16: `youtubeBelow` is set at a 520 px window), never from the column's, and gives
 * way to a short panel, so the line before the current one and the next show with it (`BELOW_TYPE`).
 */
export function lyricsText(layout: PlayerLayout): { padX: number; fontPx: number } {
  if (layout.mode === "beside") {
    const padX = LYRICS.youtubePadX;
    return { padX, fontPx: besideFontPx(layout.panel.width - 2 * padX) };
  }
  const held = Math.max(BELOW_TYPE.minPx, (layout.panel.height - SYNC_PILL_BAND) / BELOW_TYPE.linesEm);
  return { padX: layout.text.left, fontPx: Math.min(lyricFontPx("youtubeBelow", layout.panel.width), held) };
}
