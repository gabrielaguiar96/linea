import { describe, expect, test } from "bun:test";
import { type RGB, contrastRatio, over, relativeLuminance } from "./contrast";
import { BACKDROP, BACKDROP_LOOKS, type BackdropLook, BLURRED_FLOORS, REASON_INK, SHARP_BACKDROP, lightestVeil } from "./look";
import { blurCells, blurInCells, lookCells, lookVeil, topBandRect, topScrimFor, veilFloors, veilFor } from "./veil";

const cells = (n: number, c: RGB): RGB[] => Array.from({ length: n }, () => c);
const WHITE: RGB = { r: 1, g: 1, b: 1 };
const BLACK: RGB = { r: 0, g: 0, b: 0 };

/** The veil's own model: the cell under the look's brightness and its gradient's lightest black, then `extra` of black. */
function passes(cell: RGB, extra: number, look: BackdropLook = BACKDROP): boolean {
  const lit: RGB = { r: cell.r * look.brightness, g: cell.g * look.brightness, b: cell.b * look.brightness };
  const bg = over(BLACK, extra, over(BLACK, lightestVeil(look), lit));
  return veilFloors(look).every(({ ink, alpha, min }) => contrastRatio(relativeLuminance(over(ink, alpha, bg)), relativeLuminance(bg)) >= min);
}

