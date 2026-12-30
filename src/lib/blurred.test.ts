import { describe, expect, test } from "bun:test";
import { type CoverPicture, blurredCover, blurredOnce } from "./blurred";
import { BACKDROP } from "./look";

type Rgba = [number, number, number, number];
/** A cover `size` px wide on a `cells` × `cells` grid, each cell as `colour` says. */
function cover(colour: (x: number, y: number) => Rgba, cells = 96, size = 600): CoverPicture {
  const data = new Uint8ClampedArray(cells * cells * 4);
  for (let y = 0; y < cells; y++) for (let x = 0; x < cells; x++) data.set(colour(x, y), (y * cells + x) * 4);
  return { cols: cells, rows: cells, data, width: size, height: size };
}
const at = ({ cols, data }: { cols: number; data: Uint8ClampedArray }, x: number, y: number) => [...data.slice((y * cols + x) * 4, (y * cols + x) * 4 + 4)];

/** The filter by its definition, at one point of the window: every point of the box, 2 px apart, weighed by its distance. */
function byDefinition(picture: CoverPicture, width: number, height: number, x: number, y: number): number[] {
  const fit = Math.max(width / picture.width, height / picture.height);
  const [left, top] = [(width - picture.width * fit) / 2, (height - picture.height * fit) / 2];
  const sum = [0, 0, 0, 0];
  const step = 2;
  for (let py = step / 2; py < height; py += step) {
    for (let px = step / 2; px < width; px += step) {
      const weight = (Math.exp(-((px - x) ** 2 + (py - y) ** 2) / (2 * BACKDROP.blurPx ** 2)) * step * step) / (2 * Math.PI * BACKDROP.blurPx ** 2);
      const col = Math.min(picture.cols - 1, Math.floor(((px - left) / (picture.width * fit)) * picture.cols));
      const row = Math.min(picture.rows - 1, Math.floor(((py - top) / (picture.height * fit)) * picture.rows));
      const cell = (row * picture.cols + col) * 4;
      for (let c = 0; c < 3; c++) sum[c] += picture.data[cell + c] * weight;
      sum[3] += weight;
    }
  }
  const [r, g, b] = sum.slice(0, 3).map((value) => value / sum[3]);
  const grey = 0.213 * r + 0.715 * g + 0.072 * b;
  const seen = [r, g, b].map((value) => Math.min(255, Math.max(0, grey + (value - grey) * BACKDROP.saturate)) * BACKDROP.brightness);
  return [...seen, sum[3] * 255];
}

describe("the cover already blurred", () => {
  test("it_is_what_the_filter_draws_in_the_three_forms", () => {
    // Four strong colours and a slope, as no cover is kind to a blur.
    const picture = cover((x, y) => [x < 48 ? 230 : 30, y < 48 ? 200 : 20, Math.round((x + y) * 1.3), 255]);
    for (const [width, height] of [[600, 600], [820, 560], [820, 70], [360, 70]] as const) {
      const drawn = blurredCover(picture, width, height, BACKDROP);
      for (const [fx, fy] of [[0, 0], [0.25, 0.5], [0.5, 0.5], [0.8, 0.3], [0.999, 0.999]]) {
        const [col, row] = [Math.floor(fx * drawn.cols), Math.floor(fy * drawn.rows)];
        const wanted = byDefinition(picture, width, height, ((col + 0.5) * width) / drawn.cols, ((row + 0.5) * height) / drawn.rows);
        const got = at(drawn, col, row);
        const off = Math.max(...got.map((value, i) => Math.abs(value - wanted[i])));
        expect({ width, height, fx, fy, off: off <= 2.5 ? "close" : `${off}: ${got} for ${wanted}` }).toEqual({ width, height, fx, fy, off: "close" });
      }
    }
  });

  test("its_edges_let_what_is_behind_through_and_its_middle_does_not", () => {
    const wide = blurredCover(cover(() => [200, 200, 200, 255]), 820, 560, BACKDROP);
    expect(at(wide, Math.floor(wide.cols / 2), Math.floor(wide.rows / 2))[3]).toBeGreaterThanOrEqual(254);
    // A corner has a quarter of the blur's reach inside the box.
    expect(at(wide, 0, 0)[3]).toBeLessThan(110);
    // A white cover is only darkened, at its edge too.
    for (const [x, y] of [[0, 0], [Math.floor(wide.cols / 2), Math.floor(wide.rows / 2)]]) for (const channel of at(wide, x, y).slice(0, 3)) expect(Math.abs(channel - 200 * BACKDROP.brightness)).toBeLessThanOrEqual(1);
  });

  test("what_is_see_through_in_a_cover_gives_no_colour", () => {
    const half = blurredCover(cover((x) => (x < 48 ? [200, 200, 200, 255] : [255, 0, 0, 0])), 600, 600, BACKDROP);
    const [r, g, b, a] = at(half, Math.floor(half.cols / 2), Math.floor(half.rows / 2));
    expect(Math.max(r, g, b) - Math.min(r, g, b)).toBeLessThanOrEqual(1);
    expect(a).toBeGreaterThan(110);
    expect(a).toBeLessThan(145);
  });

  test("it_is_made_once_for_a_cover_and_a_size", () => {
    const made: string[] = [];
    const make: typeof blurredCover = (picture, width, height, look) => (made.push(`${width}x${height}`), blurredCover(picture, width, height, look));
    const [one, other] = [cover(() => [10, 20, 30, 255]), cover(() => [90, 80, 70, 255])];
    // Asked again at every state the app hears, and there and back between the forms.
    const first = blurredOnce(one, 820, 560, BACKDROP, make);
    for (let i = 0; i < 50; i++) expect(blurredOnce(one, 820, 560, BACKDROP, make)).toBe(first);
    blurredOnce(one, 820, 70, BACKDROP, make);
    blurredOnce(one, 600, 600, BACKDROP, make);
    expect(blurredOnce(one, 820, 560, BACKDROP, make)).toBe(first);
    expect(made).toEqual(["820x560", "820x70", "600x600"]);
    blurredOnce(other, 820, 560, BACKDROP, make);
    expect(made).toHaveLength(4);
    expect(blurredOnce(one, 820, 560, BACKDROP, make)).toBe(first);
    expect(made).toHaveLength(4);
  });

  test("a_window_dragged_through_many_sizes_keeps_few", () => {
    let made = 0;
    const make: typeof blurredCover = (picture, width, height, look) => (made++, blurredCover(picture, width, height, look));
    const one = cover(() => [10, 20, 30, 255]);
    for (let width = 600; width < 620; width++) blurredOnce(one, width, 400, BACKDROP, make);
    expect(made).toBe(20);
    blurredOnce(one, 619, 400, BACKDROP, make);
    expect(made).toBe(20);
    blurredOnce(one, 600, 400, BACKDROP, make);
    expect(made).toBe(21);
  });
});
