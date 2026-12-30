import { describe, expect, test } from "bun:test";
import { SYNC_PILL_BAND } from "./syncPill";
import { LYRICS, SEARCH, STACK_META, TOP_BAR, fadeAlpha, lyricFade } from "./look";
import { WIDE_LIST_MIN, COLUMN_ANCHOR, COLUMN_END, WIDE_BAND_MAX, WIDE_MIN_COVER, anchorScrollTop, columnLayout, columnLyricsEnd, leadBlank, wideLayout, wideList } from "./playingLayout";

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
    // Four rows in the 104 px of the YouTube mode's smallest window: whole, not 10 px down and cut at the end.
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 104 }, 0.5, 104, 10)).toBe(400);
    // Beside the video, its top at the anchor: up by what it would pass the end.
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 260 }, 0.4, 333, 40, "top")).toBe(327);
    // Taller than the area: from its first row.
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 160 }, 0.5, 104, 10)).toBe(400);
    // And under the pill's band, where the area starts 42 px into the scroller.
    expect(anchorScrollTop({ offsetTop: 400, offsetHeight: 160 }, 0.5, 146, 52, "middle", 42)).toBe(358);
    expect(anchorScrollTop({ offsetTop: 20, offsetHeight: 40 }, 0.5, 300)).toBe(0);
  });

  test("the_first_line_rests_in_the_slot_above_the_anchor_and_the_second_at_it", () => {
    // Lines of `heights` stacked under a blank, `gap` apart, as the scroller lays them out: its gap parts
    // the blank from the first line too.
    const stack = (blank: number, heights: number[], gap: number) => {
      let top = blank + gap;
      return heights.map((offsetHeight) => {
        const row = { offsetTop: top, offsetHeight };
        top += offsetHeight + gap;
        return row;
      });
    };
    // The column (355 px, its anchor, the fade 71) and the YouTube mode beside the video at 960 x 600 (370
    // px, the current line's top 2.75 em of 29.9 px under the scroller's top, the fade 18).
    for (const { anchor, height, clear, edge, gap, heights } of [
      { anchor: COLUMN_ANCHOR, height: 355, clear: 71, edge: "middle" as const, gap: 16.5, heights: [35.4, 35.4, 70.8, 35.4] },
      { anchor: COLUMN_ANCHOR, height: 355, clear: 71, edge: "middle" as const, gap: 16.5, heights: [35.4, 70.8, 35.4] },
      { anchor: (2.75 * 29.9) / 370, height: 370, clear: 18, edge: "top" as const, gap: 16.4, heights: [35.3, 70.6, 35.3] },
      { anchor: (2.75 * 29.9) / 370, height: 370, clear: 18, edge: "top" as const, gap: 16.4, heights: [13, 35.3, 35.3] },
    ]) {
      const label = `${edge} ${heights.join("/")}`;
      const measured = stack(0, heights, gap);
      const blank = leadBlank(measured[0], measured[1], 0, anchor, height, clear, edge);
      const [first, second, third] = stack(blank, heights, gap);
      const at = (row: { offsetTop: number; offsetHeight: number }) => row.offsetTop + (edge === "middle" ? row.offsetHeight / 2 : 0);
      // The second line at the anchor (within the pixel the blank is rounded down by), the first right
      // above it, the gap apart, clear of the top fade.
      expect(anchor * height - at(second), label).toBeGreaterThanOrEqual(0);
      expect(anchor * height - at(second), label).toBeLessThan(1);
      expect(second.offsetTop - (first.offsetTop + first.offsetHeight), label).toBeCloseTo(gap, 6);
      expect(first.offsetTop, label).toBeGreaterThanOrEqual(clear);
      // Nothing scrolls while the first or the second line is current (or none yet), so the second line
      // becomes current where it already is; the third scrolls to the anchor, as every line after it.
      expect(anchorScrollTop(null, anchor, height, clear, edge), label).toBe(0);
      expect(anchorScrollTop(first, anchor, height, clear, edge), label).toBe(0);
      expect(anchorScrollTop(second, anchor, height, clear, edge), label).toBe(0);
      expect(at(third) - anchorScrollTop(third, anchor, height, clear, edge), label).toBeCloseTo(anchor * height, 6);
    }
  });

  test("a_first_line_too_tall_for_the_slot_starts_under_the_top_fade", () => {
    // A first line on four rows in the column, laid out under a blank of 20 px and the 16.5 px gap: the slot
    // above the anchor would put its top 13 px above the scroller; it starts at the fade's end (71) instead,
    // and the second line comes to the anchor by the follow's scroll.
    const rows = [
      { offsetTop: 36.5, offsetHeight: 141.6 },
      { offsetTop: 194.6, offsetHeight: 35.4 },
    ];
    const blank = leadBlank(rows[0], rows[1], 20, COLUMN_ANCHOR, 355, 71);
    expect(blank + 16.5).toBe(71);
    const second = { offsetTop: blank + 16.5 + 158.1, offsetHeight: 35.4 };
    expect(second.offsetTop + 17.7 - anchorScrollTop(second, COLUMN_ANCHOR, 355, 71)).toBeCloseTo(COLUMN_ANCHOR * 355, 6);
  });

  test("one_line_rests_at_the_anchor_and_none_keeps_the_anchors_room", () => {
    expect(leadBlank({ offsetTop: 0, offsetHeight: 35.4 }, null, 0, COLUMN_ANCHOR, 355, 71)).toBe(Math.floor(COLUMN_ANCHOR * 355 - 17.7));
    expect(leadBlank({ offsetTop: 16.4, offsetHeight: 35.3 }, null, 0, 0.2, 370, 18, "top")).toBeCloseTo(74 - 16.4, 6);
    expect(leadBlank(null, null, 0, COLUMN_ANCHOR, 355, 71)).toBe(Math.round(COLUMN_ANCHOR * 355));
  });

  test("wide_layout_at_820x560", () => {
    const wide = wideLayout(820, 560)!;
    expect(wide.cover).toEqual({ x: 48, y: 64, size: 300 });
    expect(wide.meta).toEqual({ x: 48, y: 385, width: 300, scale: 1 });
    expect(wide.lyrics).toEqual({ x: 412, y: 48, width: 368, height: 488 });
    // The current line at 48% of the window, as the drawing: (0.48 × 560 − 48 − 42) / 446.
    expect(wide.anchor).toBeCloseTo(0.401, 3);
  });

  test("the_cover_fits_the_height", () => {
    expect(wideLayout(1100, 500)!.cover.size).toBe(240);
  });

  test("the_cover_follows_the_width", () => {
    // 36.6% of the width; at 760 x 560 that (278) would leave 17% of the height empty, so it grows to 288.
    expect(wideLayout(960, 620)!.cover.size).toBe(351);
    expect(wideLayout(760, 560)!.cover).toEqual({ x: 42, y: 76, size: 288 });
  });

  test("a_narrow_side_by_side_keeps_the_drawings_margins", () => {
    // lote3-outras-telas.png, 700 x 560: 36 px at the left and between the cover and the lyrics.
    const wide = wideLayout(700, 560)!;
    expect(wide.cover.x).toBe(36);
    expect(wide.lyrics.x - (wide.cover.x + wide.cover.size)).toBe(36);
    // The narrowest one: a cover, and the lyrics' room for a line.
    const least = wideLayout(640, 560)!;
    expect(least.cover.size).toBeGreaterThanOrEqual(WIDE_MIN_COVER);
    expect(least.lyrics.width).toBeGreaterThanOrEqual(260);
  });

  test("no_empty_band_is_over_a_tenth_of_the_window", () => {
    expect(STACK_META).toBe(119);
    const drawn = new Set<string>();
    for (let width = 640; width <= 1920; width += 10) {
      for (let height = 240; height <= 1200; height += 10) {
        const wide = wideLayout(width, height);
        if (wide === null) continue;
        drawn.add(`${width}x${height}`);
        const label = `${width}x${height}`;
        const above = wide.cover.y - TOP_BAR.height;
        const below = height - (wide.meta.y + STACK_META * wide.meta.scale);
        // A pixel of rounding.
        expect(above, label).toBeLessThanOrEqual(WIDE_BAND_MAX * height + 1);
        expect(below, label).toBeLessThanOrEqual(WIDE_BAND_MAX * height + 1);
        expect(above, label).toBeGreaterThanOrEqual(0);
        expect(below, label).toBeGreaterThanOrEqual(0);
        expect(wide.meta.scale, label).toBeLessThanOrEqual(1.25);
        expect(wide.lyrics.width, label).toBeGreaterThanOrEqual(240);
      }
    }
    // The windows people have are side by side; one much taller than its width is the column.
    for (const size of ["640x560", "700x560", "820x560", "1280x800", "1440x900", "1920x1080"]) expect(drawn.has(size), size).toBe(true);
    expect(wideLayout(700, 900)).toBeNull();
  });

  test("a_wide_window_too_short_for_the_cover_uses_the_column", () => {
    expect(WIDE_MIN_COVER).toBe(96);
    expect(wideLayout(820, 240)).toBeNull();
    expect(wideLayout(820, 355)).toBeNull();
    const least = wideLayout(820, 356)!;
    // The least cover, and what the height leaves beyond it.
    expect(least.cover.size).toBe(115);
    expect(least.anchor).toBeGreaterThanOrEqual(0);
    expect(least.anchor).toBeLessThanOrEqual(1);
  });

  test("a_list_beside_the_cover_never_gets_under_288_px", () => {
    const at = (width: number, height: number) => {
      const wide = wideLayout(width, height)!;
      return { wide, list: wideList(wide.cover, wide.lyrics, width) };
    };
    for (let width = 640; width <= 1440; width += 10) {
      const { wide, list } = at(width, Math.round(width * 0.7));
      expect(list.width).toBeGreaterThanOrEqual(WIDE_LIST_MIN);
      expect(list.x).toBeGreaterThanOrEqual(wide.cover.x + wide.cover.size + 16);
      expect(list.x + list.width).toBeLessThanOrEqual(width - 14);
    }
    expect(at(640, 560).wide.lyrics.width).toBeLessThan(WIDE_LIST_MIN);
    // What is in the list, `SEARCH.fieldInsetX` from its side, starts where the lyrics do, and ends where they end.
    for (const [width, height] of [[640, 560], [820, 560], [1280, 800]]) {
      const { wide, list } = at(width, height);
      expect(list.x + SEARCH.fieldInsetX).toBe(wide.lyrics.x);
      expect(list.x + list.width).toBe(Math.max(wide.lyrics.x + wide.lyrics.width, list.x + WIDE_LIST_MIN));
    }
  });
});
