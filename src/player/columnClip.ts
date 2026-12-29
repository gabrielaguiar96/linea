// The clip in one column (approved on 2026-12-29): the video where the cover's picture was, the lyrics under it, and the
// title, the progress and the transport as in the column of a cover, at the window's bottom. One place says all of it,
// for the window's size (`fit.ts`, `forms.ts`) and for what is drawn in it (`places.ts`): the video, and where the lyrics
// go with it (`columnClip().lyrics`), which nothing else decides.
import { BOTTOM_BLOCK, LYRICS, TOP_BAR, bottomBlockHeight, lyricFontPx } from "../lib/look";
import { SYNC_PILL_BAND } from "../lib/syncPill";
import { WIDTH_TWO_COLUMN_MIN } from "../lib/design";
import type { Size } from "./fit";
import { type Rect, VIDEO_MIN, bandsOf, fit16x9 } from "./layout";

/** The line before the current one, that one on two rows and the next, with the gaps between them; or a long one alone, on five. */
const ROWS_EM = Math.max(4 * LYRICS.lineHeight + 2 * LYRICS.gapEm, 5 * LYRICS.lineHeight);
/** The lyrics under the video: their type, how far over the title they and the lists end, and where the current line's middle
 *  rests. */
export const CLIP_COLUMN = { fontPx: 32, end: 12, anchor: 0.4155 } as const;

/** The title's block, with its margin. */
const BLOCK = BOTTOM_BLOCK.marginBottom + bottomBlockHeight();
const lyricsHeight = (fontPx: number) => SYNC_PILL_BAND + Math.ceil(ROWS_EM * fontPx) + CLIP_COLUMN.end;

/** As far in as the title where the video keeps its least, and else from side to side. */
const inset = (width: number) => (width - VIDEO_MIN.width >= 2 * BOTTOM_BLOCK.marginX ? BOTTOM_BLOCK.marginX : 0);
/** The height that hugs the video and the lyrics as drawn: 741 at 600 wide. */
const hugging = (width: number) => TOP_BAR.height + Math.round(((width - 2 * inset(width)) * 9) / 16) + lyricsHeight(CLIP_COLUMN.fontPx) + BLOCK;

/**
 * The window for the clip in one column, from the size it has or is asked for, on a screen with this much `room`: never so
 * narrow that the video is under its least, nor two columns; never lower than what hugs its content, and a taller one has
 * more of the lyrics. Where that does not fit, narrower until it does (`biggest`'s rule in `fit.ts`); at the least width, as
 * tall as the screen, and the type gives way. A fixed point.
 */
export function fitColumnClip(size: Size, room: Size): Size {
  const [most, tallest] = [Math.floor(Math.min(room.width, WIDTH_TWO_COLUMN_MIN - 1)), Math.floor(room.height)];
  let width = Math.max(VIDEO_MIN.width, Math.min(Math.round(size.width), most));
  while (width > VIDEO_MIN.width && hugging(width) > tallest) width -= 1;
  return { width, height: Math.min(tallest, Math.max(hugging(width), Math.round(size.height))) };
}

export interface ColumnClip {
  video: Rect;
  lyrics: { room: Rect; fontPx: number; anchor: number; end: number };
  /** The title's block, across the window. */
  block: Rect;
  /** Beside the video: with the block and the top bar, what drags the window around it. */
  bands: Rect[];
}

/**
 * The pieces in a window of any size, also one on its way through a drag: in one too low, the type gives way first, down to
 * the least one, then the video, down to its own; then the lyrics, and the video only takes what there is.
 */
export function columnClip(width: number, height: number): ColumnClip {
  const free = Math.max(0, height - TOP_BAR.height - BLOCK);
  const box = fit16x9(width - 2 * inset(width), Math.max(free - lyricsHeight(LYRICS.minPx), Math.min(VIDEO_MIN.height, free)));
  const video = { x: Math.floor((width - box.width) / 2), y: TOP_BAR.height, ...box };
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
