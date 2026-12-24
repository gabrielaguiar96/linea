import { expect, test } from "bun:test";
import { type Placed, cornerAt, insets } from "./screen-place";

const placed = (x: number, y: number, width: number, height: number, scale: number): Placed => ({ x, y, width, height, scale });

test("the_corner_counts_a_dock_at_the_left_and_the_menu_bar", () => {
  // A 1512 × 982 Mac at 200%, the Dock 70 points wide at the left, 33 of menu bar.
  const area = placed(140, 66, 2884, 1898, 2);
  const idle = placed(400, 400, 640, 600, 2);
  const at = cornerAt(idle, area, "darwin");
  expect(at).toEqual({ x: 1192, y: 682 });
  expect(insets({ ...idle, x: at.x * 2, y: at.y * 2 }, area, "darwin")).toEqual({ left: 1122, top: 649, right: 0, bottom: 0 });
});

test("a_window_and_a_screen_at_two_scales_are_compared_in_points", () => {
  // The window still at 200%, its screen at 100%, 1512 points in.
  const area = placed(1512, 0, 1920, 1080, 1);
  const window = placed(2 * 2472, 200, 1920, 960, 2);
  expect(insets(window, area, "darwin")).toEqual({ left: 960, top: 100, right: 0, bottom: 500 });
  expect(cornerAt(window, area, "darwin")).toEqual({ x: 2472, y: 600 });
});

test("windows_counts_real_pixels_and_places_by_the_windows_scale", () => {
  // 150%, the taskbar 72 real pixels wide at the left.
  const area = placed(72, 0, 1848, 1080, 1.5);
  const window = placed(100, 100, 480, 450, 1.5);
  const at = cornerAt(window, area, "win32");
  expect(at).toEqual({ x: 960, y: 420 });
  expect(insets({ ...window, x: at.x * 1.5, y: at.y * 1.5 }, area, "win32")).toEqual({ left: 1368, top: 630, right: 0, bottom: 0 });
});
