import { describe, expect, test } from "bun:test";
import { TOP_BAR } from "../lib/look";
import { accountOf, adBox, arrowTo, begins, coverSide, coversIn, fieldAt, HOME, type HomeState, homeShows, invitation, retryAfterMs, rowsOf, SHEET, sheetBox } from "./home";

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
  expect([360, 440, 600, 712, 820, 1280].map(coverSide)).toEqual([124, 104, 114, 142, 169, 284]);
});

test("the_search_is_in_the_middle_and_never_under_the_bars_buttons", () => {
  expect(fieldAt(712, { left: 70, right: 552 })).toEqual({ left: 196, width: 320 });
  expect(fieldAt(1280, { left: 70, right: 1120 })).toEqual({ left: 480, width: 320 });
  expect(fieldAt(712, { left: 70, right: 420 })).toEqual({ left: 92, width: 320 }); // pushed aside
  expect(fieldAt(440, { left: 70, right: 280 })).toEqual({ left: 78, width: 194 }); // and narrower
  expect(fieldAt(360, { left: 70, right: 120 })).toBeNull();
});

describe("the rows of the shelves", () => {
  test.each([
    ["the ones that fill the width first, the short ones side by side after them", [1, 3, 20, 10], [4], 4, [[2], [3], [0, 1]]],
    ["the grid an account's Home opens with stays the first", [14, 1, 10, 20], [2, 2], 4, [[0], [1], [2], [3]]],
    ["in a narrow window a shelf of three is not short", [1, 3, 20, 10], [4], 2, [[1], [2], [3], [0]]],
    ["short ones that do not fit together have a row each, the fullest first", [2, 3, 20], [3], 4, [[2], [1], [0]]],
    ["only short ones: the first row is full", [1, 1, 3], [3], 4, [[0, 2], [1]]],
    ["only short ones, and none fills it", [1, 2], [2], 4, [[0, 1]]],
    ["the only one", [1], [1], 4, [[0]]],
    ["none", [], [], 4, []],
    ["the next part goes after what is there, or in the room beside it", [3, 20, 10, 1, 2], [2, 3], 4, [[1], [0, 3], [2], [4]]],
    ["a gallery's, which came at once", [5, 4], [], 4, [[0], [1]]],
  ] as [string, number[], number[], number, number[][]][])("%s", (_, sizes, parts, covers, rows) => expect(rowsOf(sizes, parts, covers)).toEqual(rows));

  test("nothing_there_moves_as_more_comes", () => {
    const sizes = [1, 3, 20, 2, 10, 1, 1, 7, 3, 2, 4, 1];
    for (const covers of [2, 3, 4]) {
      let before: number[][] = [];
      const parts: number[] = [];
      for (const count of [2, 4, 1, 5]) {
        parts.push(count);
        const rows = rowsOf(sizes.slice(0, parts.reduce((a, b) => a + b)), parts, covers);
        before.forEach((row, at) => expect(rows[at].slice(0, row.length)).toEqual(row));
        expect(rows.flat().sort((a, b) => a - b)).toEqual(rows.flat().map((_, at) => at));
        before = rows;
      }
    }
  });
});

test("what_there_was_stays_whatever_failed", () => {
  const home: HomeState = { shelves: [], signedIn: false, fresh: false, more: false, error: null, stillIn: false, outdated: false, parts: [] };
  const shelves = [{ title: "One", items: [] }];
  expect([null, home, { ...home, error: "network" as const }, { ...home, shelves, error: "network" as const }, { ...home, shelves }].map(homeShows)).toEqual([
    "loading",
    "loading",
    "failed",
    "shelves",
    "shelves",
  ]);
});

test("the_pill_says_only_the_new_version", () => {
  const home = (more: Partial<HomeState>): HomeState => ({ shelves: [], parts: [], signedIn: true, fresh: true, more: false, error: null, stillIn: false, outdated: false, ...more });
  const update = { kind: "ready", version: "0.2.0" } as const;
  expect(invitation(home({}), null, false)).toBeNull();
  expect(invitation(home({}), update, false)).toBe("ready");
  expect(invitation(home({}), { kind: "available", version: "0.2.0" }, false)).toBe("available");
  expect(invitation(home({ signedIn: false }), null, false)).toBeNull();
  expect(invitation(home({ signedIn: false }), update, false)).toBe("ready");
  expect(invitation(home({ signedIn: false }), { kind: "available", version: "0.2.0" }, false)).toBe("available");
  // With YouTube Music out of reach the version is still said.
  expect(invitation(home({ signedIn: false, fresh: false }), update, false)).toBe("ready");
  expect(invitation(null, update, false)).toBe("ready");
  expect(invitation(home({ stillIn: true }), update, false)).toBeNull(); // the account that did not go is said there
  for (const signedIn of [true, false]) expect(invitation(home({ signedIn }), update, true)).toBeNull();
});

test("the_way_in_is_offered_once_youtube_music_says_nobody_is_in_or_does_not_open", () => {
  const home = (signedIn: boolean, fresh: boolean): HomeState => ({ shelves: [], parts: [], signedIn, fresh, more: false, error: null, stillIn: false, outdated: false });
  expect([home(false, false), home(false, true), home(true, false), home(true, true)].map(accountOf)).toEqual(["unknown", "out", "in", "in"]);
  expect([home(false, false), home(true, false)].map((of) => accountOf({ ...of, error: "changed" }))).toEqual(["out", "in"]);
});

test("a_home_that_does_not_come_is_asked_for_less_and_less_often", () => {
  expect([1, 2, 3, 4, 5, 6, 60].map(retryAfterMs)).toEqual([5_000, 10_000, 20_000, 40_000, 60_000, 60_000, 60_000]);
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
  // A tiling window manager may give less than the least: whole, and under the window's bar.
  for (const height of [300, 260, 200, 100]) {
    const box = adBox({ width: 820, height });
    expect(box.height).toBeCloseTo((box.width * 9) / 16);
    if (box.height > 0) expect(box.y).toBeGreaterThanOrEqual(TOP_BAR.height + 16 - 0.001);
  }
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
