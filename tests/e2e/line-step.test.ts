import { describe, expect, test } from "bun:test";
import { type Frame, type Step, type Top, cutAtTop, measured, saidStep, twoMovements } from "./line-step";

/** A step with the list this far along at each frame, 16 ms apart, its light with it. */
const step = (slid: number[], drawn: number | null, lit = slid): Step => ({
  from: "a",
  to: "b",
  went: "slid",
  drawn,
  frames: slid.map((share, i): Frame => [16 * i, 300 - 100 * share, 0.3 + 0.7 * lit[i], 1 - 0.7 * lit[i]]),
});

describe("what a step's frames say", () => {
  const smooth = [0, 0, 0.1, 0.3, 0.5, 0.7, 0.9, 0.97, 1, 1];

  test("a_slide_with_its_light_is_one_movement", () => {
    expect(twoMovements(step(smooth, 9))).toEqual([]);
  });

  test("a_list_that_jumps_in_front_of_a_page_that_draws_is_wrong", () => {
    const jumped = step([0, 1, 1, 1, 1, 1, 1], 6);
    expect(measured(jumped)).toBe(true);
    expect(twoMovements(jumped)).toEqual(["only 0 frames between the two lines"]);
    // No slide was even asked for: no load explains it.
    expect(twoMovements(step([0, 1], null))).toEqual(["only 0 frames between the two lines"]);
  });

  test("a_page_that_drew_none_of_the_slide_says_nothing_of_it", () => {
    const stalled = step([0, 0, 1], 1);
    expect(measured(stalled)).toBe(false);
    expect(twoMovements(stalled)).toEqual([]);
    expect(saidStep(stalled)).toContain("NOT MEASURED");
    // What it did draw is still held to one movement.
    expect(twoMovements(step([0, 0.5, 1], 1, [0, 1, 1])).length).toBe(1);
  });

  test("a_fade_ahead_of_the_list_is_wrong", () => {
    const top = (y: number, fade: number, faint: number): Top => ({ at: 0, jump: 0, edge: 0, crumb: 0, band: 0, fade, faint, y });
    expect(cutAtTop([top(100, 0, 1), top(95, 14, 0.4), top(40, 60, 0.1)])).toEqual([]);
    expect(cutAtTop([top(100, 0, 1), top(100, 22, 0.45), top(40, 60, 0.1)])).toEqual(["at 0 ms: a row melts to 0.45 with the list where nothing does"]);
    // At the end of the way back too.
    expect(cutAtTop([top(40, 60, 0.1), top(99.8, 22, 0.44), top(100, 0, 1)]).length).toBe(1);
  });
});
