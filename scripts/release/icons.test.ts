// The packages' icons are Linea's, on nothing: a ground of any color is a square in the Dock and in the taskbar.
import { expect, setDefaultTimeout, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { inflateSync } from "node:zlib";

setDefaultTimeout(60_000); // for a program that hangs, not for a busy machine

const ICONS = join(import.meta.dir, "../../src-tauri");
const conf = JSON.parse(readFileSync(join(ICONS, "tauri.conf.json"), "utf8"));
const PNG = Buffer.from("\x89PNG", "latin1");

type Image = { size: number; at: (x: number, y: number) => number[] };

/** A square PNG of 8 bits, RGBA: `at` takes parts of its side. */
function decode(png: Buffer): Image {
  const [width, height] = [png.readUInt32BE(16), png.readUInt32BE(20)];
  expect([height, png[24], png[25]]).toEqual([width, 8, 6]);
  const parts: Buffer[] = [];
  for (let i = 8; i < png.length; i += 12 + png.readUInt32BE(i)) {
    if (png.toString("latin1", i + 4, i + 8) === "IDAT") parts.push(png.subarray(i + 8, i + 8 + png.readUInt32BE(i)));
  }
  const raw = inflateSync(Buffer.concat(parts));
  const row = width * 4;
  const out = Buffer.alloc(row * height);
  for (let y = 0; y < height; y += 1) {
    const filter = raw[y * (row + 1)];
    for (let x = 0; x < row; x += 1) {
      const left = x >= 4 ? out[y * row + x - 4] : 0;
      const up = y > 0 ? out[(y - 1) * row + x] : 0;
      const corner = x >= 4 && y > 0 ? out[(y - 1) * row + x - 4] : 0;
      const [a, b, c] = [Math.abs(up - corner), Math.abs(left - corner), Math.abs(left + up - 2 * corner)];
      const paeth = a <= b && a <= c ? left : b <= c ? up : corner;
      out[y * row + x] = raw[y * (row + 1) + 1 + x] + [0, left, up, (left + up) >> 1, paeth][filter];
    }
  }
  const pixel = (part: number) => Math.min(width - 1, Math.floor(part * width));
  return { size: width, at: (x, y) => [...out.subarray(pixel(y) * row + pixel(x) * 4, pixel(y) * row + pixel(x) * 4 + 4)] };
}

/** The PNGs a file is, or has: an .icns and an .ico have one per size, beside the small ones of older kinds. */
function images(file: string): Image[] {
  const bytes = readFileSync(join(ICONS, file));
  const starts: number[] = [];
  for (let i = bytes.indexOf(PNG); i >= 0; i = bytes.indexOf(PNG, i + 1)) starts.push(i);
  return starts.map((start) => decode(bytes.subarray(start, bytes.indexOf("IEND", start) + 8)));
}

test("every_icon_is_lineas_on_nothing", () => {
  expect(conf.bundle.icon.length).toBeGreaterThan(3);
  for (const file of [...conf.bundle.icon, "icons/icon.png"]) {
    const all = images(file);
    expect(all.length).toBeGreaterThan(0);
    for (const { size, at } of all) {
      const said = `${file}, ${size}`;
      expect([said, at(0, 0)[3], at(0.999, 0)[3]]).toEqual([said, 0, 0]);
      // The dark tile, and on it the line that plays.
      const [tile, line] = [at(0.5, 0.2), at(0.35, 0.5)];
      expect([said, tile[3], Math.max(...tile.slice(0, 3)) < 60]).toEqual([said, 255, true]);
      // (Thinner than a pixel at 16, it is still the blue of the tile.)
      expect([said, line[2] > 80 && line[2] > 1.5 * line[0]]).toEqual([said, true]);
    }
  }
});

// macOS paints it as the menu bar asks: it reads the shape alone.
test("the_menu_bar_has_a_shape_of_one_color", () => {
  const [{ size, at }] = images("icons/menu-bar.png");
  expect(size).toBe(36);
  const seen = Array.from({ length: size * size }, (_, i) => at((i % size) / size, Math.floor(i / size) / size));
  expect(seen.filter(([r, g, b, a]) => a > 0 && r + g + b > 0)).toEqual([]);
  expect([at(0, 0)[3], at(0.5, 8 / 36)[3]]).toEqual([0, 255]);
});
