import { describe, expect, test } from "bun:test";
import { LYRICS, NEXT_SLACK, PILL, cutLines, fadeAlpha, lyricFade, openHead } from "../lib/look";
import { anchorScrollTop, middleAnchor } from "../lib/playingLayout";
import { SYNC_PILL_BAND } from "../lib/syncPill";
import {
  type Rect,
  BELOW_TYPE,
  BESIDE_BOTTOM,
  BESIDE_PILL_TOP,
  EMPTY_BAND_MAX,
  PLAYER_DEFAULT_SIZE,
  PLAYER_MIN_SIZE,
  STACK_HEIGHT,
  STRIP_GAP,
  STRIP_HEIGHT,
  VIDEO_INSET_MAX,
  WINDOW_RADIUS,
  belowMinHeight,
  besideHeight,
  besideTopEm,
  isBeside,
  lyricsAnchor,
  lyricsAnchorEdge,
  lyricsText,
  pillTopOf,
  playerLayout,
  videoFits,
} from "./layout";

/** Every window size of the mode, 480 × 423 to 1920 × 1200, with the edges named in the brief. */
function grid(): [number, number][] {
  const sizes: [number, number][] = [
    [480, 423],
    [759, 423],
    [760, 423],
    [480, 536],
    [800, 536],
    [799, 536],
    [1920, 536],
    [1920, 1200],
    [480, 1200],
    [1100, 600],
    [520, 700],
    [960, 600],
  ];
  for (let width = 480; width <= 1920; width += 40) {
    for (let height = 423; height <= 1200; height += 37) sizes.push([width, height]);
    // The fitted window at this width, beside and below.
    if (width >= 760) sizes.push([width, besideHeight(width)]);
    sizes.push([width, belowMinHeight(width)]);
  }
  return sizes;
}

const disjoint = (a: Rect, b: Rect) =>
  a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;

const inside = (r: Rect, width: number, height: number) => r.x >= 0 && r.y >= 0 && r.x + r.width <= width && r.y + r.height <= height;

const contains = (outer: Rect, r: Rect) =>
  r.x >= outer.x && r.y >= outer.y && r.x + r.width <= outer.x + outer.width && r.y + r.height <= outer.y + outer.height;

/** What the bands share with the video and the strip: the video's column, beside to the window's bottom and below to the strip's foot. */
function column(width: number, height: number): Rect {
  const { mode, strip, panel } = playerLayout(width, height);
  return mode === "beside" ? { x: 0, y: 48, width: panel.x, height: height - 48 } : { x: 0, y: 48, width, height: strip.y + strip.height - 48 };
}

/** The empty px above the content and below it, in the video's column. */
function leftover(width: number, height: number): { above: number; below: number } {
  const { video, strip } = playerLayout(width, height);
  return { above: video.y - 48, below: height - (strip.y + strip.height) };
}

