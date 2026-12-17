import { describe, expect, test } from "bun:test";
import { LYRICS, NEXT_SLACK, PILL, cutLines, fadeAlpha, lineAbove, lyricFade } from "../lib/look";
import { anchorScrollTop, middleAnchor } from "../lib/playingLayout";
import { SYNC_PILL_BAND } from "../lib/syncPill";
import {
  type Rect,
  BESIDE_PILL_TOP,
  BESIDE_TOP_EM,
  PLAYER_MIN_SIZE,
  STRIP_GAP,
  STRIP_HEIGHT,
  VIDEO_INSET_MAX,
  WINDOW_RADIUS,
  lyricsAnchor,
  lyricsAnchorEdge,
  lyricsText,
  pillTopOf,
  playerLayout,
  videoFits,
} from "./layout";

/** Every window size of the mode, 480 × 536 to 1920 × 1200, with the edges named in the brief. */
function grid(): [number, number][] {
  const sizes: [number, number][] = [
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
    for (let height = 536; height <= 1200; height += 40) sizes.push([width, height]);
  }
  return sizes;
}

const disjoint = (a: Rect, b: Rect) =>
  a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;

const inside = (r: Rect, width: number, height: number) => r.x >= 0 && r.y >= 0 && r.x + r.width <= width && r.y + r.height <= height;

const contains = (outer: Rect, r: Rect) =>
  r.x >= outer.x && r.y >= outer.y && r.x + r.width <= outer.x + outer.width && r.y + r.height <= outer.y + outer.height;

/** What the bands share with the video and the strip: the window under the bar (beside, the panel too), or the video's column down to the strip's foot (below). */
function column(width: number, height: number): Rect {
  const { mode, strip } = playerLayout(width, height);
  return mode === "beside" ? { x: 0, y: 48, width, height: height - 48 } : { x: 0, y: 48, width, height: strip.y + strip.height - 48 };
}

