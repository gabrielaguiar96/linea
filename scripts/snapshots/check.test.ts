import { describe, expect, test } from "bun:test";
import {
  emptyBandFailures,
  type Box,
  type LookSample,
  type LyricsRead,
  aboveLineFailures,
  auxMin,
  boxVerdict,
  contrastOf,
  domFailures,
  englishLeaks,
  firstLineFailures,
  groupFailures,
  hardCuts,
  litMin,
  lookShare,
  marginFailures,
  maskAlpha,
  measuredPart,
  nextLineFailures,
  opticFailures,
  roleMin,
  rowTextFailures,
  switchFailures,
  topGapFailures,
  visiblePart,
} from "./check";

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

  test("each_role_has_its_floor_on_each_backdrop", () => {
    const roles = ["current", "meta", "control", "inactive"] as const;
    // Absolute numbers: the blurred look's WCAG floors, and the column's taken from the approved sheet.
    expect(roles.map((role) => roleMin(role))).toEqual([4.5, 3, 3, 1.6]);
    expect(roles.map((role) => roleMin(role, "blurred"))).toEqual([4.5, 3, 3, 1.6]);
    expect(roles.map((role) => roleMin(role, "sharp"))).toEqual([4.5, 2.7, 2.7, 1.65]);
  });

  test("an_aux_line_is_measured_by_its_lines_floor_at_three_quarters", () => {
    // White 0.75, 0.45 and 0.21 over the brightest grey that holds white 1, 0.6 and 0.28 at their floors.
    expect(roleMin("aux-current")).toBe(3.31);
    expect(roleMin("aux-meta")).toBe(2.36);
    expect(roleMin("aux-inactive")).toBe(1.43);
    expect(roleMin("aux-meta", "sharp")).toBe(2.16);
    expect(roleMin("aux-inactive", "sharp")).toBe(1.46);
    // Always under its line's: the aux never asks for more than its line.
    expect(auxMin({ alpha: 0.28, min: 1.6 })).toBeLessThan(1.6);
  });

  test("a_lit_row_is_measured_by_its_roles_floor_over_the_highlight", () => {
    // White 0.6 and 0.28 over the row's highlight (white 0.1) on the brightest grey that holds them at their floors.
    expect(roleMin("lit-meta")).toBe(2.58);
    expect(roleMin("lit-control")).toBe(2.58);
    expect(roleMin("lit-inactive")).toBe(1.49);
    expect(roleMin("lit-meta", "sharp")).toBe(2.36);
    expect(roleMin("lit-control", "sharp")).toBe(2.36);
    expect(roleMin("lit-inactive", "sharp")).toBe(1.53);
    // Always under its role's: the highlight never asks the veil for more than the row would without it.
    for (const floor of [{ alpha: 0.6, min: 3 }, { alpha: 0.6, min: 2.7 }, { alpha: 0.28, min: 1.6 }]) {
      expect(litMin(floor)).toBeLessThan(floor.min);
    }
  });

  test("a_lit_row_keeps_the_mask_and_the_never_scrolled_rule_of_its_role", () => {
    const fade = { y: 90, height: 75, top: 94, bottom: 94, clear: 0.6, power: 3 };
    expect(maskAlpha({ role: "lit-meta", y: 103, height: 49, fade })).toBe(maskAlpha({ role: "meta", y: 103, height: 49, fade }));
    expect(maskAlpha({ role: "lit-control", y: 103, height: 49, fade })).toBe(maskAlpha({ role: "control", y: 103, height: 49, fade }));
    expect(maskAlpha({ role: "lit-inactive", y: 103, height: 49, fade })).toBe(1);
  });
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

  test("a_shot_without_a_group_it_should_have_fails", () => {
    // The margins are proved only where the mark is: a shot that lost its bottom block's or its bar's
    // mark would report no margin at all. Each shot says its groups, and the measured ones must match.
    const bar = { name: "top-bar", x: 10, y: 0, width: 360, height: 48 };
    const block = { name: "bottom-block", x: 20, y: 470, width: 340, height: 112 };
    expect(groupFailures([bar, block], ["top-bar", "bottom-block"])).toEqual([]);
    expect(groupFailures([bar], ["top-bar", "bottom-block"])).toEqual(["bottom-block: the group is missing"]);
    expect(groupFailures([], ["top-bar"])).toEqual(["top-bar: the group is missing"]);
    // The bar (dock) has none; a group it does not expect fails too, so the list stays the truth.
    expect(groupFailures([], [])).toEqual([]);
    expect(groupFailures([bar], [])).toEqual(["top-bar: a group this shot does not expect"]);
    // A mark with no margin rule (any other name) is not a group of this check.
    expect(groupFailures([{ ...bar, name: "other" }], [])).toEqual([]);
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

  test("a_line_the_fade_does_not_draw_at_all_is_not_measured", () => {
    // Below the video, 520 x 700: the line across the window's end shows 20 px, all in the clear zone: no ink
    // of it is in the rounded corner. 2 px more past the zone and it is measured.
    const fade = { y: 90, height: 375, top: 0, bottom: 60, clear: 0.6, power: 3, end: { clear: 22 / 60, power: 1 } };
    const line = (y: number, role: "inactive" | "current" = "inactive") => box({ role, y, height: 36, fade });
    expect(measuredPart(line(445), [scroller, window], SIZE)).toBe("scrolled");
    expect(measuredPart(line(441), [scroller, window], SIZE)).toEqual({ ...line(441), height: 24 });
    // The current line is never let go: hidden by the fade it stays, and fails its contrast.
    expect(measuredPart(line(445, "current"), [scroller, window], SIZE)).not.toBe("scrolled");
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
    // 6 px into a 20 px fade: 0.3 of it. The lyrics' shape (clear 0.6, cubic): fully transparent; any other
    // shape the scroller says (here clear 0.1, linear, which no layout draws) is the one measured: 0.22.
    const at = (clear: number, power: number) => maskAlpha(current({ y: 96, height: 20, fade: { y: 90, height: 400, top: 20, bottom: 0, clear, power } }));
    expect(at(0.6, 3)).toBe(0);
    expect(at(0.1, 1)).toBeCloseTo(0.222, 3);
  });

  test("a_receding_line_and_a_box_with_no_fade_are_not_masked", () => {
    expect(maskAlpha(current({ role: "inactive" }))).toBe(1);
    expect(maskAlpha(current({ fade: undefined }))).toBe(1);
  });
});

