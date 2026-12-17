import { describe, expect, test } from "bun:test";
import { SYNC_PILL_BAND } from "./syncPill";
import { LYRICS, fadeAlpha, lyricFade } from "./look";
import { COLUMN_ANCHOR, COLUMN_END, WIDE_MIN_COVER, anchorScrollTop, columnLayout, columnLyricsEnd, wideLayout } from "./playingLayout";

describe("playingLayout", () => {
  test("column_layout_at_380x600", () => {
    expect(columnLayout(380, 600)).toEqual({ lyrics: { x: 0, y: 48, width: 380, height: 417 }, block: { x: 20, width: 340, bottom: 18 } });
  });

  test("the_column_rests_the_current_line_where_the_drawing_does", () => {
    // 380 x 600: the scroller starts under the pill's band and ends 20 px above the block, 355 px high. The
    // line box's middle at 253 px from the window's top, 2 px over the drawing's ink middle (255,
    // coluna-capa-nitida.png).
    const { lyrics } = columnLayout(380, 600);
    const band = lyrics.height - SYNC_PILL_BAND;
    expect(band).toBe(375);
    expect(columnLyricsEnd(band)).toBe(COLUMN_END.gap);
    const scroller = band - columnLyricsEnd(band);
    expect(scroller).toBe(355);
    expect(Math.round(lyrics.y + SYNC_PILL_BAND + COLUMN_ANCHOR * scroller)).toBe(253);
  });

  test("the_column_ends_its_lyrics_where_the_drawing_leaves_air_above_the_block", () => {
    // 380 x 600, the fixture's lines at 30 px (35.4 a row, 16.5 between lines): the current line on two rows
    // with its middle at 253, the next on two rows after it, and the line after that.
    const { lyrics } = columnLayout(380, 600);
    const top = lyrics.y + SYNC_PILL_BAND;
    const height = lyrics.height - SYNC_PILL_BAND - columnLyricsEnd(lyrics.height - SYNC_PILL_BAND);
    const end = top + height;
    const row = 30 * LYRICS.lineHeight;
    const gap = 30 * LYRICS.gapEm;
    const middle = top + COLUMN_ANCHOR * height;
    const nextBottom = middle + row + gap + 2 * row;
    const afterTop = nextBottom + gap;
    const fade = lyricFade(30, height, COLUMN_ANCHOR);
    // The next line is whole: it ends before the fade's ramp starts.
    expect(nextBottom).toBeLessThanOrEqual(end - fade.bottom + 2);
    expect(fadeAlpha(end - (nextBottom - 7), fade.bottom, fade)).toBe(1);
    // The line after it starts in the ramp's last stretch (its box under 7%, its ink under 2%), then the clear zone.
    expect(fadeAlpha(end - afterTop, fade.bottom, fade)).toBeLessThan(0.07);
    expect(fadeAlpha(end - (afterTop + 5), fade.bottom, fade)).toBeLessThan(0.02);
    // Nothing drawn reaches closer to the title (its ink at 469, the block's top at 465) than the drawing's air, give or take its 3 px.
    expect(469 - (nextBottom - 7)).toBeGreaterThanOrEqual(100);
  });

  test("a_short_column_keeps_its_whole_height", () => {
    // 820 x 300 draws the column (too low for the cover): its 75 px scroller gives the gap back.
    expect(columnLyricsEnd(75)).toBe(0);
    expect(columnLyricsEnd(COLUMN_END.room + 5)).toBe(5);
    expect(columnLyricsEnd(1000)).toBe(COLUMN_END.gap);
  });

  test("a_short_window_gives_no_negative_box", () => {
    expect(columnLayout(320, 100).lyrics.height).toBe(0);
  });

  test("the_current_line_rests_at_the_anchor", () => {
    // A line 60 px tall at 400 px in a 300 px scroller: its middle (430) at half the height (150).
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 60 }, 0.5, 300)).toBe(280);
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 60 }, 0.25, 300)).toBe(355);
  });

  test("a_line_taller_than_the_room_above_the_anchor_starts_below_the_fade", () => {
    // 228 px tall at 400: its middle (514) at 0.278 of 446 would put its top at 10; the fade ends at 27.
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 228 }, 124 / 446, 446, 27)).toBe(373);
    // A line that fits keeps the anchor.
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 60 }, 0.5, 300, 27)).toBe(280);
  });

  test("a_normal_column_line_rests_where_the_old_formula_put_it", () => {
    // The column: 30 px type (35.4 px a row, 0.55 em gaps), the scroller 355 px, its anchor, the fade 71.
    const old = (row: { offsetTop: number; offsetHeight: number }, anchor: number, clientHeight: number) =>
      Math.max(0, row.offsetTop + row.offsetHeight / 2 - anchor * clientHeight);
    for (const offsetHeight of [35, 71]) {
      for (const offsetTop of [0, 40, 187, 300, 612, 900]) {
        const row = { offsetTop: offsetTop + 187, offsetHeight };
        expect(anchorScrollTop(row, COLUMN_ANCHOR, 355, 71)).toBe(old(row, COLUMN_ANCHOR, 355));
      }
    }
  });

  test("no_current_line_or_one_near_the_top_scrolls_to_the_top", () => {
    expect(anchorScrollTop(null, 0.5, 300)).toBe(0);
    expect(anchorScrollTop({ offsetTop: 20, offsetHeight: 40 }, 0.5, 300)).toBe(0);
  });

  test("wide_layout_at_820x560", () => {
    const wide = wideLayout(820, 560)!;
    expect(wide.cover).toEqual({ x: 48, y: 64, size: 300 });
    expect(wide.meta.y).toBe(385);
    expect(wide.lyrics).toEqual({ x: 412, y: 48, width: 368, height: 488 });
    // The current line at 48% of the window, as the drawing: (0.48 × 560 − 48 − 42) / 446.
    expect(wide.anchor).toBeCloseTo(0.401, 3);
  });

  test("the_cover_fits_the_height", () => {
    expect(wideLayout(1100, 500)!.cover.size).toBe(240);
  });

  test("the_cover_follows_the_width", () => {
    const wide = wideLayout(760, 560)!;
    expect(wide.cover.size).toBe(278);
    expect(wide.lyrics.x).toBe(390);
  });

  test("a_wide_window_too_short_for_the_cover_uses_the_column", () => {
    expect(WIDE_MIN_COVER).toBe(96);
    expect(wideLayout(820, 240)).toBeNull();
    expect(wideLayout(820, 355)).toBeNull();
    const least = wideLayout(820, 356)!;
    expect(least.cover.size).toBe(96);
    expect(least.anchor).toBeGreaterThanOrEqual(0);
    expect(least.anchor).toBeLessThanOrEqual(1);
  });
});
