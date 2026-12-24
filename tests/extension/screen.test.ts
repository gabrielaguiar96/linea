import { expect, test } from "bun:test";
import { boxOf, green, magenta, readBmp } from "./screen";

/** A BMP of `rows`, one letter per pixel: `m`agenta, `g`reen, white for anything else. */
function bmp(rows: string[], { topDown = false, bits = 24 } = {}): Buffer {
  const [width, height] = [rows[0].length, rows.length];
  const stride = Math.ceil((width * bits) / 32) * 4;
  const file = Buffer.alloc(54 + stride * height);
  file.write("BM", "latin1");
  file.writeUInt32LE(54, 10);
  file.writeInt32LE(width, 18);
  file.writeInt32LE(topDown ? -height : height, 22);
  file.writeUInt16LE(bits, 28);
  const bgr: Record<string, number[]> = { m: [255, 0, 255], g: [0, 255, 0] };
  rows.forEach((row, y) => [...row].forEach((letter, x) => file.set(bgr[letter] ?? [255, 255, 255], 54 + (topDown ? y : height - 1 - y) * stride + (x * bits) / 8)));
  return file;
}

test("a_colors_box_is_found_whatever_the_order_of_the_rows", () => {
  const rows = [".......", ".mmmm..", ".gggm..", "......m"];
  for (const shape of [{}, { topDown: true }, { bits: 32 }]) {
    const screen = readBmp(bmp(rows, shape));
    // The stray pixel, alone in its row and its column, is no part of it.
    expect(boxOf(screen, magenta, 2)).toEqual({ x: 4, y: 1, width: 1, height: 1 });
    expect(boxOf(screen, magenta, 1)).toEqual({ x: 1, y: 1, width: 6, height: 3 });
    expect(boxOf(screen, green, 1)).toEqual({ x: 1, y: 2, width: 3, height: 1 });
    expect(boxOf(screen, magenta, 1, { x: 2, y: 1, width: 9, height: 2 })).toEqual({ x: 2, y: 1, width: 3, height: 2 });
  }
  expect(boxOf(readBmp(bmp(["..", ".."])), green, 1)).toBeNull();
});
