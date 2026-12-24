import { describe, expect, test } from "bun:test";
import { adBox, arrowTo, begins, coversIn, fieldAt, HOME, type HomeState, homeShows, homeTitle, SHEET, sheetBox } from "./home";

test("the_title_is_a_greeting_only_to_who_is_signed_in", () => {
  const at = (hour: number) => homeTitle(true, hour);
  expect([0, 4, 5, 11, 12, 17, 18, 23].map(at)).toEqual(["goodEvening", "goodEvening", "goodMorning", "goodMorning", "goodAfternoon", "goodAfternoon", "goodEvening", "goodEvening"]);
  expect(homeTitle(false, 9)).toBe("homeTitle");
});

test("what_was_left_paused_is_nothing_playing_until_it_plays", () => {
  const clock = (playing: boolean) => ({ positionMs: 0, durationMs: 1000, playing, rate: 1, capturedAtMs: 0 }) as never;
  const tab = { title: "A video", videoId: null, player: null, clock: clock(false) };
  expect(begins(false, { ...tab, title: null, clock: null })).toBe(false);
  expect(begins(false, tab)).toBe(false);
  expect(begins(false, { ...tab, clock: clock(true) })).toBe(true);
  expect(begins(true, tab)).toBe(true); // paused after it played
  expect(begins(true, { ...tab, title: null, clock: null })).toBe(false); // and gone: the next one begins anew
  expect(begins(false, { ...tab, videoId: "lineaplay01" })).toBe(true); // Linea's own, loading or paused
});

test("how_many_covers_a_row_has", () => {
  expect([360, 439, 440, 599, 600, 712, 1280].map(coversIn)).toEqual([2, 2, 3, 3, 4, 4, 4]);
});

test("the_search_is_in_the_middle_and_never_under_the_bars_buttons", () => {
  expect(fieldAt(712, { left: 70, right: 552 })).toEqual({ left: 196, width: 320 });
  expect(fieldAt(1280, { left: 70, right: 1120 })).toEqual({ left: 480, width: 320 });
  expect(fieldAt(712, { left: 70, right: 420 })).toEqual({ left: 92, width: 320 }); // pushed aside
  expect(fieldAt(440, { left: 70, right: 280 })).toEqual({ left: 78, width: 194 }); // and narrower
  expect(fieldAt(360, { left: 70, right: 120 })).toBeNull();
});

test("what_there_was_stays_whatever_failed", () => {
  const home: HomeState = { shelves: [], signedIn: false, fresh: false, more: false, error: null, stillIn: false };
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

test("an_ad_is_in_the_corner_above_the_songs_bar_and_whole_in_a_narrow_window", () => {
  expect(adBox({ width: 820, height: 560 })).toEqual({ x: 484, y: 560 - HOME.bar - 16 - 180, width: 320, height: 180 });
  expect(adBox({ width: 320, height: 560 })).toEqual({ x: 16, y: 560 - HOME.bar - 16 - 162, width: 288, height: 162 });
});

describe("the sheet of the sign-in", () => {
  test("googles_page_has_420_px_in_the_least_window_it_is_given_and_ends_before_the_sheet", () => {
    const { x, y, width, height, page } = sheetBox(SHEET.window);
    expect(page.height).toBeGreaterThanOrEqual(420);
    expect([page.x, page.width]).toEqual([x, width]);
    expect(page.y - y).toBe(SHEET.head);
    expect(y + height - (page.y + page.height)).toBe(SHEET.foot);
  });
  test("it_is_in_the_middle_and_grows_no_further_than_its_size", () => {
    const box = sheetBox({ width: 1280, height: 800 });
    expect([box.x, box.y, box.width, box.height]).toEqual([440, 90, SHEET.maxWidth, SHEET.maxHeight]);
  });
});