describe("veil", () => {
  test("a_dark_cover_gets_no_extra_veil", () => {
    expect(veilFor(cells(256, { r: 0.15, g: 0.05, b: 0.05 }))).toBe(0);
  });

  test("a_white_cover_gets_the_least_veil_that_passes_every_role", () => {
    const v = veilFor(cells(256, WHITE));
    expect(v).toBeCloseTo(0.19, 1);
    expect(Math.abs(v - 0.19)).toBeLessThanOrEqual(0.01 + 1e-9);
    expect(passes(WHITE, v)).toBe(true);
    expect(passes(WHITE, v - 0.01)).toBe(false);
  });

  test("the_brightest_cell_decides_the_veil", () => {
    const mixed = [...cells(240, { r: 0.3, g: 0.02, b: 0.02 }), ...cells(16, WHITE)];
    expect(veilFor(mixed)).toBe(veilFor(cells(256, WHITE)));
  });

  test("the_veil_is_measured_on_the_cells_blurred_as_the_backdrop_draws_them", () => {
    // A white spot of one cell in a dark grid: the backdrop's blur never shows it white, so it needs less.
    const spot = cells(256, { r: 0.1, g: 0.02, b: 0.02 });
    spot[8 * 16 + 8] = WHITE;
    const raw = veilFor(spot);
    const blurred = veilFor(spot, blurInCells(380, 600, "square"));
    expect(raw).toBe(veilFor(cells(256, WHITE)));
    expect(blurred).toBeLessThan(raw);
    // A cover that is white all over stays white under any blur: the same veil.
    expect(veilFor(cells(256, WHITE), 1.3)).toBe(veilFor(cells(256, WHITE)));
  });

  test("the_blur_in_cells_follows_the_window", () => {
    // 600 tall: the square shown 600 × 1.25 = 750 px, 46.9 px a cell; the blur of 60 px is 1.28 cells.
    expect(blurInCells(380, 600, "square")).toBeCloseTo(1.28, 2);
    // A bigger window shows bigger cells: less blur in cells.
    expect(blurInCells(1600, 1000, "square")).toBeLessThan(blurInCells(380, 600, "square"));
    // A thumbnail is taken as 4:3, the smallest picture: 600 × 4/3 × 1.25 = 1000 px, 62.5 px a cell.
    expect(blurInCells(520, 600, "16:9")).toBeCloseTo(0.96, 2);
    // No size yet: the raw grid.
    expect(blurInCells(0, 0, "square")).toBe(0);
  });

  test("the_column_needs_no_extra_veil_on_any_cover", () => {
    // The sharp cover's gradient is never lighter than 20% black (at a fifth of the way down), the
    // blurred one's than 10% (the top).
    expect(lightestVeil(SHARP_BACKDROP)).toBe(0.2);
    expect(lightestVeil(BACKDROP)).toBe(0.1);
    // The column's floors are what the approved sheet keeps over its brightest backdrop, the moon of its
    // dark half (a white cell): no cover is brighter, so none needs black past the gradient.
    const white = cells(128 * 128, WHITE);
    expect(veilFor(white, blurInCells(380, 600, "square", SHARP_BACKDROP), SHARP_BACKDROP)).toBe(0);
    expect(passes(WHITE, 0, SHARP_BACKDROP)).toBe(true);
    expect(veilFor(cells(128 * 128, { r: 0.96, g: 0.957, b: 0.94 }), 0.5, SHARP_BACKDROP)).toBe(0);
    expect(veilFor(cells(128 * 128, { r: 0.15, g: 0.05, b: 0.05 }), 0.5, SHARP_BACKDROP)).toBe(0);
  });

  test("the_column_floors_are_what_the_sheet_keeps_over_its_moon", () => {
    // The moon: white at the look's brightness under the gradient's lightest black, grey 0.464.
    const grey = SHARP_BACKDROP.brightness * (1 - lightestVeil(SHARP_BACKDROP));
    const bg: RGB = { r: grey, g: grey, b: grey };
    const ratio = (ink: RGB, alpha: number) => contrastRatio(relativeLuminance(over(ink, alpha, bg)), relativeLuminance(bg));
    // The sheet's inactive lines (white 0.45) keep 2.18:1 there; the floors are each alpha's ratio, rounded down.
    expect(ratio(WHITE, 0.45)).toBeCloseTo(2.18, 2);
    for (const { alpha, min } of Object.values(SHARP_BACKDROP.floors)) {
      expect(ratio(WHITE, alpha)).toBeGreaterThanOrEqual(min);
      expect(ratio(WHITE, alpha)).toBeLessThan(min + 0.03);
    }
    // The queue's orange keeps the meta floor there too.
    const reason: RGB = { r: REASON_INK.r / 255, g: REASON_INK.g / 255, b: REASON_INK.b / 255 };
    expect(ratio(reason, 1)).toBeGreaterThanOrEqual(SHARP_BACKDROP.floors.meta.min);
  });

  test("the_queues_orange_reason_holds_its_floor_wherever_the_white_ones_do", () => {
    // Coloured meta text: over every grey where white keeps its floors, the orange keeps the meta floor,
    // and, dimmed with a played row (`LIST.playedAlpha`), the inactive one. So it never darkens a grey cover.
    const reason: RGB = { r: REASON_INK.r / 255, g: REASON_INK.g / 255, b: REASON_INK.b / 255 };
    for (const look of [BACKDROP, SHARP_BACKDROP]) {
      for (let step = 0; step <= 100; step++) {
        const bg: RGB = { r: step / 100, g: step / 100, b: step / 100 };
        const ratio = (ink: RGB, alpha: number) => contrastRatio(relativeLuminance(over(ink, alpha, bg)), relativeLuminance(bg));
        const whiteHolds = Object.values(look.floors).every(({ alpha, min }) => ratio(WHITE, alpha) >= min);
        if (!whiteHolds) continue;
        expect(ratio(reason, 1)).toBeGreaterThanOrEqual(look.floors.meta.min);
        expect(ratio(reason, 0.6)).toBeGreaterThanOrEqual(look.floors.inactive.min);
      }
    }
    // And the blurred look's white cover keeps its veil: the orange asks for no more black than white does.
    expect(veilFor(cells(256, WHITE))).toBe(0.19);
  });

  test("the_column_blur_is_half_a_cell_of_its_fine_grid", () => {
    // 600 tall: the square shown 600 × 640/600 = 640 px (the mockup's), 5 px a cell of 128; 2.5 px is 0.5.
    expect(SHARP_BACKDROP.cols).toBe(128);
    expect(blurInCells(380, 600, "square", SHARP_BACKDROP)).toBeCloseTo(0.5, 9);
    // Never the blurred look's 60 px: that would melt the bright spots the sharp cover shows.
    expect(blurInCells(380, 600, "square", SHARP_BACKDROP)).toBeLessThan(1);
    expect(blurInCells(380, 600, "square")).toBeCloseTo(1.28, 2);
  });

  test("the_sharp_look_sees_a_bright_spot_the_blurred_look_melts", () => {
    // A white square an eighth of the cover wide, in a dark cover: 16 × 16 cells of the column's grid,
    // 2 × 2 of the blurred look's. The column draws it nearly white, so it gets the white cover's veil;
    // under 60 px of blur it never reaches the screen white.
    const dark: RGB = { r: 0.1, g: 0.02, b: 0.02 };
    const fine = cells(128 * 128, dark);
    for (let row = 56; row < 72; row++) for (let col = 56; col < 72; col++) fine[row * 128 + col] = WHITE;
    const coarse = cells(256, dark);
    for (const at of [7 * 16 + 7, 7 * 16 + 8, 8 * 16 + 7, 8 * 16 + 8]) coarse[at] = WHITE;
    // Measured by the blurred look's floors, which a white cell does not hold without extra black (the
    // column's own floors hold on any cover, so its veil never shows the spot).
    const strict: BackdropLook = { ...SHARP_BACKDROP, floors: BLURRED_FLOORS };
    const sharp = veilFor(fine, blurInCells(380, 600, "square", strict), strict);
    expect(sharp).toBeGreaterThan(0);
    expect(sharp).toBe(veilFor(cells(128 * 128, WHITE), 0, strict));
    expect(veilFor(coarse, blurInCells(380, 600, "square"))).toBeLessThan(veilFor(cells(256, WHITE)));
  });

  test("blurring_keeps_a_flat_grid_and_spreads_a_spot", () => {
    const flat = cells(16 * 9, { r: 0.4, g: 0.5, b: 0.6 });
    for (const cell of blurCells(flat, 16, 1.3)) {
      expect(cell.r).toBeCloseTo(0.4, 9);
      expect(cell.b).toBeCloseTo(0.6, 9);
    }
    const spot = cells(256, BLACK);
    spot[0] = WHITE;
    const spread = blurCells(spot, 16, 1);
    expect(spread[0].r).toBeLessThan(1);
    expect(spread[1].r).toBeGreaterThan(0);
    expect(spread[16].r).toBeCloseTo(spread[1].r, 9);
    expect(blurCells(spot, 16, 0)).toBe(spot);
  });

  test("never_above_the_cap", () => {
    for (const v of [0, 0.2, 0.5, 0.8, 1]) expect(veilFor(cells(256, { r: v, g: v, b: v }))).toBeLessThanOrEqual(BACKDROP.maxExtra);
    expect(veilFor([])).toBeLessThanOrEqual(BACKDROP.maxExtra);
  });

  test("a_veil_read_for_another_cover_is_never_shown", () => {
    const grey: RGB = { r: 0.8, g: 0.8, b: 0.8 };
    const read = { key: "a.jpg", value: { blurred: cells(256, grey), sharp: cells(128 * 128, grey) } };
    const own = veilFor(cells(256, grey), 0, BACKDROP);
    expect(own).toBeLessThan(BACKDROP.maxExtra);
    expect(lookVeil(read, "a.jpg", "blurred", 0)).toBe(own);
    expect(lookVeil(read, "b.jpg", "blurred", 0)).toBe(BACKDROP.maxExtra);
    expect(lookVeil(null, "a.jpg", "blurred", 0)).toBe(BACKDROP.maxExtra);
    expect(lookVeil(null, null, "sharp", 0)).toBe(BACKDROP.maxExtra);
    // A grid that could not be read: the darkest, which passes on any cover.
    expect(lookVeil({ key: "a.jpg", value: { blurred: null, sharp: null } }, "a.jpg", "sharp", 0)).toBe(BACKDROP.maxExtra);
  });

  test("a_change_of_look_shows_the_covers_own_veil_at_once", async () => {
    // Both grids are read when the cover loads, one call per look's grid: switching look (a resize across
    // the column's width) reads nothing and never passes through the darkest veil.
    const asked: number[] = [];
    const light: RGB = { r: 0.7, g: 0.72, b: 0.75 };
    const read = await lookCells("a.jpg", "square", async (src, _aspect, cols = BACKDROP.cols) => {
      asked.push(cols);
      return { key: src, value: cells(cols * cols, light) };
    });
    expect(asked.sort((a, b) => a - b)).toEqual([BACKDROP_LOOKS.blurred.cols, BACKDROP_LOOKS.sharp.cols].sort((a, b) => a - b));
    expect(read.key).toBe("a.jpg");
    for (const look of ["blurred", "sharp"] as const) {
      const shown = lookVeil(read, "a.jpg", look, 0);
      expect(shown).toBe(veilFor(cells(BACKDROP_LOOKS[look].cols ** 2, light), 0, BACKDROP_LOOKS[look]));
      expect(shown).toBeLessThan(BACKDROP.maxExtra);
    }
    // One grid unreadable: that look gets the darkest, the other its own.
    const half = await lookCells("b.jpg", "square", async (src, _aspect, cols = BACKDROP.cols) =>
      cols === BACKDROP_LOOKS.sharp.cols ? null : { key: src, value: cells(cols * cols, light) },
    );
    expect(half.value.sharp).toBeNull();
    expect(lookVeil(half, "b.jpg", "sharp", 0)).toBe(BACKDROP.maxExtra);
    expect(lookVeil(half, "b.jpg", "blurred", 0)).toBeLessThan(BACKDROP.maxExtra);
  });

  test("the_top_scrim_keeps_the_top_icons_readable", () => {
    // The band behind the scrim (`readTopBand`), any grid: its top half is under the bar.
    // White 0.75 over the sharp cover (no blur, no dimming) needs 0.51 of black on a white cover.
    expect(topScrimFor(cells(64, WHITE))).toBe(0.51);
    // A dark cover: the design's floor.
    expect(topScrimFor(cells(64, { r: 0.08, g: 0.06, b: 0.1 }))).toBe(0.3);
    // Only the rows under the bar (the band's top half) count: white below them does not.
    expect(topScrimFor([...cells(32, BLACK), ...cells(32, WHITE)])).toBe(0.3);
    // One light pixel under the bar decides: the grid is fine enough to see the paper's grain.
    expect(topScrimFor([...cells(31, BLACK), WHITE, ...cells(32, BLACK)])).toBe(0.51);
  });

  test("the_top_band_is_the_top_of_the_square_the_cover_shows", () => {
    // `object-fit: cover` shows the centred square: the band is its top 96/320.
    expect(topBandRect(600, 600)).toEqual({ x: 0, y: 0, width: 600, height: 180 });
    expect(topBandRect(800, 600)).toEqual({ x: 100, y: 0, width: 600, height: 180 });
    expect(topBandRect(600, 800)).toEqual({ x: 0, y: 100, width: 600, height: 180 });
  });
});