describe("player layout", () => {
  test("the_numbers", () => {
    expect(STRIP_HEIGHT).toBe(72);
    expect(STRIP_GAP).toEqual({ beside: 13, below: 8 });
    expect(VIDEO_INSET_MAX).toBe(16);
    expect(PLAYER_MIN_SIZE).toEqual({ width: 480, height: 536 });
  });

  test("beside_at_1100x600", () => {
    const layout = playerLayout(1100, 600);
    expect(layout.mode).toBe("beside");
    expect(layout.header).toEqual({ x: 0, y: 0, width: 1100, height: 48 });
    // The video, its strip and the panel beside them: 378 + 85 = 463 of the 552 under the bar, the 89 left
    // over 44 above and 45 below.
    expect(layout.video).toEqual({ x: 16, y: 92, width: 672, height: 378 });
    // The strip's 72 px under its 13 px gap (`STRIP_GAP`): the title 20.8 px under the video, as drawn.
    expect(layout.strip).toEqual({ x: 16, y: 470, width: 672, height: 85 });
    expect(layout.stripGap).toBe(13);
    expect(layout.panel).toEqual({ x: 704, y: 92, width: 396, height: 463 });
    expect(layout.bands).toEqual([
      { x: 0, y: 48, width: 1100, height: 44 },
      { x: 0, y: 555, width: 1100, height: 45 },
      { x: 0, y: 92, width: 16, height: 463 },
      { x: 688, y: 92, width: 16, height: 463 },
    ]);
    expect(layout).not.toHaveProperty("backdrop");
  });

  test("beside_the_composition_centres_in_the_height_under_the_bar", () => {
    // The owner's window (960 x 600, 2026-12-17): 327 + 85 = 412 of 552, the 140 left over 70 above and
    // 70 below; the Mac CI's (810 x 536): 270 + 85 = 355 of 488, 66 above and 67 below.
    expect(playerLayout(960, 600)).toMatchObject({
      video: { x: 16, y: 118, width: 582, height: 327 },
      strip: { x: 16, y: 445, width: 582, height: 85 },
      panel: { x: 614, y: 118, width: 346, height: 412 },
    });
    expect(playerLayout(810, 536)).toMatchObject({
      video: { x: 16, y: 114, width: 480, height: 270 },
      strip: { x: 16, y: 384, width: 480, height: 85 },
      panel: { x: 512, y: 114, width: 298, height: 355 },
    });
    for (const [width, height] of grid()) {
      const layout = playerLayout(width, height);
      if (layout.mode !== "beside") continue;
      const { video, strip, panel } = layout;
      const content = video.height + strip.height;
      const leftover = height - 48 - content;
      const above = video.y - 48;
      const below = height - (strip.y + strip.height);
      const at = { size: [width, height] };
      // Half the leftover above (rounded down), the rest below; the panel in the same band, so the pill is
      // 15 px under the video's top and the lyrics end at the strip's foot.
      expect({ ...at, above, below, strip: strip.y }).toEqual({ ...at, above: Math.floor(leftover / 2), below: leftover - Math.floor(leftover / 2), strip: video.y + video.height });
      expect({ ...at, panel: [panel.y, panel.height] }).toEqual({ ...at, panel: [video.y, content] });
      expect({ ...at, pill: panel.y + pillTopOf(layout) - video.y }).toEqual({ ...at, pill: BESIDE_PILL_TOP });
    }
  });

  test("beside_a_window_no_taller_than_the_content_is_laid_out_as_before", () => {
    // 1920 x 600: the height bounds the 16:9 video (467 + 85 = 552, all of it): nothing left over, the video
    // right under the bar and the panel down to the window's bottom, as before the centring.
    const layout = playerLayout(1920, 600);
    expect(layout).toMatchObject({
      mode: "beside",
      video: { x: 16 + Math.floor((1480 - 32 - 830) / 2), y: 48, width: 830, height: 467 },
      strip: { y: 515, height: 85 },
      panel: { x: 1480, y: 48, width: 440, height: 552 },
    });
    expect(layout.bands.every((band) => band.y === 48 && band.height === 552)).toBe(true);
    // Below, nothing moves: the video under the bar, the panel under the strip.
    expect(playerLayout(520, 700)).toMatchObject({ video: { y: 48 }, panel: { y: 403, height: 297 } });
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
    // Beside, the 13 at every size of the mode.
    for (const [width, height] of grid()) {
      const layout = playerLayout(width, height);
      if (layout.mode === "beside") expect({ size: [width, height], gap: layout.stripGap }).toEqual({ size: [width, height], gap: STRIP_GAP.beside });
    }
  });

  test("the_panel_width_and_the_switch_to_beside", () => {
    // Panel width: clamp(round(width × 0.36), 320, 440), never more than leaves 480 + 2 × 16 to the video.
    expect(playerLayout(800, 536).panel.width).toBe(288);
    expect(playerLayout(810, 536).panel.width).toBe(298);
    expect(playerLayout(832, 536).panel.width).toBe(320);
    expect(playerLayout(1920, 536).panel.width).toBe(440);
    // At 800 × 536 the 512-wide area keeps the 16 px inset: the video is at its 480 × 270 minimum, centred
    // in the height with its strip (133 px left over, 66 above).
    expect(playerLayout(800, 536).video).toEqual({ x: 16, y: 114, width: 480, height: 270 });
    // Under 800 wide it is below even when wide; not 1.3 times wider than tall, below too.
    expect(playerLayout(799, 536).mode).toBe("below");
    expect(playerLayout(1000, 800).mode).toBe("below");
    // Below, the height limits the video: 480 × 270 centred in 799, a 146 px panel.
    const narrow = playerLayout(799, 536);
    expect(narrow.video).toEqual({ x: 159, y: 48, width: 480, height: 270 });
    expect(narrow.panel.height).toBe(146);
    // Beside, the height limits the video: 1920 × 536 leaves 403 tall (488 − 72 − 13), 716 wide, centred.
    const short = playerLayout(1920, 536);
    expect(short.video).toEqual({ x: 382, y: 48, width: 716, height: 403 });
    expect(short.strip).toEqual({ x: 382, y: 451, width: 716, height: 85 });
  });

  test("video_never_smaller_than_480x270", () => {
    for (const [width, height] of grid()) {
      const { video } = playerLayout(width, height);
      expect({ size: [width, height], ok: video.width >= 480 && video.height >= 270 }).toEqual({ size: [width, height], ok: true });
    }
  });

  test("the_video_sits_right_under_the_bar_below_and_centred_beside", () => {
    for (const [width, height] of grid()) {
      const { mode, header, video, strip } = playerLayout(width, height);
      const y = mode === "below" ? 48 : 48 + Math.floor((height - 48 - (video.height + strip.height)) / 2);
      expect({ size: [width, height], header, y: video.y }).toEqual({ size: [width, height], header: { x: 0, y: 0, width, height: 48 }, y });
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
      // Right under the video, as wide as it, its 72 px under its gap.
      const { stripGap } = playerLayout(width, height);
      expect(strip).toEqual({ x: video.x, y: video.y + video.height, width: video.width, height: STRIP_HEIGHT + stripGap });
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
      const { mode, header, video, strip, panel, bands } = playerLayout(width, height);
      const col = column(width, height);
      for (const band of bands) {
        // Clear of the video, the bar, the strip (the controls) and the panel; inside the area they share.
        const clear = [video, header, strip, panel].every((r) => disjoint(band, r));
        expect({ size: [width, height], band, clear, inColumn: contains(col, band) }).toEqual({ size: [width, height], band, clear: true, inColumn: true });
      }
      // Together with the video and the strip (and the panel, beside) they are the whole area: no gap left.
      // The area sum counts that only if every piece is inside the area and disjoint from every other, so
      // say both.
      const own = mode === "beside" ? [video, strip, panel] : [video, strip];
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

  test("beside_the_current_line_rests_one_line_under_the_pill", () => {
    // 900 × 600, the drawing's window: the panel is 324 wide, so the type is 28 px, and the current
    // line's top is 2.75 × 28 = 77 px under the scroller's top (the pill's 42 px band at the panel's top),
    // which is the panel's 391 (the video's 306 and the strip's 85) − 42 = 349 tall: the line above's caps
    // at 34.9 under it, as drawn.
    expect(lyricsText(playerLayout(900, 600)).fontPx).toBe(28);
    expect(playerLayout(900, 600).panel.height).toBe(391);
    expect(lyricsAnchor(playerLayout(900, 600))).toBeCloseTo((BESIDE_TOP_EM * 28) / 349, 6);
    expect(lyricsAnchorEdge(playerLayout(900, 600))).toBe("top");
    // The same em whatever the video's height and the window's width: one line above the current one.
    for (const [width, height] of [[810, 536], [960, 600], [1100, 600], [1600, 1100]]) {
      const layout = playerLayout(width, height);
      expect(lyricsAnchor(layout) * (layout.panel.height - 42)).toBeCloseTo(BESIDE_TOP_EM * lyricsText(layout).fontPx, 6);
    }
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
    expect(videoFits(playerLayout(480, 520).video)).toBe(false);
    expect(videoFits({ x: 0, y: 0, width: 480, height: 269 })).toBe(false);
    expect(videoFits({ x: 0, y: 0, width: 479, height: 270 })).toBe(false);
    expect(videoFits(playerLayout(PLAYER_MIN_SIZE.width, PLAYER_MIN_SIZE.height).video)).toBe(true);
    expect(videoFits(playerLayout(960, 600).video)).toBe(true);
  });

  test("below_the_lyrics_start_where_the_strip_text_does", () => {
    // 520 x 700: the strip's text at x 16 (the strip's own), and the lyrics too, on both sides; the type
    // from the window's 520, as before.
    expect(lyricsText(playerLayout(520, 700))).toEqual({ padX: 16, fontPx: 24 });
    // 480 x 536: the strip from x 0 pads its text to 16; the lyrics match it (the strip's `text`).
    expect(lyricsText(playerLayout(480, 536))).toEqual({ padX: 16, fontPx: 24 });
    // 799 x 536: the video (and the strip) start at x 159; the lyrics take that column, 481 px of text,
    // but the type still comes from the window's 799 (R16), as the panel is the window's width below.
    const short = playerLayout(799, 536);
    expect(short.strip.x).toBe(159);
    expect(short.panel.width).toBe(799);
    expect(lyricsText(short)).toEqual({ padX: 159, fontPx: (24 * 799) / 520 });
    // Beside: 16 px into the panel; the type 28 at the drawing's ~900 px window (a 324 px panel), and in
    // proportion to the panel's width on either side of it.
    expect(lyricsText(playerLayout(900, 600))).toEqual({ padX: LYRICS.youtubePadX, fontPx: 28 });
    expect(lyricsText(playerLayout(1100, 600)).fontPx).toBeCloseTo((28 * 396) / 324, 6);
    expect(lyricsText(playerLayout(810, 536)).fontPx).toBeCloseTo((28 * 298) / 324, 6);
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
    for (const [width, height] of [[800, 536], [810, 536], [830, 536], [960, 600], [1100, 600]] as const) {
      const layout = playerLayout(width, height);
      const gap = layout.panel.x + lyricsText(layout).padX - (layout.video.x + layout.video.width);
      expect({ size: [width, height], gap }).toEqual({ size: [width, height], gap: 32 });
    }
  });

  test("the_strip_text_and_the_video_never_miss_by_1_to_15_px", () => {
    // Either the strip's text shares the video's edge, or the video starts at x 0 and the text keeps its
    // 16 px from the window's side; never a video 1 to 15 px in.
    // Every width from the minimum to 1000 at heights from 536 (where the height limits the video
    // below) to 700, every 2 px, and the edges named: 480, 512, 800 and 830, beside, below and the minimum.
    const sizes: [number, number][] = [];
    for (let width = 480; width <= 1000; width += 1) for (let height = 536; height <= 700; height += 2) sizes.push([width, height]);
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
    // Beside at every width: at 800 and 830 the panel gives way (288 and 318) so the area is 512, and the
    // video is 16 px in with the text on its edges, as drawn; at 832 the panel is back at its 320.
    expect(playerLayout(800, 536)).toMatchObject({ mode: "beside", video: { x: 16, width: 480 }, text: { left: 16, right: 496 } });
    expect(playerLayout(830, 536)).toMatchObject({ mode: "beside", video: { x: 16, width: 480 }, text: { left: 16, right: 496 } });
    expect(playerLayout(832, 536)).toMatchObject({ mode: "beside", video: { x: 16, width: 480 }, text: { left: 16, right: 496 } });
  });

  test("the_line_above_shows_its_rows_that_fit_and_beside_never_vanishes", () => {
    // The scroller as the follow leaves it, the current line (one row) at the anchor, the line above on one,
    // two and three rows, as `LyricLines` reads it: `lineAbove` keeps its rows that start inside the
    // scroller (the others clipped), the top fade ends where they start, and `cutLines` gets the rows kept.
    for (const [width, height] of grid()) {
      const layout = playerLayout(width, height);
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
        const kept = lineAbove(lines[9], view, fade.top);
        if (layout.mode === "beside") {
          // 2.75 em leaves room for one row and the gap: the line above always shows its last row.
          expect(kept, label).not.toBe("gone");
        }
        if (kept === "gone") {
          expect(lines[9].every((row) => row.top < scroll - 0.5), label).toBe(true);
          continue;
        }
        const shown = lines[9].filter((row) => kept.cut === null || row.top >= kept.cut - 0.5);
        expect(shown.length, label).toBeGreaterThan(0);
        // Every row kept starts inside the scroller and is clear of the top fade (within `NEXT_SLACK`).
        for (const row of shown) {
          expect(row.top, label).toBeGreaterThanOrEqual(scroll - 0.5);
          expect(fadeAlpha(row.top - scroll + NEXT_SLACK, kept.top, fade), label).toBe(1);
        }
        // Every row clipped starts above it; and the line is never hidden by `cutLines` for them.
        for (const row of lines[9].filter((one) => !shown.includes(one))) expect(row.top, label).toBeLessThan(scroll - 0.5);
        const hidden = cutLines(lines.map((one, i) => (i === 9 ? shown : one)), view, { ...fade, top: kept.top }, 10);
        expect(hidden.includes(9), label).toBe(false);
      }
    }
  });

  test("no_neighbour_of_a_one_row_current_line_is_ever_cut_hard", () => {
    // The scroller as the follow leaves it: one-row lines (and, a harder case, neighbours on two rows),
    // the current one at the anchor; the lines `cutLines` hides are gone. Whatever else crosses an edge
    // shows only inside the fade's clear zone, and the current line is never masked.
    for (const [width, height] of grid()) {
      const layout = playerLayout(width, height);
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
        expect(fadeAlpha(current.top - scroll, fade.top, fade), label).toBe(1);
        expect(fadeAlpha(scroll + H - (current.top + current.height), fade.bottom, fade), label).toBe(1);
        // Each row across an edge by more than half a pixel (less is the line box's empty top or foot, no
        // ink), as the gallery's `hardCuts` judges it: what shows is all inside the clear zone.
        lines.forEach((rows, index) => {
          if (hidden.has(index)) return;
          for (const row of rows) {
            const end = row.top + row.height;
            if (row.top < scroll - 0.5 && end > scroll + 0.5) expect(fadeAlpha(end - scroll, fade.top, fade), `${label} #${index} top`).toBe(0);
            if (row.top < scroll + H - 0.5 && end > scroll + H + 0.5) expect(fadeAlpha(scroll + H - row.top, fade.bottom, fade), `${label} #${index} bottom`).toBe(0);
          }
        });
      }
    }
  });
});
