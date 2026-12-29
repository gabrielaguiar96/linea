import { describe, expect, test } from "bun:test";
import { fitColumnClip } from "./columnClip";
import { type Size, fitPlayer as fitOn } from "./fit";
import { BELOW_PANEL_MIN, belowMinHeight, besideHeight, isBeside, playerLayout } from "./layout";

const size = (width: number, height: number): Size => ({ width, height });
/** On a screen that holds any window, unless the test gives its room. */
const fitPlayer = (from: Size, to: Size, room = size(Infinity, Infinity)) => fitOn(from, to, room);

describe("the fitted size", () => {
  test("the_width_changed_the_height_follows", () => {
    expect(fitPlayer(size(960, 480), size(1100, 480))).toEqual(size(1100, besideHeight(1100)));
    expect(fitPlayer(size(960, 480), size(1100, 700))).toEqual(size(1100, besideHeight(1100)));
    expect(fitPlayer(size(1100, 531), size(800, 531))).toEqual(size(800, 473));
  });

  test("only_the_height_changed_the_width_follows", () => {
    const taller = fitPlayer(size(960, 530), size(960, 610));
    expect(taller.height).toBeWithin(610, 613);
    expect(besideHeight(taller.width)).toBe(taller.height);
    expect(taller.width).toBeGreaterThan(960);
    const shorter = fitPlayer(size(960, 530), size(960, 490));
    expect(shorter.height).toBeWithin(490, 493);
    expect(besideHeight(shorter.width)).toBe(shorter.height);
    expect(shorter.width).toBeLessThan(960);
    // The shortest window: the width that moves the least.
    expect(fitPlayer(size(960, 530), size(960, 440))).toEqual(size(832, 473));
    expect(fitPlayer(size(800, 473), size(800, 473))).toEqual(size(800, 473));
  });

  test("every_height_has_a_width", () => {
    // What `besideWidth` counts on: as the width grows a pixel, the fitted height grows, never by more than 3.
    for (let width = 760; width < 2600; width += 1) {
      const step = besideHeight(width + 1) - besideHeight(width);
      expect({ width, ok: step >= 0 && step <= 3 }).toEqual({ width, ok: true });
    }
  });

  test("below_the_height_never_leaves_bands_beside_the_video", () => {
    expect(fitPlayer(size(960, 480), size(960, 800))).toEqual(size(960, 800));
    expect(fitPlayer(size(960, 480), size(960, 745))).toEqual(size(960, belowMinHeight(960)));
    expect(fitPlayer(size(700, 700), size(700, 680))).toEqual(size(700, 680));
    expect(fitPlayer(size(700, 700), size(700, 560))).toEqual(size(700, belowMinHeight(700)));
    // From below to beside by the height alone: the width leads, the window does not jump wider.
    expect(fitPlayer(size(800, 700), size(800, 600))).toEqual(size(800, 473));
  });

  test("the_result_is_a_fixed_point", () => {
    const froms = [size(960, 480), size(700, 700), size(1440, 900), size(760, 423)];
    for (const from of froms) {
      for (let width = 640; width <= 1920; width += 40) {
        for (let height = 423; height <= 1200; height += 37) {
          const once = fitPlayer(from, size(width, height));
          expect(fitPlayer(once, once)).toEqual(once);
          expect(fitPlayer(from, once).height, `${JSON.stringify(from)} ${width}x${height}`).toBe(once.height);
          expect(isBeside(once.width, once.height) ? once.height === besideHeight(once.width) : once.height >= belowMinHeight(once.width)).toBe(true);
        }
      }
    }
  });
});

describe("one column", () => {
  test("let_go_of_under_640_wide_it_is_fitted_as_one_column_and_from_there_as_two", () => {
    for (const from of [size(960, 530), size(600, 741)]) {
      for (const room of [size(Infinity, Infinity), size(1280, 672), size(700, 600)]) {
        for (let width = 330; width <= 700; width += 1) {
          for (const height of [423, 600, 741, 900]) {
            const fitted = fitPlayer(from, size(width, height), room);
            expect({ width, two: fitted.width >= 640 }).toEqual({ width, two: width >= 640 });
            if (width < 640) expect(fitted).toEqual(fitColumnClip(size(width, height), room));
          }
        }
      }
    }
  });
});

