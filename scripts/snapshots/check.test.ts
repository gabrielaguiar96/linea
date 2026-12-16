import { describe, expect, test } from "bun:test";
import { type Box, ROLE_MIN, boxVerdict, contrastOf, englishLeaks, marginFailures, maskAlpha, measuredPart, opticFailures, visiblePart } from "./check";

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

  test("a_text_that_is_the_portuguese_of_another_key_is_not_a_leak", () => {
    const table = {
      en: { a: "Close", b: "Play" },
      "pt-BR": { a: "Fechar", b: "Close" },
    };
    expect(englishLeaks(["Close", "Fechar", "Play"], table)).toEqual(["Play"]);
  });
});

describe("caixa sem medida", () => {
  test("a_box_with_no_pixels_is_unmeasured_and_fails", () => {
    const verdict = boxVerdict(box(), null);
    expect(verdict).toMatchObject({ ratio: null, pass: false, measured: false });
    const ok = boxVerdict(box(), { light: { r: 0, g: 0, b: 0 }, dark: { r: 0, g: 0, b: 0 } });
    expect(ok).toMatchObject({ pass: true, measured: true });
  });
});

describe("o que é desenhado", () => {
  const rect = (x: number, y: number, width: number, height: number) => ({ x, y, width, height });

  test("a_box_cut_by_its_scroller_is_measured_only_where_it_shows", () => {
    // A lyric line whose second row runs past the scroller's bottom (y 465) under the bottom block.
    const line = box({ x: 20, y: 416, width: 300, height: 71 });
    expect(visiblePart(line, [rect(0, 90, 380, 375)], SIZE)).toEqual({ ...line, height: 49 });
  });

  test("a_box_wholly_outside_its_scroller_is_not_drawn", () => {
    // A line scrolled above the scroller's top (y 90): not painted at all.
    expect(visiblePart(box({ y: 40, height: 36 }), [rect(0, 90, 380, 375)], SIZE)).toBeNull();
    // Off the window.
    expect(visiblePart(box({ y: 640, height: 36 }), [], SIZE)).toBeNull();
  });

  test("a_box_with_no_clipping_ancestor_is_whole", () => {
    const title = box({ x: 72, y: 470, width: 80, height: 18 });
    expect(visiblePart(title, [], SIZE)).toEqual(title);
  });
});

describe("só a rolagem esconde uma caixa", () => {
  const scroller = { x: 0, y: 90, width: 380, height: 375, scrollsX: false, scrollsY: true };
  const window = { x: 0, y: 0, width: 380, height: 600, scrollsX: false, scrollsY: false };

  test("a_drawn_box_is_measured_by_its_visible_part", () => {
    const line = box({ x: 20, y: 416, width: 300, height: 71 });
    expect(measuredPart(line, [scroller, window], SIZE)).toEqual({ ...line, height: 49 });
  });

  test("a_line_scrolled_out_of_its_scroller_is_not_measured", () => {
    expect(measuredPart(box({ role: "inactive", y: 40, height: 36 }), [scroller, window], SIZE)).toBe("scrolled");
  });

  test("a_box_off_the_window_stays_whole_and_fails_unmeasured", () => {
    // A title or a control pushed out of the window is a defect, not a scroll: it keeps its box, whose
    // pixels are off the canvas, so it fails as unmeasured.
    const title = box({ y: 640, height: 18 });
    expect(measuredPart(title, [window], SIZE)).toEqual(title);
  });

  test("a_box_pushed_sideways_out_of_a_vertical_list_fails", () => {
    // The queue's list scrolls up and down only (`overflow-x: hidden`): a long title that pushes a row's
    // text past the right edge is cut by a clip that does not scroll that way, so it is a defect.
    const list = { x: 0, y: 90, width: 380, height: 375, scrollsX: false, scrollsY: true };
    const pushed = box({ role: "meta", x: 392, y: 200, width: 24, height: 24 });
    expect(measuredPart(pushed, [list, window], SIZE)).toEqual(pushed);
  });

  test("a_box_scrolled_out_sideways_of_a_horizontal_list_is_not_measured", () => {
    const strip = { x: 0, y: 90, width: 380, height: 60, scrollsX: true, scrollsY: false };
    expect(measuredPart(box({ role: "meta", x: 400, y: 100, width: 24, height: 24 }), [strip, window], SIZE)).toBe("scrolled");
  });

  test("a_current_or_control_box_is_never_scrolled_out", () => {
    // The current line and the controls are what the screen is for: one a scroller hides whole is a
    // defect, kept whole so it fails as unmeasured.
    for (const role of ["current", "control"] as const) {
      const hidden = box({ role, y: 40, height: 36 });
      expect(measuredPart(hidden, [scroller, window], SIZE)).toEqual(hidden);
    }
  });
});

describe("a máscara da borda da letra", () => {
  const dark = { light: { r: 0, g: 0, b: 0 }, dark: { r: 0, g: 0, b: 0 } };
  // A scroller from y 90 to 165 (75 px) with a 94 px fade at each end: its fully clear part (0.6) is 56 px.
  const fade = { y: 90, height: 75, top: 94, bottom: 94, clear: 0.6, power: 3 };
  const current = (over: Partial<Box> = {}) => box({ role: "current", y: 103, height: 49, fade, ...over });

  test("a_current_line_inside_a_fully_transparent_fade_fails", () => {
    expect(maskAlpha(current())).toBe(0);
    const verdict = boxVerdict(current(), dark);
    expect(verdict).toMatchObject({ pass: false, measured: true });
    expect(verdict.ratio).toBeCloseTo(1, 1);
  });

  test("the_same_line_with_a_fade_that_leaves_it_clear_passes", () => {
    const short = { ...fade, top: 8, bottom: 8 };
    expect(maskAlpha(current({ fade: short }))).toBe(1);
    expect(boxVerdict(current({ fade: short }), dark)).toMatchObject({ pass: true });
  });

  test("the_least_alpha_over_the_visible_part_decides", () => {
    // 4 px into a 20 px fade: 0.2 of it, inside the clear 0.6.
    expect(maskAlpha(current({ y: 94, height: 20, fade: { y: 90, height: 400, top: 20, bottom: 0, clear: 0.6, power: 3 } }))).toBe(0);
    // Its end nearest the bottom edge: 10 px from it, in a 20 px fade (0.5 of it, still clear).
    expect(maskAlpha(current({ y: 300, height: 80, fade: { y: 90, height: 300, top: 0, bottom: 20, clear: 0.6, power: 3 } }))).toBe(0);
    // 18 px in of 20: 0.9, where the ramp is 0.42.
    expect(maskAlpha(current({ y: 108, height: 40, fade: { y: 90, height: 400, top: 20, bottom: 0, clear: 0.6, power: 3 } }))).toBeCloseTo(0.42, 2);
  });

  test("the_shape_the_element_says_is_the_one_measured", () => {
    // 6 px into a 20 px fade: 0.3 of it. Roomy (clear 0.6): fully transparent; tight (clear 0.1, linear): 0.22.
    const at = (clear: number, power: number) => maskAlpha(current({ y: 96, height: 20, fade: { y: 90, height: 400, top: 20, bottom: 0, clear, power } }));
    expect(at(0.6, 3)).toBe(0);
    expect(at(0.1, 1)).toBeCloseTo(0.222, 3);
  });

  test("a_receding_line_and_a_box_with_no_fade_are_not_masked", () => {
    expect(maskAlpha(current({ role: "inactive" }))).toBe(1);
    expect(maskAlpha(current({ fade: undefined }))).toBe(1);
  });
});
