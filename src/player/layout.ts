// Where the YouTube surface puts the video and the panel (lyrics, queue, search): one rule, below
// the top strip. Nothing ever overlaps the video (YouTube's Required Minimum Functionality), and
// the video is never below 480 × 270 inside the mode's 480 × 520 minimum window.
import { CHROME_ROW_HEIGHT } from "../lib/design";

export type Rect = { x: number; y: number; width: number; height: number };

export type PlayerLayout = { mode: "beside" | "below"; header: Rect; video: Rect; panel: Rect };

/** The mode's smallest window: the 480 × 270 video plus a 200 px panel below and the top strip. */
export const PLAYER_MIN_SIZE = { width: 480, height: 520 } as const;
/** The mode's first size, until the owner resizes it (`lastPlayerSize`). */
export const PLAYER_DEFAULT_SIZE = { width: 960, height: 600 } as const;

/** The smallest video the mode shows (YouTube's minimum embed size). */
export const VIDEO_MIN = { width: 480, height: 270 } as const;

/** The video box is at least 480 × 270: before that (the page not laid out yet, the window still
 *  on its way to the mode's size), the player is not loaded at all. */
export function videoFits(video: Rect): boolean {
  return video.width >= VIDEO_MIN.width && video.height >= VIDEO_MIN.height;
}

/** The panel's height below the video never goes under this. */
const BELOW_PANEL_MIN = 200;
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
 * - `beside` when the window is at least 800 wide and 1.3 times wider than tall: the panel on the
 *   right, `clamp(round(width × 0.36), 320, 440)` wide; the video takes the rest, 16:9, centred in
 *   it (its width drops when the free height limits it);
 * - `below` otherwise: the video the full width, `min(round(width × 9 / 16), free height − 200)`
 *   tall (its width drops to keep 16:9), and the panel under it;
 * - no margin around the video: it touches the edges of its area, so 480 × 270 fits in 480 × 520.
 */
export function playerLayout(width: number, height: number): PlayerLayout {
  const w = Math.max(0, Math.floor(width));
  const h = Math.max(0, Math.floor(height));
  const top = Math.min(CHROME_ROW_HEIGHT, h);
  const free = h - top;
  const header: Rect = { x: 0, y: 0, width: w, height: top };

  if (w >= 800 && w / Math.max(1, h) >= 1.3) {
    const panelWidth = clamp(Math.round(w * PANEL_SHARE), PANEL_MIN, PANEL_MAX);
    const area = w - panelWidth;
    const video = fit16x9(area, free);
    return {
      mode: "beside",
      header,
      video: { x: Math.floor((area - video.width) / 2), y: top + Math.floor((free - video.height) / 2), ...video },
      panel: { x: area, y: top, width: panelWidth, height: free },
    };
  }

  const video = fit16x9(w, Math.max(0, Math.min(Math.round((w * 9) / 16), free - BELOW_PANEL_MIN)));
  const panelTop = top + video.height;
  return {
    mode: "below",
    header,
    video: { x: Math.floor((w - video.width) / 2), y: top, ...video },
    panel: { x: 0, y: panelTop, width: w, height: Math.max(0, h - panelTop) },
  };
}
