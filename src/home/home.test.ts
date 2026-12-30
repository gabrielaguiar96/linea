import { describe, expect, test } from "bun:test";
import { TOP_BAR } from "../lib/look";
import { accountOf, adBox, appItems, arrowTo, begins, fieldAt, footOf, gridOf, HOME, HOME_MIN, type HomeState, homeShows, invitation, newest, retryAfterMs, rowsOf, rowsOver, SHEET, sheetBox, SHELF, spanOf, WORDS } from "./home";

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

test("with_no_tray_the_menu_has_what_only_the_tray_had", () => {
  const { settings, app } = appItems({ romanize: true, checkUpdates: false });
  expect(settings.map(({ item, on }) => [item, on])).toEqual([["romanize", true], ["check-updates", false]]);
  expect(app.map(({ item, on }) => [item, on])).toEqual([["logs", undefined], ["quit", undefined]]);
  expect(appItems({ romanize: false, checkUpdates: null }).settings.map(({ item }) => item)).toEqual(["romanize"]); // a build that looks for no version
});

describe("the grid of the window", () => {
  const widths = [360, 420, 440, 600, 712, 820, 1000, 1280, 1400, 2000];
  const heights = [HOME_MIN.height, 420, 470, 520, 600, 700, 900, 1200];
  const all = widths.flatMap((width) => heights.flatMap((height) => [false, true].flatMap((song) => [false, true].map((said) => ({ width, height, song, said })))));

  test("whole_shelves_fill_the_height_and_whole_covers_the_width_from_margin_to_margin", () => {
    for (const { width, height, song, said } of all) {
      const grid = gridOf({ width, height }, footOf(song, said));
      const at = `${width}x${height}${song ? ", a song" : ""}${said ? ", a notice" : ""}`;
      expect([at, grid.shelves * grid.pitch + grid.left]).toEqual([at, height - TOP_BAR.height - footOf(song, said)]);
      expect(grid.left).toBeLessThan(grid.shelves);
      expect(spanOf(grid, grid.covers)).toBeCloseTo(width - 2 * HOME.sideX);
      expect(grid.gap).toBeGreaterThanOrEqual(14);
      // Neither tiny nor huge.
      expect(grid.side).toBeGreaterThanOrEqual(88);
      expect(grid.side).toBeLessThan(290);
    }
  });

  test("the_words_at_their_tallest_end_before_the_next_shelf", () => {
    for (const { width, height, song, said } of all) {
      const grid = gridOf({ width, height }, footOf(song, said));
      if (grid.words === "none") continue;
      const { title, detail } = WORDS[grid.words];
      for (const titles of [1, 2, 3]) {
        const words = titles * title.line + (SHELF.lines - titles) * detail.line;
        if (SHELF.lines - titles > 2) continue;
        expect(grid.above + SHELF.head + SHELF.lift + grid.side + SHELF.under + words + 4).toBeLessThanOrEqual(grid.pitch);
      }
    }
  });

  test("what_it_is_as_it_opens_and_with_a_song", () => {
    const seen = (width: number, height: number, song: boolean) => {
      const { shelves, covers, side } = gridOf({ width, height }, footOf(song, false));
      return [shelves, covers, side];
    };
    expect(seen(712, 470, false)).toEqual([2, 6, 98]);
    expect(seen(712, 470, true)).toEqual([1, 3, 212]);
    expect(seen(1000, 700, false)).toEqual([2, 5, 179]);
    expect(seen(360, 600, true)).toEqual([2, 3, 94]);
  });

  test("what_is_said_at_the_bottom_takes_its_room_as_the_songs_bar_does", () => {
    expect([footOf(false, false), footOf(true, false), footOf(false, true), footOf(true, true)]).toEqual([0, HOME.bar, HOME.said, HOME.bar + HOME.said]);
    const seen = (song: boolean) => {
      const { shelves, covers, side } = gridOf({ width: 712, height: 470 }, footOf(song, true));
      return [shelves, covers, side];
    };
    expect(seen(false)).toEqual([1, 3, 212]);
    expect(seen(true)).toEqual([1, 4, 155]);
  });

  test("only_the_lowest_windows_leave_the_words_out_and_only_over_what_is_said", () => {
    const bare = all.filter(({ width, height, song, said }) => gridOf({ width, height }, footOf(song, said)).words === "none");
    expect(bare.length).toBeGreaterThan(0);
    for (const { height, said } of bare) expect([said, height < 420]).toEqual([true, true]);
  });

  test("a_window_some_system_made_smaller_still_has_covers", () => {
    for (const [width, height] of [[360, 150], [200, 470], [120, 90]]) {
      const grid = gridOf({ width, height }, HOME.bar);
      expect(grid.shelves).toBe(1);
      expect(grid.covers).toBeGreaterThanOrEqual(2);
      expect(grid.side).toBeGreaterThan(0);
    }
  });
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

  test("a_song_or_a_notice_that_comes_changes_no_order_and_only_parts_what_no_longer_fits_side_by_side", () => {
    // Five covers are short in a row of six, and would go first in one of three.
    const sizes = [5, 8, 3, 2, 10];
    const rows = rowsOf(sizes, [4], 6);
    expect(rows).toEqual([[1], [0], [2, 3], [4]]);
    expect(rowsOver(rows, sizes, 3)).toEqual([[1], [0], [2], [3], [4]]);
    expect(rowsOf(sizes, [4], 3)[0]).toEqual([0]); // the first one in a window as narrow as that
    expect(rowsOver(rows, sizes, 6)).toEqual(rows);
    expect(rowsOver(rows, sizes, 9)).toEqual(rows);
    expect(rowsOver([], [], 3)).toEqual([]);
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

test("an_answer_that_comes_after_newer_news_changes_nothing", () => {
  const shown: unknown[] = [];
  const takes = newest(({ error }) => shown.push(error));
  const news = { shelves: [], parts: [], signedIn: false, fresh: false, more: false, error: null, stillIn: false, outdated: false };
  takes({ ...news, seq: 7 });
  takes({ ...news, seq: 9, error: "consent" });
  takes({ ...news, seq: 8 }); // asked for before that one, and here after it
  expect(shown).toEqual([null, "consent"]);
  takes({ ...news, seq: 10 });
  expect(shown).toEqual([null, "consent", null]);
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
  expect(adBox({ width: 820, height: 560 }, footOf(true, true)).y).toBe(560 - HOME.bar - HOME.said - 16 - 180); // over what is said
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