describe("on a small screen", () => {
  // The work areas of 1280 × 720 and 1366 × 768 screens with a taskbar, and a narrow one.
  const rooms = [size(1280, 672), size(1366, 720), size(700, 600)];

  test("the_height_below_that_does_not_fit_goes_beside", () => {
    // 759 × 450 would need 683: the panel stayed at 60 px, with bands at the video's sides.
    expect(belowMinHeight(759)).toBeGreaterThan(672);
    expect(fitPlayer(size(960, 480), size(759, 450), size(1280, 672))).toEqual(size(760, 473));
    // Already 760 or wider, almost square: beside at its own width.
    expect(fitPlayer(size(960, 480), size(820, 660), size(1280, 672))).toEqual(size(820, besideHeight(820)));
    // Where it fits, below as ever.
    expect(fitPlayer(size(960, 480), size(700, 450), size(1280, 672))).toEqual(size(700, belowMinHeight(700)));
  });

  test("a_screen_under_760_wide_gets_the_widest_window_below_that_fits", () => {
    const fitted = fitPlayer(size(500, 560), size(690, 450), size(700, 630));
    expect(fitted.height).toBe(belowMinHeight(fitted.width));
    expect(fitted.height).toBeLessThanOrEqual(630);
    expect(belowMinHeight(fitted.width + 1)).toBeGreaterThan(630);
    // Lower still, it is as tall as the screen, and never one column.
    expect(fitPlayer(size(500, 560), size(690, 450), size(700, 600))).toEqual(size(640, 600));
    // Wider than the screen and too short for its panel: no wider than the screen.
    expect(fitPlayer(size(500, 560), size(740, 450), size(700, 900))).toEqual(size(700, belowMinHeight(700)));
  });

  test("no_fitted_window_has_a_panel_too_short_to_use", () => {
    for (const room of rooms) {
      for (let width = 640; width <= room.width + 200; width += 7) {
        for (let height = 423; height <= room.height + 200; height += 11) {
          const fitted = fitPlayer(size(960, 480), size(width, height), room);
          const layout = playerLayout(fitted.width, fitted.height);
          expect(fitted.width <= room.width && fitted.height <= room.height).toBe(true);
          expect(layout.panel.height, `${width}x${height} in ${room.width}x${room.height}`).toBeGreaterThanOrEqual(BELOW_PANEL_MIN);
          expect(fitPlayer(fitted, fitted, room)).toEqual(fitted);
        }
      }
    }
  });

  test("a_window_bigger_than_the_screen_hugs_its_content_at_the_biggest_size_there", () => {
    // The CI's screen on macOS and Windows: 1100 wide was left at 480 tall.
    expect(fitPlayer(size(960, 480), size(1100, 480), size(1024, 720))).toEqual(size(1024, besideHeight(1024)));
    // The height alone, asking for a width past the screen (over 1250 at 680 tall).
    expect(fitPlayer(size(960, 530), size(960, 680), size(1200, 700))).toEqual(size(1200, besideHeight(1200)));
    // A wide and short screen: the height is what bounds it.
    const ultrawide = fitPlayer(size(3000, 900), size(3000, 1400), size(3440, 1000));
    expect(ultrawide.height).toBeWithin(997, 1001);
    expect(besideHeight(ultrawide.width)).toBe(ultrawide.height);
    // Below, taller than the screen: as tall as it.
    expect(fitPlayer(size(700, 700), size(700, 900), size(1280, 672))).toEqual(size(700, 672));
    // Remembered from a taller screen: it opens whole on this one.
    expect(fitPlayer(size(759, 683), size(759, 683), size(1280, 672))).toEqual(size(760, 473));
  });
});