describe("um corte seco na borda da letra", () => {
  // `youtube-min` (480 x 536): the scroller from y 432 to 536 (104 px), 10 px of fade at each end (6 px
  // fully clear), 24 px type. The current line at the middle; the previous one ends 24.6 px under the top
  // edge, the next starts 24.6 px over the bottom one: each shows 18 px of glyphs past the clear zone, cut
  // where the scroller ends.
  const fade = { y: 432, height: 104, top: 10, bottom: 10, clear: 0.6, power: 3 };
  const row = (y: number, height = 29) => ({ x: 16, y, width: 300, height });
  const line = (label: string, rows: ReturnType<typeof row>[]) => ({ label, fade, rows });

  test("the_youtube_min_neighbours_are_cut_hard_and_fail", () => {
    const failures = hardCuts([
      line("inactive:previous#14", [row(432 + 24.6 - 29)]),
      line("current:now#15", [row(432 + 52 - 14.5)]),
      line("inactive:next#16", [row(536 - 24.6)]),
    ]);
    expect(failures).toHaveLength(2);
    expect(failures[0]).toContain("inactive:previous#14");
    expect(failures[0]).toContain("top");
    expect(failures[1]).toContain("inactive:next#16");
    expect(failures[1]).toContain("bottom");
  });

  test("a_row_cut_only_inside_the_clear_zone_passes", () => {
    // A 40 px fade: clear for its first 24 px. A row showing 20 px past each edge is all clear.
    const roomy = { ...fade, top: 40, bottom: 40 };
    expect(hardCuts([{ label: "a", fade: roomy, rows: [row(432 + 20 - 29)] }])).toEqual([]);
    expect(hardCuts([{ label: "b", fade: roomy, rows: [row(536 - 20)] }])).toEqual([]);
    // 26 px past the top edge: 2 px into the ramp, and it fails.
    expect(hardCuts([{ label: "c", fade: roomy, rows: [row(432 + 26 - 29)] }])).toHaveLength(1);
  });

  test("a_whole_row_is_never_a_cut_even_inside_the_fade", () => {
    expect(hardCuts([line("a", [row(433, 29)]), line("b", [row(536 - 29, 29)])])).toEqual([]);
  });

  test("an_edge_with_no_fade_cuts_any_row_across_it", () => {
    const bare = { ...fade, top: 0, bottom: 0 };
    expect(hardCuts([{ label: "a", fade: bare, rows: [row(432 - 20)] }])).toHaveLength(1);
    expect(hardCuts([{ label: "b", fade: bare, rows: [row(536 - 3)] }])).toHaveLength(1);
  });

  test("only_the_row_across_the_edge_counts_and_a_sub_pixel_overlap_does_not", () => {
    // A wrapped line: its first row across the top edge, deep in the clear zone; its second row whole.
    expect(hardCuts([line("a", [row(432 + 4 - 29), row(432 + 4)])])).toEqual([]);
    // The row overhangs the edge by 0.7 px (the text's rect against the layout): not across it.
    expect(hardCuts([line("b", [row(432 - 0.7)])])).toEqual([]);
    // A box with no fade (not in a lyrics scroller) or no rows is not judged.
    expect(hardCuts([{ label: "c", rows: [row(0)] }, { label: "d", fade }])).toEqual([]);
  });
});

