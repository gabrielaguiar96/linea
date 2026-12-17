// The lyric view's guarantees that the ported modules do not state on their own.
import { describe, expect, test } from "bun:test";
import { darken, lensTintAlpha, meetsContract, type RGB } from "./lyricLens";
import { interpolatedPositionMs } from "./playhead";
import { clockInput } from "./state";

describe("lyric view", () => {
  test("lens_tint_keeps_contrast_on_light_cover", () => {
    // White, yellow and pale covers: the scrims plus the tint the lens picks keep the contract.
    // lyricLens works in 0..1 RGB.
    for (const color of [{ r: 1, g: 1, b: 1 }, { r: 1, g: 0.9, b: 0 }, { r: 0.92, g: 0.88, b: 0.82 }] as RGB[]) {
      const alpha = lensTintAlpha(Array.from({ length: 64 }, () => color));
      expect(meetsContract(darken(color, alpha))).toBe(true);
    }
  });

  test("a dark cover needs no tint", () => {
    expect(lensTintAlpha(Array.from({ length: 64 }, () => ({ r: 0.05, g: 0.055, b: 0.086 })))).toBe(0);
  });

  test("playhead_resyncs_after_hidden", () => {
    // A hidden window stops requestAnimationFrame; the position is read from absolute time, so the
    // first frame after a minute away lands on the right spot instead of animating the gap.
    const clock = { positionMs: 10_000, atMs: 1_000, playing: true, durationMs: 214_000, rate: 1 };
    expect(interpolatedPositionMs(clockInput(clock), 61_000)).toBe(70_000);
    expect(interpolatedPositionMs(clockInput({ ...clock, playing: false }), 61_000)).toBe(10_000);
    expect(interpolatedPositionMs(clockInput(clock), 10_000_000)).toBe(214_000);
  });
});
