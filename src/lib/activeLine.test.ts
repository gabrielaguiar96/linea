import { describe, expect, test } from "bun:test";
import { CLOCK_SLACK_MS, activeLineId, steadyLineId } from "./activeLine";
import { INSTRUMENTAL_ID_PREFIX, instrumentalDisplayLines, type LyricLine } from "./instrumental";

const lines: LyricLine[] = [
  { id: "l0", text: "first line here", timestampMs: 10_000 },
  { id: "l1", text: "second line", timestampMs: 14_000 },
  // 30 s of silence after l1: an instrumental gap.
  { id: "l2", text: "after the break", timestampMs: 48_000 },
];

describe("the line on the screen", () => {
  test("a clock told a little back does not put out the line it had lit", () => {
    expect(steadyLineId(lines, "l1", 14_000 - CLOCK_SLACK_MS, 0, true)).toBe("l1");
    expect(steadyLineId(lines, "l1", 14_000 - CLOCK_SLACK_MS - 1, 0, true)).toBe("l0");
    // The first one, with none before it; and by the calibration's offset too.
    expect(steadyLineId(lines, "l0", 9_900, 0, true)).toBe("l0");
    expect(steadyLineId(lines, "l1", 14_100, 500, true)).toBe("l1");
  });

  test("lines_that_come_faster_than_the_slack_do_not_put_it_out_either", () => {
    const fast: LyricLine[] = [
      { id: "a", text: "one", timestampMs: 12_000 },
      { id: "b", text: "two", timestampMs: 14_000 },
      { id: "c", text: "three", timestampMs: 14_300 },
    ];
    expect(steadyLineId(fast, "b", 13_900, 0, true)).toBe("b");
    expect(steadyLineId(fast, "c", 13_900, 0, true)).toBe("c");
    // Over, it goes out as ever.
    expect(steadyLineId(fast, "b", 14_300, 0, true)).toBe("c");
  });

  test("it never lights a line early, nor keeps one that is over or of no time", () => {
    expect(steadyLineId(lines, "l0", 13_900, 0, true)).toBe("l0");
    expect(steadyLineId(lines, null, 13_900, 0, true)).toBe("l0");
    expect(steadyLineId(lines, "l0", 14_000, 0, true)).toBe("l1");
    expect(steadyLineId(lines, "l2", 13_900, 0, true)).toBe("l0");
    expect(steadyLineId(lines, "another song's", 13_900, 0, true)).toBe("l0");
    expect(steadyLineId(lines, "l1", 13_900, 0, false)).toBeNull();
  });
});

describe("active line (client side)", () => {
  test("the last line that started, honouring the calibration offset", () => {
    expect(activeLineId(lines, 9_999, 0, true)).toBeNull();
    expect(activeLineId(lines, 15_000, 0, true)).toBe("l1");
    // Track time of a line = timestamp + offset (the core's rule, and lyricSeekFraction's).
    expect(activeLineId(lines, 10_200, 500, true)).toBeNull();
    expect(activeLineId(lines, 10_500, 500, true)).toBe("l0");
    expect(activeLineId(lines, 9_500, -500, true)).toBe("l0");
  });

  test("unsynced lyrics have no active line", () => {
    expect(activeLineId(lines, 15_000, 0, false)).toBeNull();
  });

  test("the instrumental row the client made is the active line during the gap", () => {
    const display = instrumentalDisplayLines(lines, { synced: true, approximateTiming: false, durationMs: 60_000 });
    const id = activeLineId(display, 30_000, 0, true);
    expect(id?.startsWith(INSTRUMENTAL_ID_PREFIX)).toBe(true);
    expect(activeLineId(display, 48_500, 0, true)).toBe("l2");
    // After the last line the client adds an outro row: that is the active line at the end.
    expect(activeLineId(display, 59_000, 0, true)?.startsWith(INSTRUMENTAL_ID_PREFIX)).toBe(true);
  });
});