describe("as listas rolam", () => {
  const list = { x: 0, y: 90, width: 380, height: 375, scrollsX: false, scrollsY: true };
  const window = { x: 0, y: 0, width: 380, height: 600, scrollsX: false, scrollsY: false };
  // The list's fade: 24 px at the bottom, fully clear for the first 0.6 of it (14.4 px), nothing at the top.
  const fade = { y: 90, height: 375, top: 0, bottom: 24, clear: 0.6, power: 3 };
  const inList = (over: Partial<Box> & { inList?: boolean }) => ({ ...box({ x: 20, width: 24, height: 24 }), inList: true, fade, ...over });

  test("a_list_control_scrolled_out_is_not_a_failure", () => {
    for (const role of ["control", "meta"] as const) {
      expect(measuredPart(inList({ role, y: 500 }), [list, window], SIZE)).toBe("scrolled");
      expect(measuredPart(inList({ role, y: 20 }), [list, window], SIZE)).toBe("scrolled");
    }
  });

  test("a_list_control_in_the_fade_is_melting_out_and_is_not_measured", () => {
    // The bottom fade is the last 24 px (y 441 to 465), clear for the first 14.4 of them from the edge.
    expect(measuredPart(inList({ role: "control", y: 452, height: 12 }), [list, window], SIZE)).toBe("scrolled");
    // One straddling the zone's start, or sitting in the ramp, is melting too.
    expect(measuredPart(inList({ role: "control", y: 440, height: 24 }), [list, window], SIZE)).toBe("scrolled");
    expect(measuredPart(inList({ role: "meta", y: 442, height: 10 }), [list, window], SIZE)).toBe("scrolled");
  });

  test("a_list_control_that_shows_is_measured", () => {
    const shown = inList({ role: "control", y: 200 });
    expect(measuredPart(shown, [list, window], SIZE)).toEqual(shown);
  });

  test("a_non_list_control_hidden_whole_still_fails", () => {
    const hidden = box({ role: "control", y: 40, height: 36 });
    expect(measuredPart({ ...hidden, fade }, [list, window], SIZE)).toEqual({ ...hidden, fade });
    expect(measuredPart(hidden, [list, window], SIZE)).toEqual(hidden);
  });

  test("a_current_box_in_a_list_is_never_scrolled_out", () => {
    const hidden = inList({ role: "current", y: 500 });
    expect(measuredPart(hidden, [list, window], SIZE)).toEqual(hidden);
  });

  test("a_list_row_the_edge_cuts_hard_still_fails_through_hardCuts", () => {
    // A title row from y 445 to 470 crosses the scroller's bottom edge (465): 20 px of it show, more than the
    // 14.4 px of the clear zone, so the glyphs are cut where the mask is above 0: cut hard.
    const rows = [{ x: 20, y: 445, width: 100, height: 25 }];
    expect(hardCuts([{ label: "meta:Gravity#1", fade, rows }])).toHaveLength(1);
    // A row wholly inside the clear zone shows nothing and is no cut.
    expect(hardCuts([{ label: "meta:Gravity#2", fade, rows: [{ x: 20, y: 462, width: 100, height: 17 }] }])).toEqual([]);
  });
});

describe("o que o DOM diz", () => {
  test("a_fact_the_dom_breaks_is_one_failure_each", () => {
    const facts = [
      { selector: "[data-backdrop-look]", count: 1, attrs: { "data-backdrop-look": "sharp" } },
      { selector: ".pill", text: "Sincronizando" },
      { selector: ".row.is-current [data-action=queueRemove]", count: 0 },
    ];
    // All held: no failure.
    expect(
      domFailures(facts, [
        { count: 1, attrs: [{ "data-backdrop-look": "sharp" }], texts: [""], heights: [600] },
        { count: 1, attrs: [{}], texts: ["Sincronizando"], heights: [30] },
        { count: 0, attrs: [], texts: [], heights: [] },
      ]),
    ).toEqual([]);
    // The wrong look, no pill at all, and a ✕ on the current row.
    expect(
      domFailures(facts, [
        { count: 1, attrs: [{ "data-backdrop-look": "blurred" }], texts: [""], heights: [600] },
        { count: 0, attrs: [], texts: [], heights: [] },
        { count: 1, attrs: [{}], texts: [""], heights: [32] },
      ]),
    ).toEqual([
      'dom [data-backdrop-look] #0: data-backdrop-look="blurred" (want "sharp")',
      "dom .pill: 0 found (want at least 1)",
      "dom .row.is-current [data-action=queueRemove]: 1 found (want 0)",
    ]);
    // A missing attribute and a different text.
    expect(domFailures([{ selector: ".pill", attrs: { role: "status" }, text: "Sincronizada" }], [{ count: 1, attrs: [{ role: null }], texts: ["Sincronizando"], heights: [30] }])).toEqual([
      'dom .pill #0: role=null (want "status")',
      'dom .pill #0: text "Sincronizando" (want "Sincronizada")',
    ]);
  });

  test("a_row_text_past_its_room_fails", () => {
    // "Música · 0:20" 8 px past the text of the 224 px row (youtube-beside-search-760).
    expect(rowTextFailures([{ text: "Música · 0:20", over: 8 }, { text: "Sabote…", over: 0 }, { text: "Gravity", over: 1 }])).toEqual(['row text "Música · 0:20": 8 px past its room']);
  });

  test("a_box_height_pins_a_row_that_must_not_wrap", () => {
    // "Tentando de novo" on its one 16 px row, under the 32 px pill (nolyrics-retrying).
    const facts = [
      { selector: ".nls__status[data-no-lyrics=retrying]", count: 1, height: 16 },
      { selector: "[data-action=retryLyrics]", count: 1, height: 32 },
    ];
    // One row and the pill: no failure, within the subpixel tolerance.
    expect(
      domFailures(facts, [
        { count: 1, attrs: [{}], texts: ["Sem letra · Tentando de novo"], heights: [16.4] },
        { count: 1, attrs: [{}], texts: ["Tentar de novo"], heights: [32] },
      ]),
    ).toEqual([]);
    // The line wrapped to two rows, and the pill shrank.
    expect(
      domFailures(facts, [
        { count: 1, attrs: [{}], texts: ["Sem letra · Tentando de novo"], heights: [32] },
        { count: 1, attrs: [{}], texts: ["Tentar de novo"], heights: [28] },
      ]),
    ).toEqual([
      "dom .nls__status[data-no-lyrics=retrying] #0: height 32 (want 16)",
      "dom [data-action=retryLyrics] #0: height 28 (want 32)",
    ]);
  });
});

