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

/** The sides a square art is asked at: a few, so that one album is one picture in the Home's cards of nearly one size, and
 *  a window that grows asks for few again. The first is a list's row, the last the biggest YouTube Music's answers name. */
const ART_SIDES = [120, 240, 360, 544] as const;
const BIGGEST = ART_SIDES[ART_SIDES.length - 1];

/**
 * The picture to ask for, to be drawn `side` px wide (none: as big as it gets) on a double-density screen. A square art's
 * address says its size (`…=w60-h60-l90-rj`) and gives any other, so each screen asks for its own, whatever size YouTube
 * Music named: a song's row in its Home has 120 px at most, a card's 544 (measured 2026-12-25: 360 gives 360, 70 KB, and
 * 544 130 KB). Any other picture, as a video's still, is only at the sizes it was named with: as it came.
 */
export function pictureAt(url: string | null | undefined, side = Infinity): string | null {
  const px = ART_SIDES.find((art) => art >= 2 * side) ?? BIGGEST;
  return url?.replace(/=w(\d+)-h\1(?!\d)/, `=w${px}-h${px}`) ?? null;
}
