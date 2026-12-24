import { describe, expect, test } from "bun:test";
import { arrowTo, coversIn, type HomeState, homeShows, homeTitle } from "./home";

test("the_title_is_a_greeting_only_to_who_is_signed_in", () => {
  const at = (hour: number) => homeTitle(true, hour);
  expect([0, 4, 5, 11, 12, 17, 18, 23].map(at)).toEqual(["goodEvening", "goodEvening", "goodMorning", "goodMorning", "goodAfternoon", "goodAfternoon", "goodEvening", "goodEvening"]);
  expect(homeTitle(false, 9)).toBe("homeTitle");
});

test("how_many_covers_a_row_has", () => {
  expect([360, 439, 440, 599, 600, 712, 1280].map(coversIn)).toEqual([2, 2, 3, 3, 4, 4, 4]);
});

test("what_there_was_stays_whatever_failed", () => {
  const home: HomeState = { shelves: [], signedIn: false, fresh: false, more: false, error: null };
  const shelves = [{ title: "One", items: [] }];
  expect([null, home, { ...home, error: "network" as const }, { ...home, shelves, error: "network" as const }, { ...home, shelves }].map(homeShows)).toEqual([
    "loading",
    "loading",
    "failed",
    "shelves",
    "shelves",
  ]);
});

describe("the arrows", () => {
  const counts = [6, 2, 4];
  const cases: [string, [number, number], [number, number] | null][] = [
    ["ArrowRight", [0, 0], [0, 1]],
    ["ArrowRight", [0, 5], null],
    ["ArrowLeft", [0, 0], null],
    ["ArrowLeft", [2, 3], [2, 2]],
    ["ArrowDown", [0, 5], [1, 1]],
    ["ArrowDown", [2, 0], null],
    ["ArrowUp", [1, 1], [0, 1]],
    ["ArrowUp", [0, 1], null],
    ["Enter", [0, 1], null],
  ];
  for (const [key, [shelf, item], to] of cases) {
    test(`${key} from ${shelf}, ${item}`, () => expect(arrowTo({ shelf, item }, key, counts)).toEqual(to && { shelf: to[0], item: to[1] }));
  }
});
