// The clip in one column with the lyrics under it (approved on 2026-12-29): the video from edge to edge at the window's top,
// with the top bar over it and its foot melting into the window's background, then the lyrics, and the title, the progress
// and the transport as in the column of a cover, at the window's bottom. In an ad the top bar has its own place, over the
// video. One place says all of it, for the window's size (`forms.ts`) and for what is drawn in it (`places.ts`): the video,
// and where the lyrics go with it (`columnClip().lyrics`), which nothing else decides.
import { BOTTOM_BLOCK, LYRICS, TOP_BAR, bottomBlockHeight, lyricFontPx } from "../lib/look";
import { SYNC_PILL_BAND } from "../lib/syncPill";
import { WIDTH_TWO_COLUMN_MIN } from "../lib/design";
import type { Size } from "./fit";
import { type Rect, VIDEO_MIN, bandsOf, fit16x9 } from "./layout";

/** The line before the current one, that one on two rows and the next, with the gaps between them; or a long one alone, on five. */
const ROWS_EM = Math.max(4 * LYRICS.lineHeight + 2 * LYRICS.gapEm, 5 * LYRICS.lineHeight);
/** The lyrics under the video: their type, how far over the title they and the lists end, and where the current line's middle
 *  rests; and how much of the video's foot melts. */
export const CLIP_COLUMN = { fontPx: 32, end: 12, anchor: 0.407, melt: 96 } as const;

/** The title's block, with its margin. */
const BLOCK = BOTTOM_BLOCK.marginBottom + bottomBlockHeight();
const lyricsHeight = (fontPx: number) => SYNC_PILL_BAND + Math.ceil(ROWS_EM * fontPx) + CLIP_COLUMN.end;

/** What is over the video: in an ad, the top bar. */
const over = (ad: boolean) => (ad ? TOP_BAR.height : 0);
/** The height that hugs the video and the lyrics as drawn: 716 at 600 wide. */
const hugging = (width: number, ad: boolean) => over(ad) + Math.round((width * 9) / 16) + lyricsHeight(CLIP_COLUMN.fontPx) + BLOCK;

/**
 * The window for the clip in one column, from the size it has or is asked for, on a screen with this much `room`: never so
 * narrow that the video is under its least, nor two columns; never lower than what hugs its content, and a taller one has
 * more of the lyrics. Where that does not fit, narrower until it does (`biggest`'s rule in `fit.ts`); at the least width, as
 * tall as the screen, and the type gives way. A fixed point.
 */
export function fitColumnClip(size: Size, room: Size, ad = false): Size {
  const [most, tallest] = [Math.floor(Math.min(room.width, WIDTH_TWO_COLUMN_MIN - 1)), Math.floor(room.height)];
  let width = Math.max(VIDEO_MIN.width, Math.min(Math.round(size.width), most));
  while (width > VIDEO_MIN.width && hugging(width, ad) > tallest) width -= 1;
  return { width, height: Math.min(tallest, Math.max(hugging(width, ad), Math.round(size.height))) };
}

/** The window an ad asks for, from its `size` with none, which is as wide: taller by the top bar, never past the screen. */
export const columnClipSize = (size: Size, room: Size, ad: boolean): Size => {
  const fitted = fitColumnClip(size, room);
  return { width: fitted.width, height: Math.min(Math.floor(room.height), fitted.height + over(ad)) };
};
/** That size with what the ad added taken off it: the one to remember. */
export const columnWithoutAd = (size: Size, ad: boolean): Size => ({ width: size.width, height: size.height - over(ad) });

export interface ColumnClip {
  video: Rect;
  lyrics: { room: Rect; fontPx: number; anchor: number; end: number };
  /** The title's block, across the window. */
  block: Rect;
  /** Beside the video, in a window lower than it asks for: with the block and the top bar, what drags the window around it. */
  bands: Rect[];
}

/**
 * The pieces in a window of any size, also one on its way through a drag: in one too low, the type gives way first, down to
 * the least one, then the video, down to its own; then the lyrics, and the video only takes what there is.
 */
export function columnClip(width: number, height: number, ad = false): ColumnClip {
  const free = Math.max(0, height - over(ad) - BLOCK);
  const box = fit16x9(width, Math.max(free - lyricsHeight(LYRICS.minPx), Math.min(VIDEO_MIN.height, free)));
  const video = { x: Math.floor((width - box.width) / 2), y: over(ad), ...box };
  const room = { x: 0, y: video.y + video.height, width, height: Math.max(0, free - video.height) };
  const held = (room.height - SYNC_PILL_BAND - CLIP_COLUMN.end) / ROWS_EM;
  const block = { x: 0, y: room.y + room.height, width, height: BLOCK };
  return {
    video,
    lyrics: {
      room,
      fontPx: Math.max(LYRICS.minPx, Math.min(held, CLIP_COLUMN.fontPx, lyricFontPx(width - 2 * LYRICS.columnPadX))),
      anchor: CLIP_COLUMN.anchor,
      end: Math.max(0, Math.min(CLIP_COLUMN.end, room.height - lyricsHeight(LYRICS.minPx) + CLIP_COLUMN.end)),
    },
    block,
    bands: bandsOf({ x: 0, y: video.y, width, height: video.height }, video, { ...video, y: room.y, height: 0 }),
  };
}
