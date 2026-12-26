import { describe, expect, test } from "bun:test";
import { HOME_SIZE } from "../home/home";
import { FIRST_SETTINGS } from "../lib/forms";
import { after, around, DEMO, heroShape, LINE, LINE_MS, placesFor, placeState, sceneAfter, SCENES, shownForms, STAGE, stageIn, sungAt, untouched, waveIn, wavePath, windowBox } from "./onboarding";

const BIG = { width: 1000, height: 538 };

describe("the first opening", () => {
  test("the_scenes_follow_one_another_and_the_last_one_stays", () => {
    expect(SCENES.map(sceneAfter)).toEqual(["lyric", "forms", "places", "play", "play"]);
  });

  test("the_stage_is_home_as_it_opens_and_stays_in_the_middle_of_any_window", () => {
    expect<object>(STAGE).toEqual(HOME_SIZE);
    expect(stageIn(HOME_SIZE)).toEqual({ scale: 1, x: 0, y: 0 });
    const { scale, x, y } = stageIn(BIG);
    expect(y).toBeCloseTo(0);
    expect(2 * x + STAGE.width * scale).toBeCloseTo(BIG.width);
    const whole = windowBox(BIG);
    expect([x + whole.x * scale, y + whole.y * scale, whole.width * scale, whole.height * scale].map(Math.round)).toEqual([0, 0, 1000, 538]);
  });

  test("every_shape_is_on_the_stage_and_holds_its_own", () => {
    for (const shown of ["full", "one", "two", "bar", "strip"] as const) {
      const { box, lyrics, cover } = heroShape(shown, HOME_SIZE);
      expect(box.x >= 0 && box.y >= 0 && box.x + box.width <= STAGE.width && box.y + box.height <= STAGE.height).toBe(true);
      expect(lyrics.x + lyrics.width <= box.width && lyrics.y + lyrics.height <= box.height).toBe(true);
      if (cover.shows) expect(cover.x + cover.side <= box.width && cover.y + cover.side <= box.height).toBe(true);
    }
    expect(LINE.x * 2 + LINE.width).toBe(STAGE.width);
  });

  test("the_strip_and_the_browser_are_shown_only_where_the_extension_can_be_had", () => {
    expect(shownForms("none")).toEqual(["one", "two", "bar"]);
    expect(shownForms("new")).toContain("strip");
    expect([placesFor("none"), placesFor("new"), placesFor("met")].map((places) => places.includes("browser"))).toEqual([false, true, true]);
    expect(after(shownForms("none"), "bar")).toBe("one");
  });

  test("each_place_says_what_is_true_of_it", () => {
    const now = { account: "out", signIn: "closed", offer: "new" } as const;
    expect(placeState("ytmusic", now)).toBe("ask");
    expect(placeState("ytmusic", { ...now, signIn: "open" })).toBe("busy");
    expect(placeState("ytmusic", { ...now, signIn: "failed" })).toBe("ask");
    expect(placeState("ytmusic", { ...now, account: "in" })).toBe("done");
    expect([placeState("browser", now), placeState("browser", { ...now, offer: "met" })]).toEqual(["ask", "done"]);
    expect(placeState("players", now)).toBe("done");
  });

  test("the_words_are_sung_one_after_another_and_the_song_goes_around", () => {
    const { lines } = DEMO["pt-BR"];
    expect(sungAt(lines, -500)).toEqual({ line: 0, words: [0, 0, 0, 0, 0] });
    const half = sungAt(lines, LINE_MS * 0.43);
    expect(half.words[0]).toBe(1);
    expect(half.words[4]).toBe(0);
    expect(sungAt(lines, LINE_MS * 0.95).words).toEqual([1, 1, 1, 1, 1]);
    expect(sungAt(lines, LINE_MS * lines.length).line).toBe(0);
    // One line each in the narrowest of the shapes.
    for (const demo of Object.values(DEMO)) for (const line of demo.lines) expect(line.length).toBeLessThanOrEqual(22);
  });

  test("the_first_song_is_seen_in_two_columns_by_who_never_had_a_window", () => {
    expect(untouched(FIRST_SETTINGS)).toBe(true);
    expect([{ dockLocked: true }, { twoColumns: true }, { lastColumnSize: [400, 600] as [number, number] }].some((one) => untouched({ ...FIRST_SETTINGS, ...one }))).toBe(false);
  });

  test("the_window_opens_from_the_line", () => {
    const from = waveIn(HOME_SIZE);
    expect(from).toEqual({ x: 226, y: 277, width: 260, height: 2 });
    const [start, end] = [around(from, HOME_SIZE), around({ x: 0, y: 0, ...HOME_SIZE }, HOME_SIZE)];
    expect(start.split(",").length).toBe(end.split(",").length); // the same points, or nothing goes from one to the other
    expect(wavePath(0, 0)).toMatch(/^M226 278\.0 .* 486 278\.0$/);
  });
});
