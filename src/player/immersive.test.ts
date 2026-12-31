import { describe, expect, test } from "bun:test";
import type { Size } from "./fit";
import { fitImmersive, immersiveClip, immersiveSize, withoutAd } from "./immersive";

const size = (width: number, height: number): Size => ({ width, height });
const ANY = size(Infinity, Infinity);
const FIRST = size(800, 450);
const ADS = [null, { panel: false }, { panel: true }] as const;

describe("the clip as the window", () => {
  test("as_drawn_it_is_16_by_9_and_grows_around_the_video_for_an_ad", () => {
    expect(ADS.map((ad) => immersiveSize(FIRST, ANY, ad))).toEqual([FIRST, size(800, 647), size(800, 467)]);
    expect(immersiveClip(800, 450, null)).toEqual({ clip: { x: 0, y: 0, width: 800, height: 450 }, up: 0, beside: null });
    // The video has the size it had, under the top bar.
    expect(immersiveClip(800, 647, ADS[1])).toEqual({ clip: { x: 0, y: 48, width: 800, height: 450 }, up: 48, beside: null });
    expect(immersiveClip(800, 467, ADS[2])).toEqual({ clip: { x: 20, y: 48, width: 480, height: 270 }, up: 48, beside: { x: 508, y: 48, width: 284, height: 284 } });
  });

  test("a_clip_of_another_shape_is_whole_in_the_middle_and_an_ad_never_has_its_shape", () => {
    expect(immersiveClip(800, 450, null, 4 / 3).clip).toEqual({ x: 100, y: 0, width: 600, height: 450 });
    expect(immersiveClip(800, 450, null, 9 / 16).clip).toEqual({ x: 273.4375, y: 0, width: 253.125, height: 450 });
    expect(immersiveClip(800, 450, null, 64 / 27).clip).toEqual({ x: 0, y: 56.25, width: 800, height: 337.5 });
    expect(immersiveClip(800, 647, ADS[1], 4 / 3).clip.width).toBe(800);
  });

  test("a_drag_leaves_it_16_by_9_by_the_side_that_moved_and_never_under_640_by_360", () => {
    expect(fitImmersive(FIRST, size(1000, 450), ANY)).toEqual(size(1000, 563));
    expect(fitImmersive(FIRST, size(800, 540), ANY)).toEqual(size(960, 540));
    expect(fitImmersive(FIRST, size(1000, 700), ANY)).toEqual(size(1000, 563));
    expect(fitImmersive(FIRST, size(500, 300), ANY)).toEqual(size(640, 360));
    expect(fitImmersive(FIRST, size(800, 260), ANY)).toEqual(size(640, 360));
  });

  test("fitted_it_stays_as_it_is_and_is_whole_on_any_screen", () => {
    for (const room of [ANY, size(1280, 672), size(1024, 720), size(3440, 1000), size(600, 500)]) {
      for (const ad of ADS) {
        for (let width = 400; width <= 2000; width += 37) {
          for (let height = 230; height <= 1300; height += 53) {
            for (const from of [FIRST, size(width, 450)]) {
              const once = fitImmersive(from, size(width, height), room, ad);
              expect(fitImmersive(once, once, room, ad)).toEqual(once);
              expect(fitImmersive(from, once, room, ad)).toEqual(once);
              expect(once.width <= room.width && once.height <= room.height).toBe(true);
              if (ad === null && room.width >= 640) expect([once.width >= 640, Math.abs(once.width / once.height - 16 / 9) < 0.01]).toEqual([true, true]);
            }
          }
        }
      }
    }
  });

  test("what_an_ad_added_is_never_remembered", () => {
    expect(withoutAd(FIRST, null)).toEqual(FIRST);
    expect(withoutAd(size(800, 647), ADS[1])).toEqual(FIRST);
    expect(withoutAd(size(800, 467), ADS[2])).toBeNull();
  });

  test("at_every_size_a_drag_goes_through_the_video_is_whole_in_the_window", () => {
    for (const ad of ADS) {
      for (let width = 320; width <= 1600; width += 40) {
        for (let height = 221; height <= 1100; height += 40) {
          const { clip, beside } = immersiveClip(width, height, ad);
          const ok = clip.x >= 0 && clip.y >= 0 && clip.x + clip.width <= width + 0.01 && clip.y + clip.height <= height + 0.01 && clip.height > 20 && Math.abs(clip.width / clip.height - 16 / 9) < 0.001;
          expect({ ad, width, height, ok, beside: beside === null || beside.x >= clip.x + clip.width }).toEqual({ ad, width, height, ok: true, beside: true });
        }
      }
    }
  });
});