describe("player layout", () => {
  test("the_numbers", () => {
    expect(STRIP_HEIGHT).toBe(72);
    expect(STRIP_GAP).toEqual({ beside: 13, below: 8, stack: 16 });
    expect(STACK_HEIGHT).toBe(119);
    expect(VIDEO_INSET_MAX).toBe(16);
    expect(BESIDE_BOTTOM).toBe(20);
    expect(EMPTY_BAND_MAX).toBe(0.1);
    expect(PLAYER_MIN_SIZE).toEqual({ width: 480, height: 423 });
    expect(PLAYER_DEFAULT_SIZE).toEqual({ width: 960, height: 480 });
  });

  test("beside_the_window_hugs_the_content", () => {
    // Bar 48, video 327, gap 13, strip 72, bottom 20 (spec 10.1; lote 3, A).
    expect(besideHeight(960)).toBe(480);
    const layout = playerLayout(960, 480);
    expect(layout).toMatchObject({
      mode: "beside",
      header: { x: 0, y: 0, width: 960, height: 48 },
      video: { x: 16, y: 48, width: 582, height: 327 },
      strip: { x: 16, y: 375, width: 582, height: 85 },
      stripShape: "row",
      scale: 1,
      stripGap: 13,
      // The lyrics use the whole height, from the bar to the window's bottom.
      panel: { x: 614, y: 48, width: 346, height: 432 },
    });
    expect(layout.bands).toEqual([
      { x: 0, y: 460, width: 614, height: 20 },
      { x: 0, y: 48, width: 16, height: 412 },
      { x: 598, y: 48, width: 16, height: 412 },
    ]);
    expect(layout).not.toHaveProperty("backdrop");
  });

  test("below_the_least_height_gives_the_video_the_whole_width", () => {
    expect(belowMinHeight(480)).toBe(536);
    expect(belowMinHeight(520)).toBe(549);
    for (let width = 480; width < 760; width += 1) {
      const layout = playerLayout(width, belowMinHeight(width));
      const wide = width < 512 ? width : width - 32;
      expect({ width, mode: layout.mode, video: layout.video.width, panel: layout.panel.height }).toEqual({ width, mode: "below", video: wide, panel: 146 });
      // One px shorter, the height would hold the video narrower (or the panel under its 146 at the 270 px video).
      const shorter = playerLayout(width, belowMinHeight(width) - 1);
      expect({ width, less: shorter.video.width < wide || shorter.panel.height < 146 }).toEqual({ width, less: true });
    }
  });

  test("a_window_too_low_for_the_panel_keeps_the_480x270_video", () => {
    // Below, dragged shorter than `belowMinHeight` before the border is released: the panel gives first.
    expect(playerLayout(480, 423)).toMatchObject({ mode: "below", video: { x: 0, y: 48, width: 480, height: 270 }, panel: { y: 390, height: 33 } });
    expect(playerLayout(700, 480)).toMatchObject({ mode: "below", video: { width: 480, height: 270 }, panel: { height: 90 } });
  });

  test("beside_from_760_and_1_3_times_wider_than_tall", () => {
    expect(isBeside(760, 423)).toBe(true);
    expect(isBeside(759, 423)).toBe(false);
    expect(isBeside(1000, 769)).toBe(true);
    expect(isBeside(1000, 770)).toBe(false);
    // The panel gives way to 248 so the video keeps its 480, 16 px in.
    expect(playerLayout(760, 423)).toMatchObject({ mode: "beside", video: { x: 16, y: 48, width: 480, height: 270 }, panel: { x: 512, y: 48, width: 248, height: 375 } });
    // Over 1250 wide and almost 4:3, the whole layout below fits: it goes there, with nothing left over.
    expect(isBeside(1440, 1065)).toBe(true);
    expect(isBeside(1440, 1066)).toBe(false);
    expect(playerLayout(1440, 1080)).toMatchObject({ mode: "below", video: { x: 16, width: 1408 } });
  });

  test("a_window_that_cannot_change_puts_the_controls_under_the_progress", () => {
    // 960 × 600 (lote 3, B): the panel at 320, the video 608 × 342, the stack 135; 75 left, a third above.
    const layout = playerLayout(960, 600);
    expect(layout).toMatchObject({
      mode: "beside",
      video: { x: 16, y: 73, width: 608, height: 342 },
      strip: { x: 16, y: 415, width: 608, height: 135 },
      stripShape: "stack",
      scale: 1,
      stripGap: 16,
      panel: { x: 640, y: 48, width: 320, height: 552 },
    });
    expect(leftover(960, 600)).toEqual({ above: Math.floor(75 / 3), below: 50 });
    // 1440 × 900: the panel 432, the video 976 wide, the type and the controls 1.25 times.
    expect(playerLayout(1440, 900)).toMatchObject({ video: { width: 976, height: 549 }, stripShape: "stack", scale: 1.25, stripGap: 20, panel: { x: 1008, width: 432 } });
    // Between the fitted height and the stack's, the panel gives way and the video grows, in a row.
    expect(playerLayout(960, 495)).toMatchObject({ stripShape: "row", video: { y: 48, width: 608, height: 342 }, panel: { width: 320 } });
    // A stack only when all of it fits, with the 20 px under it: 342 + 135 + 20 = 497 under the bar.
    expect(playerLayout(960, 544).stripShape).toBe("row");
    expect(playerLayout(960, 545).stripShape).toBe("stack");
  });

  test("a_window_wider_than_its_height_gives_the_width_to_the_panel", () => {
    // 1920 × 600: the height bounds the video (447 tall over the strip and the 20 px), 795 wide, 16 px in;
    // the panel takes the rest, so no band is left on either side of the video.
    expect(playerLayout(1920, 600)).toMatchObject({ mode: "beside", video: { x: 16, y: 48, width: 795, height: 447 }, strip: { y: 495, height: 85 }, panel: { x: 827, width: 1093 } });
  });

  test("no_empty_band_at_the_fitted_size_at_any_width", () => {
    for (let width = 480; width <= 1920; width += 8) {
      if (width >= 760) {
        const height = besideHeight(width);
        const { mode, video } = playerLayout(width, height);
        expect({ width, mode, x: video.x, ...leftover(width, height) }).toEqual({ width, mode: "beside", x: 16, above: 0, below: 20 });
      }
      const height = belowMinHeight(width);
      const { mode, video } = playerLayout(width, height);
      if (mode === "beside") throw new Error(`${width}x${height} is beside`);
      expect({ width, y: video.y, left: video.x <= 16, right: width - video.x - video.width <= 16 }).toEqual({ width, y: 48, left: true, right: true });
    }
  });

  test("no_empty_band_over_a_tenth_of_the_height_at_any_size", () => {
    // Every window beside the video at or over its fitted height (a window that cannot change), and the
    // sizes named in the spec; and every one below from `belowMinHeight`: at most 16 px on each side.
    const sizes: [number, number][] = [[960, 600], [1280, 720], [1280, 800], [1440, 900], [1920, 1080], [1024, 768], [2560, 1440]];
    for (let width = 760; width <= 1920; width += 4) for (let height = besideHeight(width); isBeside(width, height); height += 1) sizes.push([width, height]);
    const over: string[] = [];
    for (const [width, height] of sizes) {
      const { above, below } = leftover(width, height);
      if (above > height * EMPTY_BAND_MAX || below > height * EMPTY_BAND_MAX) over.push(`${width}x${height} ${above}/${below}`);
      const { video, panel } = playerLayout(width, height);
      if (video.x !== 16 || panel.x - video.x - video.width !== 16) over.push(`${width}x${height} sides`);
    }
    for (let width = 480; width <= 1920; width += 4) {
      for (let height = belowMinHeight(width); height <= 1400; height += 10) {
        const { video, mode } = playerLayout(width, height);
        if (mode === "beside" || video.x > 16 || width - video.x - video.width > 16) over.push(`${width}x${height} below ${video.x}`);
      }
    }
    expect(over).toEqual([]);
  });

  test("below_at_520x700", () => {
    const layout = playerLayout(520, 700);
    expect(layout.mode).toBe("below");
    expect(layout.header).toEqual({ x: 0, y: 0, width: 520, height: 48 });
    expect(layout.video).toEqual({ x: 16, y: 48, width: 488, height: 275 });
    // The strip's 72 px under its 8 px gap: the title 14.8 px under the video, as drawn below it.
    expect(layout.strip).toEqual({ x: 16, y: 323, width: 488, height: 80 });
    expect(layout.stripGap).toBe(8);
    expect(layout.panel).toEqual({ x: 0, y: 403, width: 520, height: 297 });
    expect(layout.bands).toEqual([
      { x: 0, y: 48, width: 16, height: 355 },
      { x: 504, y: 48, width: 16, height: 355 },
    ]);
  });

  test("the_minimum_window_keeps_the_480x270_video", () => {
    const layout = playerLayout(480, 536);
    expect(layout.mode).toBe("below");
    expect(layout.video).toEqual({ x: 0, y: 48, width: 480, height: 270 });
    // No room for the strip's gap: the video's 270 and the panel's 146 come first.
    expect(layout.strip).toEqual({ x: 0, y: 318, width: 480, height: 72 });
    expect(layout.stripGap).toBe(0);
    expect(layout.panel).toEqual({ x: 0, y: 390, width: 480, height: 146 });
    expect(layout.bands).toEqual([]);
  });

  test("the_strip_gap_is_what_the_height_leaves_below_and_whole_beside", () => {
    // Below, the gap grows a pixel a pixel over 536 tall, up to its 8, and the panel never goes under 146.
    for (const [height, gap] of [[536, 0], [537, 1], [543, 7], [544, 8], [600, 8]] as const) {
      const layout = playerLayout(480, height);
      expect({ height, gap: layout.stripGap, video: layout.video.height, panel: layout.panel.height >= 146 }).toEqual({ height, gap, video: 270, panel: true });
    }
    // Beside, the 13 in a row and the stack's 16 at its scale, at every size of the mode.
    for (const [width, height] of grid()) {
      const layout = playerLayout(width, height);
      const gap = layout.stripShape === "row" ? STRIP_GAP.beside : Math.round(STRIP_GAP.stack * layout.scale);
      // The stack's takes the last px of a window at almost 4:3 (`besideParts`), never more than 12.
      const more = layout.stripShape === "row" ? 0 : 12;
      if (layout.mode === "beside") expect({ size: [width, height], ok: layout.stripGap >= gap && layout.stripGap <= gap + more }).toEqual({ size: [width, height], ok: true });
      expect({ size: [width, height], ok: layout.scale >= 1 && layout.scale <= 1.25 && (layout.stripShape === "stack" || layout.scale === 1) }).toEqual({ size: [width, height], ok: true });
    }
  });

  test("the_panel_width_beside", () => {
    // At the fitted height: clamp(round(width × 0.36), 320, 440), never more than leaves 480 + 2 × 16.
    for (const [width, panel] of [[760, 248], [800, 288], [810, 298], [832, 320], [960, 346], [1100, 396], [1920, 440]] as const) {
      expect({ width, panel: playerLayout(width, besideHeight(width)).panel.width }).toEqual({ width, panel });
    }
    // The drawing's "janela média" (lote 3): 760 to 832 wide, one height.
    expect(besideHeight(760)).toBe(423);
    expect(besideHeight(832)).toBe(423);
  });

  test("video_never_smaller_than_480x270", () => {
    for (const [width, height] of grid()) {
      const { video } = playerLayout(width, height);
      expect({ size: [width, height], ok: video.width >= 480 && video.height >= 270 }).toEqual({ size: [width, height], ok: true });
    }
  });

  test("the_panel_never_overlaps_the_video", () => {
    for (const [width, height] of grid()) {
      const { header, video, strip, panel } = playerLayout(width, height);
      for (const [a, b] of [
        [video, panel],
        [video, header],
        [panel, header],
        [strip, panel],
        [strip, header],
      ] as const) {
        expect({ size: [width, height], a, b, disjoint: disjoint(a, b) }).toEqual({ size: [width, height], a, b, disjoint: true });
      }
      for (const r of [header, video, strip, panel]) {
        expect(Number.isInteger(r.x) && Number.isInteger(r.y) && Number.isInteger(r.width) && Number.isInteger(r.height)).toBe(true);
        expect(inside(r, width, height)).toBe(true);
      }
    }
  });

  test("the_title_and_transport_never_overlap_the_video", () => {
    for (const [width, height] of grid()) {
      const { video, strip } = playerLayout(width, height);
      expect({ size: [width, height], video, strip, disjoint: disjoint(video, strip) }).toEqual({ size: [width, height], video, strip, disjoint: true });
      // Right under the video, as wide as it: its 72 px, or the stack at its scale, under its gap.
      const { stripGap, stripShape, scale } = playerLayout(width, height);
      const block = stripShape === "row" ? STRIP_HEIGHT : Math.ceil(STACK_HEIGHT * scale);
      expect(strip).toEqual({ x: video.x, y: video.y + video.height, width: video.width, height: block + stripGap });
    }
  });

  test("the_video_never_reaches_a_rounded_corner", () => {
    for (const [width, height] of grid()) {
      const { video } = playerLayout(width, height);
      expect({ size: [width, height], clear: video.y >= WINDOW_RADIUS && video.y + video.height <= height - WINDOW_RADIUS }).toEqual({ size: [width, height], clear: true });
    }
  });

  test("the_bands_drag_and_never_hold_the_video_or_a_control", () => {
    const area = (r: Rect) => r.width * r.height;
    for (const [width, height] of grid()) {
      const { header, video, strip, panel, bands } = playerLayout(width, height);
      const col = column(width, height);
      for (const band of bands) {
        // Clear of the video, the bar, the strip (the controls) and the panel; inside the area they share.
        const clear = [video, header, strip, panel].every((r) => disjoint(band, r));
        expect({ size: [width, height], band, clear, inColumn: contains(col, band) }).toEqual({ size: [width, height], band, clear: true, inColumn: true });
      }
      // Together with the video and the strip they are the whole column: no gap left.
      // The area sum counts that only if every piece is inside the area and disjoint from every other, so
      // say both.
      const own = [video, strip];
      expect({ size: [width, height], inColumn: own.map((r) => contains(col, r)) }).toEqual({ size: [width, height], inColumn: own.map(() => true) });
      const pieces = [...own, ...bands];
      for (let i = 0; i < pieces.length; i += 1) {
        for (let j = i + 1; j < pieces.length; j += 1) {
          expect({ size: [width, height], a: pieces[i], b: pieces[j], disjoint: disjoint(pieces[i], pieces[j]) }).toEqual({ size: [width, height], a: pieces[i], b: pieces[j], disjoint: true });
        }
      }
      const covered = pieces.reduce((sum, r) => sum + area(r), 0);
      expect({ size: [width, height], covered }).toEqual({ size: [width, height], covered: area(col) });
    }
  });

  test("beside_the_current_line_rests_two_lines_under_the_pill", () => {
    // Its top from the window's top, against the drawings (lote 3): 182 at 960 × 480, 207 at 799 × 423, 231 at
    // 960 × 600, 369 at 1440 × 900. Two one-row lines and their gaps are 3.46 em: they always fit above it.
    const fromTop = (width: number, height: number) => {
      const layout = playerLayout(width, height);
      const scroller = layout.panel.height - SYNC_PILL_BAND;
      expect(lyricsAnchorEdge(layout)).toBe("top");
      return layout.panel.y + SYNC_PILL_BAND + lyricsAnchor(layout) * scroller;
    };
    for (const [width, height, drawn, off] of [[960, 480, 182, 14], [799, 423, 207, 14], [960, 600, 231, 14], [1440, 900, 369, 30]] as const) {
      expect({ width, near: Math.abs(fromTop(width, height) - drawn) <= off, at: fromTop(width, height) }).toMatchObject({ width, near: true });
    }
    for (const [width, height] of grid()) {
      const layout = playerLayout(width, height);
      if (layout.mode !== "beside") continue;
      const above = lyricsAnchor(layout) * (layout.panel.height - SYNC_PILL_BAND);
      expect({ size: [width, height], two: above >= besideTopEm(layout.panel.width) * lyricsText(layout).fontPx - 0.01 }).toEqual({ size: [width, height], two: true });
    }
    // The narrow panel's lines wrap: a one-row line and a two-row one with their gaps fit at 799, two on two at 760.
    expect(besideTopEm(playerLayout(960, 480).panel.width)).toBe(3.5);
    expect(besideTopEm(playerLayout(799, 423).panel.width)).toBeGreaterThanOrEqual(3 * LYRICS.lineHeight + 2 * LYRICS.gapEm);
    expect(besideTopEm(playerLayout(760, 423).panel.width)).toBeGreaterThanOrEqual(4 * LYRICS.lineHeight + 2 * LYRICS.gapEm);
    // Below, the panel is under the video: the current line's middle rests mid-panel, as in the column.
    expect(lyricsAnchor(playerLayout(520, 700))).toBe(0.5);
    expect(lyricsAnchor(playerLayout(480, 536))).toBe(0.5);
    expect(lyricsAnchorEdge(playerLayout(520, 700))).toBe("middle");
    for (const [width, height] of grid()) {
      const anchor = lyricsAnchor(playerLayout(width, height));
      expect({ size: [width, height], ok: anchor >= 0 && anchor <= 1 }).toEqual({ size: [width, height], ok: true });
    }
  });

  test("a window still on its way to the mode's size gives no negative box", () => {
    for (const [width, height] of [
      [320, 54],
      [600, 70],
      [0, 0],
    ]) {
      const { header, video, strip, panel, bands } = playerLayout(width, height);
      for (const r of [header, video, strip, panel, ...bands]) {
        expect(r.width >= 0 && r.height >= 0).toBe(true);
      }
    }
  });

  test("the_player_loads_only_once_the_video_fits", () => {
    expect(videoFits(playerLayout(0, 0).video)).toBe(false);
    expect(videoFits(playerLayout(320, 54).video)).toBe(false);
    expect(videoFits(playerLayout(480, 380).video)).toBe(false);
    expect(videoFits({ x: 0, y: 0, width: 480, height: 269 })).toBe(false);
    expect(videoFits({ x: 0, y: 0, width: 479, height: 270 })).toBe(false);
    expect(videoFits(playerLayout(PLAYER_MIN_SIZE.width, PLAYER_MIN_SIZE.height).video)).toBe(true);
    expect(videoFits(playerLayout(960, 480).video)).toBe(true);
  });

  test("below_the_lyrics_start_where_the_strip_text_does", () => {
    // 520 x 700: the strip's text at x 16 (the strip's own), and the lyrics too, on both sides; the type
    // from the window's 520, as before.
    expect(lyricsText(playerLayout(520, 700))).toEqual({ padX: 16, fontPx: 24 });
    // 480 x 536: the strip from x 0 pads its text to 16; the lyrics match it (the strip's `text`). The type
    // gives way to the 146 px panel.
    expect(lyricsText(playerLayout(480, 536))).toEqual({ padX: 16, fontPx: 22.127659574468083 });
    // 750 x 580, shorter than its 689: the video (and the strip) start at x 103; the lyrics take that column,
    // but the type still comes from the window's 750 (R16), as the panel is the window's width below.
    const short = playerLayout(750, 580);
    expect(short.strip.x).toBe(103);
    expect(short.panel.width).toBe(750);
    expect(lyricsText(short).padX).toBe(103);
    // Tall enough, the type is the window's 750 alone.
    expect(lyricsText(playerLayout(750, 800)).fontPx).toBeCloseTo((24 * 750) / 520, 6);
    // Beside: 16 px into the panel; the type 28 at the drawing's 960 × 480 (a 346 px panel), and in
    // proportion to the panel's width on either side of it, never under 24; in the stack, 28 at ~320.
    expect(lyricsText(playerLayout(960, 480))).toEqual({ padX: LYRICS.youtubePadX, fontPx: 28 });
    expect(lyricsText(playerLayout(1100, besideHeight(1100))).fontPx).toBeCloseTo((28 * 396) / 346, 6);
    expect(lyricsText(playerLayout(760, 423)).fontPx).toBe(24);
    expect(lyricsText(playerLayout(960, 600)).fontPx).toBeCloseTo((28 * 320) / 324, 6);
    expect(lyricsText(playerLayout(1440, 900)).fontPx).toBeCloseTo((28 * 432) / 324, 6);
  });

  test("beside_the_pill_sits_as_drawn_inside_its_band", () => {
    // Beside: 15 px under the bar (the drawing's box at 63 to 89), still inside the 42 px band.
    expect(pillTopOf(playerLayout(900, 600))).toBe(BESIDE_PILL_TOP);
    expect(BESIDE_PILL_TOP + PILL.height).toBeLessThanOrEqual(SYNC_PILL_BAND);
    // Below: where the regular window has it.
    expect(pillTopOf(playerLayout(520, 700))).toBe(PILL.top);
  });

  test("beside_the_lyrics_start_32_px_from_the_video", () => {
    // The video's 16 px band and the lyrics' 16 px inset: 32 to their box, 33 to their ink, the drawing's
    // (lote 2, frame 5), at 1100 and at the narrowest beside windows alike, wherever the width holds the video.
    for (const [width, height] of [[760, 423], [800, 536], [810, 536], [960, 480], [960, 600], [1100, 531], [1440, 900], [1920, 600]] as const) {
      const layout = playerLayout(width, height);
      const gap = layout.panel.x + lyricsText(layout).padX - (layout.video.x + layout.video.width);
      expect({ size: [width, height], gap }).toEqual({ size: [width, height], gap: 32 });
    }
  });

  test("the_strip_text_and_the_video_never_miss_by_1_to_15_px", () => {
    // Either the strip's text shares the video's edge, or the video starts at x 0 and the text keeps its
    // 16 px from the window's side; never a video 1 to 15 px in.
    // Every width from the minimum to 1000 at heights from the minimum to 700, and the edges named.
    const sizes: [number, number][] = [];
    for (let width = 480; width <= 1000; width += 1) for (let height = 423; height <= 700; height += 4) sizes.push([width, height]);
    for (const width of [480, 481, 495, 511, 512, 513, 799, 800, 801, 815, 830, 831, 832, 890]) for (const height of [536, 537, 545, 553, 560, 600]) sizes.push([width, height]);
    for (const [width, height] of [...sizes, ...grid()]) {
      const layout = playerLayout(width, height);
      const { video, strip, text } = layout;
      const right = video.x + video.width;
      const left = video.x === 0 ? VIDEO_INSET_MAX : video.x;
      const end = right === width ? width - VIDEO_INSET_MAX : right;
      const at = { size: [width, height], mode: layout.mode, video: [video.x, right] };
      // The video is at x 0 or at least 16 in: never 1 to 15. Beside, always 16 in, as drawn.
      expect({ ...at, x: video.x === 0 || video.x >= VIDEO_INSET_MAX }).toEqual({ ...at, x: true });
      if (layout.mode === "beside") expect({ ...at, inset: video.x >= VIDEO_INSET_MAX }).toEqual({ ...at, inset: true });
      expect({ ...at, text }).toEqual({ ...at, text: { left, right: end } });
      // The text is inside the strip, which is the video's width.
      expect({ ...at, inside: text.left >= strip.x && text.right <= strip.x + strip.width }).toEqual({ ...at, inside: true });
      // Below, the lyrics start where the text does (and the type, from the window, is unchanged).
      if (layout.mode === "below") expect({ ...at, padX: lyricsText(layout).padX }).toEqual({ ...at, padX: text.left });
    }
  });

  test("the_video_is_in_16_px_or_spans_its_column", () => {
    // The minimum: the 480 video from x 0, the text at 16.
    expect(playerLayout(480, 536)).toMatchObject({ mode: "below", video: { x: 0, width: 480 }, text: { left: 16, right: 464 } });
    // 512 wide, below: room for 16 on each side of 480.
    expect(playerLayout(512, 600)).toMatchObject({ mode: "below", video: { x: 16, width: 480 }, text: { left: 16, right: 496 } });
    // 500 wide and tall enough: the video spans the window, the text keeps 16.
    expect(playerLayout(500, 700)).toMatchObject({ mode: "below", video: { x: 0, width: 500 }, text: { left: 16, right: 484 } });
    // 482 to 511 by 536 to 560: the height holds the video (480 × 270 at 536, 508 × 286 at 560, the strip's
    // gap and the 146 px panel under it), with no room for 16 on each side: it goes to x 0; the text keeps 16
    // from the window and ends at the video's right edge, and so do the lyrics.
    expect(playerLayout(500, 536)).toMatchObject({ mode: "below", video: { x: 0, width: 480 }, text: { left: 16, right: 480 } });
    expect(lyricsText(playerLayout(500, 536)).padX).toBe(16);
    expect(playerLayout(511, 560)).toMatchObject({ mode: "below", video: { x: 0, width: 508 }, text: { left: 16, right: 508 } });
    expect(playerLayout(482, 536)).toMatchObject({ mode: "below", video: { x: 0, width: 480 }, text: { left: 16, right: 480 } });
    // Beside at every width: up to 832 the panel gives way (248 at 760) so the area is 512, and the video is
    // 16 px in with the text on its edges, as drawn.
    for (const width of [760, 800, 830, 832]) {
      expect(playerLayout(width, 423)).toMatchObject({ mode: "beside", video: { x: 16, width: 480 }, text: { left: 16, right: 496 } });
    }
  });

  test("below_the_line_before_and_the_next_fit_with_the_current_one", () => {
    // The current line's middle mid-scroller: over it and under it, half its row, a gap and a whole row.
    for (let width = 480; width < 760; width += 1) {
      for (const height of [belowMinHeight(width), belowMinHeight(width) + 40, belowMinHeight(width) + 200]) {
        const layout = playerLayout(width, height);
        const { fontPx } = lyricsText(layout);
        const half = (layout.panel.height - SYNC_PILL_BAND) / 2;
        expect({ width, height, fits: (LYRICS.lineHeight * 1.5 + LYRICS.gapEm) * fontPx <= half }).toEqual({ width, height, fits: true });
        expect(fontPx).toBeGreaterThanOrEqual(BELOW_TYPE.minPx);
      }
    }
    // Dragged shorter than it fits, the type stops at its least.
    expect(lyricsText(playerLayout(480, 423)).fontPx).toBe(BELOW_TYPE.minPx);
  });

  /** The top fade over `lines` (the tenth is the line above, the next one current), as `LyricLines` asks for it. */
  const headOf = (lines: { top: number; height: number }[][], view: { top: number; height: number }, box: number) => {
    const across = lines
      .flatMap((rows, index) => (index === 10 ? [] : rows.map((row) => ({ inside: row.top + row.height - view.top, top: row.top, index }))))
      .filter(({ top, inside }) => top < view.top - 0.5 && inside > 0.5)
      .reduce((most, one) => (one.inside > most.inside ? one : most), { inside: 0, top: 0, index: -1 });
    const above = lines[9].find((row) => row.top >= view.top - 0.5);
    const { length, shape } = openHead({ crossing: across.inside, melts: across.index === 9 ? box : 0, above: above ? above.top - view.top : Infinity, current: lines[10][0].top - view.top }, box, view.height);
    return { across, above, alpha: (y: number) => fadeAlpha(y - view.top, length, shape) };
  };

  test("the_line_above_shows_its_rows_that_fit_and_beside_never_vanishes", () => {
    // The scroller as the follow leaves it, the current line (one row) at the anchor, the line above on one,
    // two and three rows, as `LyricLines` reads it (`headOf`): only the mask ends it at the top.
    for (const [width, height] of grid()) {
      const layout = playerLayout(width, height);
      // Below, a window dragged under `belowMinHeight` has less than the panel's 146 until it is released.
      if (layout.panel.height < 146) continue;
      const { fontPx } = lyricsText(layout);
      const anchor = lyricsAnchor(layout);
      const edge = lyricsAnchorEdge(layout);
      const H = layout.panel.height - SYNC_PILL_BAND;
      const box = fontPx * 1.18;
      const gap = fontPx * 0.55;
      const fade = lyricFade(fontPx, H, middleAnchor(anchor, edge, fontPx, H));
      for (const rows of [1, 2, 3]) {
        // Lines 0..20, the current one (10) on one row, the one above it (9) on `rows` rows.
        const lines: { top: number; height: number }[][] = [];
        let top = Math.round(anchor * H) + gap;
        for (let i = 0; i < 21; i++) {
          const count = i === 9 ? rows : 1;
          lines.push(Array.from({ length: count }, (_, k) => ({ top: top + k * box, height: box })));
          top += count * box + gap;
        }
        const [current] = lines[10];
        const scroll = anchorScrollTop({ offsetTop: current.top, offsetHeight: current.height }, anchor, H, fade.top, edge);
        const view = { top: scroll, height: H };
        const label = `${width}x${height} ${layout.mode} above on ${rows}`;
        const { across, above, alpha } = headOf(lines, view, box);
        // 3.5 em leaves room for two rows and their gaps: the line above always shows its last row.
        if (layout.mode === "beside") expect(above, label).toBeDefined();
        // What crosses the top is not drawn, and the current line never melts.
        if (across.index >= 0) expect(alpha(view.top + across.inside), label).toBe(0);
        expect(alpha(current.top), label).toBe(1);
        if (above === undefined) continue;
        // It fits: whole. Its own row crosses the top: the next one melts, over no more than its height.
        if (across.index !== 9) expect(alpha(above.top + NEXT_SLACK), label).toBe(1);
        else expect(alpha(above.top + above.height), label).toBeGreaterThan(0.9);
      }
    }
  });

  test("no_neighbour_of_a_one_row_current_line_is_ever_cut_hard", () => {
    // The scroller as the follow leaves it: one-row lines (and, a harder case, neighbours on two rows),
    // the current one at the anchor; the lines `cutLines` hides are gone. Whatever else crosses an edge
    // shows only inside the fade's clear zone, and the current line is never masked.
    for (const [width, height] of grid()) {
      const layout = playerLayout(width, height);
      // Below, a window dragged under `belowMinHeight` has less than the panel's 146 until it is released.
      if (layout.panel.height < 146) continue;
      const { fontPx } = lyricsText(layout);
      const anchor = lyricsAnchor(layout);
      const edge = lyricsAnchorEdge(layout);
      const H = layout.panel.height - SYNC_PILL_BAND;
      const box = fontPx * 1.18;
      const gap = fontPx * 0.55;
      for (const pattern of [[1], [2, 1]]) {
        // Each line as its rows; the current one (index 10) on one row.
        const lines: { top: number; height: number }[][] = [];
        let top = Math.round(anchor * H) + gap;
        for (let i = 0; i < 21; i++) {
          const count = i === 10 ? 1 : pattern[i % pattern.length];
          lines.push(Array.from({ length: count }, (_, k) => ({ top: top + k * box, height: box })));
          top += count * box + gap;
        }
        const fade = lyricFade(fontPx, H, middleAnchor(anchor, edge, fontPx, H));
        const [current] = lines[10];
        const scroll = anchorScrollTop({ offsetTop: current.top, offsetHeight: current.height }, anchor, H, fade.top, edge);
        const view = { top: scroll, height: H };
        const hidden = new Set(cutLines(lines, view, fade, 10));
        const label = `${width}x${height} ${pattern.join("/")}`;
        expect(hidden.has(10), label).toBe(false);
        const { alpha } = headOf(lines, view, box);
        expect(alpha(current.top), label).toBe(1);
        expect(fadeAlpha(scroll + H - (current.top + current.height), fade.bottom, fade), label).toBe(1);
        // Each row across an edge by more than half a pixel (less is the line box's empty top or foot, no
        // ink), as the gallery's `hardCuts` judges it: what shows is all inside the clear zone.
        lines.forEach((rows, index) => {
          if (hidden.has(index)) return;
          for (const row of rows) {
            const end = row.top + row.height;
            if (row.top < scroll - 0.5 && end > scroll + 0.5) expect(alpha(end), `${label} #${index} top`).toBe(0);
            if (row.top < scroll + H - 0.5 && end > scroll + H + 0.5) expect(fadeAlpha(scroll + H - row.top, fade.bottom, fade), `${label} #${index} bottom`).toBe(0);
          }
        });
      }
    }
  });
});
