// The lyric view's guarantees that the ported modules do not state on their own.
import { describe, expect, test } from "bun:test";
import { interpolatedPositionMs } from "./playhead";
import { clockInput } from "./state";

describe("lyric view", () => {
  test("playhead_resyncs_after_hidden", () => {
    // A hidden window stops requestAnimationFrame; the position is read from absolute time, so the
    // first frame after a minute away lands on the right spot instead of animating the gap.
    const clock = { positionMs: 10_000, atMs: 1_000, playing: true, durationMs: 214_000, rate: 1 };
    expect(interpolatedPositionMs(clockInput(clock), 61_000)).toBe(70_000);
    expect(interpolatedPositionMs(clockInput({ ...clock, playing: false }), 61_000)).toBe(10_000);
    expect(interpolatedPositionMs(clockInput(clock), 10_000_000)).toBe(214_000);
  });
});
