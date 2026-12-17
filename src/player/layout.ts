// Where the YouTube surface puts its pieces: the 48 px top bar across the window, the video under it,
// the info strip (title, transport, progress) right under the video, and the panel (lyrics, queue,
// search). One rule. Nothing ever overlaps the video (YouTube's Required Minimum Functionality), and the
// video is never below 480 × 270 inside the mode's 480 × 536 minimum window. The window's one background
// (the thumbnail, blurred, `Backdrop`) is behind all of it; there is no area of its own for it here.
import { LYRICS, PILL, TOP_BAR, lyricFontPx } from "../lib/look";
import type { AnchorEdge } from "../lib/playingLayout";
import { SYNC_PILL_BAND } from "../lib/syncPill";

export type Rect = { x: number; y: number; width: number; height: number };

export type PlayerLayout = {
  mode: "beside" | "below";
  header: Rect;
  video: Rect;
  strip: Rect;
  /** The strip's own top before its title: the drawn gap between the video and the title (`STRIP_GAP`). */
  stripGap: number;
  /**
   * Where the strip's text starts and its transport ends, in the window's x: the video's own edges, or 16
   * px from the window's side where the video reaches it (`stripTextOf`).
   */
  text: { left: number; right: number };
  panel: Rect;
  /** The empty space the 16:9 video leaves under the bar: below, its column minus the video and the
   *  strip; beside, the window under the bar minus the video, the strip and the panel (above and below
   *  the three of them, and on either side of the video and the strip). Top, bottom, left and right,
   *  only the non-empty ones. They drag the window, as the bar and the strip do. None of them holds any
   *  of the video, so the video never drags. */
  bands: Rect[];
};

/**
 * `area` minus the video and the strip under it, top, bottom, left and right, only the non-empty ones: the
 * top and bottom bands span the area, the side ones the video's and the strip's height, from the area's
 * left to the video and from the video to `sideEnd` (the panel's left beside, the area's right below).
 */
function bandsOf(area: Rect, video: Rect, strip: Rect, sideEnd: number): Rect[] {
  const areaBottom = area.y + area.height;
  const stripBottom = strip.y + strip.height;
  const right = video.x + video.width;
  return [
    { x: area.x, y: area.y, width: area.width, height: video.y - area.y },
    { x: area.x, y: stripBottom, width: area.width, height: areaBottom - stripBottom },
    { x: area.x, y: video.y, width: video.x - area.x, height: stripBottom - video.y },
    { x: right, y: video.y, width: sideEnd - right, height: stripBottom - video.y },
  ].filter((r) => r.width > 0 && r.height > 0);
}

/** The info strip under the video: the 44 px line (title and artist or the player's note, and the
 *  compact transport) and the 28 px progress with its times. Its gap above (`STRIP_GAP`) comes on top. */
export const STRIP_HEIGHT = 72;

/**
 * The strip's top, above its 44 px line: the gap from the video to the title as drawn (lote 2, frames 5 and
 * 6: the title's ink 20.8 px under the video beside it, 14.8 under it, where the line alone puts it about 7
 * under). Beside, the video's column always has room for it. Below, the panel's 146 px floor and the
 * video's 270 come first: the gap takes only what the height leaves over them, none at 536 tall.
 */
export const STRIP_GAP = { beside: 13, below: 8 } as const;

/** The mode's smallest window: the 48 px bar, the 480 × 270 video, the strip and a 146 px panel below. */
export const PLAYER_MIN_SIZE = { width: 480, height: 536 } as const;
/** The mode's first size, until the owner resizes it (`lastPlayerSize`). */
export const PLAYER_DEFAULT_SIZE = { width: 960, height: 600 } as const;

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

/** The panel's height below the strip never goes under this: 536 − 48 − 270 − 72 = 146 at the mode's
 *  minimum. It holds the search field (compact, `searchFit.ts`) and one whole result card, or the
 *  queue's header and one row. */
export const BELOW_PANEL_MIN = 146;
const PANEL_SHARE = 0.36;
const PANEL_MIN = 320;
const PANEL_MAX = 440;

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
 * - **below**, 480 to 511, and **the minimum**, 480 × 536: the video is at x 0. Where the width holds it,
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

/**
 * - the bar is `{ 0, 0, w, 48 }` in both modes;
 * - `beside` when the window is at least 800 wide and 1.3 times wider than tall: the panel on the right,
 *   under the bar, `clamp(round(w × 0.36), 320, 440)` wide, and never so wide that the video's area is
 *   under 480 + 2 × 16 (288 at 800, 298 at 810, 320 from 832): the video is 16 px in beside at every
 *   width, as drawn (lote 2, frame 5), and the lyrics take the difference; the video's area is the rest;
 * - `below` otherwise: the video's area is the whole width, and the panel takes what is left under the
 *   strip, never less than 146;
 * - the video is the largest 16:9 in the area less `inset` on each side (16 where the area is at least
 *   480 + 2 × 16, else 0: never between, `stripTextOf`) by the height under the bar less the strip and
 *   its gap (and less the panel's 146, below), centred across the area with the inset of 16, at x 0 with
 *   the inset of 0 (never 1 to 15 px in), right under the bar (`y = 48`) below;
 * - the strip has the video's x and width, right under it, `STRIP_HEIGHT` plus its gap (`STRIP_GAP`, only
 *   what is left over the video's 270 and, below, the panel's 146) tall; its text starts and ends where
 *   `stripTextOf` says;
 * - beside, the drawn composition centres in the height under the bar (the owner's, 2026-12-17: the video
 *   and its strip hugging the bar left all the extra height as an empty band under them, while the lyrics
 *   ran down to the window's bottom). With `content` the video, the strip and its gap, what the height
 *   leaves over goes half above them (`floor`) and the rest below, and the panel takes the same band
 *   (`panel.y = video.y`, `panel.height = content`): the sync pill 15 px under the video's top, as lote 2,
 *   frame 5 draws it, and the lyrics' bottom fade ending at the strip's bottom. A window no taller than the
 *   content is laid out as before: the video right under the bar, the panel down to the window's bottom;
 * - whatever is left over (`bands`) is the window's one background.
 */
