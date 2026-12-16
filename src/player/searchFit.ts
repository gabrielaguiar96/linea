// The search panel's field row, by the panel's height: the old column's spacing (12 above, a 36 px
// field, 10 below, 14 under the list) wherever it leaves room for one whole result card, and a compact
// one (8, 36, 6, 4) in the short panels below the video (146 px at the mode's 480 × 536 minimum),
// where the regular one would clip the first card.
import { SEARCH } from "../lib/look";
import { THUMB } from "./thumb";

/** A result card's padding above and below its thumbnail (`SearchResultRow`). */
export const RESULT_CARD_PADDING_Y = 9;
/** A result card: the 128 × 72 thumbnail and its padding. */
export const RESULT_CARD_HEIGHT = THUMB.height + 2 * RESULT_CARD_PADDING_Y;

export type FieldRow = { top: number; height: number; below: number; bottom: number };

export const SEARCH_FIELD = {
  regular: { top: 12, height: SEARCH.field, below: 10, bottom: 14 },
  compact: { top: 8, height: SEARCH.field, below: 6, bottom: 4 },
} as const satisfies Record<string, FieldRow>;

/** The height the result list gets in a panel this tall with this field row. */
export function resultSpace(panelHeight: number, row: FieldRow): number {
  return panelHeight - row.top - row.height - row.below - row.bottom;
}

/** The regular row when one whole card still fits under it, the compact one otherwise. */
export function searchFieldRow(panelHeight: number): FieldRow {
  return resultSpace(panelHeight, SEARCH_FIELD.regular) >= RESULT_CARD_HEIGHT ? SEARCH_FIELD.regular : SEARCH_FIELD.compact;
}
