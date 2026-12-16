import { describe, expect, test } from "bun:test";
import { type RGB, contrastRatio, over, relativeLuminance } from "./contrast";
import { BACKDROP, VEIL_FLOORS } from "./look";
import { veilFor, veilShown } from "./veil";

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
});