describe("a linha seguinte da coluna", () => {
  // The column at 380 x 600: the scroller from 90 to 445, its bottom fade 71 long (it starts at 374).
  const fade = { y: 90, height: 355, top: 0, bottom: 71, clear: 0.6, power: 3 };
  const rows = (y: number, n: number, h = 35.4) => Array.from({ length: n }, (_, i) => ({ x: 30, y: y + i * h, width: 300, height: h }));
  const box = (label: string, role: string, y: number, n: number, h?: number) => ({ label, role, fade, rows: rows(y, n, h) });
  const current = box("current", "current", 217.3, 2);

  test("a_whole_next_line_and_the_line_after_it_gone_pass", () => {
    // The reference: the next line ends 1.8 px into the ramp, the line after it is hidden (not listed).
    expect(nextLineFailures([box("before", "inactive", 165.4, 1), current, box("next", "inactive", 304.6, 2)], { aux: 0 })).toEqual([]);
  });

  test("a_next_line_in_the_fade_fails", () => {
    // E2's aux capture: "Grace" from 371 to 407, in the ramp; its translations, under the end.
    const next = [box("next", "inactive", 335.8, 2), box("aux 1", "aux-inactive", 411.8, 1, 26), box("aux 2", "aux-inactive", 443.1, 1, 26)];
    expect(nextLineFailures([current, ...next], { aux: 2 })).toEqual([
      "next line: next has a row ending 32.6 px into the bottom fade",
      "next line: aux 1 has a row ending 63.8 px into the bottom fade",
      "next line: aux 2 has a row ending 95.1 px into the bottom fade",
    ]);
  });

  test("the_aux_lines_shown_are_counted", () => {
    const short = { ...fade, bottom: 9 };
    const at = (b: ReturnType<typeof box>) => ({ ...b, fade: short });
    const next = [at(box("next", "inactive", 335.8, 2)), at(box("aux 1", "aux-inactive", 411.8, 1, 26))];
    expect(nextLineFailures([at(current), ...next], { aux: 1 })).toEqual([]);
    expect(nextLineFailures([at(current), ...next], { aux: 2 })).toEqual(["next line: 1 aux lines shown (want 2)"]);
  });

  test("a_line_after_the_next_that_shows_in_part_fails", () => {
    // The RTL capture of E2: the line after the next, its first row whole, its second in the ramp.
    const lines = [current, box("next", "inactive", 286.6, 1), box("after", "inactive", 338.5, 2)];
    expect(nextLineFailures(lines, { aux: 0 })).toEqual(["next line: after, after the next line, shows in part"]);
  });

  test("a_next_line_that_must_be_gone_fails_when_drawn", () => {
    // `playing-long`: a current line on six rows; a next line drawn in the scroller fails, one scrolled past its end does not count.
    const tall = box("current", "current", 160.3, 6);
    expect(nextLineFailures([tall, box("next", "inactive", 389.1, 2)], "gone")).toEqual(["next line: next shows, but the next line and those after it must be gone"]);
    expect(nextLineFailures([tall, box("after", "inactive", 460, 2)], "gone")).toEqual([]);
  });
});

