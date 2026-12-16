import { describe, expect, test } from "bun:test";
import { PLAYER_MIN_SIZE, playerLayout } from "./layout";
import { RESULT_CARD_HEIGHT, SEARCH_FIELD, resultSpace, searchFieldRow } from "./searchFit";

describe("the search panel's fit", () => {
  test("one_whole_result_card_fits_in_every_panel_of_the_mode", () => {
    for (let width = PLAYER_MIN_SIZE.width; width <= 1920; width += 20) {
      for (let height = PLAYER_MIN_SIZE.height; height <= 1200; height += 20) {
        const { panel } = playerLayout(width, height);
        const space = resultSpace(panel.height, searchFieldRow(panel.height));
        expect({ size: [width, height], fits: space >= RESULT_CARD_HEIGHT }).toEqual({ size: [width, height], fits: true });
      }
    }
    // The edges: the mode's minimum and the narrowest below at 536 tall.
    for (const [width, height] of [[480, 536], [799, 536], [520, 700]] as const) {
      const { panel } = playerLayout(width, height);
      expect(resultSpace(panel.height, searchFieldRow(panel.height))).toBeGreaterThanOrEqual(RESULT_CARD_HEIGHT);
    }
  });

  test("the_old_spacing_stays_wherever_it_fits", () => {
    expect(searchFieldRow(playerLayout(520, 700).panel.height)).toBe(SEARCH_FIELD.regular);
    expect(searchFieldRow(playerLayout(1100, 600).panel.height)).toBe(SEARCH_FIELD.regular);
    expect(searchFieldRow(playerLayout(480, 536).panel.height)).toBe(SEARCH_FIELD.compact);
  });

  test("the_field_is_36_tall_in_both_rows", () => {
    expect(SEARCH_FIELD.regular.height).toBe(36);
    expect(SEARCH_FIELD.compact.height).toBe(36);
  });
});
