import { describe, expect, test } from "bun:test";
import { DEFAULT_LYRIC_TEXT_SCALE, lyricTextScale } from "./design";
import { auxLook, bottomBlockHeight, lineLook, lyricFontPx } from "./look";

describe("look", () => {
  test("lyric_sizes_at_their_reference_widths", () => {
    expect([lyricFontPx("column", 380), lyricFontPx("wide", 820), lyricFontPx("youtubeBeside", 396), lyricFontPx("youtubeBelow", 520)]).toEqual([30, 32, 28, 24]);
  });

  test("it_grows_with_the_width_up_to_40_and_never_below_24", () => {
    expect(lyricFontPx("column", 760)).toBe(40);
    expect(lyricFontPx("wide", 1100)).toBe(40);
    expect(lyricFontPx("youtubeBelow", 480)).toBe(24);
    expect(lyricFontPx("column", 320)).toBeCloseTo(25.26, 2);
  });

  test("the_scale_multiplies_after_the_cap", () => expect(lyricFontPx("wide", 1100, 1.2)).toBe(48));

  test("the_default_scale_is_1", () => {
    expect(DEFAULT_LYRIC_TEXT_SCALE).toBe(1);
    expect(lyricTextScale(undefined)).toBe(1);
  });

  test("line_look_by_distance", () => {
    expect(lineLook(3, 3, true)).toEqual({ opacity: 1, blurPx: 0, role: "current" });
    expect(lineLook(2, 3, true)).toEqual({ opacity: 0.3, blurPx: 0, role: "inactive" });
    expect(lineLook(4, 3, true)).toEqual({ opacity: 0.4, blurPx: 0, role: "inactive" });
    expect(lineLook(1, 3, true)).toEqual({ opacity: 0.28, blurPx: 1.2, role: "inactive" });
    expect(lineLook(0, null, true)).toEqual({ opacity: 0.4, blurPx: 0, role: "inactive" }); // before the first line, it is "next"
    expect(lineLook(2, null, true).opacity).toBe(0.28);
    expect(lineLook(5, null, false)).toEqual({ opacity: 0.85, blurPx: 0, role: "meta" });
  });

  test("the_aux_line_follows_its_line", () => {
    const aux = auxLook(lineLook(2, 3, true));
    expect(aux.opacity).toBeCloseTo(0.225, 6); // 0.3 × 0.75 is not exactly 0.225 in floating point
    expect({ sizeRatio: aux.sizeRatio, weight: aux.weight }).toEqual({ sizeRatio: 0.72, weight: 500 });
  });

  test("the_bottom_block_is_117_tall", () => expect(bottomBlockHeight()).toBe(117));
});