describe("a linha de cima e a primeira linha", () => {
  // Beside the video at 960 x 600: the scroller from 160 (the panel at 118, the pill's band), its rows 35.3
  // tall, 16.4 between lines, the current line's top at 242.2 (2.75 em under the scroller's top), the top fade 18.
  const ROW = 35.3;
  const GAP = 16.4;
  const scroller = { y: 160, height: 370, fadeTop: 18, clear: 0.6, power: 3, clearTop: 18, anchorAt: 82.2, edge: "top" };
  const line = (id: string, y: number, rows: number, over: Partial<NonNullable<LyricsRead>["lines"][number]> = {}) => ({
    id,
    active: false,
    drawn: true,
    clip: null,
    y,
    height: rows * ROW,
    rows: Array.from({ length: rows }, (_, i) => ({ y: y + i * ROW, height: ROW })),
    ...over,
  });
  /** The line above on `rows` rows, its last one ending a gap over the current line at 242.2. */
  const read = (rows: number, over: Partial<NonNullable<LyricsRead>["lines"][number]> = {}): LyricsRead => {
    const current = 160 + 82.2;
    return { top: scroller.y, scroller, lines: [line("l2", current - GAP - rows * ROW, rows, over), line("l3", current, 2, { active: true })] };
  };

  test("the_rows_of_the_line_above_that_fit_show_clear_of_the_fade", () => {
    expect(aboveLineFailures(read(1), 1)).toEqual([]);
    // Two and three rows: the first ones across the top, clipped where the last one starts.
    expect(aboveLineFailures(read(2, { clip: 160 + 82.2 - GAP - ROW }), 2)).toEqual([]);
    expect(aboveLineFailures(read(3, { clip: 160 + 82.2 - GAP - ROW }), 3)).toEqual([]);
    // Without `rows`, every shot runs it, and the same holds.
    expect(aboveLineFailures(read(2, { clip: 160 + 82.2 - GAP - ROW }))).toEqual([]);
    // Its own row across the top and two aux rows (27.2 px, 31.3 apart) that fit, its last rows (the column's
    // `playing-aux`): they show under the clip, the top fade shortened to end where they start (7.3 px under
    // the scroller's top); clipped or hidden with the text, it fails.
    const auxRows = [0, 1].map((i) => ({ y: 160 + 82.2 - GAP - 58.5 + i * 31.3, height: 27.2 }));
    const withAux = (over: Partial<NonNullable<LyricsRead>["lines"][number]>): LyricsRead => {
      const current = 160 + 82.2;
      return { top: scroller.y, scroller: { ...scroller, fadeTop: 9 }, lines: [line("l2", auxRows[0].y - 5 - ROW, 1, { auxRows, ...over }), line("l3", current, 2, { active: true })] };
    };
    expect(aboveLineFailures(withAux({ clip: auxRows[0].y }), 1)).toEqual([]);
    expect(aboveLineFailures(withAux({ drawn: false }), 1)).toEqual(["line above: hidden whole, though 2 of its rows fit above the current line"]);
    expect(aboveLineFailures(withAux({ clip: auxRows[1].y }), 1)).toEqual(["line above: 1 of its rows that fit are clipped"]);
  });

  test("the_line_above_hidden_whole_or_clipped_or_melted_fails", () => {
    // E3's defect: the line on two rows hidden whole, though its last row fits.
    expect(aboveLineFailures(read(2, { drawn: false }), 2)).toEqual(["line above: hidden whole, though 1 of its rows fit above the current line"]);
    expect(aboveLineFailures(read(2, { drawn: false }))).toEqual(["line above: hidden whole, though 1 of its rows fit above the current line"]);
    // Its last row under its clip.
    expect(aboveLineFailures(read(2, { clip: 242 }))).toEqual(["line above: 1 of its rows that fit are clipped"]);
    // Its row inside the fade drawn (the column's 71 over a line above at 19 px): wiped, not shown.
    expect(aboveLineFailures({ top: scroller.y, scroller: { ...scroller, fadeTop: 71 }, lines: read(1)!.lines })).toEqual(["line above: its first row starts 40.5 px inside the top fade (want it clear)"]);
    // A shot made for it: the line above on the rows it says, and some of it shown.
    expect(aboveLineFailures(read(1), 2)).toEqual(["line above: 1 rows (want 2)"]);
    expect(aboveLineFailures(null, 2)).toEqual(["line above: none to read (want one on 2 rows)"]);
  });

  test("the_lines_above_leave_no_hole_over_them", () => {
    const step = ROW + GAP;
    // The area starts at the bar's foot, 118; the scroller draws from there, or from under the pill's band (160).
    const song = (current: number, gone: string[] = []) =>
      [1, 2, 3, 4, 5].map((n) => line(`l${n}`, current - (5 - n) * step, 1, { active: n === 5, drawn: !gone.includes(`l${n}`) }));
    const open = { ...scroller, y: 118, height: 412, fadeTop: 60, clear: 0, power: 1 };
    // l3 starts 20.8 px in; l2 would be over the top.
    expect(topGapFailures({ top: 118, scroller: open, lines: song(242.2) })).toEqual([]);
    // The pill's band kept empty with no pill, or the first line that fits hidden: the hole the owner saw.
    expect(topGapFailures({ top: 118, scroller, lines: song(242.2) })).toEqual(["lines above: 72.5 px empty over the first one that shows (at most 52.8)"]);
    expect(topGapFailures({ top: 118, scroller: open, lines: song(242.2, ["l3"]) })).toEqual(["lines above: 72.5 px empty over the first one that shows (at most 52.8)"]);
    // Drawn, but melted away by a fade that keeps too much clear.
    expect(topGapFailures({ top: 118, scroller: { ...open, fadeTop: 100, clear: 0.6 }, lines: song(242.2) })).toHaveLength(1);
    // The song's first lines, all of them inside: nothing more to show.
    expect(topGapFailures({ top: 118, scroller: open, lines: song(118 + 100 + 4 * step) })).toEqual([]);
    expect(topGapFailures(null)).toEqual([]);
  });

  test("nothing_to_say_without_a_line_above_or_one_that_does_not_fit", () => {
    expect(aboveLineFailures(null)).toEqual([]);
    expect(aboveLineFailures({ top: scroller.y, scroller, lines: [line("l1", 190, 1, { active: true }), line("l2", 241.7, 1)] })).toEqual([]);
    // Its only row across the scroller's top (the YouTube mode's minimum window): hidden whole is right.
    expect(aboveLineFailures({ top: scroller.y, scroller, lines: [line("l2", 150, 1, { drawn: false }), line("l3", 201.7, 1, { active: true })] })).toEqual([]);
  });

  test("the_first_line_rests_in_the_slot_above_the_anchor_or_held_at_the_fades_end", () => {
    const first = 160 + 82.2 - GAP - ROW;
    const ok: LyricsRead = { top: scroller.y, scroller: { ...scroller, fadeTop: 0 }, lines: [line("l1", first, 1, { active: true }), line("l2", first + ROW + GAP, 1)] };
    expect(firstLineFailures(ok, "slot")).toEqual([]);
    // The old start: the first line at the anchor, the second under it.
    const old: LyricsRead = { top: scroller.y, scroller: { ...scroller, fadeTop: 0 }, lines: [line("l1", 160 + 82.2, 1, { active: true }), line("l2", 160 + 82.2 + ROW + GAP, 1)] };
    expect(firstLineFailures(old, "slot")).toEqual(["first line: the second line's top at 133.9 px (want the anchor, 82.2)"]);
    // A first line under the top fade.
    const under: LyricsRead = { top: scroller.y, scroller: { ...scroller, fadeTop: 0 }, lines: [line("l1", 165, 1, { active: true }), line("l2", 165 + ROW + GAP, 1)] };
    expect(firstLineFailures(under, "slot")).toContain("first line: its top 5 px under the scroller's, inside the top fade (18)");
    // A first line too tall for the slot: at the fade's end, the second under the anchor.
    const tall: LyricsRead = { top: scroller.y, scroller: { ...scroller, fadeTop: 0 }, lines: [line("l1", 178, 3, { active: true }), line("l2", 178 + 3 * ROW + GAP, 1)] };
    expect(firstLineFailures(tall, "held")).toEqual([]);
    // A shot made for one start never passes as the other.
    expect(firstLineFailures(tall, "slot")).toEqual(["first line: the second line's top at 140.3 px (want the anchor, 82.2)"]);
    expect(firstLineFailures(ok, "held")).toEqual([
      "first line: its top at 30.5 px (want it held at the top fade's end, 18)",
      "first line: the second line's top at 82.2 px (want it under the anchor, 82.2: the first fits the slot)",
    ]);
    // The middle as the anchor (the column): the second line's middle there.
    const column: LyricsRead = {
      top: scroller.y,
      scroller: { ...scroller, fadeTop: 0, clearTop: 71, anchorAt: 163.1, edge: "middle" },
      lines: [line("l1", 160 + 163.1 - ROW / 2 - GAP - ROW, 1, { active: true }), line("l2", 160 + 163.1 - ROW / 2, 1)],
    };
    expect(firstLineFailures(column, "slot")).toEqual([]);
    expect(firstLineFailures({ ...column!, lines: [{ ...column!.lines[0], active: false }, column!.lines[1]] }, "slot")).toEqual(["first line: l1 is not the current line"]);
  });
});

