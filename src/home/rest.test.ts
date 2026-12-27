import { expect, test } from "bun:test";
import { restAt } from "./rest";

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
