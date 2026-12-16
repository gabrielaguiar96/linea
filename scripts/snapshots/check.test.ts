import { describe, expect, test } from "bun:test";
import { type Box, ROLE_MIN, contrastOf, englishLeaks, marginFailures, opticFailures } from "./check";

const SIZE = { width: 380, height: 600 };
const box = (over: Partial<Box> = {}): Box => ({
  label: "icon",
  role: "meta",
  x: 100,
  y: 20,
  width: 20,
  height: 20,
  color: { r: 255, g: 255, b: 255, a: 1 },
  ...over,
});

describe("contraste", () => {
  test("white_over_its_worst_background_pixel", () => {
    expect(contrastOf({ r: 255, g: 255, b: 255, a: 1 }, [{ r: 0, g: 0, b: 0 }])).toBeCloseTo(21, 1);
    // 30% white: the light pixel decides, not the dark one.
    const ratio = contrastOf({ r: 255, g: 255, b: 255, a: 0.3 }, [
      { r: 60, g: 60, b: 60 },
      { r: 150, g: 150, b: 150 },
    ]);
    expect(ratio).toBeLessThan(1.6);
  });

  test("each_role_has_its_floor", () => expect(ROLE_MIN).toEqual({ current: 4.5, meta: 3, control: 3, inactive: 1.6 }));
});

describe("óptica", () => {
  test("a_box_under_the_top_bar_fails", () => {
    const rules = { topBar: 48, radius: 18 };
    expect(opticFailures([box()], SIZE, rules)).toHaveLength(1);
    expect(opticFailures([box()], SIZE, { ...rules, exempt: ["icon"] })).toEqual([]);
  });

  test("no_top_bar_means_no_top_bar_rule", () => {
    expect(opticFailures([box()], SIZE, { topBar: 0, radius: 18 })).toEqual([]);
  });

  test("a_box_in_a_rounded_corner_fails", () => {
    const rules = { topBar: 0, radius: 18 };
    expect(opticFailures([box({ x: 2, y: 2, width: 10, height: 10 })], SIZE, rules)).toHaveLength(1);
    expect(opticFailures([box({ x: 20, y: 20, width: 10, height: 10 })], SIZE, rules)).toEqual([]);
  });

  test("the_bottom_block_has_its_margins", () => {
    const group = { name: "bottom-block", x: 20, y: 582 - 100, width: 340, height: 100 };
    expect(marginFailures([group], SIZE)).toEqual([]);
    expect(marginFailures([{ ...group, x: 24 }], SIZE).length).toBeGreaterThan(0);
  });
});

describe("inglês", () => {
  test("english_on_a_portuguese_system_leaks", () => {
    const table = {
      en: { a: "Now playing", b: "Up next", c: "Gravity" },
      "pt-BR": { a: "Tocando agora", b: "A seguir", c: "Gravity" },
    };
    expect(englishLeaks(["A seguir · 3", "Up next · 3", "Now playing: Gravity", "Gravity", "Now playingX"], table)).toEqual([
      "Up next · 3",
      "Now playing: Gravity",
    ]);
  });
});
