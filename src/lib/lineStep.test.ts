import { describe, expect, test } from "bun:test";
import { LINE_STEP, atLeast, fadeBetween, straight } from "./lineStep";

describe("the step from one line to the next", () => {
  test("it_is_over_before_a_quick_line_is", () => {
    expect(LINE_STEP.durationS).toBeGreaterThan(0.3);
    expect(LINE_STEP.durationS).toBeLessThan(0.6);
  });

  test("the_line_beside_comes_with_a_slide_whatever_the_clock_did", () => {
    const change = { from: 4, to: 5, sought: false, byHand: false, hidden: false, reduced: false };
    expect(straight(change)).toBeNull();
    // The clock put right may take it back.
    expect(straight({ ...change, to: 3 })).toBeNull();
    // Before the first line, it comes to it as to any other.
    expect(straight({ ...change, from: -1, to: 0 })).toBeNull();
  });

  test("a_jump_goes_straight_there_and_says_why", () => {
    const change = { from: 4, to: 5, sought: false, byHand: false, hidden: false, reduced: false };
    expect(straight({ ...change, from: null })).toBe("first");
    expect(straight({ ...change, to: 9 })).toBe("lines");
    expect(straight({ ...change, sought: true })).toBe("seek");
    expect(straight({ ...change, byHand: true })).toBe("hand");
    expect(straight({ ...change, hidden: true })).toBe("hidden");
    expect(straight({ ...change, reduced: true })).toBe("reduced-motion");
  });

  test("a_fade_goes_from_one_to_the_other_and_ends_as_the_other", () => {
    const from = { length: 20, shape: { clear: 0.6, power: 3 } };
    const to = { length: 60, shape: { clear: 0, power: 1 } };
    expect(fadeBetween(from, to, 0)).toEqual(from);
    expect(fadeBetween(from, to, 0.5)).toEqual({ length: 40, shape: { clear: 0.3, power: 2 } });
    expect(fadeBetween(from, to, 1)).toBe(to);
    // From none: only its length grows.
    expect(fadeBetween({ length: 0, shape: { clear: 0.6, power: 3 } }, to, 0.5)).toEqual({ length: 30, shape: to.shape });
  });

  test("a_fade_too_short_for_what_crosses_it_gets_a_ramp", () => {
    const fade = { length: 20, shape: { clear: 0.5, power: 1 } };
    expect(atLeast(fade, 10)).toBe(fade);
    expect(atLeast(fade, 30)).toEqual({ length: 40, shape: { clear: 0.25, power: 1 } });
    expect(atLeast({ length: 0, shape: { clear: 0, power: 1 } }, 12)).toEqual({ length: 12, shape: { clear: 0, power: 1 } });
    expect(atLeast({ length: 0, shape: { clear: 0, power: 1 } }, 0).length).toBe(0);
  });
});
