import { describe, expect, test } from "bun:test";
import { activeLineId } from "./activeLine";
import { INSTRUMENTAL_ID_PREFIX, instrumentalDisplayLines, type LyricLine } from "./instrumental";

const lines: LyricLine[] = [
  { id: "l0", text: "first line here", timestampMs: 10_000 },
  { id: "l1", text: "second line", timestampMs: 14_000 },
  // 30 s of silence after l1: an instrumental gap.
  { id: "l2", text: "after the break", timestampMs: 48_000 },
];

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
