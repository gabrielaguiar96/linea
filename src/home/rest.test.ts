import { expect, test } from "bun:test";
import { firstFor, restAt, rests } from "./rest";

test("it_rests_on_whole_steps_the_way_it_was_going", () => {
  const at = (from: number, now: number) => restAt(from, now, 200, 1000);
  expect(at(0, 0)).toBe(0);
  expect(at(0, 53)).toBe(200); // a notch of the wheel is a shelf
  expect(at(200, 147)).toBe(0);
  expect(at(400, 402)).toBe(400); // nothing moved
  expect(at(0, 310)).toBe(400); // further than a step, the nearest
  expect(at(0, 290)).toBe(200);
  expect(at(1000, 420)).toBe(400);
  expect(at(1000, 1000)).toBe(1000);
  expect(at(0, 5000)).toBe(1000);
  expect(at(0, -30)).toBe(0); // the end's bounce
});

test("steps_that_are_not_whole_pixels_and_a_list_with_nothing_to_scroll", () => {
  expect(restAt(113.4, 150, 113.4, 453.6)).toBeCloseTo(226.8);
  expect(restAt(113.2, 60, 113.4, 453.6)).toBe(0); // read back a little off
  expect(restAt(0, 40, 200, 0)).toBe(0);
});

test("what_the_keys_reach_comes_in_whole_and_moves_nothing_that_shows_it", () => {
  expect(firstFor(6, 0, 6)).toBe(1);
  expect(firstFor(5, 0, 6)).toBe(0);
  expect(firstFor(2, 3, 6)).toBe(2);
  expect(firstFor(9, 0, 1)).toBe(9);
});

test("places_that_change_size_show_what_they_showed_though_a_row_above_was_parted", async () => {
  const heard: Record<string, () => void> = {};
  const node = { scrollTop: 0, clientHeight: 400, scrollHeight: 2000, scrollTo: ({ top }: { top: number }) => (node.scrollTop = top), addEventListener: (name: string, then: () => void) => (heard[name] = then), removeEventListener() {} };
  const together = [[0], [1, 2], [3], [4]];
  const apart = [[0], [1], [2], [3], [4]];
  const list = (step: number, rows: number[][]) => ({ axis: "y" as const, step, rows, calm: () => true });
  const rest = rests(node as unknown as HTMLElement, list(200, together));
  rest.update(list(150, apart));
  expect(node.scrollTop).toBe(0); // the top is the top
  rest.update(list(200, together));
  node.scrollTop = 400;
  heard.scroll();
  await Bun.sleep(200);
  rest.update(list(150, apart));
  expect(node.scrollTop).toBe(3 * 150);
  rest.update(list(200, together));
  expect(node.scrollTop).toBe(2 * 200);
  rest.destroy();
});

test("places_that_change_size_on_the_persons_way_somewhere_show_where_it_was_going", async () => {
  const heard: Record<string, (event?: unknown) => void> = {};
  const node = { scrollTop: 0, clientHeight: 400, scrollHeight: 2000, scrollTo: ({ top, behavior }: { top: number; behavior: string }) => behavior === "instant" && (node.scrollTop = top), addEventListener: (name: string, then: () => void) => (heard[name] = then), removeEventListener() {} };
  const list = (step: number) => ({ axis: "y" as const, step, calm: () => false });
  const rest = rests(node as unknown as HTMLElement, list(200));
  node.scrollTop = 610;
  heard.scroll();
  rest.update(list(150));
  expect(node.scrollTop).toBe(3 * 150);
  await Bun.sleep(200);
  expect(node.scrollTop).toBe(3 * 150); // nothing was left to settle
  // On its own slide it is where the slide goes, however far it got.
  node.scrollTop = 500;
  heard.scroll();
  await Bun.sleep(200); // slides to 600
  node.scrollTop = 520;
  heard.scroll();
  rest.update(list(200));
  expect(node.scrollTop).toBe(4 * 200);
  rest.destroy();
});
