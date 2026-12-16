// Where the YouTube surface puts its pieces: the 48 px top bar across the window, the video right under
// it, the info strip (title, transport, progress) right under the video, and the panel (lyrics, queue,
// search). One rule. Nothing ever overlaps the video (YouTube's Required Minimum Functionality), and the
// video is never below 480 × 270 inside the mode's 480 × 536 minimum window. The window's one background
// (the thumbnail, blurred, `Backdrop`) is behind all of it; there is no area of its own for it here.
import { LYRICS, TOP_BAR, lyricFontPx } from "../lib/look";
import { SYNC_PILL_BAND } from "../lib/syncPill";

export type Rect = { x: number; y: number; width: number; height: number };

export type PlayerLayout = {
  mode: "beside" | "below";
  header: Rect;
  video: Rect;
  strip: Rect;
  panel: Rect;
  /** The video's column minus the video and the strip: the empty space the 16:9 video leaves around
   *  them, top, bottom, left and right, only the non-empty ones. They drag the window, as the bar and
   *  the strip do. None of them holds any of the video, so the video never drags. */
  bands: Rect[];
};

/** `column` minus the video and the strip under it, top, bottom, left and right, only the non-empty ones. */
function bandsOf(column: Rect, video: Rect, strip: Rect): Rect[] {
  const columnBottom = column.y + column.height;
  const stripBottom = strip.y + strip.height;
  const right = video.x + video.width;
  return [
    { x: column.x, y: column.y, width: column.width, height: video.y - column.y },
    { x: column.x, y: stripBottom, width: column.width, height: columnBottom - stripBottom },
    { x: column.x, y: video.y, width: video.x - column.x, height: stripBottom - video.y },
    { x: right, y: video.y, width: column.x + column.width - right, height: stripBottom - video.y },
  ].filter((r) => r.width > 0 && r.height > 0);
}

/** The info strip under the video: the 44 px line (title and artist or the player's note, and the
 *  compact transport) and the 28 px progress with its times. */
export const STRIP_HEIGHT = 72;

/** The mode's smallest window: the 48 px bar, the 480 × 270 video, the strip and a 146 px panel below. */
export const PLAYER_MIN_SIZE = { width: 480, height: 536 } as const;
/** The mode's first size, until the owner resizes it (`lastPlayerSize`). */
export const PLAYER_DEFAULT_SIZE = { width: 960, height: 600 } as const;

/** The smallest video the mode shows (YouTube's minimum embed size). */
export const VIDEO_MIN = { width: 480, height: 270 } as const;

/** The most the video stays in from its column's sides: `(area − 480) / 2`, up to this. */
export const VIDEO_INSET_MAX = 16;

/** The window's rounded corners (`--panel-radius`): the video never reaches one. */
export const WINDOW_RADIUS = 18;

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
 * - the bar is `{ 0, 0, w, 48 }` in both modes;
 * - `beside` when the window is at least 800 wide and 1.3 times wider than tall: the panel on the right,
 *   under the bar, `clamp(round(w × 0.36), 320, 440)` wide; the video's area is the rest of the width;
 * - `below` otherwise: the video's area is the whole width, and the panel takes what is left under the
 *   strip, never less than 146;
 * - the video is the largest 16:9 in the area less `inset` on each side (`clamp((area − 480) / 2, 0, 16)`)
 *   by the height under the bar less the strip (and less the panel's 146, below), centred across the
 *   area, right under the bar (`y = 48`);
 * - the strip has the video's x and width: the title starts at the video's left edge and the transport
 *   ends at its right edge;
 * - whatever the video's column has left over (`bands`) is the window's one background.
 */
export function playerLayout(width: number, height: number): PlayerLayout {
  const w = Math.max(0, Math.floor(width));
  const h = Math.max(0, Math.floor(height));
  const top = Math.min(TOP_BAR.height, h);
  const free = h - top;
  const strip = Math.min(STRIP_HEIGHT, free);
  const beside = w >= 800 && w / Math.max(1, h) >= 1.3;
  const panelWidth = beside ? clamp(Math.round(w * PANEL_SHARE), PANEL_MIN, PANEL_MAX) : 0;
  const area = w - panelWidth;
  const inset = clamp((area - VIDEO_MIN.width) / 2, 0, VIDEO_INSET_MAX);
  const video = fit16x9(area - 2 * inset, free - strip - (beside ? 0 : BELOW_PANEL_MIN));
  const videoRect = { x: Math.floor((area - video.width) / 2), y: top, ...video };
  const stripRect = { x: videoRect.x, y: top + video.height, width: video.width, height: strip };
  const stripBottom = stripRect.y + strip;
  const header = { x: 0, y: 0, width: w, height: top };

  if (beside) {
    return {
      mode: "beside",
      header,
      video: videoRect,
      strip: stripRect,
      panel: { x: area, y: top, width: panelWidth, height: free },
      bands: bandsOf({ x: 0, y: top, width: area, height: free }, videoRect, stripRect),
    };
  }
  return {
    mode: "below",
    header,
    video: videoRect,
    strip: stripRect,
    panel: { x: 0, y: stripBottom, width: w, height: Math.max(0, h - stripBottom) },
    bands: bandsOf({ x: 0, y: top, width: w, height: stripBottom - top }, videoRect, stripRect),
  };
}

/**
 * Where the lyrics' current line rests in the panel's scroller (`LyricLines`' `anchor`), as side by side
 * rests it at the cover's middle (`wideLayout`): beside, at the video's middle height, so the pill sits
 * right above the lyrics and the current line faces the video; below, mid-panel, as in the column. The
 * scroller starts under the pill's reserved band.
 */
export function lyricsAnchor(layout: PlayerLayout): number {
  if (layout.mode === "below") return 0.5;
  const { video, panel } = layout;
  const scroller = panel.height - SYNC_PILL_BAND;
  if (scroller <= 0) return 0.5;
  const raw = (video.y + video.height / 2 - (panel.y + SYNC_PILL_BAND)) / scroller;
  return Math.min(1, Math.max(0, raw));
}

/**
 * The lyrics' side padding and type. Beside, 24 px into the panel, the type from the panel's width.
 * Below, the lyrics start where the strip's text does (the video's x, padded to 16 px at the least) and
 * end as far from the right, so the left edges of video, title and lyrics line up; the type comes from
 * that column (`youtubeBelow` is set at 520 px wide, a column of 488 px between 16 px pads).
 */
export function lyricsText(layout: PlayerLayout): { padX: number; fontPx: number } {
  if (layout.mode === "beside") return { padX: LYRICS.youtubePadX, fontPx: lyricFontPx("youtubeBeside", layout.panel.width) };
  const padX = Math.max(VIDEO_INSET_MAX, layout.strip.x);
  return { padX, fontPx: lyricFontPx("youtubeBelow", layout.panel.width - 2 * (padX - VIDEO_INSET_MAX)) };
}
