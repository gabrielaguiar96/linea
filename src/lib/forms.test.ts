import { describe, expect, test } from "bun:test";
import { FIRST_SETTINGS, type Form, type FormButton, type PlayerView, type WindowSettings, formOf, hasClip, kept, press, sizeOf, twoColumnsOf, viewLit } from "./forms";
import type { QueueItem } from "./state";

const ROOM = { width: Infinity, height: Infinity };
const item = (thumbnailUrl: string | null): QueueItem => ({ videoId: "a", from: "innertube", thumbnailUrl });
const song = item("https://yt3.googleusercontent.com/art=w544-h544-l90-rj");
const clip = item("https://i.ytimg.com/vi/a/hq720.jpg");

describe("the window's forms", () => {
  test("the_size_is_the_form", () => {
    for (const [width, height, locked, form] of [
      [600, 600, false, "one"],
      [639, 480, false, "one"],
      [640, 480, false, "two"],
      [960, 220, false, "bar"],
      [960, 480, true, "bar"],
    ] as const) {
      expect(formOf({ width, height }, locked), `${width}x${height}, locked ${locked}`).toBe(form);
    }
  });

  test("every_button_in_every_form", () => {
    // The button: where it goes from one column, two columns and the bar (whose last tall form was two columns).
    const table: Record<FormButton, [Form, Form, Form]> = {
      one: ["one", "one", "one"],
      two: ["two", "two", "two"],
      bar: ["bar", "bar", "bar"],
      expand: ["one", "two", "two"],
      music: ["one", "two", "bar"],
      video: ["two", "two", "two"],
    };
    for (const [button, goes] of Object.entries(table) as [FormButton, [Form, Form, Form]][]) {
      for (const [i, form] of (["one", "two", "bar"] as const).entries()) {
        for (const view of ["music", "video"] as PlayerView[]) {
          const chosen = button === "music" || button === "video" ? button : view;
          expect(press(button, { form, view, twoColumns: form !== "one" }), `${button} from ${form}, ${view}`).toEqual({ form: goes[i], view: chosen });
        }
      }
    }
  });

  test("the_clip_shows_only_where_there_is_one_and_the_choice_stays", () => {
    expect([hasClip(null), hasClip(song), hasClip(clip), hasClip(item(null))]).toEqual([false, false, true, true]);
    expect(hasClip({ ...song, pair: { videoId: "clip", kind: "video" } })).toBe(true);
    expect(twoColumnsOf(clip, "video")).toBe("clip");
    expect(twoColumnsOf(clip, "music")).toBe("cover");
    expect(twoColumnsOf(song, "video")).toBe("cover");
    // Another player's track.
    expect(twoColumnsOf(null, "video")).toBe("cover");
  });

  test("the_recording_that_plays_is_lit_in_every_form_and_a_lone_clip_only_where_it_shows", () => {
    const both = { ...song, pair: { videoId: "clip", kind: "video" as const } };
    for (const shown of [true, false]) expect([viewLit(both, "video", shown), viewLit(both, "music", shown), viewLit(song, "video", shown), viewLit(null, "video", shown)]).toEqual(["video", "music", null, null]);
    expect([viewLit(clip, "video", true), viewLit(clip, "video", false)]).toEqual(["video", "music"]);
  });

  test("each_form_comes_back_at_its_own_size", () => {
    let settings: WindowSettings = { ...FIRST_SETTINGS };
    expect(sizeOf("one", "cover", settings, ROOM)).toEqual({ width: 600, height: 600 });
    expect(sizeOf("two", "cover", settings, ROOM)).toEqual({ width: 820, height: 560 });
    expect(sizeOf("two", "clip", settings, ROOM)).toEqual({ width: 960, height: 530 });
    settings = kept(settings, { width: 420.4, height: 700 }, "clip");
    expect(settings.twoColumns).toBe(false);
    settings = kept(settings, { width: 900, height: 600 }, "cover");
    settings = kept(settings, { width: 1100, height: 595 }, "clip");
    expect(settings).toMatchObject({ twoColumns: true, lastColumnSize: [420, 700], lastWideSize: [900, 600], lastPlayerSize: [1100, 595] });
    expect(kept(settings, { width: 420, height: 70 }, "cover")).toEqual(settings);
    expect(sizeOf("one", "clip", settings, ROOM)).toEqual({ width: 420, height: 700 });
    expect(sizeOf("two", "cover", settings, ROOM)).toEqual({ width: 900, height: 600 });
    expect(sizeOf("two", "clip", settings, ROOM)).toEqual({ width: 1100, height: 595 });
  });

  test("the_clips_window_is_two_columns_and_whole_on_the_screen", () => {
    const at = (lastPlayerSize: [number, number], room = ROOM) => sizeOf("two", "clip", { ...FIRST_SETTINGS, lastPlayerSize }, room);
    expect(at([960, 600])).toEqual({ width: 960, height: 530 });
    expect(at([320, 54]).width).toBe(640);
    expect(at([759, 683], { width: 1280, height: 672 })).toEqual({ width: 760, height: 473 });
  });
});
