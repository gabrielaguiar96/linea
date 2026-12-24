import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { LIST, SEARCH } from "../lib/look";
import { PLAYER_MIN_SIZE, belowMinHeight, isBeside, playerLayout } from "./layout";
import { RESULT_CARD_HEIGHT, SEARCH_FIELD, type SearchUnder, resultSpace, searchFieldRow } from "./searchFit";
import { THUMB } from "./thumb";

/** What the YouTube mode's search panel starts under: the bar beside the video, the strip below it. */
const underOf = (mode: "beside" | "below"): SearchUnder => (mode === "below" ? "strip" : "bar");

describe("the search panel's fit", () => {
  test("one_whole_result_card_fits_in_every_panel_of_the_mode", () => {
    for (let width = PLAYER_MIN_SIZE.width; width <= 1920; width += 20) {
      for (let height = PLAYER_MIN_SIZE.height; height <= 1200; height += 20) {
        // Below, the window goes back to `belowMinHeight` when its border is released (`fit.ts`).
        const { panel, mode } = playerLayout(width, isBeside(width, height) ? height : Math.max(height, belowMinHeight(width)));
        const space = resultSpace(panel.height, searchFieldRow(panel.height, underOf(mode)));
        expect({ size: [width, height], fits: space >= RESULT_CARD_HEIGHT }).toEqual({ size: [width, height], fits: true });
      }
    }
    // The edges: the shortest and the widest below, and the shortest beside.
    for (const [width, height] of [[480, 536], [759, belowMinHeight(759)], [760, 423], [520, 700]] as const) {
      const { panel, mode } = playerLayout(width, height);
      expect(resultSpace(panel.height, searchFieldRow(panel.height, underOf(mode)))).toBeGreaterThanOrEqual(RESULT_CARD_HEIGHT);
    }
  });

  test("a_card_is_the_thumbnail_and_the_drawn_padding", () => {
    expect(RESULT_CARD_HEIGHT).toBe(THUMB.song.height + 2 * LIST.rowPadY);
    expect(RESULT_CARD_HEIGHT).toBe(68);
  });

  test("under_the_bar_the_field_starts_4_px_under_it_as_drawn", () => {
    // The regular window's column (its lyrics' rectangle: 600 − 48 − 18 − 117) and the panel beside the video.
    expect(searchFieldRow(417, "bar")).toBe(SEARCH_FIELD.bar);
    expect(searchFieldRow(playerLayout(1100, 600).panel.height, "bar")).toBe(SEARCH_FIELD.bar);
    expect(SEARCH_FIELD.bar.top).toBe(4);
  });

  test("under_the_strip_the_old_spacing_stays_wherever_it_fits", () => {
    expect(searchFieldRow(playerLayout(520, 700).panel.height, "strip")).toBe(SEARCH_FIELD.regular);
    expect(searchFieldRow(playerLayout(480, 536).panel.height, "strip")).toBe(SEARCH_FIELD.regular);
    expect(searchFieldRow(resultSpace(0, SEARCH_FIELD.regular) * -1 + RESULT_CARD_HEIGHT - 1, "strip")).toBe(SEARCH_FIELD.compact);
    // A compact row is never looser above the field than the one it replaces.
    expect(SEARCH_FIELD.compact.top).toBeLessThanOrEqual(SEARCH_FIELD.regular.top);
    expect(SEARCH_FIELD.barCompact.top).toBeLessThanOrEqual(SEARCH_FIELD.bar.top);
    // A short regular window (820 × 300: a 117 px lyrics' rectangle) keeps the field 4 px under the bar.
    expect(searchFieldRow(117, "bar")).toBe(SEARCH_FIELD.barCompact);
  });

  test("the_field_is_36_tall_in_every_row", () => {
    for (const row of Object.values(SEARCH_FIELD)) expect(row.height).toBe(36);
  });

  test("the_row_moves_its_add_button_at_the_width_look_names", () => {
    // CSS cannot read `SEARCH.addBesideMin`: the row's container query holds it as a literal, of the row's
    // content box (the width less the row's 10 px sides). This keeps the two the same number.
    const source = readFileSync(join(import.meta.dir, "SearchResultRow.svelte"), "utf8");
    const queries = [...source.matchAll(/@container \(min-width: (\d+)px\)/g)].map((match) => Number(match[1]));
    expect(queries).toEqual([SEARCH.addBesideMin - 2 * 10]);
    expect(source).toContain("paddingX: 10,");
  });
});
