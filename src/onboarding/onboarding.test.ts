import { describe, expect, test } from "bun:test";
import { HOME_SIZE } from "../home/home";
import { FIRST_SETTINGS, type WindowSettings } from "../lib/forms";
import { STRINGS } from "../lib/i18n";
import { around, demoActs, DEMO_SIZES, demoSettings, demoView, formAt, INK, inkAt, openAt, placesFor, placeState, seen, SONG_MS, songFrom, songLines, SUNG_MS } from "./onboarding";

const LOCALES = Object.keys(STRINGS) as (keyof typeof STRINGS)[];
const verse = (nth: number) => songLines("en")[nth].timestampMs!;

describe("the demonstration's song", () => {
  test("its_lines_and_words_go_one_after_another_to_the_end_of_the_song", () => {
    for (const locale of LOCALES) {
      const lines = songLines(locale);
      expect(new Set(lines.map((line) => line.id)).size).toBe(lines.length);
      lines.forEach((line, at) => {
        const ends = lines[at + 1]?.timestampMs ?? SONG_MS;
        expect(line.words!.map((word) => word.text).join(" ")).toBe(line.text);
        expect(line.words![0].startMs).toBe(line.timestampMs!);
        expect(line.words!.at(-1)!.endMs).toBeLessThan(ends);
      });
      expect(lines.map((line) => line.timestampMs)).toEqual(songLines("en").map((line) => line.timestampMs));
    }
  });

  test("the_window_takes_a_form_at_its_verse_the_first_time_only", () => {
    const verses = Array.from({ length: 14 }, (_, nth) => formAt(verse(nth) + 500));
    expect(verses).toEqual([null, null, null, "one", "bar", "two", null, null, null, null, null, null, null, null]);
  });

  test("the_places_come_as_the_last_verse_is_sung_before_it_begins_again", () => {
    expect(SUNG_MS).toBeGreaterThanOrEqual(songLines("en")[6].words!.at(-1)!.endMs - 1);
    expect(SUNG_MS).toBeLessThan(verse(7));
  });

  test("the_window_shows_it_as_any_players_song", () => {
    const view = demoView("pt-BR", songLines("pt-BR"), "data:image/jpeg,", songFrom(5_000));
    expect(view).toMatchObject({ status: "found", synced: true, videoId: null, player: null, artwork: { status: "found" }, clock: { playing: true, positionMs: 0, atMs: 5_000 } });
  });

  test("the_windows_controls_move_its_clock", () => {
    const clock = songFrom(1_000);
    const later = 1_000 + verse(2) + 300;
    expect(demoActs(clock, { kind: "playPause" }, later)).toMatchObject({ playing: false, positionMs: verse(2) + 300, atMs: later });
    expect(demoActs(clock, { kind: "next" }, later).positionMs).toBe(verse(3));
    expect(demoActs(clock, { kind: "previous" }, later).positionMs).toBe(verse(1));
    expect(demoActs(clock, { kind: "previous" }, 1_100).positionMs).toBe(0);
    expect(demoActs(clock, { kind: "seek", positionMs: SONG_MS * 2 }, later).positionMs).toBeLessThan(SONG_MS);
    // Before it begins, it is at its beginning.
    expect(demoActs(clock, { kind: "playPause" }, 0).positionMs).toBe(0);
  });
});

