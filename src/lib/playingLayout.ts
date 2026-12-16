// Where the playing screen puts its pieces: the lyrics' rectangle between the top bar and the bottom
// block, and the block itself. One rule, from the look's numbers (`look.ts`).
import { BOTTOM_BLOCK, TOP_BAR, bottomBlockHeight } from "./look";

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
 * The scroll that rests the current line's middle at `anchor` of the scroller's height (`row` measured
 * from the scroller: its `offsetTop` and `offsetHeight`). No current line, or one too near the top to
 * reach the anchor, scrolls to the top.
 */
export function anchorScrollTop(row: { offsetTop: number; offsetHeight: number } | null, anchor: number, clientHeight: number): number {
  if (row === null) return 0;
  return Math.max(0, row.offsetTop + row.offsetHeight / 2 - anchor * clientHeight);
}
