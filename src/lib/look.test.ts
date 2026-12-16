import { describe, expect, test } from "bun:test";
import { DEFAULT_LYRIC_TEXT_SCALE, lyricTextScale } from "./design";
import { auxLook, bottomBlockHeight, fadeAlpha, fadeMask, lineLook, lineMark, lyricFade, lyricFontPx, wordMark } from "./look";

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

  test("a_plain_line_is_measured_whole_in_its_role", () => {
    expect(lineMark("current", "text")).toBe("current");
    expect(lineMark("inactive", "text")).toBe("inactive");
  });

  test("a_karaoke_line_is_measured_by_its_words", () => {
    // The line carries no mark: the sung and active words are the current line's white, the unsung ones
    // (white 0.62) informative text, at least 3:1.
    expect(lineMark("current", "words")).toBeNull();
    expect(wordMark("current", "active")).toBe("current");
    expect(wordMark("current", "upcoming")).toBe("meta");
    // Off the current line every word is "active" in tone and takes the line's own role.
    expect(wordMark("inactive", "active")).toBe("inactive");
  });

  test("an_instrumental_row_has_no_text_to_measure", () => {
    // The dots are drawn shapes, not text: the row carries no mark, so the gallery never looks for a
    // text box that is not there.
    expect(lineMark("current", "instrumental")).toBeNull();
  });
});

describe("the lyrics' edge fade", () => {
  test("the_column_keeps_two_line_boxes", () => {
    // 380 x 600: font 30, scroller 375 high, the current line at the middle.
    expect(lyricFade(30, 375, 0.5)).toEqual({ top: 71, bottom: 71, clear: 0.6, power: 3 });
  });

  test("side_by_side_leaves_the_previous_line_whole", () => {
    // 820 x 560: font 32 and the anchor 0.278 over 446 px. The previous line's top is at 30 px at the
    // lowest (the current one on two rows): the fade has ended before it.
    const fade = lyricFade(32, 446, 124 / 446);
    expect(fade).toMatchObject({ top: 27, clear: 0.1, power: 1 });
    expect(fadeAlpha(30.2, fade.top, fade)).toBe(1);
    // The line before the previous one, cut at the top: its last 12 px show, faint, and the first 2.7 do not.
    expect(fadeAlpha(2, fade.top, fade)).toBe(0);
    expect(fadeAlpha(12, fade.top, fade)).toBeGreaterThan(0.3);
  });

  test("a_short_scroller_gets_a_short_fade_and_never_none", () => {
    // The column at 820 x 300: 75 px high, 40 px type.
    expect(lyricFade(40, 75, 0.5)).toMatchObject({ top: 8, bottom: 8 });
  });

  test("the_fade_is_clear_then_rises_to_one", () => {
    const roomy = { clear: 0.6, power: 3 };
    expect(fadeAlpha(0, 100, roomy)).toBe(0);
    expect(fadeAlpha(60, 100, roomy)).toBe(0);
    expect(fadeAlpha(80, 100, roomy)).toBeCloseTo(0.125, 6);
    expect(fadeAlpha(100, 100, roomy)).toBe(1);
    expect(fadeAlpha(5, 0, roomy)).toBe(1);
    expect(fadeAlpha(55, 100, { clear: 0.1, power: 1 })).toBeCloseTo(0.5, 6);
  });

  test("the_mask_names_both_edges", () => {
    const roomy = { clear: 0.6, power: 3 };
    expect(fadeMask(0, 0, roomy)).toBe("linear-gradient(to bottom, #000, #000)");
    expect(fadeMask(10, 0, roomy)).toContain("rgba(0, 0, 0, 0.422) 9px");
    expect(fadeMask(0, 10, roomy)).toContain("calc(100% - 9px)");
  });
});