export function playerLayout(width: number, height: number): PlayerLayout {
  const w = Math.max(0, Math.floor(width));
  const h = Math.max(0, Math.floor(height));
  const top = Math.min(TOP_BAR.height, h);
  const free = h - top;
  const strip = Math.min(STRIP_HEIGHT, free);
  const beside = w >= 800 && w / Math.max(1, h) >= 1.3;
  const panelWidth = beside ? Math.min(clamp(Math.round(w * PANEL_SHARE), PANEL_MIN, PANEL_MAX), w - VIDEO_MIN.width - 2 * VIDEO_INSET_MAX) : 0;
  const area = w - panelWidth;
  const inset = area - VIDEO_MIN.width >= 2 * VIDEO_INSET_MAX ? VIDEO_INSET_MAX : 0;
  const panelFloor = beside ? 0 : BELOW_PANEL_MIN;
  const gap = clamp(free - strip - panelFloor - VIDEO_MIN.height, 0, beside ? STRIP_GAP.beside : STRIP_GAP.below);
  const video = fit16x9(area - 2 * inset, free - strip - gap - panelFloor);
  const videoRect = { x: inset === 0 ? 0 : Math.floor((area - video.width) / 2), y: top, ...video };
  const stripRect = { x: videoRect.x, y: top + video.height, width: video.width, height: strip + gap };
  const stripBottom = stripRect.y + stripRect.height;
  const header = { x: 0, y: 0, width: w, height: top };
  const text = stripTextOf(videoRect, w);

  if (beside) {
    const content = video.height + strip + gap;
    const down = Math.max(0, Math.floor((free - content) / 2));
    const centred = { ...videoRect, y: top + down };
    const below = { ...stripRect, y: centred.y + video.height };
    return {
      mode: "beside",
      header,
      video: centred,
      strip: below,
      stripGap: gap,
      text,
      panel: { x: area, y: centred.y, width: panelWidth, height: content },
      bands: bandsOf({ x: 0, y: top, width: w, height: free }, centred, below, area),
    };
  }
  return {
    mode: "below",
    header,
    video: videoRect,
    strip: stripRect,
    stripGap: gap,
    text,
    panel: { x: 0, y: stripBottom, width: w, height: Math.max(0, h - stripBottom) },
    bands: bandsOf({ x: 0, y: top, width: w, height: stripBottom - top }, videoRect, stripRect, w),
  };
}

/**
 * Beside the video, the current line's **top** rests this many of its type's em under the pill's band, so
 * the one line above it starts right under the pill however many rows the current line wraps to: the
 * drawing's (lote 2, frame 5, at its 28 px type), whose line above has its caps 125 px from the window's
 * top, 35 under the pill, with the band ending at 90: 2.75 em puts the line above's box 28.6 px under the
 * band and its caps (0.226 em into the box) at 34.9. The middle of the current line, the anchor before, put
 * the line above a one-row current line half a line box (0.59 em) lower than above a wrapped one.
 */
export const BESIDE_TOP_EM = 2.75;

/**
 * The pill's top beside the video, in its band (from the panel's top, which is the video's): 15, as drawn
 * (lote 2, frame 5: the pill's box at 63 to 89 from the window's top, the video's top at 48; measured again
 * on the frame's pixels, 15.8 to 42.1 under the video's top, its caps' line above 34 px under it). It still ends inside the reserved band
 * (15 + 26 = 41 of `SYNC_PILL_BAND`'s 42), so no line is ever under it. Elsewhere it is `PILL.top`.
 */
export const BESIDE_PILL_TOP = 15;

/**
 * Where the lyrics' current line rests in the panel's scroller (`LyricLines`' `anchor`): beside, its top
 * at `BESIDE_TOP_EM` of the lyrics' type under the scroller's top (`lyricsAnchorEdge`), so one line shows
 * above it, under the pill, as drawn, however tall the video and however the current line wraps; below,
 * its middle mid-panel, as in the column. The scroller starts under the pill's reserved band.
 */
export function lyricsAnchor(layout: PlayerLayout): number {
  if (layout.mode === "below") return 0.5;
  const scroller = layout.panel.height - SYNC_PILL_BAND;
  if (scroller <= 0) return 0.5;
  const raw = (BESIDE_TOP_EM * lyricsText(layout).fontPx) / scroller;
  return Math.min(1, Math.max(0, raw));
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
 * The lyrics' side padding and type. Beside, `LYRICS.youtubePadX` into the panel (with the video's 16 px
 * band, their ink 33 from the video, as drawn), the type from the panel's width.
 * Below, the lyrics start where the strip's text does (`text.left`) and end as far from the right, so the
 * title and the lyrics share one left edge, the video's where they share it (`stripTextOf`); the type comes
 * from the window's width (R16: `youtubeBelow` is set at a 520 px window), never from the column's.
 */
export function lyricsText(layout: PlayerLayout): { padX: number; fontPx: number } {
  if (layout.mode === "beside") return { padX: LYRICS.youtubePadX, fontPx: lyricFontPx("youtubeBeside", layout.panel.width) };
  return { padX: layout.text.left, fontPx: lyricFontPx("youtubeBelow", layout.panel.width) };
}