describe("nenhuma faixa vazia grande", () => {
  // 960 x 480 (lote3-youtube.png, A): the video under the bar, the strip to 460, the panel the whole height.
  const hugging = {
    layout: "beside" as const,
    width: 960,
    height: 480,
    header: { x: 0, y: 0, width: 960, height: 48 },
    top: { x: 16, y: 48, width: 582, height: 327 },
    foot: { x: 16, y: 375, width: 582, height: 85 },
    panel: { x: 614, y: 48, width: 346, height: 432 },
    scroller: { x: 614, y: 90, width: 346, height: 390 },
    pill: { x: 630, y: 63, width: 120, height: 26 },
  };

  test("the_window_that_hugs_the_content_passes", () => {
    expect(emptyBandFailures(hugging, 15)).toEqual([]);
    expect(emptyBandFailures(null, 15)).toEqual([]);
  });

  test("the_layout_the_owner_refused_fails", () => {
    // 960 x 600 with the leftover split evenly: 70 px over the video and 70 under the strip.
    const centred = {
      ...hugging,
      height: 600,
      top: { ...hugging.top, y: 118 },
      foot: { ...hugging.foot, y: 445 },
      panel: { ...hugging.panel, y: 118, height: 412 },
      scroller: { ...hugging.scroller, y: 160, height: 370 },
      pill: { ...hugging.pill, y: 133 },
    };
    expect(emptyBandFailures(centred, 15)).toEqual([
      "empty band: 70 px over the content (at most 60)",
      "empty band: 70 px under the content (at most 60)",
      "empty band: the panel starts at 118 (want the bar's foot, 48)",
      "empty band: the panel ends at 530 (want the window's foot, 600)",
      "empty band: the lyrics end at 530 (want the window's foot, 600)",
      "empty band: the pill 85 px under the bar (want 15)",
    ]);
  });

  test("below_the_video_its_sides_are_the_drawn_margin_at_most", () => {
    // The old 799 x 536: a 480 px video in the middle.
    const below = {
      ...hugging,
      layout: "below" as const,
      width: 799,
      height: 536,
      top: { x: 159.5, y: 48, width: 480, height: 270 },
      foot: { x: 159.5, y: 318, width: 480, height: 72 },
      panel: { x: 0, y: 390, width: 799, height: 146 },
      scroller: null,
      pill: null,
    };
    expect(emptyBandFailures(below, 15)).toEqual(["empty band: 159.5 px at the video's left (at most 16)", "empty band: 159.5 px at the video's right (at most 16)"]);
    const whole = { ...below, top: { x: 16, y: 48, width: 767, height: 431 }, foot: { x: 16, y: 479, width: 767, height: 72 }, panel: { ...below.panel, y: 551 }, height: 697 };
    expect(emptyBandFailures(whole, 15)).toEqual([]);
    // A video off the bar, and a panel that ends before the window does.
    expect(emptyBandFailures({ ...whole, top: { ...whole.top, y: 60, height: 419 } }, 15)).toEqual(["empty band: the video starts at 60 (want the bar's foot, 48)"]);
    expect(emptyBandFailures({ ...whole, panel: { ...whole.panel, height: 100 } }, 15)).toEqual(["empty band: the panel ends at 651 (want the window's foot, 697)"]);
  });

  test("beside_the_video_its_sides_are_the_drawn_margin_too", () => {
    expect(emptyBandFailures({ ...hugging, top: { ...hugging.top, x: 40, width: 558 } }, 15)).toEqual(["empty band: 40 px at the video's left (at most 16)"]);
    expect(emptyBandFailures({ ...hugging, top: { ...hugging.top, width: 540 } }, 15)).toEqual(["empty band: 58 px between the video and the panel (at most 16)"]);
  });

  test("side_by_side_has_the_same_limit", () => {
    const wide = {
      layout: "wide" as const,
      width: 1440,
      height: 900,
      header: { x: 0, y: 0, width: 1440, height: 48 },
      top: { x: 48, y: 64, width: 527, height: 527 },
      foot: { x: 48, y: 612, width: 527, height: 119 },
      panel: { x: 639, y: 48, width: 761, height: 828 },
      scroller: null,
      pill: null,
    };
    expect(emptyBandFailures(wide, 15)).toEqual(["empty band: 169 px under the content (at most 90)"]);
    expect(emptyBandFailures({ ...wide, top: { ...wide.top, y: 93 }, foot: { ...wide.foot, y: 692 } }, 15)).toEqual([]);
    expect(emptyBandFailures({ ...wide, foot: null }, 15)).toEqual(["empty band: the bar, the video or cover, the block under it or the panel is missing"]);
  });
});

