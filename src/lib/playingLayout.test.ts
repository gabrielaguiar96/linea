import { describe, expect, test } from "bun:test";
import { WIDE_MIN_COVER, anchorScrollTop, columnLayout, wideLayout } from "./playingLayout";

describe("playingLayout", () => {
  test("column_layout_at_380x600", () => {
    expect(columnLayout(380, 600)).toEqual({ lyrics: { x: 0, y: 48, width: 380, height: 417 }, block: { x: 20, width: 340, bottom: 18 } });
  });

  test("a_short_window_gives_no_negative_box", () => {
    expect(columnLayout(320, 100).lyrics.height).toBe(0);
  });

  test("the_current_line_rests_at_the_anchor", () => {
    // A line 60 px tall at 400 px in a 300 px scroller: its middle (430) at half the height (150).
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 60 }, 0.5, 300)).toBe(280);
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 60 }, 0.25, 300)).toBe(355);
  });

  test("a_line_taller_than_the_room_above_the_anchor_starts_below_the_fade", () => {
    // 228 px tall at 400: its middle (514) at 0.278 of 446 would put its top at 10; the fade ends at 27.
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 228 }, 124 / 446, 446, 27)).toBe(373);
    // A line that fits keeps the anchor.
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 60 }, 0.5, 300, 27)).toBe(280);
  });

  test("a_normal_column_line_rests_where_the_old_formula_put_it", () => {
    // The column: 30 px type (35.4 px a row, 0.55 em gaps), the scroller 375 px, the anchor 0.5, the fade 71.
    const old = (row: { offsetTop: number; offsetHeight: number }, anchor: number, clientHeight: number) =>
      Math.max(0, row.offsetTop + row.offsetHeight / 2 - anchor * clientHeight);
    for (const offsetHeight of [35, 71]) {
      for (const offsetTop of [0, 40, 187, 300, 612, 900]) {
        const row = { offsetTop: offsetTop + 187, offsetHeight };
        expect(anchorScrollTop(row, 0.5, 375, 71)).toBe(old(row, 0.5, 375));
      }
    }
  });

  test("no_current_line_or_one_near_the_top_scrolls_to_the_top", () => {
    expect(anchorScrollTop(null, 0.5, 300)).toBe(0);
    expect(anchorScrollTop({ offsetTop: 20, offsetHeight: 40 }, 0.5, 300)).toBe(0);
  });

  test("wide_layout_at_820x560", () => {
    const wide = wideLayout(820, 560)!;
    expect(wide.cover).toEqual({ x: 48, y: 64, size: 300 });
    expect(wide.meta.y).toBe(380);
    expect(wide.lyrics).toEqual({ x: 412, y: 48, width: 368, height: 488 });
    // The current line at 48% of the window, as the drawing: (0.48 × 560 − 48 − 42) / 446.
    expect(wide.anchor).toBeCloseTo(0.401, 3);
  });

  test("the_cover_fits_the_height", () => {
    expect(wideLayout(1100, 500)!.cover.size).toBe(240);
  });

  test("the_cover_follows_the_width", () => {
    const wide = wideLayout(760, 560)!;
    expect(wide.cover.size).toBe(278);
    expect(wide.lyrics.x).toBe(390);
  });

  test("a_wide_window_too_short_for_the_cover_uses_the_column", () => {
    expect(WIDE_MIN_COVER).toBe(96);
    expect(wideLayout(820, 240)).toBeNull();
    expect(wideLayout(820, 355)).toBeNull();
    const least = wideLayout(820, 356)!;
    expect(least.cover.size).toBe(96);
    expect(least.anchor).toBeGreaterThanOrEqual(0);
    expect(least.anchor).toBeLessThanOrEqual(1);
  });
});
