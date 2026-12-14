import { describe, expect, test } from "bun:test";
import { CHROME_ROW_HEIGHT } from "../lib/design";
import { type Rect, PLAYER_MIN_SIZE, playerLayout, videoFits } from "./layout";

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
    expect(layout.panel).toEqual({ x: 1100 - 396, y: CHROME_ROW_HEIGHT, width: 396, height: 600 - CHROME_ROW_HEIGHT });
    expect(layout.video.width / layout.video.height).toBeCloseTo(16 / 9, 1);
    // Panel width: clamp(round(width × 0.36), 320, 440).
    expect(playerLayout(800, 520).panel.width).toBe(320);
    expect(playerLayout(1920, 520).panel.width).toBe(440);
    // The free height limits the video: its width drops, and it is centred.
    expect(playerLayout(1920, 520).video).toEqual({ x: Math.floor((1480 - 857) / 2), y: CHROME_ROW_HEIGHT, width: 857, height: 482 });
  });

  test("tall_windows_put_lyrics_below", () => {
    const layout = playerLayout(520, 700);
    expect(layout.mode).toBe("below");
    expect(layout.video).toEqual({ x: 0, y: CHROME_ROW_HEIGHT, width: 520, height: 293 });
    expect(layout.panel).toEqual({ x: 0, y: CHROME_ROW_HEIGHT + 293, width: 520, height: 700 - CHROME_ROW_HEIGHT - 293 });
    // Under 800 wide it is below even when wide; the height leaves 200 to the panel.
    const narrow = playerLayout(799, 520);
    expect(narrow.mode).toBe("below");
    expect(narrow.video).toEqual({ x: Math.floor((799 - 501) / 2), y: CHROME_ROW_HEIGHT, width: 501, height: 282 });
    expect(narrow.panel.height).toBe(200);
    // Not 1.3 times wider than tall: below.
    expect(playerLayout(1000, 800).mode).toBe("below");
  });

  test("the_panel_never_overlaps_the_video", () => {
    for (const [width, height] of grid()) {
      const { header, video, panel } = playerLayout(width, height);
      for (const [a, b] of [
        [video, panel],
        [video, header],
        [panel, header],
      ] as const) {
        expect({ size: [width, height], a, b, disjoint: disjoint(a, b) }).toEqual({ size: [width, height], a, b, disjoint: true });
      }
      for (const r of [header, video, panel]) {
        expect(Number.isInteger(r.x) && Number.isInteger(r.y) && Number.isInteger(r.width) && Number.isInteger(r.height)).toBe(true);
        expect(inside(r, width, height)).toBe(true);
      }
      expect(header).toEqual({ x: 0, y: 0, width, height: CHROME_ROW_HEIGHT });
    }
  });

  test("a window still on its way to the mode's size gives no negative box", () => {
    for (const [width, height] of [
      [320, 54],
      [600, 70],
      [0, 0],
    ]) {
      const { header, video, panel } = playerLayout(width, height);
      for (const r of [header, video, panel]) {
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
