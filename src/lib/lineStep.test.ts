import { describe, expect, test } from "bun:test";
import { LINE_STEP, fadeBetween, playedOn } from "./lineStep";

describe("the step from one line to the next", () => {
  test("it_is_over_before_a_quick_line_is", () => {
    expect(LINE_STEP.durationS).toBeGreaterThan(0.3);
    expect(LINE_STEP.durationS).toBeLessThan(0.6);
  });

  test("only_playing_brings_the_next_line_with_a_slide", () => {
    const at = (positionMs: number, ms: number) => ({ positionMs, at: ms });
    expect(playedOn(null, at(0, 0))).toBe(false);
    expect(playedOn(at(9_990, 0), at(10_006, 16))).toBe(true);
    // At 2x, a state tick apart, and with the player's correction either way.
    expect(playedOn(at(9_000, 0), at(9_500, 250))).toBe(true);
    expect(playedOn(at(9_000, 0), at(8_800, 16))).toBe(true);
    // A seek, forward and back.
    expect(playedOn(at(9_990, 0), at(14_000, 16))).toBe(false);
    expect(playedOn(at(9_990, 0), at(5_000, 16))).toBe(false);
    // Back from a hidden window: the position is where the track is, and the lyrics are there at once.
    expect(playedOn(at(9_990, 0), at(69_990, 60_000))).toBe(false);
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
});
