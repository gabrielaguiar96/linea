import { describe, expect, test } from "bun:test";
import { FIRST_SETTINGS, type Form, type FormButton, type WindowSettings, clipPicture, fitClip, formOf, kept, press, recordingOf, sizeOf, stillTurning, turnTo } from "./forms";
import type { QueueItem } from "./state";

const ROOM = { width: Infinity, height: Infinity };
const item = (thumbnailUrl: string | null): QueueItem => ({ videoId: "a", from: "innertube", thumbnailUrl });
const song = item("https://yt3.googleusercontent.com/art=w544-h544-l90-rj");
const clipItem = item("https://i.ytimg.com/vi/a/hq720.jpg");

describe("the window's forms", () => {
  test("the_size_is_the_form", () => {
    for (const [width, height, locked, form] of [
      [600, 600, false, "one"],
      [639, 480, false, "one"],
      [640, 480, false, "two"],
      [960, 220, false, "bar"],
      [960, 480, true, "bar"],
    ] as const) {
      expect(formOf({ width, height }, { ...FIRST_SETTINGS, dockLocked: locked }, "cover"), `${width}x${height}, locked ${locked}`).toBe(form);
    }
  });

  test("with_the_lyrics_on_the_clip_only_a_button_makes_it_two_columns", () => {
    const at = (width: number, height: number, settings: Partial<WindowSettings> = {}) => formOf({ width, height }, { ...FIRST_SETTINGS, ...settings }, "clip");
    expect([at(320, 450), at(800, 450), at(1900, 1000)]).toEqual(["one", "one", "one"]);
    expect([at(800, 450, { twoColumns: true }), at(639, 450, { twoColumns: true })]).toEqual(["two", "one"]);
    expect([at(800, 220), at(800, 450, { dockLocked: true })]).toEqual(["bar", "bar"]);
    // Under it, the width says, as with the cover.
    expect([at(639, 716, { lyricsOnVideo: false }), at(640, 716, { lyricsOnVideo: false })]).toEqual(["one", "two"]);
  });

  test("the_clips_still_is_the_songs_whichever_recording_plays", () => {
    const [art, still] = [song.thumbnailUrl!, clipItem.thumbnailUrl!];
    expect(clipPicture({ ...song, pair: { videoId: "b", kind: "video", thumbnailUrl: still } })).toBe(still);
    expect(clipPicture({ ...clipItem, pair: { videoId: "b", kind: "song", thumbnailUrl: art } })).toBe(still);
    expect(clipPicture(clipItem)).toBe(still);
    expect(clipPicture(song)).toBeNull();
    expect(clipPicture({ ...song, pair: { videoId: "b", kind: "video" } })).toBeNull();
  });

  test("every_button_in_every_form", () => {
    // The button: where it goes from one column, two columns and the bar (whose last tall form was two columns).
    const table: Record<FormButton, [Form, Form, Form]> = {
      one: ["one", "one", "one"],
      two: ["two", "two", "two"],
      bar: ["bar", "bar", "bar"],
      expand: ["one", "two", "two"],
      music: ["one", "two", "bar"],
      // The clip in the form there is; a bar has no room for it.
      video: ["one", "two", "two"],
    };
    for (const [button, goes] of Object.entries(table) as [FormButton, [Form, Form, Form]][]) {
      for (const [i, form] of (["one", "two", "bar"] as const).entries()) {
        expect(press(button, { form, twoColumns: form !== "one" }), `${button} from ${form}`).toBe(goes[i]);
      }
    }
  });

  test("the_recording_that_plays_is_the_other_one_than_its_pair_and_alone_is_what_the_page_says", () => {
    const alone = (clip?: boolean) => [song, clipItem, item(null)].map((one) => recordingOf(one, clip));
    // Until the page says it, by the picture.
    expect(alone()).toEqual(["music", "video", "video"]);
    // A song whose picture is a video's still has only its art, and a video may have a square picture.
    expect(alone(false)).toEqual(["music", "music", "music"]);
    expect(alone(true)).toEqual(["video", "video", "video"]);
    // The pair says it, whatever the rest.
    for (const clip of [undefined, true, false]) {
      expect(recordingOf({ ...song, pair: { videoId: "clip", kind: "video" } }, clip)).toBe("music");
      expect(recordingOf({ ...clipItem, pair: { videoId: "song", kind: "song" } }, clip)).toBe("video");
      expect(recordingOf({ ...item(null), pair: { videoId: "clip", kind: "video" } }, clip)).toBe("music");
    }
  });

  test("each_form_comes_back_at_its_own_size", () => {
    let settings: WindowSettings = { ...FIRST_SETTINGS };
    expect(sizeOf("one", "cover", settings, ROOM)).toEqual({ width: 600, height: 600 });
    expect(sizeOf("two", "cover", settings, ROOM)).toEqual({ width: 820, height: 560 });
    expect(sizeOf("two", "clip", settings, ROOM)).toEqual({ width: 960, height: 530 });
    settings = kept(settings, { width: 420.4, height: 700 }, "one", "cover");
    expect(settings.twoColumns).toBe(false);
    settings = kept(settings, { width: 900, height: 600 }, "two", "cover");
    settings = kept(settings, { width: 1100, height: 595 }, "two", "clip");
    expect(settings).toMatchObject({ twoColumns: true, lastColumnSize: [420, 700], lastWideSize: [900, 600], lastPlayerSize: [1100, 595] });
    expect(kept(settings, { width: 420, height: 70 }, "bar", "cover")).toEqual(settings);
    expect(sizeOf("one", "cover", settings, ROOM)).toEqual({ width: 420, height: 700 });
    expect(sizeOf("two", "cover", settings, ROOM)).toEqual({ width: 900, height: 600 });
    expect(sizeOf("two", "clip", settings, ROOM)).toEqual({ width: 1100, height: 595 });
  });

  test("the_clip_in_one_column_has_a_size_of_its_own_with_the_lyrics_on_it_and_under_it_and_music_is_back_at_the_covers", () => {
    expect(sizeOf("one", "clip", FIRST_SETTINGS, ROOM)).toEqual({ width: 800, height: 450 });
    const under: WindowSettings = { ...FIRST_SETTINGS, lyricsOnVideo: false };
    // The first time it is the cover's own column, taller; one too narrow for the video is wider.
    expect(sizeOf("one", "clip", under, ROOM)).toEqual({ width: 600, height: 716 });
    const narrow: WindowSettings = { ...under, lastColumnSize: [332, 528] };
    expect(sizeOf("one", "clip", narrow, ROOM)).toEqual({ width: 480, height: 648 });
    expect(sizeOf("one", "clip", { ...under, lastColumnSize: [500, 900] }, ROOM)).toEqual({ width: 500, height: 900 });
    // The cover's size says nothing of the other.
    expect(sizeOf("one", "clip", { ...narrow, lyricsOnVideo: true }, ROOM)).toEqual({ width: 800, height: 450 });
    // Dragged, that is its size, and the others stay.
    let dragged = kept(narrow, { width: 520, height: 760 }, "one", "clip");
    dragged = kept({ ...dragged, lyricsOnVideo: true }, { width: 960, height: 540 }, "one", "clip");
    expect(dragged).toMatchObject({ twoColumns: false, lastColumnSize: [332, 528], lastColumnClipSize: [520, 760], lastImmersiveSize: [960, 540], lastPlayerSize: null });
    expect(sizeOf("one", "clip", dragged, ROOM)).toEqual({ width: 960, height: 540 });
    expect(sizeOf("one", "cover", dragged, ROOM)).toEqual({ width: 332, height: 528 });
    dragged = { ...dragged, lyricsOnVideo: false };
    expect(sizeOf("one", "clip", dragged, ROOM)).toEqual({ width: 520, height: 760 });
    // Kept from a taller screen, it opens whole on this one, still in one column.
    expect(sizeOf("one", "clip", dragged, { width: 1280, height: 624 })).toEqual({ width: 480, height: 624 });
  });

  test("the_room_an_ad_asks_for_is_never_remembered", () => {
    const [ad, beside] = [{ panel: false }, { panel: true }];
    const under: WindowSettings = { ...FIRST_SETTINGS, lyricsOnVideo: false };
    for (const [settings, sizes] of [[FIRST_SETTINGS, ["800x647", "800x467"]], [under, ["600x764", "600x764"]]] as const) {
      expect([ad, beside].map((room) => sizeOf("one", "clip", settings, ROOM, room)).map(({ width, height }) => `${width}x${height}`)).toEqual([...sizes]);
      for (const room of [ad, beside]) {
        const at = sizeOf("one", "clip", settings, ROOM, room);
        expect(sizeOf("one", "clip", kept(settings, at, "one", "clip", room), ROOM)).toEqual(sizeOf("one", "clip", settings, ROOM));
        // Nor changed by a drag that leaves it where it was.
        expect(fitClip(at, at, ROOM, settings, room)).toEqual(at);
      }
    }
    expect(sizeOf("two", "clip", FIRST_SETTINGS, ROOM, ad)).toEqual({ width: 960, height: 530 });
  });

  test("a_drag_of_the_clip_is_fitted_in_the_form_it_ends_in", () => {
    const from = { width: 960, height: 530 };
    const fit = (width: number, height: number, settings: Partial<WindowSettings>) => fitClip(from, { width, height }, ROOM, { ...FIRST_SETTINGS, ...settings }, null);
    expect(fit(500, 700, { twoColumns: true, lyricsOnVideo: false })).toEqual({ width: 500, height: 700 });
    expect(fit(500, 700, { twoColumns: true })).toEqual({ width: 640, height: 360 });
    expect(fit(1100, 480, { twoColumns: true })).toEqual({ width: 1100, height: 595 });
    expect(fit(1100, 480, {})).toEqual({ width: 1100, height: 619 });
    expect(fit(1100, 480, { lyricsOnVideo: false })).toEqual({ width: 1100, height: 595 });
    // Made a bar, it stays one.
    for (const settings of [{}, { twoColumns: true }, { lyricsOnVideo: false }]) expect(fit(800, 90, settings)).toEqual({ width: 800, height: 90 });
  });

  const [asSong, asClip]: QueueItem[] = [{ ...song, videoId: "a", pair: { videoId: "b", kind: "video" } }, { ...clipItem, videoId: "b", pair: { videoId: "a", kind: "song" } }];
  /** What is lit at each state after a press, and whether something is still to come at the end. */
  const lit = (from: QueueItem, view: "music" | "video", states: QueueItem[], before: ReturnType<typeof stillTurning> = null) => {
    let turning = turnTo(from, view, before) as ReturnType<typeof stillTurning>;
    const shown = states.map((item) => {
      if (turning) turning = stillTurning(turning, { item, current: 0, hasTrack: true });
      return turning?.view ?? recordingOf(item, undefined);
    });
    return [shown.join(" "), turning !== null];
  };

  test("a_recording_asked_for_is_lit_until_the_song_plays_in_it", () => {
    expect(lit(asSong, "video", [asSong, asSong, asClip])).toEqual(["video video video", false]);
    // One that cannot play goes back by itself: what plays is lit.
    expect(lit(asSong, "video", [asClip, asSong])).toEqual(["video music", false]);
  });

  test("one_asked_for_right_after_the_other_is_never_unlit_on_the_way", () => {
    // The clip still shows as the song, just asked for, comes: the clip was asked for again by then.
    expect(lit(asClip, "video", [asClip, asSong, asSong, asClip])).toEqual(["video video video video", false]);
    // The two went by between two states: it waits for no more than a few.
    expect(lit(asClip, "video", Array(6).fill(asClip))).toEqual(["video video video video video video", false]);
  });

  test("pressed_there_back_and_there_again_it_waits_for_the_last_one", () => {
    // The state has none of the three yet: the first clip goes by, and the song after it.
    const before = turnTo(asSong, "music", turnTo(asSong, "video", null));
    expect(lit(asSong, "video", [asClip, asSong, asClip], before)).toEqual(["video video video", false]);
    // What was still to come of another song says nothing of this one.
    expect(turnTo(asSong, "video", { ids: ["c"], view: "music", mayPass: 2 }).mayPass).toBe(0);
  });

  test("a_recording_asked_for_is_forgotten_with_its_song", () => {
    const turning = turnTo(asSong, "video", null);
    const at = (item: QueueItem | null, current: number | null, hasTrack: boolean) => stillTurning(turning, { item, current, hasTrack }) !== null;
    expect([at(asSong, 0, true), at({ ...asSong, videoId: "c", pair: undefined }, 0, true)]).toEqual([true, false]);
    // The queue was cleared and the same clip plays alone, all between two states: there is no other to turn to.
    expect(at({ ...asSong, pair: undefined }, 0, true)).toBe(false);
    // Between two songs there is none for a moment.
    expect(at(null, 0, false)).toBe(true);
    // The queue was cleared, or another player has the window: the same song, played again later, is as it comes.
    expect([at(null, null, false), at(null, null, true), at(null, 0, true)]).toEqual([false, false, false]);
  });

  test("no_form_is_bigger_than_its_screen", () => {
    const settings: WindowSettings = { ...FIRST_SETTINGS, lastColumnSize: [600, 1300], lastWideSize: [1900, 1200] };
    const room = { width: 1280, height: 672 };
    expect(sizeOf("one", "cover", settings, room)).toEqual({ width: 600, height: 672 });
    expect(sizeOf("two", "cover", settings, room)).toEqual({ width: 1280, height: 672 });
    expect(sizeOf("two", "cover", FIRST_SETTINGS, room)).toEqual({ width: 820, height: 560 });
  });

  test("the_clips_window_is_two_columns_and_whole_on_the_screen", () => {
    const at = (lastPlayerSize: [number, number], room = ROOM) => sizeOf("two", "clip", { ...FIRST_SETTINGS, lastPlayerSize }, room);
    expect(at([960, 600])).toEqual({ width: 960, height: 530 });
    expect(at([320, 54]).width).toBe(640);
    expect(at([759, 683], { width: 1280, height: 672 })).toEqual({ width: 760, height: 473 });
  });
});
