import { expect, test } from "bun:test";
import { boxOf, green, magenta, painted, readBmp } from "./screen";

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

/** A screen that shows the next of `frames` at each capture, and stays at the last. */
function drawing(...frames: string[][]) {
  let taken = 0;
  return () => readBmp(bmp(frames[Math.min(taken++, frames.length - 1)]));
}
const both = (screen: ReturnType<typeof readBmp>) => ({ video: boxOf(screen, magenta, 1), over: boxOf(screen, green, 1) });

test("a_window_not_painted_yet_is_captured_again_until_all_of_it_is_there", async () => {
  const seen = await painted(both, 5_000, drawing(["...", ".g."], ["...", ".g."], ["mmm", ".g."], ["m..", "g.."]));
  // The first capture with both is the one measured: a wrong place is never looked at twice.
  expect(seen).toEqual({ boxes: { video: { x: 0, y: 0, width: 3, height: 1 }, over: { x: 1, y: 1, width: 1, height: 1 } }, captures: 3 });
});

test("one_that_never_is_painted_is_given_up_with_what_was_there", async () => {
  const since = Date.now();
  const seen = await painted(both, 300, drawing(["...", ".g."]));
  expect(seen.boxes).toEqual({ video: null, over: { x: 1, y: 1, width: 1, height: 1 } });
  expect(seen.captures).toBeGreaterThan(1);
  expect(Date.now() - since).toBeLessThan(2_000);
});
