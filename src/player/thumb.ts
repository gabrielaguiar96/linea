// The picture of a row in the search's and the queue's lists. A song's is its album's square art, a video's
// is a 16:9 still, and each is shown whole in its own shape. Both are as wide as the square, so the titles
// start in one column and a list of songs has no empty band beside its covers. Every row is as tall as the
// square, so a mixed list keeps one rhythm.
//
// The shape comes from what the item is, known before its picture loads: a row never changes size.
//
// YouTube asks at least 120 × 70 of a thumbnail that starts its embedded player. Linea plays in YouTube
// Music's own page, whose own queue shows small pictures, so that rule is not this list's.
import type { ResultKind } from "../lib/state";

/** The square, and the still in the same width. */
export const THUMB = { song: { width: 56, height: 56 }, video: { width: 56, height: 32 } } as const satisfies Record<ResultKind, { width: number; height: number }>;

/** The column the pictures share. */
export const THUMB_COLUMN = THUMB.song.width;

/**
 * Whether a queue item's picture is a song's or a video's: `QueueItem` has no kind of its own, and YouTube
 * Music names a song's art by its square size (`…=w544-h544-l90-rj`). An item with no picture is a video's plate.
 */
export function pictureKind(url: string | null | undefined): ResultKind {
  return /=w(\d+)-h\1(?!\d)/.test(url ?? "") ? "song" : "video";
}

/** The side a row asks a song's art at: one YouTube Music gives, and enough for the 56 px square on a double-density screen. */
const ROW_ART_PX = 120;

/** The picture a row asks for: a song's art at the row's own size (the item has it at up to 544 px), any other as it is. */
export function rowPicture(url: string | null | undefined): string | null {
  return url?.replace(/=w(\d+)-h\1(?!\d)/, `=w${ROW_ART_PX}-h${ROW_ART_PX}`) ?? null;
}
