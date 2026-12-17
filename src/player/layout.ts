// Where the YouTube surface puts its pieces: the pill bar on top, the video, the title and
// transport strip right under the video, and the panel (lyrics, queue, search, key). One rule.
// Nothing ever overlaps the video (YouTube's Required Minimum Functionality), and the video is never
// below 480 × 270 inside the mode's 480 × 520 minimum window.
import { CHROME_ROW_HEIGHT } from "../lib/design";

export type Rect = { x: number; y: number; width: number; height: number };

/**
 * `backdrop`: the area the video lives in (the pill bar, the video and the strip, and the bands the
 * 16:9 video leaves around them), painted with the thumbnail, blurred and tinted, BEHIND them all.
 * It never reaches the panel, whose glass column (beside) or tint (below) stays as it is.
 */
export type PlayerLayout = {
  mode: "beside" | "below";
  header: Rect;
  video: Rect;
  strip: Rect;
  panel: Rect;
  backdrop: Rect;
  /** The backdrop's parts outside the pill bar, the video and the strip (the bands the 16:9 video
   *  leaves): they drag the window, as the pill bar and the strip do. None of them holds any of the
   *  video, so the video never drags. */
  bands: Rect[];
};

/** The backdrop minus the pill bar (its top), the video and the strip (its column under the bar). */
function bandsOf(backdrop: Rect, header: Rect, video: Rect, strip: Rect): Rect[] {
  const top = header.y + header.height;
  const columnBottom = strip.y + strip.height;
  const right = video.x + video.width;
  return [
    { x: backdrop.x, y: top, width: backdrop.width, height: video.y - top },
    { x: backdrop.x, y: columnBottom, width: backdrop.width, height: backdrop.y + backdrop.height - columnBottom },
    { x: backdrop.x, y: video.y, width: video.x - backdrop.x, height: columnBottom - video.y },
    { x: right, y: video.y, width: backdrop.x + backdrop.width - right, height: columnBottom - video.y },
  ].filter((r) => r.width > 0 && r.height > 0);
}

/** The mode's smallest window: the 480 × 270 video, the pill bar, the strip and a panel below. */
export const PLAYER_MIN_SIZE = { width: 480, height: 520 } as const;
/** The mode's first size, until the owner resizes it (`lastPlayerSize`). */
export const PLAYER_DEFAULT_SIZE = { width: 960, height: 600 } as const;

/** The smallest video the mode shows (YouTube's minimum embed size). */
export const VIDEO_MIN = { width: 480, height: 270 } as const;

/**
 * The title and transport strip under the video: the old corner's 50 px play button with 8 px above
 * and below (`PlayingTwoCol`'s `.ptc__play`). It is the most the 480 × 520 window gives after the
 * pill bar and the 270 px video while still leaving the panel 146 px: the queue's header and one card,
 * or the search's compact field and one whole result card (`searchFit.test.ts`).
 */
export const STRIP_HEIGHT = 66;

/** The window's rounded corners (`--panel-radius`): the video never reaches one. */
export const WINDOW_RADIUS = 18;

/** The video box is at least 480 × 270: before that (the page not laid out yet, the window still
 *  on its way to the mode's size), the player is not loaded at all. */
export function videoFits(video: Rect): boolean {
  return video.width >= VIDEO_MIN.width && video.height >= VIDEO_MIN.height;
}

/** The panel's height below the strip never goes under this: 520 − 38 − 270 − 66 = 146 at the
 *  mode's minimum, the most a 520-tall window gives while keeping the 480 × 270 video. It holds the
 *  search field (compact, `searchFit.ts`) and one whole result card, or the queue's header and one card. */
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
 * - `beside` when the window is at least 800 wide and 1.3 times wider than tall (the old two-column
 *   screen): the panel on the right, full height, `clamp(round(width × 0.36), 320, 440)` wide. The
 *   pill bar spans the left area only. The video takes the rest of the left area, 16:9, centred
 *   across; the video and its strip, together, are centred in the height under the pill bar (the
 *   bands left above and below are filled by the backdrop, the thumbnail blurred, as the old cover
 *   column was by the cover: centred, the video sits framed in it, as the old cover sat centred);
 * - `below` otherwise (the old one-column screen): the pill bar across, the video under it the full
 *   width, `min(round(width × 9 / 16), free height − strip − 146)` tall (its width drops to keep
 *   16:9), the strip under the video and the panel under the strip;
 * - the strip has the video's x and width: the title starts at the video's left edge and the
 *   transport ends at its right edge;
 * - no margin beside the video when the width limits it, so 480 × 270 fits in 480 × 520.
 */
export function playerLayout(width: number, height: number): PlayerLayout {
  const w = Math.max(0, Math.floor(width));
  const h = Math.max(0, Math.floor(height));
  const top = Math.min(CHROME_ROW_HEIGHT, h);
  const free = h - top;
  const strip = Math.min(STRIP_HEIGHT, free);

  if (w >= 800 && w / Math.max(1, h) >= 1.3) {
    const panelWidth = clamp(Math.round(w * PANEL_SHARE), PANEL_MIN, PANEL_MAX);
    const area = w - panelWidth;
    const video = fit16x9(area, free - strip);
    const videoY = top + Math.floor((free - strip - video.height) / 2);
    const videoX = Math.floor((area - video.width) / 2);
    const rects = {
      header: { x: 0, y: 0, width: area, height: top },
      video: { x: videoX, y: videoY, ...video },
      strip: { x: videoX, y: videoY + video.height, width: video.width, height: strip },
      backdrop: { x: 0, y: 0, width: area, height: h },
    };
    return {
      mode: "beside",
      ...rects,
      panel: { x: area, y: 0, width: panelWidth, height: h },
      bands: bandsOf(rects.backdrop, rects.header, rects.video, rects.strip),
    };
  }

  const video = fit16x9(w, Math.max(0, Math.min(Math.round((w * 9) / 16), free - strip - BELOW_PANEL_MIN)));
  const videoX = Math.floor((w - video.width) / 2);
  const panelTop = top + video.height + strip;
  const rects = {
    header: { x: 0, y: 0, width: w, height: top },
    video: { x: videoX, y: top, ...video },
    strip: { x: videoX, y: top + video.height, width: video.width, height: strip },
    backdrop: { x: 0, y: 0, width: w, height: Math.min(h, panelTop) },
  };
  return {
    mode: "below",
    ...rects,
    panel: { x: 0, y: panelTop, width: w, height: Math.max(0, h - panelTop) },
    bands: bandsOf(rects.backdrop, rects.header, rects.video, rects.strip),
  };
}
