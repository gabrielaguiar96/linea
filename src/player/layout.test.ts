import { describe, expect, test } from "bun:test";
import { type Rect, PLAYER_MIN_SIZE, STRIP_HEIGHT, VIDEO_INSET_MAX, WINDOW_RADIUS, lyricsAnchor, playerLayout, videoFits } from "./layout";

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

/** The video's column: the bar's foot down, the panel's side (beside) or the strip's foot (below). */
function column(width: number, height: number): Rect {
  const { mode, panel, strip } = playerLayout(width, height);
  return mode === "beside" ? { x: 0, y: 48, width: panel.x, height: height - 48 } : { x: 0, y: 48, width, height: strip.y + strip.height - 48 };
}

describe("player layout", () => {
  test("the_numbers", () => {
    expect(STRIP_HEIGHT).toBe(72);
    expect(VIDEO_INSET_MAX).toBe(16);
    expect(PLAYER_MIN_SIZE).toEqual({ width: 480, height: 536 });
  });

  test("beside_at_1100x600", () => {
    const layout = playerLayout(1100, 600);
    expect(layout.mode).toBe("beside");
    expect(layout.header).toEqual({ x: 0, y: 0, width: 1100, height: 48 });
    expect(layout.panel).toEqual({ x: 704, y: 48, width: 396, height: 552 });
    expect(layout.video).toEqual({ x: 16, y: 48, width: 672, height: 378 });
    expect(layout.strip).toEqual({ x: 16, y: 426, width: 672, height: 72 });
    expect(layout.bands).toEqual([
      { x: 0, y: 498, width: 704, height: 102 },
      { x: 0, y: 48, width: 16, height: 450 },
      { x: 688, y: 48, width: 16, height: 450 },
    ]);
    expect(layout).not.toHaveProperty("backdrop");
  });

  test("below_at_520x700", () => {
    const layout = playerLayout(520, 700);
    expect(layout.mode).toBe("below");
    expect(layout.header).toEqual({ x: 0, y: 0, width: 520, height: 48 });
    expect(layout.video).toEqual({ x: 16, y: 48, width: 488, height: 275 });
    expect(layout.strip).toEqual({ x: 16, y: 323, width: 488, height: 72 });
    expect(layout.panel).toEqual({ x: 0, y: 395, width: 520, height: 305 });
    expect(layout.bands).toEqual([
      { x: 0, y: 48, width: 16, height: 347 },
      { x: 504, y: 48, width: 16, height: 347 },
    ]);
  });

  test("the_minimum_window_keeps_the_480x270_video", () => {
    const layout = playerLayout(480, 536);
    expect(layout.mode).toBe("below");
    expect(layout.video).toEqual({ x: 0, y: 48, width: 480, height: 270 });
    expect(layout.strip).toEqual({ x: 0, y: 318, width: 480, height: 72 });
    expect(layout.panel).toEqual({ x: 0, y: 390, width: 480, height: 146 });
    expect(layout.bands).toEqual([]);
  });

  test("the_panel_width_and_the_switch_to_beside", () => {
    // Panel width: clamp(round(width × 0.36), 320, 440).
    expect(playerLayout(800, 536).panel.width).toBe(320);
    expect(playerLayout(1920, 536).panel.width).toBe(440);
    // At 800 × 536 the 480-wide area leaves no inset: the video is at its 480 × 270 minimum.
    expect(playerLayout(800, 536).video).toEqual({ x: 0, y: 48, width: 480, height: 270 });
    // Under 800 wide it is below even when wide; not 1.3 times wider than tall, below too.
    expect(playerLayout(799, 536).mode).toBe("below");
    expect(playerLayout(1000, 800).mode).toBe("below");
    // Below, the height limits the video: 480 × 270 centred in 799, a 146 px panel.
    const narrow = playerLayout(799, 536);
    expect(narrow.video).toEqual({ x: 159, y: 48, width: 480, height: 270 });
    expect(narrow.panel.height).toBe(146);
    // Beside, the height limits the video: 1920 × 536 leaves 416 tall, 740 wide, centred in the area.
    const short = playerLayout(1920, 536);
    expect(short.video).toEqual({ x: 370, y: 48, width: 740, height: 416 });
    expect(short.strip).toEqual({ x: 370, y: 464, width: 740, height: 72 });
  });

  test("video_never_smaller_than_480x270", () => {
    for (const [width, height] of grid()) {
      const { video } = playerLayout(width, height);
      expect({ size: [width, height], ok: video.width >= 480 && video.height >= 270 }).toEqual({ size: [width, height], ok: true });
    }
  });

  test("the_video_sits_right_under_the_bar", () => {
    for (const [width, height] of grid()) {
      const { header, video } = playerLayout(width, height);
      expect({ size: [width, height], header, y: video.y }).toEqual({ size: [width, height], header: { x: 0, y: 0, width, height: 48 }, y: 48 });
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
      // Right under the video, as wide as it.
      expect(strip).toEqual({ x: video.x, y: video.y + video.height, width: video.width, height: STRIP_HEIGHT });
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
        // Clear of the video, the bar, the strip (the controls) and the panel; inside the video's column.
        const clear = [video, header, strip, panel].every((r) => disjoint(band, r));
        expect({ size: [width, height], band, clear, inColumn: contains(col, band) }).toEqual({ size: [width, height], band, clear: true, inColumn: true });
      }
      // Together with the video and the strip they are the whole column: no gap left. The area sum
      // counts that only if every piece is inside the column and disjoint from every other, so say both.
      expect({ size: [width, height], inColumn: [video, strip].map((r) => contains(col, r)) }).toEqual({ size: [width, height], inColumn: [true, true] });
      const pieces = [video, strip, ...bands];
      for (let i = 0; i < pieces.length; i += 1) {
        for (let j = i + 1; j < pieces.length; j += 1) {
          expect({ size: [width, height], a: pieces[i], b: pieces[j], disjoint: disjoint(pieces[i], pieces[j]) }).toEqual({ size: [width, height], a: pieces[i], b: pieces[j], disjoint: true });
        }
      }
      const covered = pieces.reduce((sum, r) => sum + area(r), 0);
      expect({ size: [width, height], covered }).toEqual({ size: [width, height], covered: area(col) });
    }
  });

  test("beside_the_current_line_rests_at_the_videos_middle_height", () => {
    // 1100 × 600: the video's middle is 48 + 378 / 2 = 237; the scroller starts under the pill's 42 px
    // band (48 + 42 = 90) and is 552 − 42 = 510 tall, so the anchor is (237 − 90) / 510.
    expect(lyricsAnchor(playerLayout(1100, 600))).toBeCloseTo(147 / 510, 6);
    // Below, the panel is under the video: the current line rests mid-panel, as in the column.
    expect(lyricsAnchor(playerLayout(520, 700))).toBe(0.5);
    expect(lyricsAnchor(playerLayout(480, 536))).toBe(0.5);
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
});
