import { expect, test } from "bun:test";
import { type Resize, quietWith } from "./resize-recorder";

/** Whether it is quiet, with the window at 600 × 600 and a page that says this of itself, 10 s in. */
function quiet(page: { size: [number, number]; last: Resize }): Promise<boolean> {
  const evaluate = async () => JSON.stringify([10_000, ...page.size, page.last]);
  return quietWith((condition) => condition(), evaluate, async () => ({ width: 600, height: 600 }), 1_000)().catch(() => false);
}

test("a_page_that_has_not_heard_of_the_windows_size_is_not_quiet", async () => {
  // Nothing for five seconds, but of the size before (or the recorder's first one, with no event yet).
  expect(await quiet({ size: [320, 300], last: [5_000, 320, 300, "idle"] })).toBe(false);
  // The size is in, its event not yet.
  expect(await quiet({ size: [600, 600], last: [5_000, 320, 300, ""] })).toBe(false);
  expect(await quiet({ size: [600, 600], last: [9_500, 600, 600, "column"] })).toBe(false);
  expect(await quiet({ size: [600, 600], last: [8_900, 600, 600, "column"] })).toBe(true);
});
