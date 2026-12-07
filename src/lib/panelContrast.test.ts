import { describe, expect, test } from "bun:test";
import { darken, meetsContract } from "./lyricLens";
import { panelBackdrop, panelTintAlpha } from "./panelContrast";

describe("wide panel contrast", () => {
  test("a light panel (light cover, sky) is darkened until white lyrics pass 4.5:1", () => {
    for (const panel of [
      { h: 0.08, s: 0.1, b: 0.61 }, // the 1989 polaroid white
      { h: 0.58, s: 0.2, b: 0.61 }, // a pale sky edge
    ]) {
      const alpha = panelTintAlpha(panel);
      expect(alpha).toBeGreaterThan(0);
      expect(meetsContract(panelBackdrop(panel))).toBe(false);
      expect(meetsContract(darken(panelBackdrop(panel), alpha))).toBe(true);
    }
  });

  test("a dark tinted panel stays as it is", () => {
    expect(panelTintAlpha({ h: 0.75, s: 0.3, b: 0.3 })).toBe(0);
  });
});
