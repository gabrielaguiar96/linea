import { describe, expect, test } from "bun:test";
import { CLIP_COLUMN, columnClip, fitColumnClip } from "./columnClip";
import { LYRICS } from "../lib/look";
import { SYNC_PILL_BAND } from "../lib/syncPill";
import type { Size } from "./fit";
import { VIDEO_MIN } from "./layout";

const size = (width: number, height: number): Size => ({ width, height });
const ANY = size(Infinity, Infinity);
/** The bottom block with its margin: the title, the progress and the transport, as in the column of a cover. */
const BLOCK = 135;

describe("the clip in one column", () => {
  test("as_drawn_the_video_on_top_and_the_lyrics_between_it_and_the_title", () => {
    expect(fitColumnClip(size(600, 600), ANY)).toEqual(size(600, 741));
    const { video, lyrics } = columnClip(600, 741);
    expect(video).toEqual({ x: 20, y: 48, width: 560, height: 315 });
    // The one decision of where the lyrics are: in the window's whole width, right under the video, to the title's block.
    expect(lyrics).toMatchObject({ room: { x: 0, y: 363, width: 600, height: 243 }, fontPx: 32, anchor: 0.407, end: 12 });
  });

  test("a_long_line_on_five_rows_is_whole_under_the_pill", () => {
    for (const width of [480, 600, 639]) {
      const fitted = fitColumnClip(size(width, 1), ANY);
      const { lyrics } = columnClip(fitted.width, fitted.height);
      expect(lyrics.room.height - SYNC_PILL_BAND - lyrics.end).toBeGreaterThanOrEqual(5 * LYRICS.lineHeight * lyrics.fontPx);
    }
  });

  test("a_line_on_one_row_has_the_one_before_and_a_next_one_on_two_rows_whole", () => {
    const { lyrics } = columnClip(600, 741);
    const [row, gap] = [LYRICS.lineHeight * lyrics.fontPx, LYRICS.gapEm * lyrics.fontPx];
    const area = lyrics.room.height - SYNC_PILL_BAND - lyrics.end;
    expect(lyrics.anchor * area - 1.5 * row - gap).toBeGreaterThanOrEqual(0);
    expect(lyrics.anchor * area + 2.5 * row + gap).toBeLessThanOrEqual(area);
  });

  test("the_video_is_never_under_480_by_270_in_a_size_the_app_gives_and_reaches_the_sides_where_there_is_no_room", () => {
    for (const [width, x, video] of [[332, 0, 480], [480, 0, 480], [519, 0, 519], [520, 20, 480], [600, 20, 560], [639, 20, 599]] as const) {
      const fitted = fitColumnClip(size(width, 528), ANY);
      const clip = columnClip(fitted.width, fitted.height).video;
      expect([fitted.width, clip.x, clip.width, clip.height]).toEqual([Math.max(480, width), x, video, Math.round((video * 9) / 16)]);
      expect(clip.width >= VIDEO_MIN.width && clip.height >= VIDEO_MIN.height).toBe(true);
    }
  });

  test("it_hugs_its_content_and_a_taller_window_is_more_lyrics", () => {
    for (let width = 480; width < 640; width += 1) {
      const least = fitColumnClip(size(width, 1), ANY);
      const { video, lyrics } = columnClip(least.width, least.height);
      // The lyrics have the four rows as drawn and not a pixel more, whatever the width.
      expect([width, lyrics.room.height, lyrics.fontPx]).toEqual([width, 243, CLIP_COLUMN.fontPx]);
      expect(video.y + video.height + lyrics.room.height + BLOCK).toBe(least.height);
      expect(fitColumnClip(size(width, 900), ANY)).toEqual(size(width, 900));
    }
  });

  test("on_a_screen_too_low_it_gets_narrower_until_it_fits_and_then_the_type_gives_way", () => {
    // 600 × 741 does not fit: the widest one that does.
    const fitted = fitColumnClip(size(600, 741), size(1024, 720));
    expect(fitted).toEqual(size(563, 720));
    // At 480 the drawn type asks for 696: under that it goes down to 24 px, and the video keeps its least.
    const low = fitColumnClip(size(600, 741), size(1280, 672));
    expect(low).toEqual(size(480, 672));
    const { video, lyrics } = columnClip(low.width, low.height);
    expect([video.width, video.height]).toEqual([480, 270]);
    expect(lyrics.fontPx).toBeWithin(24, 32);
  });

  test("fitted_it_stays_as_it_is_on_any_screen_and_never_becomes_two_columns", () => {
    for (const room of [ANY, size(1024, 720), size(1280, 672), size(1366, 720), size(1200, 560)]) {
      for (let width = 320; width <= 700; width += 7) {
        for (let height = 221; height <= 1000; height += 13) {
          const once = fitColumnClip(size(width, height), room);
          expect(fitColumnClip(once, room)).toEqual(once);
          expect(once.width >= 480 && once.width < 640 && once.height <= room.height).toBe(true);
          const { video } = columnClip(once.width, once.height);
          expect(video.width >= 480 && video.height >= 270).toBe(true);
        }
      }
    }
  });

  test("at_every_height_a_drag_goes_through_the_video_is_as_big_as_it_fits_over_the_title_and_never_gone", () => {
    for (let width = 320; width < 640; width += 1) {
      for (let height = 221; height <= 800; height += 1) {
        const { video, lyrics, bands } = columnClip(width, height);
        const ok = {
          there: video.height >= 35 && Math.abs(video.width / video.height - 16 / 9) < 0.06,
          inside: video.x >= 0 && video.x + video.width <= width && video.y === 48,
          over: lyrics.room.y === video.y + video.height && lyrics.room.y + lyrics.room.height === height - BLOCK && lyrics.room.height >= 0,
          type: lyrics.fontPx >= 24 && lyrics.fontPx <= 32 && lyrics.end >= 0,
          // What is beside the video drags the window, and is never over it.
          bands: bands.every((band) => band.x + band.width <= video.x || band.x >= video.x + video.width),
        };
        if (!Object.values(ok).every(Boolean)) expect({ width, height, ...ok }).toEqual({ width, height, there: true, inside: true, over: true, type: true, bands: true });
      }
    }
    // The lyrics give way before the video does, down to its least; then they do, and the video last.
    const at = (height: number) => [columnClip(600, height).video.height, Math.round(columnClip(600, height).lyrics.fontPx)];
    expect(at(741)).toEqual([315, 32]);
    expect(at(694)).toEqual([315, 24]);
    expect(at(649)).toEqual([270, 24]);
    expect(at(500)).toEqual([270, 24]);
    expect(at(400)).toEqual([217, 24]);
  });
});
