// The search panel's field row, by what is above the panel and by its height. Under the top bar (the
// regular window, the panel beside the video) the field starts 4 px under the bar, as drawn (lote 2, frame
// 7: its top 52 px from the window's); under the video's strip it keeps the old column's 12 above. Then a
// 36 px field, 10 below and 14 under the list wherever that leaves room for one whole result card, and a
// compact row (6 below, 4 under the list, and 8 above under the strip) in the short panels (146 px at the
// mode's 480 × 536 minimum; a short regular window), where the regular one would clip the first card.
import { LIST, SEARCH } from "../lib/look";
import { THUMB } from "./thumb";

/** A result card: the 128 × 72 thumbnail and its padding (`LIST.rowPadY`), 88 px. */
export const RESULT_CARD_HEIGHT = THUMB.height + 2 * LIST.rowPadY;

export type FieldRow = { top: number; height: number; below: number; bottom: number };

export const SEARCH_FIELD = {
  bar: { top: 4, height: SEARCH.field, below: 10, bottom: 14 },
  barCompact: { top: 4, height: SEARCH.field, below: 6, bottom: 4 },
  regular: { top: 12, height: SEARCH.field, below: 10, bottom: 14 },
  compact: { top: 8, height: SEARCH.field, below: 6, bottom: 4 },
} as const satisfies Record<string, FieldRow>;

/** What the panel starts under: the 48 px top bar, or the info strip under the video. */
export type SearchUnder = "bar" | "strip";

/** The height the result list gets in a panel this tall with this field row. */
export function resultSpace(panelHeight: number, row: FieldRow): number {
  return panelHeight - row.top - row.height - row.below - row.bottom;
}

/** The row for a panel this tall under `under`: its regular row when one whole card still fits under it, its compact one otherwise. */
export function searchFieldRow(panelHeight: number, under: SearchUnder): FieldRow {
  const [wanted, compact] = under === "bar" ? [SEARCH_FIELD.bar, SEARCH_FIELD.barCompact] : [SEARCH_FIELD.regular, SEARCH_FIELD.compact];
  return resultSpace(panelHeight, wanted) >= RESULT_CARD_HEIGHT ? wanted : compact;
}