describe("a troca de fundo lida no meio", () => {
  // Reads every 10 ms of a 180 ms switch; `ease-out` as the browser draws it, near enough.
  const MS = 180;
  const ease = (x: number) => 1 - (1 - Math.min(1, Math.max(0, x))) ** 2;
  const whole = (look: string) => [{ look, opacity: 1 }];
  const over = (bottom: string, top: string, opacity: number) => [{ look: bottom, opacity: 1 }, { look: top, opacity }];
  const reads = (layersAt: (t: number) => LookSample["layers"], until = 400) =>
    Array.from({ length: until / 10 + 1 }, (_, i) => ({ t: i * 10, layers: layersAt(i * 10) }));
  /** Blurred until 40 ms, then the sharp layer fades in over it and the blurred one goes at its end. */
  const across = (t: number) => (t < 40 ? whole("blurred") : t < 40 + MS ? over("blurred", "sharp", ease((t - 40) / MS)) : whole("sharp"));

  test("the_share_of_a_look_is_the_top_layer_s_opacity_over_a_whole_one", () => {
    expect(lookShare({ t: 0, layers: whole("sharp") }, "sharp")).toBe(1);
    expect(lookShare({ t: 0, layers: whole("sharp") }, "blurred")).toBe(0);
    expect(lookShare({ t: 0, layers: over("blurred", "sharp", 0.3) }, "sharp")).toBeCloseTo(0.3);
    expect(lookShare({ t: 0, layers: over("blurred", "sharp", 0.3) }, "blurred")).toBeCloseTo(0.7);
    // No layer, a lone layer half drawn, an under layer not whole: no state the switch draws.
    expect(lookShare({ t: 0, layers: [] }, "sharp")).toBeNull();
    expect(lookShare({ t: 0, layers: [{ look: "sharp", opacity: 0.5 }] }, "sharp")).toBeNull();
    expect(lookShare({ t: 0, layers: [{ look: "blurred", opacity: 0.5 }, { look: "sharp", opacity: 0.5 }] }, "sharp")).toBeNull();
  });

  test("a_cross_fade_and_a_change_back_from_the_mix_pass", () => {
    expect(switchFailures(reads(across), { from: "blurred", to: "sharp", ms: MS, back: false })).toEqual([]);
    // Back 54 ms in (51% blurred): the blurred layer fades out from there, over the sharp one kept whole.
    const at = ease(0.3);
    const back = (t: number) =>
      t < 40 ? whole("sharp") : t < 94 ? over("sharp", "blurred", ease((t - 40) / MS)) : t < 94 + MS * at ? over("sharp", "blurred", at * (1 - ease((t - 94) / (MS * at)))) : whole("sharp");
    expect(switchFailures(reads(back), { from: "sharp", to: "blurred", ms: MS, back: true })).toEqual([]);
    // Read every 4 ms, as the gallery does: the page draws a value a frame (60 Hz), so the share holds
    // within a frame and steps at its end, by up to a frame's worth of the fade.
    const frames = Array.from({ length: 101 }, (_, i) => ({ t: i * 4, layers: across(Math.floor((i * 4) / (1000 / 60)) * (1000 / 60)) }));
    expect(switchFailures(frames, { from: "blurred", to: "sharp", ms: MS, back: false })).toEqual([]);
  });

  test("a_change_back_that_snaps_to_the_old_look_fails", () => {
    // E2's switch: back 54 ms in, the blurred layer drops its fade (whole at once) and the sharp one starts
    // again from 0 over it.
    const snap = (t: number) =>
      t < 40 ? whole("sharp") : t < 94 ? over("sharp", "blurred", ease((t - 40) / MS)) : t < 94 + MS ? over("blurred", "sharp", ease((t - 94) / MS)) : whole("sharp");
    // The snap is a jump, and it shows the blurred look nearly whole, as a late change back would.
    expect(switchFailures(reads(snap), { from: "sharp", to: "blurred", ms: MS, back: true })).toEqual([
      "switch at 100 ms: blurred jumps from 47.8% to 93.4% (want at most 27.2%)",
      "switch back: blurred reached 93.4% before the change back (want it changed back mid-fade)",
    ]);
  });

  test("a_change_back_that_drops_the_mix_at_once_fails", () => {
    // Back 54 ms in, the blurred layer is taken away whole instead of fading out.
    const dropped = (t: number) => (t < 40 ? whole("sharp") : t < 94 ? over("sharp", "blurred", ease((t - 40) / MS)) : whole("sharp"));
    expect(switchFailures(reads(dropped), { from: "sharp", to: "blurred", ms: MS, back: true })).toEqual([
      "switch at 100 ms: blurred jumps from 47.8% to 0% (want at most 27.2%)",
      "switch back: no fade from 47.8% of blurred back to sharp (want the change back to reverse from the mix)",
    ]);
  });

  test("a_switch_with_no_fade_or_an_under_layer_left_fails", () => {
    // Swapped at once: no mix, and a jump.
    expect(switchFailures(reads((t) => (t < 40 ? whole("blurred") : whole("sharp"))), { from: "blurred", to: "sharp", ms: MS, back: false })).toEqual([
      "switch: no mix of blurred and sharp drawn (want a cross-fade)",
      "switch at 40 ms: sharp jumps from 0% to 100% (want at most 60.6%)",
    ]);
    // The fade runs, but the under layer is never taken away.
    const kept = (t: number) => (t < 40 ? whole("blurred") : over("blurred", "sharp", ease((t - 40) / MS)));
    expect(switchFailures(reads(kept, 600), { from: "blurred", to: "sharp", ms: MS, back: false })).toEqual([
      "switch: ends on blurred@1 under sharp@1 (want sharp whole)",
      "switch: two layers for 560 ms (want the under one gone within 360)",
    ]);
  });

  test("a_change_back_after_the_fade_ended_proves_nothing", () => {
    const late = (t: number) =>
      t < 40 ? whole("sharp") : t < 200 ? over("sharp", "blurred", ease((t - 40) / MS)) : t < 380 ? over("sharp", "blurred", ease(160 / MS) * (1 - ease((t - 200) / MS))) : whole("sharp");
    expect(switchFailures(reads(late, 500), { from: "sharp", to: "blurred", ms: MS, back: true })).toEqual(["switch back: blurred reached 98.8% before the change back (want it changed back mid-fade)"]);
  });
});
