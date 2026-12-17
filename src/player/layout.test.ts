import { describe, expect, test } from "bun:test";
import { CHROME_ROW_HEIGHT } from "../lib/design";
import { type Rect, PLAYER_MIN_SIZE, STRIP_HEIGHT, WINDOW_RADIUS, playerLayout, videoFits } from "./layout";

/** Every window size of the mode, 480 × 520 to 1920 × 1200, with the edges named in the brief. */
function grid(): [number, number][] {
  const sizes: [number, number][] = [
    [480, 520],
    [800, 520],
    [799, 520],
    [1920, 520],
    [1920, 1200],
    [480, 1200],
    [1100, 600],
    [520, 700],
  ];
  for (let width = 480; width <= 1920; width += 40) {
    for (let height = 520; height <= 1200; height += 40) sizes.push([width, height]);
  }
  return sizes;
}

const disjoint = (a: Rect, b: Rect) =>
  a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;

const inside = (r: Rect, width: number, height: number) => r.x >= 0 && r.y >= 0 && r.x + r.width <= width && r.y + r.height <= height;

describe("player layout", () => {
  test("video_never_smaller_than_480x270", () => {
    for (const [width, height] of grid()) {
      const { video } = playerLayout(width, height);
      expect({ size: [width, height], ok: video.width >= 480 && video.height >= 270 }).toEqual({ size: [width, height], ok: true });
    }
    expect(playerLayout(800, 520).video).toMatchObject({ width: 480, height: 270 });
    expect(playerLayout(480, 520).video).toMatchObject({ width: 480, height: 270 });
  });

  test("wide_windows_put_lyrics_beside", () => {
    const layout = playerLayout(1100, 600);
    expect(layout.mode).toBe("beside");
    // The panel runs the full height on the right; the pill bar spans the left area only.
    expect(layout.panel).toEqual({ x: 1100 - 396, y: 0, width: 396, height: 600 });
    expect(layout.header).toEqual({ x: 0, y: 0, width: 1100 - 396, height: CHROME_ROW_HEIGHT });
    // The video and its strip, together, centred under the pill bar: (600 − 38 − 66 − 396) / 2 = 50.
    expect(layout.video).toEqual({ x: 0, y: CHROME_ROW_HEIGHT + 50, width: 704, height: 396 });
    expect(layout.strip).toEqual({ x: 0, y: CHROME_ROW_HEIGHT + 50 + 396, width: 704, height: STRIP_HEIGHT });
    expect(layout.video.width / layout.video.height).toBeCloseTo(16 / 9, 1);
    // Panel width: clamp(round(width × 0.36), 320, 440).
    expect(playerLayout(800, 520).panel.width).toBe(320);
    expect(playerLayout(1920, 520).panel.width).toBe(440);
    // At 800 × 520 the video is at its 480 × 270 minimum.
    expect(playerLayout(800, 520).video).toMatchObject({ width: 480, height: 270 });
    // The free height limits the video: its width drops, it is centred, and the strip follows it.
    const short = playerLayout(1920, 520);
    expect(short.video).toEqual({ x: Math.floor((1480 - 740) / 2), y: CHROME_ROW_HEIGHT, width: 740, height: 416 });
    expect(short.strip).toEqual({ x: short.video.x, y: CHROME_ROW_HEIGHT + 416, width: 740, height: STRIP_HEIGHT });
  });

  test("tall_windows_put_lyrics_below", () => {
    const layout = playerLayout(520, 700);
    expect(layout.mode).toBe("below");
    expect(layout.header).toEqual({ x: 0, y: 0, width: 520, height: CHROME_ROW_HEIGHT });
    expect(layout.video).toEqual({ x: 0, y: CHROME_ROW_HEIGHT, width: 520, height: 293 });
    expect(layout.strip).toEqual({ x: 0, y: CHROME_ROW_HEIGHT + 293, width: 520, height: STRIP_HEIGHT });
    const panelTop = CHROME_ROW_HEIGHT + 293 + STRIP_HEIGHT;
    expect(layout.panel).toEqual({ x: 0, y: panelTop, width: 520, height: 700 - panelTop });
    // Under 800 wide it is below even when wide; the height leaves 146 to the panel.
    const narrow = playerLayout(799, 520);
    expect(narrow.mode).toBe("below");
    expect(narrow.video).toEqual({ x: Math.floor((799 - 480) / 2), y: CHROME_ROW_HEIGHT, width: 480, height: 270 });
    expect(narrow.strip).toEqual({ x: narrow.video.x, y: CHROME_ROW_HEIGHT + 270, width: 480, height: STRIP_HEIGHT });
    expect(narrow.panel.height).toBe(146);
    // The mode's minimum: the 480 × 270 video and a 146 px panel.
    expect(playerLayout(480, 520).panel.height).toBe(146);
    // Not 1.3 times wider than tall: below.
    expect(playerLayout(1000, 800).mode).toBe("below");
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
      expect(header).toMatchObject({ x: 0, y: 0, height: CHROME_ROW_HEIGHT });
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

  test("the_backdrop_fills_the_video_area_and_never_the_panel", () => {
    const contains = (outer: Rect, r: Rect) =>
      r.x >= outer.x && r.y >= outer.y && r.x + r.width <= outer.x + outer.width && r.y + r.height <= outer.y + outer.height;
    for (const [width, height] of grid()) {
      const { header, video, strip, panel, backdrop } = playerLayout(width, height);
      expect({ size: [width, height], holds: [header, video, strip].every((r) => contains(backdrop, r)), clearOfPanel: disjoint(backdrop, panel), inside: inside(backdrop, width, height) }).toEqual({
        size: [width, height],
        holds: true,
        clearOfPanel: true,
        inside: true,
      });
    }
    // Beside: the whole left area, top to bottom, so both bands around the video are the backdrop.
    expect(playerLayout(1100, 600).backdrop).toEqual({ x: 0, y: 0, width: 704, height: 600 });
    // Below: from the top to the strip's foot, the full width.
    expect(playerLayout(520, 700).backdrop).toEqual({ x: 0, y: 0, width: 520, height: CHROME_ROW_HEIGHT + 293 + STRIP_HEIGHT });
  });

  test("the_bands_drag_and_never_hold_the_video_or_a_control", () => {
    const area = (r: Rect) => r.width * r.height;
    const contains = (outer: Rect, r: Rect) =>
      r.x >= outer.x && r.y >= outer.y && r.x + r.width <= outer.x + outer.width && r.y + r.height <= outer.y + outer.height;
    for (const [width, height] of grid()) {
      const { header, video, strip, panel, backdrop, bands } = playerLayout(width, height);
      for (const band of bands) {
        // Clear of the video, the pill bar, the strip (the controls) and the panel; inside the backdrop.
        const clear = [video, header, strip, panel].every((r) => disjoint(band, r));
        expect({ size: [width, height], band, clear, inBackdrop: contains(backdrop, band) }).toEqual({ size: [width, height], band, clear: true, inBackdrop: true });
      }
      // Together with the pill bar, the video and the strip they are the whole backdrop: no gap left.
      // The area sum counts that only if every piece is inside the backdrop (a piece out of it by some
      // pixels and a gap of as many would add up the same) and disjoint from every other, so say both.
      expect({ size: [width, height], inBackdrop: [header, video, strip].map((r) => contains(backdrop, r)) }).toEqual({ size: [width, height], inBackdrop: [true, true, true] });
      const pieces = [header, video, strip, ...bands];
      for (let i = 0; i < pieces.length; i += 1) {
        for (let j = i + 1; j < pieces.length; j += 1) {
          expect({ size: [width, height], a: pieces[i], b: pieces[j], disjoint: disjoint(pieces[i], pieces[j]) }).toEqual({ size: [width, height], a: pieces[i], b: pieces[j], disjoint: true });
        }
      }
      const covered = [header, video, strip, ...bands].reduce((sum, r) => sum + area(r), 0);
      expect({ size: [width, height], covered }).toEqual({ size: [width, height], covered: area(backdrop) });
    }
    // Beside at 1100 × 600: the band above the video and the band under the strip.
    expect(playerLayout(1100, 600).bands).toEqual([
      { x: 0, y: CHROME_ROW_HEIGHT, width: 704, height: 50 },
      { x: 0, y: CHROME_ROW_HEIGHT + 50 + 396 + STRIP_HEIGHT, width: 704, height: 50 },
    ]);
    // Below at full width: the video and the strip fill the backdrop under the bar, no band.
    expect(playerLayout(520, 700).bands).toEqual([]);
    // Below at 799 × 520: the 480-wide video leaves a band on each side of it and its strip.
    expect(playerLayout(799, 520).bands.map((r) => r.width)).toEqual([159, 160]);
  });

  test("a window still on its way to the mode's size gives no negative box", () => {
    for (const [width, height] of [
      [320, 54],
      [600, 70],
      [0, 0],
    ]) {
      const { header, video, strip, panel } = playerLayout(width, height);
      for (const r of [header, video, strip, panel]) {
        expect(r.width >= 0 && r.height >= 0).toBe(true);
      }
    }
  });

  test("the_player_loads_only_once_the_video_fits", () => {
    expect(videoFits(playerLayout(0, 0).video)).toBe(false);
    expect(videoFits(playerLayout(320, 54).video)).toBe(false);
    expect(videoFits({ x: 0, y: 0, width: 480, height: 269 })).toBe(false);
    expect(videoFits({ x: 0, y: 0, width: 479, height: 270 })).toBe(false);
    expect(videoFits(playerLayout(PLAYER_MIN_SIZE.width, PLAYER_MIN_SIZE.height).video)).toBe(true);
    expect(videoFits(playerLayout(960, 600).video)).toBe(true);
  });
});
