import { describe, expect, test } from "bun:test";
import { DEFAULT_LYRIC_TEXT_SCALE, lyricTextScale } from "./design";
import { COLUMN_ANCHOR } from "./playingLayout";
import {
  BACKDROP,
  FADE,
  SHARP_BACKDROP,
  auxLook,
  backdropFilter,
  bottomBlockHeight,
  NEXT_SLACK,
  columnBottom,
  cutLines,
  fadeAlpha,
  fadeMask,
  lineAbove,
  linesAbove,
  openBottom,
  lineLook,
  lineMark,
  lyricFade,
  lyricFontPx,
  playingBackdrop,
  switchLook,
  veilGradient,
  wordMark,
} from "./look";

describe("look", () => {
  test("lyric_sizes_at_their_reference_widths", () => {
    expect([lyricFontPx("column", 380), lyricFontPx("wide", 820), lyricFontPx("youtubeBeside", 346), lyricFontPx("youtubeStack", 324), lyricFontPx("youtubeBelow", 520)]).toEqual([30, 32, 28, 28, 24]);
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

  test("line_look_by_distance_side_by_side_and_in_the_youtube_mode", () => {
    expect(lineLook(3, 3, true)).toEqual({ opacity: 1, role: "current", blurPx: 0 });
    expect(lineLook(2, 3, true)).toEqual({ opacity: 0.3, role: "inactive", blurPx: 0 });
    expect(lineLook(4, 3, true)).toEqual({ opacity: 0.4, role: "inactive", blurPx: 0 });
    expect(lineLook(1, 3, true)).toEqual({ opacity: 0.28, role: "inactive", blurPx: 0 });
    // Two or more below the current, blurred as drawn (lote 1, frame 2; lote 2, frame 5); above, sharp.
    expect(lineLook(5, 3, true)).toEqual({ opacity: 0.28, role: "inactive", blurPx: 1.2 });
    expect(lineLook(9, 3, true, "blurred")).toEqual({ opacity: 0.28, role: "inactive", blurPx: 1.2 });
    expect(lineLook(0, null, true)).toEqual({ opacity: 0.4, role: "inactive", blurPx: 0 }); // before the first line, it is "next"
    expect(lineLook(2, null, true).opacity).toBe(0.28);
    expect(lineLook(5, null, false)).toEqual({ opacity: 0.85, role: "meta", blurPx: 0 });
  });

  test("line_look_by_distance_in_the_column", () => {
    // The approved column: the two lines before the current and the one after at white 45%, all sharp.
    expect(lineLook(3, 3, true, "sharp")).toEqual({ opacity: 1, role: "current", blurPx: 0 });
    expect(lineLook(2, 3, true, "sharp")).toEqual({ opacity: 0.45, role: "inactive", blurPx: 0 });
    expect(lineLook(1, 3, true, "sharp")).toEqual({ opacity: 0.45, role: "inactive", blurPx: 0 });
    expect(lineLook(4, 3, true, "sharp")).toEqual({ opacity: 0.45, role: "inactive", blurPx: 0 });
    // Farther, by the drawn ratios: 0.45 × 0.28/0.3 above, 0.45 × 0.28/0.4 below.
    expect(lineLook(0, 3, true, "sharp")).toEqual({ opacity: 0.42, role: "inactive", blurPx: 0 });
    expect(lineLook(5, 3, true, "sharp")).toEqual({ opacity: 0.315, role: "inactive", blurPx: 0 });
    expect(lineLook(12, 3, true, "sharp").opacity).toBe(0.315);
    expect(lineLook(5, null, false, "sharp")).toEqual({ opacity: 0.85, role: "meta", blurPx: 0 });
  });

  test("the_aux_line_follows_its_line", () => {
    expect(auxLook(lineLook(4, 3, true)).opacity).toBeCloseTo(0.3, 6); // the next line's 0.4 × 0.75
    expect(auxLook(lineLook(3, 3, true)).opacity).toBeCloseTo(0.75, 6);
    // No clamp: under the previous (0.3) and the distant (0.28) lines it is three quarters of them.
    expect(auxLook(lineLook(2, 3, true)).opacity).toBeCloseTo(0.225, 6);
    expect(auxLook(lineLook(0, 3, true)).opacity).toBeCloseTo(0.21, 6);
    expect(auxLook(lineLook(2, 3, true, "sharp")).opacity).toBeCloseTo(0.3375, 6);
    // Measured in its own role, its line's at three quarters (the gallery's `roleMin`).
    expect(auxLook(lineLook(3, 3, true)).role).toBe("aux-current");
    expect(auxLook(lineLook(2, 3, true)).role).toBe("aux-inactive");
    expect(auxLook(lineLook(2, 3, false)).role).toBe("aux-meta");
    const aux = auxLook(lineLook(2, 3, true));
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

describe("the backdrop by surface", () => {
  test("the_column_wears_the_sharp_cover_and_side_by_side_the_blurred_one", () => {
    // Owner, 2026-12-17: the column's background is the cover nearly sharp; side by side keeps the
    // blurred one behind its own sharp cover. By the layout drawn, not the one asked for: a wide window
    // too short for the cover draws the column, with the column's background.
    expect(playingBackdrop("column", "column")).toBe("sharp");
    expect(playingBackdrop("wide", "wide")).toBe("blurred");
    expect(playingBackdrop("wide", "column")).toBe("sharp");
    // Not measured yet: the layout asked for, so a wide window never shows the sharp cover for a frame.
    expect(playingBackdrop("wide", null)).toBe("blurred");
    expect(playingBackdrop("column", null)).toBe("sharp");
  });

  test("the_switch_across_750_px_cross_fades_the_backdrop_but_never_its_first_look", () => {
    const opening = { shown: "blurred" as const, fade: null, armed: false };
    // The first measure (the fade still 0) settles a wide window too short for the cover on the column at once.
    const settled = switchLook(opening, "sharp", 180, false);
    expect(settled).toEqual({ shown: "sharp", fade: null, armed: true });
    // A later resize across the switch fades the new look in over the old, whole under it.
    const widened = switchLook(settled, "blurred", 180, false);
    expect(widened).toEqual({ shown: "blurred", fade: { bottom: "sharp", top: "blurred", from: 0, to: 1, ms: 180 }, armed: true });
    // With reduced motion, the same resize is instant.
    expect(switchLook(settled, "blurred", 180, true)).toEqual({ shown: "blurred", fade: null, armed: true });
    // The look the window already wears changes nothing, not even a fade running.
    expect(switchLook(widened, "blurred", 180, false)).toBe(widened);
    // Before the window is measured (0 ms) no change fades, and none arms the next.
    expect(switchLook(opening, "sharp", 0, false)).toEqual({ shown: "sharp", fade: null, armed: false });
  });

  test("the_column_keeps_the_next_line_whole_and_the_lines_after_it_whole_or_gone", () => {
    // The column at 380 x 600 (the scroller 355 px from its top), its lines at 30 px: 35.4 a row, 16.5
    // between lines, the current line's middle at the anchor (163.1), the default bottom fade 71 (its ramp
    // from 284 down). Rows in the scroller's coordinates, the view at the top.
    const ROW = 35.4;
    const GAP = 16.5;
    const view = { top: 0, height: 355 };
    const middle = COLUMN_ANCHOR * 355;
    /** A line of `rows` rows from `top`, then its aux rows (27.2 px, 5 px apart, the aux type). */
    const line = (top: number, rows: number, aux = 0) => [
      ...Array.from({ length: rows }, (_, i) => ({ top: top + i * ROW, height: ROW })),
      ...Array.from({ length: aux }, (_, i) => ({ top: top + rows * ROW + 5 + i * 31.3, height: 27.2, aux: true })),
    ];
    const end = (rows: { top: number; height: number }[]) => Math.max(...rows.map((r) => r.top + r.height));
    /** The lines from a current line of `rows` rows (and `aux` aux rows) at the anchor: it, the next and the one after. */
    const column = (rows: number, aux: number, nextRows: number, afterRows: number) => {
      const current = line(middle - (rows * ROW + aux * 31.3 + (aux ? 5 : 0)) / 2, rows, aux);
      const next = line(end(current) + GAP, nextRows, aux);
      return [current, next, line(end(next) + GAP, afterRows, aux)];
    };

    // The reference (two rows each): the next line ends 1.8 px into the ramp, under its ink: the fade
    // stays 71, and the line after it, which starts in the fade, is gone.
    expect(columnBottom(column(2, 0, 2, 2), view, 71, 1)).toEqual({ bottom: 71, aux: 0, hidden: [2] });
    // One-row lines (the RTL fixture): the line after the next reaches into the fade with one row whole
    // above it: gone, never half-melted.
    expect(columnBottom(column(1, 0, 1, 2), view, 71, 1)).toEqual({ bottom: 71, aux: 0, hidden: [2] });
    // A current line on three rows: the fade shortens to start under the next line (53 px), the air
    // above the block shrinks, and the line after the next one is still gone.
    const three = column(3, 0, 2, 2);
    const shortened = columnBottom(three, view, 71, 1)!;
    expect(shortened).toEqual({ bottom: 53, aux: 0, hidden: [2] });
    expect(end(three[1]) - NEXT_SLACK).toBeLessThanOrEqual(355 - shortened.bottom);
    // Aux rows under the current and the next line (the aux fixture): the next line's text and its first
    // aux row whole, the fade down to 9 px; its second aux row would cross the scroller's end: hidden.
    const aux = column(2, 2, 2, 2);
    const withAux = columnBottom(aux, view, 71, 1)!;
    expect(withAux).toEqual({ bottom: 9, aux: 1, hidden: [] });
    expect(end(aux[1].slice(0, 3)) - NEXT_SLACK).toBeLessThanOrEqual(355 - withAux.bottom);
    // A current line on six rows (`playing-long`, its top held under the top fade at 71): the next line
    // would cross the scroller's end, so it is gone whole, under the default fade.
    const long = [line(71, 6), line(71 + 6 * ROW + GAP, 2), line(71 + 8 * ROW + 2 * GAP, 2)];
    expect(columnBottom(long, view, 71, 1)).toEqual({ bottom: 71, aux: 0, hidden: [1] });
    // A taller window: a line after the next one that ends above the fade stays, whole.
    expect(columnBottom(column(2, 0, 2, 2), { top: 0, height: 555 }, 71, 1)).toEqual({ bottom: 71, aux: 0, hidden: [] });
    // No next line, or one above the view (a hand scroll): the default rules.
    expect(columnBottom(column(2, 0, 2, 2), view, 71, 3)).toBeNull();
    expect(columnBottom(column(2, 0, 2, 2), { top: 230, height: 355 }, 71, 1)).toBeNull();
  });

  test("the_line_above_shows_the_rows_that_fit_and_the_top_fade_never_wipes_it", () => {
    // Beside the video at 960 x 600 (the owner's window): the lyrics at 29.9 px, 35.3 a row, 16.4 between
    // lines, the current line's top 2.75 em (82.2 px) under the scroller's top, the default top fade 18.
    const ROW = 35.3;
    const GAP = 16.4;
    const view = { top: 0, height: 370 };
    /** The line above a current line whose top is at `currentTop`: `rows` rows, then `aux` aux rows (27.2 px, 5 apart). */
    const above = (currentTop: number, rows: number, aux = 0) => {
      const bottom = currentTop - GAP;
      const auxHeight = aux ? 5 + aux * 31.3 - 4.1 : 0;
      const top = bottom - auxHeight - rows * ROW;
      return [
        ...Array.from({ length: rows }, (_, i) => ({ top: top + i * ROW, height: ROW })),
        ...Array.from({ length: aux }, (_, i) => ({ top: top + rows * ROW + 5 + i * 31.3, height: 27.2, aux: true })),
      ];
    };
    // One row: whole under the fade, nothing hidden.
    expect(lineAbove(above(82.2, 1), view, 18)).toEqual({ top: 18, cut: null });
    // Two and three rows (the owner's screenshot, the Mac CI's capture): the rows across the top go whole,
    // from where the last row starts; the last row shows, clear of the fade.
    const two = above(82.2, 2);
    expect(lineAbove(two, view, 18)).toEqual({ top: 18, cut: two[1].top });
    const three = above(82.2, 3);
    expect(lineAbove(three, view, 18)).toEqual({ top: 18, cut: three[2].top });
    expect(three[2].top).toBeGreaterThanOrEqual(18);
    // A line above that starts inside the default fade (the column's, 71, over a six-row current line held
    // at it): whole, and the fade ends where it starts (within `NEXT_SLACK`), so it keeps its alpha.
    const held = above(71, 1);
    const shortened = lineAbove(held, view, 71);
    expect(shortened).toEqual({ top: Math.floor(held[0].top + NEXT_SLACK), cut: null });
    expect(fadeAlpha(held[0].top + NEXT_SLACK, shortened === "gone" ? 0 : shortened.top, FADE.shape)).toBe(1);
    // Its aux rows stay under the rows kept; with its own text all above the top (the column's
    // `playing-aux`), its aux rows that fit show, its last rows, the text clipped whole.
    const withAux = above(253 - 90, 1, 2);
    expect(lineAbove(withAux, view, 71)).toEqual({ top: Math.min(71, Math.floor(withAux[0].top + NEXT_SLACK)), cut: null });
    const auxOnly = above(100, 1, 2);
    expect(auxOnly[0].top).toBeLessThan(0);
    expect(lineAbove(auxOnly, view, 71)).toEqual({ top: Math.floor(auxOnly[1].top + NEXT_SLACK), cut: auxOnly[1].top });
    // With no room above the current line, nothing of it starts inside: it goes whole.
    expect(lineAbove(above(10, 1, 2), view, 71)).toBe("gone");
    const twoWithAux = above(82.2 + 2 * 31.3, 2, 2);
    expect(lineAbove(twoWithAux, view, 18)).toEqual({ top: 18, cut: twoWithAux[1].top });
    // Scrolled: the same rows in the view's coordinates.
    expect(lineAbove(two.map((row) => ({ ...row, top: row.top + 400 })), { top: 400, height: 370 }, 18)).toEqual({ top: 18, cut: two[1].top + 400 });
  });

  test("two_lines_above_show_whole_where_they_fit", () => {
    // The YouTube mode beside (28 px type: 33 px rows, 15.4 px gaps): the line above and the one before it.
    const view = { top: 0, height: 390 };
    const row = (top: number) => ({ top, height: 33 });
    // Both fit: the fade goes up to where the farther one starts, so neither melts.
    expect(linesAbove([[row(49.6)], [row(1.2)]], view, 60)).toEqual({ top: Math.floor(1.2 + NEXT_SLACK), cut: null, whole: 2 });
    const alone = (rows: { top: number; height: number }[]) => ({ ...(lineAbove(rows, view, 60) as { top: number; cut: number | null }), whole: 1 });
    // The farther one crosses the top: the nearest line's rule alone, as `lineAbove`.
    expect(linesAbove([[row(40)], [row(-8.4)]], view, 60)).toEqual(alone([row(40)]));
    // Wrapped, with only its last row inside: it does not count, and the caller hides it.
    expect(linesAbove([[row(60)], [row(-21), row(12)]], view, 60)).toEqual(alone([row(60)]));
    // The nearest one clipped or gone: nothing farther is read.
    expect(linesAbove([[row(-20), row(13)], [row(-80)]], view, 60)).toEqual(alone([row(-20), row(13)]));
    expect(linesAbove([[row(-20)], [row(-80)]], view, 60)).toBe("gone");
    // As many as fit whole, and none past the first that does not.
    expect(linesAbove([[row(120)], [row(80)], [row(40)], [row(-8)], [row(-48)]], view, 60)).toMatchObject({ whole: 3, cut: null });
    // One line asked, or no farther line: `lineAbove`.
    expect(linesAbove([[row(49.6)]], view, 60)).toEqual(alone([row(49.6)]));
  });

  test("a_switch_back_mid_fade_reverses_from_the_mix_on_screen", () => {
    const settled = { shown: "sharp" as const, fade: null, armed: true };
    const widened = switchLook(settled, "blurred", 180, false);
    expect(widened).toEqual({ shown: "blurred", fade: { bottom: "sharp", top: "blurred", from: 0, to: 1, ms: 180 }, armed: true });
    // Back across 750 px with the blurred layer at 40%: it fades out from 40% over what is left of it, the
    // sharp one whole under it, never a snap to either look.
    const back = switchLook(widened, "sharp", 180, false, 0.4);
    expect(back).toEqual({ shown: "sharp", fade: { bottom: "sharp", top: "blurred", from: 0.4, to: 0, ms: 72 }, armed: true });
    // And forth again at 30%: it fades in from there.
    expect(switchLook(back, "blurred", 180, false, 0.3)).toEqual({
      shown: "blurred",
      fade: { bottom: "sharp", top: "blurred", from: 0.3, to: 1, ms: 126 },
      armed: true,
    });
    // Reduced motion mid-fade: the asked look at once.
    expect(switchLook(widened, "sharp", 180, true, 0.4)).toEqual({ shown: "sharp", fade: null, armed: true });
  });

  test("the_column_draws_the_approved_mockup", () => {
    // coluna-capa-nitida-mockup: blur(2.5px) brightness(0.58), no saturation, the 640 px cover of a
    // 600 px window, and the five-stop gradient down to the bottom block.
    expect(backdropFilter(SHARP_BACKDROP)).toBe("blur(2.5px) saturate(1) brightness(0.58)");
    expect(600 * SHARP_BACKDROP.scale).toBeCloseTo(640, 9);
    expect(veilGradient(SHARP_BACKDROP)).toBe(
      "linear-gradient(to bottom, rgba(0,0,0,0.25) 0%, rgba(0,0,0,0.2) 20%, rgba(0,0,0,0.35) 55%, rgba(0,0,0,0.75) 76%, rgba(0,0,0,0.88) 100%)",
    );
    // Every other surface: as before.
    expect(backdropFilter(BACKDROP)).toBe("blur(60px) saturate(1.6) brightness(0.4)");
    expect(veilGradient(BACKDROP)).toBe("linear-gradient(to bottom, rgba(0,0,0,0.1) 0%, rgba(0,0,0,0.3) 100%)");
  });
});

describe("the lyrics' edge fade", () => {
  test("the_column_keeps_two_line_boxes", () => {
    // 380 x 600: font 30, scroller 355 high (ending 20 px above the block), the current line at the
    // column's anchor (163 px down): two line boxes (70.8) still fit above it with the two lines and the
    // gap before it, and below it with the next line on two rows.
    expect(lyricFade(30, 355, COLUMN_ANCHOR)).toEqual({ top: 71, bottom: 71, clear: 0.6, power: 3 });
  });

  test("side_by_side_leaves_the_previous_line_whole", () => {
    // 820 x 560: font 32 and the anchor 0.278 over 446 px. The previous line's top is at 30 px at the
    // lowest (the current one on two rows): the fade has ended before it.
    const fade = lyricFade(32, 446, 124 / 446);
    expect(fade).toMatchObject({ top: 27, clear: 0.6, power: 3 });
    expect(fadeAlpha(30.2, fade.top, fade)).toBe(1);
    // The line before the previous one has only its last 12.6 px inside the scroller: all of them clear.
    expect(fadeAlpha(12.6, fade.top, fade)).toBe(0);
  });

  test("a_short_scroller_gets_a_short_fade_and_never_none", () => {
    // The column at 820 x 300: 75 px high, 40 px type.
    expect(lyricFade(40, 75, COLUMN_ANCHOR)).toMatchObject({ top: 8, bottom: 8 });
  });

  test("the_fade_is_clear_then_rises_to_one", () => {
    const roomy = { clear: 0.6, power: 3 };
    expect(fadeAlpha(0, 100, roomy)).toBe(0);
    expect(fadeAlpha(60, 100, roomy)).toBe(0);
    expect(fadeAlpha(80, 100, roomy)).toBeCloseTo(0.125, 6);
    expect(fadeAlpha(100, 100, roomy)).toBe(1);
    expect(fadeAlpha(5, 0, roomy)).toBe(1);
  });

  test("the_mask_names_both_edges", () => {
    const roomy = { clear: 0.6, power: 3 };
    expect(fadeMask(0, 0, roomy)).toBe("linear-gradient(to bottom, #000, #000)");
    expect(fadeMask(10, 0, roomy)).toContain("rgba(0, 0, 0, 0.422) 9px");
    expect(fadeMask(0, 10, roomy)).toContain("calc(100% - 9px)");
  });
});

describe("the open bottom of the lyrics", () => {
  const LINE = 28 * 1.18;
  test("a_row_that_fits_above_the_end_melts_there_instead_of_vanishing", () => {
    // 960 x 480, beside the video: the sixth line ends 15 px above the window's end, nothing crosses it.
    const { bottom, end } = openBottom(0, 66, LINE);
    expect(bottom).toBe(58);
    expect(fadeAlpha(15, bottom, end)).toBeCloseTo(15 / 58, 6);
    expect(fadeAlpha(15 + LINE, bottom, end)).toBeGreaterThan(0.8);
    // The default shape drew nothing of its lower half.
    expect(fadeAlpha(15 + LINE / 2, 66, { clear: 0.6, power: 3 })).toBe(0);
  });

  test("what_crosses_the_end_is_never_drawn", () => {
    for (const crossing of [1, 12, 25, LINE]) {
      const { bottom, end } = openBottom(crossing, 66, LINE);
      expect(bottom).toBeLessThanOrEqual(66);
      expect(fadeAlpha(crossing, bottom, end)).toBe(0);
      const row = { top: 300 - crossing, height: LINE };
      expect(cutLines([[row]], { top: 0, height: 300 }, { top: 0, bottom, clear: 0.6, power: 3, end }, null)).toEqual([]);
    }
  });

  test("a_scroller_too_short_for_it_keeps_the_default", () => {
    expect(openBottom(24.6, 10, LINE)).toEqual({ bottom: 10, end: { clear: 0.6, power: 3 } });
  });

  test("the_current_line_never_melts", () => {
    // It ends 20 px over the end, and the next one shows 6 px there: only what is under it fades.
    const { bottom, end } = openBottom(6, 66, LINE, 20);
    expect(bottom).toBe(20);
    expect(fadeAlpha(20, bottom, end)).toBe(1);
    expect(fadeAlpha(6, bottom, end)).toBe(0);
    // It fills the area, or runs past it: nothing fades.
    expect(openBottom(0, 66, LINE, 0).bottom).toBe(0);
    expect(openBottom(0, 10, LINE, 0).bottom).toBe(0);
  });

  test("the_mask_takes_the_bottoms_own_shape", () => {
    const roomy = { clear: 0.6, power: 3 };
    expect(fadeMask(0, 40, roomy, { clear: 0, power: 1 })).toContain("rgba(0, 0, 0, 0.5) calc(100% - 20px)");
    expect(fadeMask(10, 40, roomy, { clear: 0, power: 1 })).toContain("rgba(0, 0, 0, 0.422) 9px");
  });
});

describe("a line the fade cannot soften", () => {
  // `youtube-min`: 104 px of scroller, 24 px type (line box 28.32, gap 13.2), the current line at the
  // middle, 10 px fades (6 px clear). The previous line ends 24.6 px under the top, the next starts 24.6 px
  // over the bottom: each would show 18 px of glyphs past the clear zone, cut where the scroller ends.
  const fade = { ...lyricFade(24, 104, 0.5) };
  const L = 24 * 1.18;
  const P = L + 24 * 0.55;
  const lines = [0, 1, 2, 3, 4].map((i) => [{ top: 200 + i * P, height: L }]);
  const view = { top: 200 + 2 * P + L / 2 - 52, height: 104 };

  test("the_youtube_min_neighbours_across_the_edges_are_hidden", () => {
    expect(fade).toMatchObject({ top: 10, bottom: 10 });
    expect(cutLines(lines, view, fade, 2)).toEqual([1, 3]);
  });

  test("a_line_across_an_edge_only_inside_the_clear_zone_stays", () => {
    // A 50 px fade is clear for 30: 24.6 px of the neighbour sit inside it, drawn as nothing.
    expect(cutLines(lines, view, { ...fade, top: 50, bottom: 50 }, 2)).toEqual([]);
    // 41 px of fade: 24.6 clear, short of the 1.5 px the gallery's tolerance needs. Hidden.
    expect(cutLines(lines, view, { ...fade, top: 41, bottom: 41 }, 2)).toEqual([1, 3]);
  });

  test("an_edge_with_no_fade_hides_any_line_across_it_and_a_whole_line_is_never_hidden", () => {
    expect(cutLines(lines, view, { ...fade, top: 0, bottom: 0 }, 2)).toEqual([1, 3]);
    // The first line flush with the top of a scroller that has not scrolled: whole.
    expect(cutLines(lines, { top: 200, height: 104 }, { ...fade, top: 0, bottom: 0 }, null)).toEqual([2]);
  });

  test("only_the_row_across_the_edge_decides", () => {
    // A two-row line at the bottom of a 104 px scroller with a 40 px fade (clear for its last 24 px, the
    // ramp from 64 to 80): its first row whole and in the ramp, its second across the edge.
    const bare = { ...fade, top: 0, bottom: 40 };
    const twoRows = (second: number) => [[{ top: second - L, height: L }, { top: second, height: L }]];
    // The crossing row shows 20 px, inside the clear zone: the line stays, its first row melting in the ramp.
    expect(cutLines(twoRows(104 - 20), { top: 0, height: 104 }, bare, null)).toEqual([]);
    // It shows 26 px, past the clear zone less the margin (22.5): the whole line goes.
    expect(cutLines(twoRows(104 - 26), { top: 0, height: 104 }, bare, null)).toEqual([0]);
    // The edge between the rows of a line (its aux row's margin): no row across it, nothing to hide.
    expect(cutLines([[{ top: 40, height: 28 }, { top: 112, height: 20 }]], { top: 0, height: 104 }, bare, null)).toEqual([]);
  });

  test("a_line_and_its_aux_rows_are_one_unit", () => {
    // `playing-aux`: the previous line sits in the top fade's clear zone, drawn as nothing, and its two
    // aux rows (the translation and the romanization, under it) in the ramp, drawn. A 60 px fade is clear
    // for 36: the owner's row ends at 34, its aux rows reach 78. The whole line goes, aux and all.
    const top = { ...fade, top: 60, bottom: 0 };
    const view = { top: 0, height: 300 };
    const owner = { top: 0, height: 34 };
    const aux = [
      { top: 36, height: 18, aux: true },
      { top: 60, height: 18, aux: true },
    ];
    expect(cutLines([[owner, ...aux]], view, top, null)).toEqual([0]);
    // The same line with no aux is left as it is: nothing of it shows anyway.
    expect(cutLines([[owner]], view, top, null)).toEqual([]);
    // An owner scrolled out above whole, its aux rows still inside: the same.
    expect(cutLines([[{ top: -40, height: 34 }, ...aux]], view, top, null)).toEqual([0]);
    // An owner that shows in the ramp (its end 50 px in: past a tenth of its ink) stays, with its aux.
    expect(cutLines([[{ top: 16, height: 34 }, { top: 52, height: 18, aux: true }]], view, top, null)).toEqual([]);
    // At the bottom: the owner in the clear zone, its aux past the edge: the unit goes.
    const bottom = { ...fade, top: 0, bottom: 60 };
    expect(cutLines([[{ top: 270, height: 28 }, { top: 300, height: 18, aux: true }]], view, bottom, null)).toEqual([0]);
    // The current line keeps its aux, wherever it is.
    expect(cutLines([[owner, ...aux]], view, top, 0)).toEqual([]);
  });

  test("the_current_line_is_never_hidden", () => {
    const tall = [[{ top: 0, height: 200 }]];
    expect(cutLines(tall, { top: 50, height: 104 }, fade, 0)).toEqual([]);
    expect(cutLines(tall, { top: 50, height: 104 }, fade, null)).toEqual([0]);
  });
});
