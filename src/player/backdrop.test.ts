import { describe, expect, test } from "bun:test";
import { edgeTint, glassColorForWhiteLyrics } from "../lib/coverTint";
import { COVER_SCRIMS } from "../lib/design";
import type { RGB } from "../lib/lyricLens";
import { BACKDROP, backdropColor, backdropDarken, whiteTextReadable } from "./backdrop";

const grey = (v: number): RGB => ({ r: v, g: v, b: v });
const cells = (c: RGB) => Array.from({ length: BACKDROP.cols * BACKDROP.rows }, () => c);
const darkened = (c: RGB, alpha: number): RGB => ({ r: c.r * (1 - alpha), g: c.g * (1 - alpha), b: c.b * (1 - alpha) });

describe("the video area's backdrop", () => {
  test("a dark thumbnail keeps the old cover's wash and no more", () => {
    expect(backdropDarken(cells(grey(0.1)), null)).toBe(COVER_SCRIMS.wash);
    expect(backdropDarken([], null)).toBe(COVER_SCRIMS.wash);
  });

  test("white text stays readable on any thumbnail, a white one included", () => {
    const light = glassColorForWhiteLyrics(edgeTint({ h: 0.1, s: 0.1, b: 0.95 }).color, true);
    const dark = glassColorForWhiteLyrics(edgeTint({ h: 0.6, s: 0.3, b: 0.2 }).color, false);
    for (const tint of [null, light, dark]) {
      for (const v of [0, 0.25, 0.5, 0.75, 1]) {
        const alpha = backdropDarken(cells(grey(v)), tint);
        expect(alpha).toBeGreaterThanOrEqual(COVER_SCRIMS.wash);
        expect(alpha).toBeLessThanOrEqual(BACKDROP.maxDarken);
        expect({ v, readable: whiteTextReadable(darkened(backdropColor(grey(v), tint), alpha)) }).toEqual({ v, readable: true });
      }
    }
  });

  test("it is measured on the bright end of the thumbnail, not on its average", () => {
    const mostlyDark = cells(grey(0.05));
    for (let i = 0; i < 20; i += 1) mostlyDark[i] = grey(1);
    expect(backdropDarken(mostlyDark, null)).toBeGreaterThan(COVER_SCRIMS.wash);
    // One stray bright cell does not decide it.
    const oneStray = cells(grey(0.05));
    oneStray[0] = grey(1);
    expect(backdropDarken(oneStray, null)).toBe(COVER_SCRIMS.wash);
  });

  test("the tint shows over the picture", () => {
    const tint = glassColorForWhiteLyrics(edgeTint({ h: 0.95, s: 0.3, b: 0.4 }).color, false);
    const shown = backdropColor(grey(0.5), tint);
    expect(shown).not.toEqual(grey(0.5));
    expect(backdropColor(grey(0.5), null)).toEqual(grey(0.5));
  });
});
