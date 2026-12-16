import { describe, expect, test } from "bun:test";
import { type RGB, contrastRatio, over, relativeLuminance } from "./contrast";
import { BACKDROP, TOP_BAR, TOP_SCRIM, VEIL_FLOORS } from "./look";
import { topScrimFor, veilFor, veilShown } from "./veil";

const cells = (n: number, c: RGB): RGB[] => Array.from({ length: n }, () => c);
const WHITE: RGB = { r: 1, g: 1, b: 1 };
const BLACK: RGB = { r: 0, g: 0, b: 0 };

/** The veil's own model: the cell under the backdrop's brightness and top veil, then `extra` of black. */
function passes(cell: RGB, extra: number): boolean {
  const lit: RGB = { r: cell.r * BACKDROP.brightness, g: cell.g * BACKDROP.brightness, b: cell.b * BACKDROP.brightness };
  const bg = over(BLACK, extra, over(BLACK, BACKDROP.veilTop, lit));
  return VEIL_FLOORS.every(({ alpha, min }) => contrastRatio(relativeLuminance(over(WHITE, alpha, bg)), relativeLuminance(bg)) >= min);
}

describe("veil", () => {
  test("a_dark_cover_gets_no_extra_veil", () => {
    expect(veilFor(cells(256, { r: 0.15, g: 0.05, b: 0.05 }))).toBe(0);
  });

  test("a_white_cover_gets_the_least_veil_that_passes_every_role", () => {
    const v = veilFor(cells(256, WHITE));
    expect(v).toBeCloseTo(0.39, 1);
    expect(Math.abs(v - 0.39)).toBeLessThanOrEqual(0.01 + 1e-9);
    expect(passes(WHITE, v)).toBe(true);
    expect(passes(WHITE, v - 0.01)).toBe(false);
  });

  test("the_brightest_cell_decides_the_veil", () => {
    const mixed = [...cells(240, { r: 0.3, g: 0.02, b: 0.02 }), ...cells(16, WHITE)];
    expect(veilFor(mixed)).toBe(veilFor(cells(256, WHITE)));
  });

  test("never_above_the_cap", () => {
    for (const v of [0, 0.2, 0.5, 0.8, 1]) expect(veilFor(cells(256, { r: v, g: v, b: v }))).toBeLessThanOrEqual(BACKDROP.maxExtra);
    expect(veilFor([])).toBeLessThanOrEqual(BACKDROP.maxExtra);
  });

  test("a_veil_read_for_another_cover_is_never_shown", () => {
    expect(veilShown({ key: "a.jpg", value: 0.1 }, "b.jpg")).toBe(BACKDROP.maxExtra);
    expect(veilShown({ key: "a.jpg", value: 0.1 }, "a.jpg")).toBe(0.1);
    expect(veilShown(null, "a.jpg")).toBe(BACKDROP.maxExtra);
    expect(veilShown(null, null)).toBe(BACKDROP.maxExtra);
  });

  test("the_top_scrim_keeps_the_top_icons_readable", () => {
    // White 0.75 over the sharp cover (no blur, no dimming) needs 0.51 of black on a white cover.
    expect(topScrimFor(cells(256, WHITE))).toBe(0.51);
    // A dark cover: the design's floor.
    expect(topScrimFor(cells(256, { r: 0.08, g: 0.06, b: 0.1 }))).toBe(0.3);
    // Only the top three rows of the 16 × 16 grid are under the bar: white below them does not count.
    expect(topScrimFor([...cells(48, BLACK), ...cells(208, WHITE)])).toBe(0.3);
  });

  test("the_top_scrim_holds_on_a_pixel_lighter_than_its_cell", () => {
    // Measured on a light paper cover: its brightest top cell, and the lightest pixel under the icons.
    const cell: RGB = { r: 224 / 255, g: 196 / 255, b: 157 / 255 };
    const pixel: RGB = { r: 232 / 255, g: 220 / 255, b: 192 / 255 };
    const scrim = topScrimFor(cells(256, cell));
    const bg = over(BLACK, scrim, pixel);
    const icon = over(WHITE, TOP_BAR.alpha, bg);
    expect(contrastRatio(relativeLuminance(icon), relativeLuminance(bg))).toBeGreaterThanOrEqual(TOP_SCRIM.min);
  });
});
