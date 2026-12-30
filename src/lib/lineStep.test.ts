import { describe, expect, test } from "bun:test";
import { type Fade, LINE_STEP, atLeast, fadeAlong, fadeBetween, straight } from "./lineStep";
import { LYRICS, fadeAlpha, lyricFade, openHead } from "./look";
import { COLUMN_ANCHOR, anchorScrollTop } from "./playingLayout";
import { SYNC_PILL_BAND } from "./syncPill";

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

  describe("the fade on the way", () => {
    // Lines of 40 px, a line up of 69: nothing melts before it, 72 px do after it.
    const none: Fade = { length: 0, shape: { clear: 0, power: 1 } };
    const melting: Fade = { length: 72, shape: { clear: 0.2, power: 1 } };
    const [AWAY, LINE] = [69, 40];
    /** The alpha of the ink that rests `ink` px inside the end, all along the step; where it is past the end, the end's. */
    const along = (from: Fade, to: Fade, ink: number, away = AWAY) =>
      Array.from({ length: 1001 }, (_, i) => {
        const at = i / 1000;
        const fade = fadeAlong(from, to, at, away, LINE);
        const y = ink - away * (to.length > 0 ? at : 1 - at);
        const alpha = (d: number) => fadeAlpha(d, fade.length, fade.shape);
        return { y, alpha: alpha(Math.max(0, y)), slope: Math.max(...Array.from({ length: 80 }, (_, d) => Math.abs(alpha(d + 1) - alpha(d)))) };
      });

    for (const [name, from, to] of [["out", none, melting], ["back in", melting, none]] as const) {
      test(`${name}: it comes and goes with the list, soft all the way`, () => {
        const frames = along(from, to, 10);
        const rest = name === "out" ? frames[0] : frames[frames.length - 1];
        expect(rest.alpha).toBe(1);
        // A thousandth of the way at a time, the ink's light never jumps, and no letter is cut hard where it crosses.
        frames.forEach((frame, i) => i > 0 && expect(Math.abs(frame.alpha - frames[i - 1].alpha)).toBeLessThan(0.03));
        for (const { y, alpha, slope } of frames) {
          if (y < 0) expect(alpha).toBeLessThan(0.05);
          expect(slope).toBeLessThan(0.05);
        }
        // Still where it rests, it has its light.
        for (const { y, alpha } of frames) if (y > 9) expect(alpha).toBeGreaterThan(0.9);
      });
    }

    test("a_list_that_has_nowhere_to_go_still_passes_from_one_fade_to_the_other", () => {
      // From the first line to the second the list stays, or barely moves, while an end's fade may come or go.
      for (const away of [0, 5]) {
        for (const [from, to] of [[none, melting], [melting, none]]) {
          const ends = [0, 0.02, 0.5, 0.98, 1].map((at) => fadeAlong(from, to, at, away, LINE).length);
          expect(Math.abs(ends[0] - from.length)).toBeLessThan(0.01);
          expect(Math.abs(ends[1] - ends[0])).toBeLessThan(5);
          expect(ends[2]).toBeCloseTo(36);
          expect(Math.abs(ends[4] - ends[3])).toBeLessThan(5);
        }
      }
    });

    test("a_step_that_ends_the_one_before_goes_on_from_its_fade", () => {
      for (const at of [0.02, 0.06, 0.3, 0.9, 0.97, 0.99]) {
        for (const [from, to] of [[none, melting], [melting, none]]) {
          const drawn = fadeAlong(from, to, at, AWAY, LINE);
          const next = fadeAlong(drawn, melting, 0, AWAY, LINE);
          for (const d of [0, 5, 10, 20, 40]) expect(Math.abs(fadeAlpha(d, next.length, next.shape) - fadeAlpha(d, drawn.length, drawn.shape))).toBeLessThan(0.1);
        }
      }
    });
  });
});

test("no_step_cuts_a_letter_at_the_top_in_any_window_there_or_back_with_the_pill_or_not", () => {
  // The rests and the list are the lyrics' own rules (`LyricLines`); what is read is what the e2e reads (`cutAtTop`).
  const wrong: string[] = [];
  const PX = 24;
  const box = PX * LYRICS.lineHeight;
  for (const pill of [true, false]) {
    for (let height = 200; height <= 420; height += 5) {
      for (const wraps of [[1, 2, 2, 3, 2, 2], [2, 1, 1, 2, 1, 1], [1, 1, 1, 1, 1, 1]]) {
        let y = height;
        const lines = wraps.map((rows) => {
          const line = { offsetTop: y, offsetHeight: rows * box, rows: Array.from({ length: rows }, (_, row) => y + row * box) };
          y += rows * box + PX * LYRICS.gapEm;
          return line;
        });
        const [over, edge] = [SYNC_PILL_BAND, pill ? SYNC_PILL_BAND : 0];
        const area = height - over;
        const anchor = (over + COLUMN_ANCHOR * area) / height;
        const topOf = (line: number) => anchorScrollTop(lines[line], anchor, height, over + lyricFade(PX, area, COLUMN_ANCHOR).top, "middle", over) + edge;
        const restOf = (line: number): Fade => {
          const top = topOf(line);
          const crossing = Math.max(0, ...lines.flatMap(({ rows }, of) => (of === line ? [] : rows.filter((row) => row < top - 0.5 && row + box > top + 0.5).map((row) => row + box - top))));
          const above = lines[line - 1].rows.find((row) => row >= top - 0.5);
          const own = lines[line - 1].rows.some((row) => row < top - 0.5 && row + box > top + 0.5);
          return openHead({ crossing, melts: own ? box : 0, above: above === undefined ? Infinity : above - top, current: lines[line].offsetTop - top }, box, height - edge);
        };
        for (const [a, b] of [[4, 3], [3, 4]]) {
          const [from, to, start, stop] = [restOf(a), restOf(b), topOf(a), topOf(b)];
          let most = 0;
          for (let at = 0; at <= 1; at += 0.005) {
            const fade = fadeAlong(from, to, at, Math.abs(stop - start), PX);
            const alpha = (d: number) => fadeAlpha(d, fade.length, fade.shape);
            for (const row of lines.flatMap(({ rows }) => rows)) {
              const middle = row + box / 2 - start - (stop - start) * at;
              const [top, bottom] = [middle - 0.33 * box, middle + 0.33 * box];
              if (bottom <= 0 || top >= height / 2) continue;
              if (top < 0) most = Math.max(most, alpha(0));
              for (let d = Math.max(0, top); d + 1 <= bottom; d++) most = Math.max(most, Math.abs(alpha(d + 1) - alpha(d)));
            }
          }
          if (most > 0.08) wrong.push(`${height} px${pill ? " with the pill" : ""}, rows ${wraps}, line ${a} to ${b}: ${most.toFixed(3)}`);
        }
      }
    }
  }
  expect(wrong).toEqual([]);
});