describe("the settings after the first opening", () => {
  const own = (over: Partial<WindowSettings>): WindowSettings => ({ ...FIRST_SETTINGS, ...over });

  test("who_never_had_a_window_starts_in_the_one_they_saw", () => {
    expect(seen(FIRST_SETTINGS, null)).toEqual(own({ onboarded: true, twoColumns: true, lastColumnSize: [332, 528], lastWideSize: [712, 470] }));
    expect<object>(DEMO_SIZES.two).toEqual(HOME_SIZE); // on to Home, nothing changes size
  });

  test("the_persons_own_window_comes_back", () => {
    expect(seen(own({ dockLocked: true, twoColumns: false }), null)).toMatchObject({ onboarded: true, dockLocked: true, twoColumns: false });
    const sized = own({ lastColumnSize: [400, 640] });
    expect(seen(sized, null)).toMatchObject({ dockLocked: false, twoColumns: false, lastColumnSize: [400, 640] });
    expect(demoSettings(sized)).toMatchObject({ dockLocked: false, twoColumns: true, lastColumnSize: [332, 528], onboarded: false });
  });

  test("a_size_given_to_the_window_there_stays", () => {
    const sized = own({ twoColumns: true, lastColumnSize: [400, 640], lastWideSize: [900, 560] });
    expect(seen(sized, null, demoSettings(sized))).toMatchObject({ lastColumnSize: [400, 640], lastWideSize: [900, 560] });
    expect(seen(sized, "two", { ...demoSettings(sized), lastWideSize: [800, 500] })).toMatchObject({ lastColumnSize: [400, 640], lastWideSize: [800, 500] });
    expect(seen(FIRST_SETTINGS, "two", { ...demoSettings(FIRST_SETTINGS), lastWideSize: [800, 500] })).toMatchObject({ lastColumnSize: [332, 528], lastWideSize: [800, 500] });
  });

  test("the_form_picked_there_stays", () => {
    expect(seen(FIRST_SETTINGS, "bar")).toMatchObject({ dockLocked: true, twoColumns: true });
    expect(seen(FIRST_SETTINGS, "one")).toMatchObject({ dockLocked: false, twoColumns: false });
    expect(seen(own({ dockLocked: true }), "two")).toMatchObject({ dockLocked: false, twoColumns: true });
  });
});

describe("the places to listen", () => {
  test("the_browser_is_there_only_where_the_extension_can_be_had", () => {
    expect([placesFor("none"), placesFor("new"), placesFor("met")].map((places) => places.includes("youtube"))).toEqual([false, true, true]);
  });

  test("each_says_what_is_true_of_it", () => {
    const now = { account: "out", signIn: "closed", offer: "new" } as const;
    expect([placeState("spotify", now), placeState("appleMusic", now)]).toEqual(["done", "done"]);
    expect(placeState("ytmusic", now)).toBe("ask");
    expect(placeState("ytmusic", { ...now, signIn: "open" })).toBe("busy");
    expect(placeState("ytmusic", { ...now, signIn: "failed" })).toBe("ask");
    expect(placeState("ytmusic", { ...now, account: "in" })).toBe("done");
    expect([placeState("youtube", now), placeState("youtube", { ...now, offer: "met" })]).toEqual(["ask", "done"]);
  });
});

describe("the mark", () => {
  const points = (path: string) => path.slice(1).split("L").map((point) => point.split(" ").map(Number));

  test("it_is_drawn_whole_then_becomes_a_straight_line", () => {
    expect(inkAt(0)).toMatchObject({ drawn: 0, name: 0 });
    expect(inkAt(INK.unnamed[0])).toMatchObject({ drawn: 1, name: 1 });
    const line = points(inkAt(INK.runs[1]).path);
    expect(new Set(line.map(([, y]) => y))).toEqual(new Set([235]));
    expect([line[0][0], line.at(-1)![0]]).toEqual([120, 592]);
  });

  test("on_its_way_it_never_breaks_nor_turns_sharply", () => {
    for (let ms: number = INK.runs[0]; ms <= INK.runs[1]; ms += 30) {
      const at = points(inkAt(ms).path);
      const ways = at.slice(1).map(([x, y], i) => [x - at[i][0], y - at[i][1]]);
      const lengths = ways.map(([x, y]) => Math.hypot(x, y));
      expect(Math.max(...lengths)).toBeLessThan(4);
      for (let i = 1; i < ways.length; i++) {
        const turn = Math.abs(Math.atan2(ways[i][0] * ways[i - 1][1] - ways[i][1] * ways[i - 1][0], ways[i][0] * ways[i - 1][0] + ways[i][1] * ways[i - 1][1]));
        expect(turn).toBeLessThan(0.75);
      }
    }
  });

  test("it_opens_from_the_line_to_all_of_a_window_of_any_size", () => {
    for (const window of [HOME_SIZE, { width: 500, height: 70 }, { width: 1_400, height: 900 }]) {
      expect(openAt(INK.opens[0], window)).toBeNull();
      const first = openAt(INK.opens[0] + 60, window)!;
      expect(first.bottom - first.top).toBeLessThan(1);
      const last = openAt(INK.opens[1], window)!;
      expect(last.over).toBe(true);
      expect([last.left <= 0, last.top < 0, last.right >= window.width, last.bottom > window.height]).toEqual([true, true, true, true]);
      expect(around(first, window).split(",").length).toBe(around(last, window).split(",").length);
    }
  });
});
