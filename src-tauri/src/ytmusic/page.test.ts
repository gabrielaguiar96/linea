// Linea's script in the YouTube Music page (page.js), over a page that misbehaves as the real one was measured to
// (tests/media/ytmusic-fake-page.js), on a clock of its own. The Rust side's reading every 250 ms is played by
// tests/media/ytmusic-page.ts.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { windowKey } from "../../../src/lib/shortcuts";
import { ACCOUNT_NAME, CLIP_OPENING_MS, CLIPS, homeSections, moreShelves, PAGE_CATALOG } from "../../../tests/media/ytmusic-fake";
import { FakeStorage, openPage, ORIGIN, POLL_MS, type Page, type Snapshot } from "../../../tests/media/ytmusic-page";

const [ONE, TWO, SONG] = ["lineaplay01", "lineaplay02", "lineasong01"];
const [UNSTARTED, ENDED, PLAYING, PAUSED, BUFFERING, CUED] = [-1, 0, 1, 2, 3, 5];
const playing = (s: Snapshot) => s.song?.state === PLAYING && !s.song.ad;
const ended = (s: Snapshot) => s.song?.state === ENDED;
/** The song's own sound, and an ad's over it. */
const heard = (page: Page) => page.sounds.map((sound) => (sound.ad ? `ad over ${sound.videoId}` : sound.videoId));
const loads = (page: Page) => page.calls.filter((call) => call.name.endsWith("VideoById"));
/** A signed-in page past the seconds in which it puts the account's last song back. */
const settled = async (options = {}) => {
  const page = await openPage({ signedIn: true, ...options });
  await page.run(5_000);
  return page;
};

/** The cards of the fixtures whose second line stays in the page: a person's playlist, an artist, a podcast. */
const LINE_STAYS = ["Domingo devagar", "Lia Quintal", "Rádio Farol"];

/** The answer to ask `n`, read as the Rust side does. */
const answer = async (page: Page, n: number, limitMs = 5_000) => {
  for (let waited = 0; waited < limitMs; waited += POLL_MS) {
    const got = page.eval((l) => l.answers(n));
    if (got.state !== "waiting") return got;
    await page.run(POLL_MS);
  }
  return { state: "waiting" as const };
};

/** The video's four corners. */
const ROUND: [number, number, number, number] = [10, 10, 10, 10];
const SQUARE: [number, number, number, number] = [0, 0, 0, 0];

describe("what the system shows as playing", () => {
  const MARK = "\u2063\u2064\u2063";
  test("it_is_marked_as_the_pages_in_an_ad_too_and_before_the_system_hears_of_it", async () => {
    const page = await openPage();
    expect(page.shown).toEqual([{ title: "", artist: MARK, album: "" }]); // before anything plays
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the song", playing);
    expect(page.shown.map((now) => now?.artist)).toEqual(["", "Linea advertiser", "Linea E2E"].map((name) => name + MARK));
    const { mediaSession } = page.window.navigator;
    mediaSession.metadata = new page.window.MediaMetadata({ title: "A song", artist: "Someone", album: "An album" });
    expect(page.shown.at(-1)).toEqual({ title: "A song", artist: `Someone${MARK}`, album: "An album" });
    mediaSession.metadata = mediaSession.metadata; // marked once
    expect(page.shown.at(-1)!.artist).toBe(`Someone${MARK}`);
    mediaSession.metadata = null;
    expect(page.shown.at(-1)!.artist).toBe(MARK);
  });
});

test("a_document_that_goes_asks_nobody", async () => {
  const { window } = await openPage();
  const goes = new Event("beforeunload", { cancelable: true });
  expect(window.dispatchEvent(goes)).toBe(true);
  expect(goes.defaultPrevented).toBe(false);
});

describe("Linea's keys, with the focus in the page", () => {
  const press = (page: Page, key: string, more: Partial<KeyboardEvent> = {}) => {
    const event = Object.assign(new Event("keydown", { cancelable: true }), { key, code: "", ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, isComposing: false, repeat: false, ...more });
    let went = false;
    page.window.addEventListener("keydown", () => (went = true), { once: true });
    page.window.dispatchEvent(event);
    return { taken: event.defaultPrevented && !went, event };
  };
  const only = async (id: string, options = {}) => {
    const page = await openPage(options);
    page.eval((l) => l.only(true, ROUND, true));
    page.eval((l) => l.load(id, true, 0, 1));
    return page;
  };

  test("the_page_has_none_of_them_and_linea_hears_each_once", async () => {
    const page = await only(ONE);
    await page.until("the song", playing);
    const pressed = [press(page, " "), press(page, "f", { ctrlKey: true }), press(page, "Escape"), press(page, " ", { repeat: true })];
    expect(pressed.map((one) => one.taken)).toEqual([true, true, true, true]);
    expect(page.eval((l) => l.snapshot()).keys).toEqual(["play", "search", "close"]);
    expect(page.eval((l) => l.snapshot()).keys).toEqual([]);
  });

  test("they_are_the_windows_own_three_by_the_same_rule", async () => {
    const page = await only(ONE);
    await page.until("the song", playing);
    const flags = [{}, { ctrlKey: true }, { metaKey: true }, { ctrlKey: true, metaKey: true }, { shiftKey: true }, { altKey: true, ctrlKey: true }, { isComposing: true }, { code: "KeyF", ctrlKey: true }];
    for (const key of [" ", "Escape", "f", "F", "а", "u", "k", "Enter", "ArrowUp"]) {
      for (const more of flags) {
        const said = windowKey({ target: null, defaultPrevented: false, key, code: "", ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, isComposing: false, ...more } as unknown as KeyboardEvent, false);
        expect(press(page, key, more).taken).toBe(said !== null);
        expect(page.eval((l) => l.snapshot()).keys).toEqual(said === null ? [] : [said]);
      }
    }
  });

  test("an_ad_has_all_of_its_own", async () => {
    const page = await only("lineaadbef1");
    await page.until("the ad", (s) => s.song?.ad === true);
    expect([press(page, " "), press(page, "Escape"), press(page, "f", { ctrlKey: true })].map((one) => one.taken)).toEqual([false, false, false]);
    expect(page.eval((l) => l.snapshot()).keys).toEqual([]);
    await page.until("the song after it", playing);
    expect(press(page, " ").taken).toBe(true);
  });
});

describe("the picture", () => {
  const ranges = (page: Page) => page.calls.filter((call) => call.name === "setPlaybackQualityRange").map((call) => call.range);
  const KEY = "yt-player-quality";
  const kept = (store: FakeStorage) => JSON.parse(JSON.parse(store.getItem(KEY)!).data).quality;
  const small = async (options = {}, browser = {}) => {
    const page = await openPage(options, true, ORIGIN, false, { innerWidth: 240, innerHeight: 135, devicePixelRatio: 2, ...browser });
    page.eval((l) => l.only(true, ROUND, true));
    page.eval((l) => l.load("lineaplong1", true, 0, 1));
    await page.until("its first frame", (s) => s.song?.frame === true);
    return page;
  };

  test("a_page_that_grows_gets_a_better_one_with_the_song_going_on_and_is_left_in_auto", async () => {
    const store = new FakeStorage();
    const page = await small({}, { localStorage: store });
    await page.run(5_000);
    expect([page.player.getPlaybackQuality(), ranges(page)]).toEqual(["medium", []]);
    Object.assign(page.window, { innerWidth: 1228, innerHeight: 691 });
    await page.run(5_000);
    expect(ranges(page)).toEqual([["tiny", "hd1080"], ["auto", "auto"]]);
    expect([page.player.getPlaybackQuality(), page.player.getPreferredQuality(), kept(store)]).toEqual(["hd1080", "auto", 0]);
    expect(loads(page)).toHaveLength(1);
    expect(page.sounds).toHaveLength(1);
    // As much on a monitor of another scale.
    page.window.devicePixelRatio = 3;
    await page.run(5_000);
    expect(ranges(page)).toHaveLength(2);
  });

  test("it_goes_back_to_auto_though_nobody_reads_the_page_any_more", async () => {
    const page = await small();
    Object.assign(page.window, { innerWidth: 1228, innerHeight: 691 });
    await page.until("asked", () => ranges(page).length === 1);
    await page.run(10_000, false);
    expect(ranges(page)).toEqual([["tiny", "hd1080"], ["auto", "auto"]]);
  });

  test("with_linea_showing_the_cover_none_is_asked_for", async () => {
    const page = await small();
    page.eval((l) => l.only(true, ROUND, false));
    Object.assign(page.window, { innerWidth: 1228, innerHeight: 691 });
    await page.run(10_000);
    expect(ranges(page)).toEqual([]);
    page.eval((l) => l.only(true, ROUND, true));
    await page.run(5_000);
    expect(ranges(page)).toHaveLength(2);
  });

  test("what_a_page_that_ended_left_asked_for_holds_no_song_of_the_next_one", async () => {
    const store = new FakeStorage();
    const stuck = JSON.stringify({ data: JSON.stringify({ quality: 144, previousQuality: 1080 }) });
    store.setItem(KEY, stuck);
    // The page alone is held by it.
    const alone = await openPage({}, false, ORIGIN, false, { localStorage: store });
    alone.player.loadVideoById(ONE);
    expect([alone.player.getPreferredQuality(), alone.player.getPlaybackQuality()]).toEqual(["tiny", "tiny"]);
    const page = await small({}, { localStorage: store });
    expect([page.player.getPreferredQuality(), page.player.getPlaybackQuality(), store.getItem(KEY)]).toEqual(["auto", "medium", null]);
    // One that dies with a better one asked for leaves it, and only until then.
    Object.assign(page.window, { innerWidth: 1228, innerHeight: 691 });
    await page.until("asked", () => ranges(page).length === 1);
    expect(kept(store)).toBe(1080);
    const next = await small({}, { localStorage: store });
    expect([next.player.getPreferredQuality(), store.getItem(KEY)]).toEqual(["auto", null]);
  });

  test("a_page_with_no_store_is_as_any_other", async () => {
    const browser = Object.defineProperty({}, "localStorage", { enumerable: true, value: { getItem: () => null, setItem() {}, removeItem() { throw new Error("SecurityError"); } } });
    const page = await openPage({}, true, ORIGIN, false, browser as Record<string, unknown>);
    expect(page.window.__linea).toBeDefined();
  });
});

describe("how loud it plays", () => {
  const at = (page: Page) => (page.player.isMuted() ? 0 : page.player.getVolume());
  const asked = (page: Page) => page.calls.filter((call) => /olume|ute$/.test(call.name)).length;

  test("nothing_is_said_of_it_until_it_is_told", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    page.player.setVolume(30);
    await page.run(1_000);
    expect([page.last().volume, at(page)]).toEqual([null, 30]);
  });

  test("it_holds_for_every_song_and_ad_that_comes_with_a_volume_of_its_own", async () => {
    const page = await openPage({ volumes: [{ volume: 100, muted: true }, { volume: 5, muted: false }, { volume: 80, muted: false }] });
    page.eval((l) => l.volume(40));
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the ad", (s) => s.song?.ad === true);
    await page.run(POLL_MS);
    expect(at(page)).toBe(40);
    await page.until("the song", playing);
    page.eval((l) => l.load(TWO, true, 0, 2));
    await page.until("the next one", (s) => playing(s) && s.song!.loadId === 2);
    expect(at(page)).toBe(40);
    expect(page.read.every((s) => s.volume?.told === 40 && s.volume.now === 40), "none of that is of anybody").toBe(true);
    const before = asked(page);
    await page.run(5_000);
    expect(asked(page), "asked for once").toBe(before);
  });

  test("muted_it_is_silent_from_the_first_moment_of_a_load", async () => {
    const page = await openPage();
    page.eval((l) => l.volume(0));
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    expect(page.calls.some((call) => call.name === "unMute")).toBe(false);
    expect([at(page), page.last().volume]).toEqual([0, { told: 0, now: 0 }]);
    page.eval((l) => l.volume(65));
    expect(at(page)).toBe(65);
  });

  test("what_somebody_changes_in_the_player_is_said_and_left", async () => {
    const page = await openPage();
    page.eval((l) => l.volume(40));
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    await page.run(1_000);
    page.player.setVolume(75);
    await page.run(1_000);
    expect([page.last().volume, at(page)]).toEqual([{ told: 40, now: 75 }, 75]);
    page.player.mute();
    await page.run(POLL_MS);
    expect(page.last().volume).toEqual({ told: 40, now: 0 });
    page.eval((l) => l.volume(0)); // the Rust side's answer to it
    await page.run(1_000);
    expect(page.last().volume).toEqual({ told: 0, now: 0 });
  });

  describe("as_the_song_fades_out", () => {
    const FADE_MS = 2_000;
    /** `ONE` heard at 40, fading for `ms` by now. Its readings from the fade on are `page.read`. */
    const fades = async (ms: number, told = 40) => {
      const page = await openPage();
      page.eval((l) => l.volume(told));
      page.eval((l) => l.load(ONE, true, 0, 1));
      await page.until("playing", playing);
      await page.run(1_000);
      page.read.length = 0;
      page.eval((l) => l.fade(FADE_MS));
      if (ms > 0) await page.run(ms);
      return page;
    };
    const nobodyChangedIt = (page: Page, told = 40) => expect(page.read.every((s) => s.volume?.told === told && s.volume.now === told)).toBe(true);

    test("it_goes_down_evenly_to_almost_nothing_and_the_volume_said_stays", async () => {
      const page = await fades(0);
      page.calls.length = 0;
      const heardAt: number[] = [];
      for (let i = 0; i < 4; i++) await page.run(FADE_MS / 4), heardAt.push(at(page));
      expect(heardAt).toEqual([30, 20, 10, 1]);
      const steps = page.calls.filter((call) => call.name === "setVolume").map((call) => call.percent!);
      expect(steps.every((percent, i) => i === 0 || percent <= steps[i - 1]!)).toBe(true);
      expect(new Set(steps).size, "little by little").toBeGreaterThan(30);
      expect(page.calls.some((call) => call.name === "mute")).toBe(false);
      nobodyChangedIt(page);
    });

    test("kept_it_is_heard_at_once_exactly_as_it_was", async () => {
      for (const ms of [0, 250, 1_000, 1_750, 2_250]) {
        const page = await fades(ms);
        page.eval((l) => l.fade(0));
        expect(at(page), `after ${ms} ms`).toBe(40);
        await page.run(3_000);
        expect(at(page)).toBe(40);
        nobodyChangedIt(page);
        // And from there on somebody can change it again.
        page.player.setVolume(75);
        await page.run(POLL_MS);
        expect(page.last().volume).toEqual({ told: 40, now: 75 });
      }
    });

    test("the_next_song_is_heard_in_full_from_its_first_moment", async () => {
      const page = await fades(FADE_MS);
      page.eval((l) => l.load(TWO, true, 0, 2));
      expect(at(page)).toBe(40);
      await page.until("the next one", (s) => playing(s) && s.song!.loadId === 2);
      expect(at(page)).toBe(40);
      nobodyChangedIt(page);
    });

    test("with_nobody_to_end_it_the_song_comes_back_by_itself", async () => {
      const page = await fades(FADE_MS);
      await page.run(2_000, false);
      expect(at(page)).toBe(40);
    });

    test("a_volume_changed_meanwhile_is_the_one_it_fades_from_and_comes_back_to", async () => {
      const page = await fades(FADE_MS / 2);
      page.eval((l) => l.volume(80));
      expect(at(page)).toBe(40);
      page.eval((l) => l.fade(0));
      expect(at(page)).toBe(80);
      page.read.length = 0;
      await page.run(1_000);
      nobodyChangedIt(page, 80);
    });

    test("muted_it_stays_muted_and_paused_it_comes_back_too", async () => {
      const muted = await fades(FADE_MS / 2, 0);
      muted.eval((l) => l.fade(0));
      expect([at(muted), muted.calls.some((call) => call.name === "unMute")]).toEqual([0, false]);
      const page = await fades(FADE_MS / 2);
      page.eval((l) => l.pause());
      await page.run(500);
      page.eval((l) => l.fade(0));
      expect(at(page)).toBe(40);
      nobodyChangedIt(page);
    });
  });
});

describe("a load", () => {
  test("it_plays_and_every_reading_names_it", async () => {
    const page = await openPage();
    await page.run(1_000);
    expect(page.last()).toMatchObject({ ready: true, song: null, again: null });
    page.eval((l) => l.load(ONE, true, 0, 7));
    await page.until("playing", playing);
    await page.run(3_000);
    expect(page.last().song).toMatchObject({ loadId: 7, videoId: ONE, ends: 0, failures: 0, durationS: 20, rate: 1, title: "Linea player one", author: "Linea E2E", clip: true });
    expect(page.last().song!.timeS).toBeGreaterThan(2.5);
    expect(page.read.filter((s) => s.song).every((s) => s.song!.loadId === 7)).toBe(true);
    expect(heard(page)).toEqual([ONE]);
    expect(loads(page)).toHaveLength(1);
  });

  test("it_starts_where_it_is_told_and_a_cue_waits_there", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, false, 8_000, 1));
    await page.run(5_000);
    expect(page.last()).toMatchObject({ again: null, song: { state: CUED, timeS: 8 } });
    expect(page.sounds).toEqual([]);
    page.eval((l) => l.play());
    const first = await page.until("playing", playing);
    expect(first.song!.timeS).toBeWithin(8, 9);
    expect(loads(page).map((call) => call.name)).toEqual(["cueVideoById"]);
  });

  test("it_is_asked_for_as_measured_with_sound_and_in_the_gesture", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    expect(page.calls.map(({ name, gesture }) => [name, gesture])).toEqual([["loadVideoById", true], ["unMute", true], ["playVideo", true]]);
  });

  test("the_player_is_listened_to_once", async () => {
    const page = await openPage();
    let listeners = 0;
    const { addEventListener } = page.player;
    page.player.addEventListener = (...args) => ((listeners += 1), addEventListener(...args));
    await page.run(1_000);
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(2_000);
    expect(listeners).toBe(2); // its states, and its errors
  });

  test("what_is_no_number_is_told_as_one", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    Object.assign(page.player, { getCurrentTime: () => NaN, getDuration: () => undefined, getPlaybackRate: () => Infinity });
    await page.run(250);
    expect(page.last().song).toMatchObject({ timeS: 0, durationS: 20, rate: 1 });
  });

  test("until_the_player_takes_it_the_song_before_is_not_read_as_it", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(5_000);
    page.eval((l) => l.load(TWO, true, 3_000, 2));
    // The player still plays the first, under its id.
    const now = page.eval((l) => l.snapshot());
    expect(page.player.getVideoData().video_id).toBe(ONE);
    expect(now.song).toMatchObject({ loadId: 2, videoId: TWO, state: UNSTARTED, timeS: 3, title: null, durationS: null, frame: false });
    await page.run(10_000);
    expect(page.calls.filter((call) => call.name === "stopVideo")).toEqual([]);
    expect(heard(page)).toEqual([ONE, TWO]);
  });

  test("the_same_song_again_is_a_new_load", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(8_000);
    page.eval((l) => l.load(ONE, true, 0, 2));
    expect(page.eval((l) => l.snapshot()).song).toMatchObject({ loadId: 2, state: UNSTARTED, timeS: 0 });
    const again = await page.until("playing again", playing);
    expect(again.song).toMatchObject({ loadId: 2, ends: 0 });
    expect(again.song!.timeS).toBeLessThan(1);
    expect(page.last().again).toBeNull();
  });

  test("an_end_of_the_run_before_is_not_the_new_loads", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 19_000, 1));
    await page.until("playing", playing);
    // The first comes to its end while the second is on its way: not one reading in between.
    while (page.player.getCurrentTime() < 19.98) await page.dom.advance(5);
    page.eval((l) => l.load(ONE, true, 0, 2));
    await page.run(5_000);
    expect(page.read.filter((s) => s.song?.loadId === 2).every((s) => s.song!.ends === 0 && s.song!.state !== ENDED)).toBe(true);
    expect(playing(page.last())).toBe(true);
  });

  test("a_load_the_player_says_nothing_of_is_taken_in_a_moment", async () => {
    // Not measured on the real one: the same song, asked for while it plays, might only jump to its start.
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(5_000);
    page.player.loadVideoById = () => page.player.seekTo(0);
    page.eval((l) => l.load(ONE, true, 0, 2));
    expect(page.eval((l) => l.snapshot()).song!.state).toBe(UNSTARTED);
    await page.run(1_000);
    expect(page.last()).toMatchObject({ again: null, song: { loadId: 2, state: PLAYING, frame: true } });
    expect(page.dom.root.classList.contains("linea-wait")).toBe(false);
  });

  test("two_loads_and_back_in_a_moment", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(5_000);
    page.eval((l) => l.load(TWO, true, 0, 2));
    await page.dom.advance(20);
    page.eval((l) => l.load(ONE, true, 0, 3));
    expect(page.eval((l) => l.snapshot()).song).toMatchObject({ loadId: 3, state: UNSTARTED });
    const back = await page.until("playing", playing);
    expect(back.song).toMatchObject({ loadId: 3, videoId: ONE });
    expect(back.song!.timeS).toBeLessThan(1);
    expect(heard(page)).toEqual([ONE, ONE]);
  });
});

describe("nothing plays but what Linea asked for", () => {
  test("a_page_that_plays_the_accounts_last_song_by_itself_is_silenced_and_not_told", async () => {
    const page = await openPage({ signedIn: true, restorePlays: true });
    await page.run(10_000);
    expect(page.sounds).toEqual([]);
    expect(page.player.getVideoData().video_id).toBe("pagelast001");
    expect(page.read.every((s) => s.song === null && s.again === null)).toBe(true);
  });

  test("an_ad_of_a_song_of_the_pages_own_is_silenced_with_it", async () => {
    // The state is -1 all through it.
    const page = await openPage();
    page.player.classList.add("ad-showing");
    Object.defineProperty(page.player.querySelector("video")!, "paused", { value: false });
    page.eval((l) => l.snapshot());
    expect(page.calls.map((call) => call.name)).toEqual(["stopVideo"]);
  });

  test.each([false, true])("a_song_the_page_puts_the_accounts_last_one_over_is_asked_for_again (it plays: %p)", async (restorePlays) => {
    const page = await openPage({ signedIn: true, restorePlays });
    await page.run(1_000);
    page.eval((l) => l.load(ONE, true, 0, 4));
    await page.run(12_000);
    expect(playing(page.last())).toBe(true);
    expect(page.read.filter((s) => s.again).map((s) => s.again)).toEqual(["replaced"]);
    expect(page.read.every((s) => !s.song || (s.song.loadId === 4 && s.song.videoId === ONE && s.song.failures === 0))).toBe(true);
    expect(page.last().song!.ends).toBe(0);
    expect(new Set(heard(page))).toEqual(new Set([ONE]));
    // From where it was: the second of it already heard is not heard twice.
    expect(loads(page)[1].startSeconds).toBeGreaterThan(0);
  });

  test("the_same_song_left_stopped_is_asked_for_again", async () => {
    // The account's last song is the one asked for: the id says nothing.
    const page = await openPage({ signedIn: true });
    await page.run(1_900);
    page.eval((l) => l.load("pagelast001", true, 0, 1));
    await page.run(6_000);
    expect(page.read.filter((s) => s.again).map((s) => s.again)).toEqual(["stopped"]);
    expect(playing(page.last())).toBe(true);
  });

  test("asked_for_again_as_the_person_last_wanted_it", async () => {
    const page = await openPage({ signedIn: true });
    await page.run(1_000);
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.dom.advance(800);
    page.eval((l) => (l.pause(), l.seek(9_000)));
    await page.run(8_000);
    expect(page.read.some((s) => s.again === "replaced")).toBe(true);
    expect(loads(page).at(-1)).toMatchObject({ name: "cueVideoById", startSeconds: 9 });
    expect(page.last().song).toMatchObject({ state: CUED, timeS: 9 });
  });

  test("a_pause_made_in_the_player_itself_holds_too", async () => {
    const page = await openPage({ signedIn: true, restoreAtMs: 6_000 });
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(3_000);
    page.eval(() => page.player.pauseVideo());
    await page.run(8_000);
    expect(loads(page).at(-1)!.name).toBe("cueVideoById");
    expect(heard(page)).toEqual([ONE]);
  });

  test("and_so_does_a_play", async () => {
    const page = await openPage({ signedIn: true, restoreAtMs: 6_000 });
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(2_000);
    page.eval((l) => l.pause());
    await page.run(2_000);
    page.eval(() => page.player.playVideo());
    await page.run(6_000);
    expect(page.read.some((s) => s.again === "replaced")).toBe(true);
    expect(playing(page.last())).toBe(true);
  });

  test("music_in_between_starts_the_count_again", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    for (let turn = 0; turn < 7; turn += 1) {
      await page.until("playing", playing);
      await page.run(1_000);
      page.window.ytmusicFake.pageLoads("pagelast001", false);
      await page.run(1_000);
    }
    expect(page.read.filter((s) => s.again)).toHaveLength(7);
    expect(page.last().gaveUp).toBeNull();
  });

  test("a_moment_unstarted_is_no_reason_to_ask_again", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(3_000);
    const { getPlayerState } = page.player;
    page.player.getPlayerState = () => UNSTARTED;
    expect(page.eval((l) => l.snapshot()).again).toBeNull();
    await page.dom.advance(150);
    expect(page.eval((l) => l.snapshot()).again).toBeNull();
    await page.dom.advance(100);
    expect(page.eval((l) => l.snapshot()).again).toBe("stopped");
    page.player.getPlayerState = getPlayerState;
    expect(page.eval((l) => l.snapshot()).again).toBeNull();
  });

  test("a_slow_play_is_given_time", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, false, 0, 1));
    await page.run(5_000);
    const { playVideo } = page.player;
    page.player.playVideo = () => page.window.setTimeout(() => page.eval(() => playVideo()), 550);
    page.eval((l) => l.play());
    await page.until("playing", playing);
    expect(page.read.every((s) => s.again === null)).toBe(true);
  });

  test("a_pause_before_the_player_takes_the_song_leaves_it_waiting", async () => {
    const page = await openPage();
    page.eval((l) => (l.load(ONE, true, 4_000, 1), l.pause()));
    await page.run(3_000);
    expect(page.last().song).toMatchObject({ state: CUED, timeS: 4 });
    expect(page.sounds).toEqual([]);
  });

  test("a_page_that_never_gives_in_is_given_up", async () => {
    const page = await openPage({ signedIn: true });
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(1_000);
    // It puts its own song over Linea's every time.
    const { loadVideoById } = page.player;
    page.player.loadVideoById = () => loadVideoById("pagelast001");
    page.eval((l) => l.load(ONE, true, 0, 2));
    await page.run(20_000);
    expect(page.read.filter((s) => s.again)).toHaveLength(5);
    expect(page.last()).toMatchObject({ gaveUp: "replaced", again: null, song: { state: UNSTARTED } });
    page.player.loadVideoById = loadVideoById;
    page.eval((l) => l.load(TWO, true, 0, 3));
    await page.until("playing", playing);
    expect(page.last().gaveUp).toBeNull();
  });

  test("every_load_and_play_comes_from_the_apps_eval", async () => {
    const page = await openPage({ signedIn: true });
    await page.run(500);
    page.eval((l) => l.load(ONE, true, 15_000, 1));
    await page.run(30_000);
    page.eval((l) => l.load("linearefus2", true, 0, 2));
    await page.run(30_000);
    const asked = page.calls.filter((call) => /VideoById|playVideo/.test(call.name));
    expect(asked.length).toBeGreaterThan(4);
    expect(asked.every((call) => call.gesture)).toBe(true);
  });
});

describe("the song that comes next, made ready", () => {
  const PREPARE = "preloadVideoByPlayerVars";
  /** `ONE` plays, and `TWO` was asked for ahead. */
  const prepared = async (options = {}) => {
    const page = await settled(options);
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    page.eval((l) => l.prepare(TWO));
    return page;
  };
  /** How long after its `load` the song `id` sounds. */
  const soundsIn = async (page: Page, id: string, loadId: number) => {
    const from = page.dom.now;
    page.eval((l) => l.load(id, true, 0, loadId));
    await page.until("playing", (s) => playing(s) && s.song!.videoId === id);
    return page.sounds.find((sound) => sound.videoId === id)!.fromMs - from;
  };

  test("the_song_that_plays_goes_on_as_if_nothing_was_asked", async () => {
    const page = await prepared();
    await page.run(5_000);
    expect(page.calls.filter((call) => call.name === PREPARE)).toMatchObject([{ videoId: TWO }]);
    expect(heard(page)).toEqual([ONE]);
    expect(page.last()).toMatchObject({ again: null, song: { loadId: 1, videoId: ONE, state: PLAYING } });
    expect(loads(page)).toHaveLength(1);
  });

  test("its_load_plays_at_once_with_nothing_else_heard_and_is_asked_for_once", async () => {
    const page = await prepared();
    await page.run(2_000);
    const [ready, cold] = [await soundsIn(page, TWO, 2), await soundsIn(page, SONG, 3)];
    expect(ready).toBeLessThan(cold / 2);
    expect(heard(page)).toEqual([ONE, TWO, SONG]);
    expect(loads(page)).toHaveLength(3);
  });

  test("another_song_chosen_over_it_plays_as_any_other_and_it_is_not_heard", async () => {
    const page = await prepared();
    await page.run(1_000);
    page.eval((l) => l.load(SONG, true, 0, 2));
    await page.run(5_000);
    expect(heard(page)).toEqual([ONE, SONG]);
  });

  test("until_the_page_has_a_player_there_is_nobody_to_tell", async () => {
    const page = await openPage({ playerAtMs: 2_000 });
    page.eval((l) => l.prepare(TWO));
    await page.run(5_000);
    expect(page.calls).toEqual([]);
  });
});

describe("the end of a song", () => {
  test.each([true, false])("the_pages_own_next_song_is_never_heard (signed in: %p)", async (signedIn) => {
    const page = signedIn ? await settled() : await openPage();
    page.eval((l) => l.load(ONE, true, 15_000, 3));
    await page.until("ended", ended);
    await page.run(10_000);
    expect(heard(page)).toEqual([ONE]);
    // The end stays the end, once, whatever the page put in its player.
    expect(page.last()).toMatchObject({ again: null, song: { loadId: 3, videoId: ONE, state: ENDED, ends: 1, timeS: 20, durationS: 20, title: "Linea player one", frame: false } });
    if (signedIn) expect(page.player.getVideoData().video_id).toBe("pagelast001");
    expect(loads(page)).toHaveLength(1);
  });

  test("silent_even_when_nobody_reads_the_page", async () => {
    const page = await settled();
    page.eval((l) => l.load(ONE, true, 15_000, 3));
    await page.run(20_000, false);
    expect(heard(page)).toEqual([ONE]);
    await page.run(POLL_MS);
    expect(page.last().song).toMatchObject({ state: ENDED, ends: 1 });
  });

  test.each([0, 300, 580, 700, 1_300])("the_next_load_%p_ms_after_it_plays_and_nothing_else", async (wait) => {
    const page = await settled();
    page.eval((l) => l.load(ONE, true, 17_000, 1));
    while (page.player.getPlayerState() !== CUED || page.player.getCurrentTime() > 0) await page.dom.advance(10);
    await page.dom.advance(wait);
    page.eval((l) => l.load(TWO, true, 0, 2));
    await page.run(6_000);
    expect(page.last().song).toMatchObject({ loadId: 2, videoId: TWO, state: PLAYING, ends: 0 });
    expect(new Set(heard(page))).toEqual(new Set([ONE, TWO]));
  });

  test("played_again_it_starts_over_and_ends_once_more", async () => {
    const page = await settled();
    page.eval((l) => l.load(ONE, true, 17_000, 1));
    await page.until("ended", ended);
    await page.run(3_000); // the page has its own next song by now
    page.eval((l) => l.play());
    const again = await page.until("playing", playing);
    expect(again.song).toMatchObject({ loadId: 1, videoId: ONE, ends: 1 });
    expect(again.song!.timeS).toBeLessThan(1);
    await page.until("ended", ended);
    expect(page.last().song!.ends).toBe(2);
    expect(new Set(heard(page))).toEqual(new Set([ONE]));
  });

  test("sought_back_it_goes_on_from_there", async () => {
    const page = await settled();
    page.eval((l) => l.load(ONE, true, 17_000, 1));
    await page.until("ended", ended);
    await page.run(3_000);
    page.eval((l) => l.seek(10_000));
    const back = await page.until("playing", playing);
    expect(back.song).toMatchObject({ loadId: 1, ends: 1 });
    expect(back.song!.timeS).toBeWithin(10, 11);
  });
});

describe("play, pause, seek and stop", () => {
  test("they_reach_the_player_and_show", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    page.eval((l) => l.pause());
    await page.run(5_000);
    expect(page.last()).toMatchObject({ again: null, song: { state: PAUSED } });
    page.eval((l) => l.seek(12_500));
    await page.run(500);
    expect(page.last().song).toMatchObject({ state: PAUSED, timeS: 12.5 });
    page.eval((l) => l.play());
    await page.run(1_000);
    expect(playing(page.last())).toBe(true);
    expect(loads(page)).toHaveLength(1);
  });

  test("put_anew_in_the_output_the_song_or_the_ad_is_sought_to_where_it_is_and_nothing_else_is_asked", async () => {
    for (const [id, ad] of [[ONE, false], ["lineaadbef1", true]] as const) {
      const page = await openPage();
      page.eval((l) => l.anew()); // with nothing on
      page.eval((l) => l.load(id, true, 0, 1));
      await page.until("it plays", (s) => s.song?.state === PLAYING && s.song.ad === ad);
      const video = page.player.querySelector("video") as unknown as { currentTime: number };
      const [at, asked, sought] = [video.currentTime, page.calls.length, [] as number[]];
      Object.defineProperty(video, "currentTime", { get: () => at, set: (seconds: number) => sought.push(seconds) });
      page.eval((l) => l.anew());
      expect([sought, page.calls.length]).toEqual([[at], asked]);
      await page.run(500);
      expect(page.last()).toMatchObject({ again: null, song: { state: PLAYING, ad } });
    }
  });

  test("one_whose_media_ended_in_an_error_waits_where_it_was_until_it_is_renewed", async () => {
    const page = await openPage();
    page.eval((l) => l.renew()); // with nothing on
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("it plays", (s) => playing(s) && s.song!.timeS > 2);
    const video = page.player.querySelector("video") as unknown as { error: object | null };
    const at = page.last().song!.timeS;
    video.error = { code: 2 };
    await page.run(3_000);
    expect(page.last()).toMatchObject({ again: null, gaveUp: null, song: { state: BUFFERING, loadId: 1 } });
    expect(page.last().song!.timeS).toBeLessThanOrEqual(at + 0.3);
    page.eval((l) => l.renew());
    video.error = null;
    await page.until("it plays again", playing);
    expect(loads(page).map(({ name, startSeconds }) => [name, startSeconds])).toEqual([["loadVideoById", 0], ["loadVideoById", expect.closeTo(at, 0)]]);
  });

  test("a_seek_before_the_player_takes_the_song_holds", async () => {
    const page = await openPage();
    page.eval((l) => (l.load(ONE, true, 0, 1), l.seek(9_000)));
    const first = await page.until("playing", playing);
    expect(first.song!.timeS).toBeWithin(9, 10);
  });

  test("stopped_there_is_no_song_and_no_sound_until_the_next_load", async () => {
    const page = await openPage({ signedIn: true, restorePlays: true, restoreAtMs: 6_000 });
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(3_000);
    page.eval((l) => l.stop());
    const before = page.sounds.length;
    await page.run(8_000);
    expect(page.last()).toMatchObject({ song: null, again: null });
    expect(page.sounds).toHaveLength(before);
  });

  test("before_any_load_they_do_nothing", async () => {
    const page = await openPage({ signedIn: true });
    await page.run(3_000);
    page.eval((l) => (l.play(), l.pause(), l.seek(1_000), l.stop(), l.again(1)));
    await page.run(1_000);
    expect(page.sounds).toEqual([]);
    expect(loads(page)).toEqual([]);
    expect(page.last().song).toBeNull();
  });

  test("are_you_still_there_reads_as_a_pause_and_play_goes_on", async () => {
    const page = await openPage();
    page.eval((l) => l.load("lineathere1", true, 0, 1));
    await page.until("paused", (s) => s.song?.state === PAUSED);
    await page.run(5_000);
    expect(page.last()).toMatchObject({ again: null, song: { state: PAUSED } });
    page.eval((l) => l.play());
    await page.until("playing", playing);
    expect(page.last().song!.timeS).toBeWithin(4, 6);
    expect(loads(page)).toHaveLength(1);
    // The play was the answer: the page does not go on asking in every song.
    page.eval((l) => l.load(ONE, true, 0, 2));
    await page.until("the next song", (s) => playing(s) && s.song!.videoId === ONE);
    await page.run(5_000);
    expect(playing(page.last())).toBe(true);
  });

  test("another_song_answers_are_you_still_there_as_well_and_the_page_never_answers_it_by_itself", async () => {
    const page = await openPage();
    page.eval((l) => l.load("lineathere1", true, 0, 1));
    await page.until("paused", (s) => s.song?.state === PAUSED);
    page.eval((l) => l.load(ONE, false, 0, 2)); // nobody asked for sound
    page.eval((l) => l.seek(1_000));
    await page.run(5_000);
    expect(page.dom.root.querySelector("tp-yt-paper-dialog")).toMatchObject({ opened: true });
    page.eval((l) => l.load(ONE, true, 0, 3));
    await page.until("the next song", (s) => playing(s) && s.song!.loadId === 3);
    await page.run(5_000);
    expect(playing(page.last())).toBe(true);
  });
});

describe("ads", () => {
  test("before_the_song_the_clock_is_the_songs", async () => {
    const page = await openPage();
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the ad", (s) => s.song?.ad === true);
    await page.run(3_000);
    expect(page.last()).toMatchObject({ again: null, song: { state: PLAYING, ad: true, timeS: 0, frame: false } });
    expect(page.player.querySelector("video")!).toHaveProperty("currentTime");
    expect((page.player.querySelector("video") as any).currentTime).toBeGreaterThan(2);
    await page.until("the song", playing);
    expect(heard(page)).toEqual(["ad over lineaadbef1", "lineaadbef1"]);
  });

  test("after_the_song_the_end_comes_only_once_the_ad_is_over", async () => {
    const page = await settled();
    page.eval((l) => l.load("lineaadaft1", true, 7_000, 1));
    await page.until("the ad", (s) => s.song?.ad === true);
    await page.run(3_000);
    expect(page.last().song).toMatchObject({ state: PLAYING, ad: true, ends: 0, timeS: 10 });
    await page.until("the end", ended);
    await page.run(5_000);
    expect(page.last().song).toMatchObject({ ends: 1, ad: false });
    expect(heard(page)).toEqual(["lineaadaft1", "ad over lineaadaft1"]);
  });

  test("it_plays_and_pauses_by_its_own_media_and_is_never_asked_for_again", async () => {
    const page = await openPage();
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the ad", (s) => s.song?.ad === true);
    await page.run(2_000);
    expect(page.player.getPlayerState()).toBe(UNSTARTED); // the player's own word, all through it
    expect(page.last().song!.state).toBe(PLAYING);
    page.eval((l) => l.pause());
    await page.run(10_000);
    expect(page.last()).toMatchObject({ again: null, song: { ad: true, state: PAUSED } });
    page.eval((l) => l.play());
    await page.until("the song", playing);
    expect(loads(page)).toHaveLength(1);
  });

  test("one_the_browser_does_not_start_is_no_pause_and_is_asked_for_again", async () => {
    const page = await openPage();
    page.window.ytmusicFake.adsHeld = [true];
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the song", playing);
    expect(page.read.filter((s) => s.again).map((s) => s.again)).toEqual(["stopped"]);
    expect(page.read.some((s) => s.song!.state === PAUSED)).toBe(false);
    expect(loads(page)).toHaveLength(2);
  });

  test("one_that_never_starts_is_given_up", async () => {
    const page = await openPage();
    page.window.ytmusicFake.adsHeld = Array(99).fill(true);
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.run(20_000);
    expect(page.read.filter((s) => s.again)).toHaveLength(5);
    expect(page.last()).toMatchObject({ gaveUp: "stopped", song: { ad: true, state: UNSTARTED } });
  });

  test("one_still_on_its_way_is_given_time", async () => {
    const page = await openPage();
    page.window.ytmusicFake.adsHeld = [true];
    Object.defineProperty(page.player.querySelector("video")!, "readyState", { value: 1 });
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.run(5_000);
    expect(page.last()).toMatchObject({ again: null, song: { ad: true, state: UNSTARTED } });
    expect(loads(page)).toHaveLength(1);
  });

  test("paused_before_it_starts_it_is_left_alone", async () => {
    const page = await openPage();
    page.window.ytmusicFake.adsHeld = [true];
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the ad", (s) => s.song?.ad === true);
    page.eval((l) => l.pause());
    await page.run(5_000);
    expect(page.last()).toMatchObject({ again: null, gaveUp: null, song: { ad: true, state: PAUSED } });
    expect(loads(page)).toHaveLength(1);
  });

  test("each_ad_starts_by_itself", async () => {
    const page = await openPage();
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the song", playing);
    page.window.ytmusicFake.adsHeld = [true];
    page.window.ytmusicFake.pageLoads("pagelast001", false);
    await page.run(1_000);
    await page.until("the song again", playing);
    expect(page.read.filter((s) => s.again).map((s) => s.again)).toEqual(["replaced", "stopped"]);
  });

  test("a_play_that_does_not_reach_it_is_no_pause", async () => {
    const page = await openPage();
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the ad", (s) => s.song?.ad === true);
    await page.run(500);
    page.eval((l) => l.pause());
    await page.run(2_000);
    page.player.playVideo = () => {};
    page.eval((l) => l.play());
    await page.run(1_000);
    expect(page.read.some((s) => s.again === "stopped")).toBe(true);
  });

  test("one_of_a_list_being_opened_is_not_the_songs", async () => {
    const page = await openPage({ adAtOnce: true });
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    page.window.ytmusicFake.adsHeld = [true]; // it does not start, which of the song's own ad would be wrong
    page.window.ytmusicFakeAnswer = new Promise(() => {});
    page.eval((l) => l.open("RDlineaads"));
    page.window.ytmusicFake.pageLoads("lineaadbef1", true);
    await page.run(5_000);
    expect(page.player.classList.contains("ad-showing")).toBe(true);
    expect(page.player.getVideoData().video_id).toBe("lineaadbef1");
    expect(page.read.every((s) => s.again === null)).toBe(true);
    expect(page.last().song).toMatchObject({ videoId: ONE, ad: false });
  });

  test("paused_by_the_systems_keys_it_stays_so", async () => {
    const page = await openPage();
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the ad", (s) => s.song?.ad === true);
    await page.run(1_000);
    page.eval(() => page.player.pauseVideo());
    await page.run(5_000);
    expect(page.last()).toMatchObject({ again: null, song: { ad: true, state: PAUSED } });
    expect(loads(page)).toHaveLength(1);
  });

  test("a_song_that_waits_is_not_asked_for_over_an_ad", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, false, 0, 1));
    await page.run(2_000);
    page.player.classList.add("ad-showing");
    Object.defineProperty(page.player.querySelector("video")!, "readyState", { value: 4 });
    await page.run(5_000);
    expect(page.last()).toMatchObject({ again: null, song: { ad: true, state: PAUSED } });
    expect(loads(page)).toHaveLength(1);
  });

  /** How an ad may show: by the song's id (as seen), by its own, and then with nothing that says whose it is. */
  const ADS = {
    "the song's id": {},
    "its own id": { adIds: "own" },
    "its own id, at once": { adIds: "own", adAtOnce: true },
    "no word of the song": { adIds: "own", adsUnnamed: true },
    "no word of the song, at once": { adIds: "own", adsUnnamed: true, adAtOnce: true },
  } as const;
  const adMs = (page: Page) => page.sounds.filter((s) => s.ad).map((s) => s.toMs! - s.fromMs).reduce((all, ms) => all + ms, 0);

  describe.each(Object.keys(ADS) as (keyof typeof ADS)[])("an ad with %s", (kind) => {
    const how = ADS[kind];

    // From nothing, over another song, and over the same one.
    test.each([[null, 0], [TWO, 2_000], ["lineaadbef1", 8_000], ["lineaadbef1", 300], ["lineaadbef1", 2_000]] as const)("is_never_cut_by_us (over %p, %p ms in)", async (before, ms) => {
      const page = await openPage(how);
      await page.run(500);
      if (before) page.eval((l) => l.load(before, true, 0, 1)), await page.run(ms);
      const [asked, from] = [loads(page).length, page.sounds.length];
      page.eval((l) => l.load("lineaadbef1", true, 0, 2));
      await page.run(9_000);
      expect(page.calls.filter((call) => call.name === "stopVideo")).toEqual([]);
      expect(loads(page)).toHaveLength(asked + 1);
      expect(page.last()).toMatchObject({ again: null, song: { loadId: 2, state: PLAYING, ad: false } });
      const own = page.sounds.slice(from).filter((s) => s.ad && s.toMs !== null);
      expect(own.at(-1)!.toMs! - own.at(-1)!.fromMs).toBeWithin(5_000, 5_050); // the fake looks every 50 ms
    });

    test("paused_at_any_moment_it_is_not_cut_and_the_song_does_not_start_by_itself", async () => {
      for (const at of [70, 150, 260, 500, 700, 1_500, 4_000]) {
        const page = await openPage(how);
        await page.run(500);
        page.eval((l) => l.load("lineaadbef1", true, 0, 1));
        await page.dom.advance(at);
        const shown = page.player.classList.contains("ad-showing");
        page.eval((l) => l.pause());
        await page.run(8_000);
        expect(page.last()).toMatchObject({ again: null, song: { loadId: 1 } });
        expect(page.last().song!.state).not.toBe(PLAYING);
        expect(page.calls.some((call) => call.name === "stopVideo")).toBe(false);
        expect(page.sounds.some((s) => !s.ad)).toBe(false);
        if (!shown) continue;
        expect(loads(page)).toHaveLength(1);
        page.eval((l) => l.play());
        await page.until("the song", playing);
        expect(loads(page)).toHaveLength(1);
        expect(adMs(page)).toBeWithin(5_000, 5_050);
      }
    });

    test("paused_at_any_moment_of_the_same_song_asked_for_twice_it_is_not_cut", async () => {
      for (const [before, at] of [100, 300, 700, 1_000].flatMap((before) => [100, 200, 300, 400, 550, 700].map((at) => [before, at]))) {
        const page = await openPage(how);
        await page.run(500);
        page.eval((l) => l.load("lineaadbef1", true, 0, 1));
        await page.dom.advance(before);
        page.eval((l) => l.load("lineaadbef1", true, 0, 2));
        await page.dom.advance(at);
        const shown = page.player.classList.contains("ad-showing");
        page.eval((l) => l.pause());
        await page.run(8_000);
        expect(page.last().song).toMatchObject({ loadId: 2 });
        expect(page.last().song!.state).not.toBe(PLAYING);
        expect(page.sounds.some((s) => !s.ad)).toBe(false);
        if (shown) expect(loads(page), `${before} ms, then ${at} ms`).toHaveLength(2);
      }
    });

    test("stops_with_the_network_and_goes_on_with_it", async () => {
      const page = await openPage(how);
      page.eval((l) => l.load("lineaadbef1", true, 0, 1));
      await page.until("the ad", (s) => s.song?.ad === true);
      await page.run(1_000);
      Object.assign(page.network, { down: true, online: false });
      await page.run(10_000);
      expect(page.last()).toMatchObject({ online: false, again: null, song: { state: BUFFERING, ad: true } });
      Object.assign(page.network, { down: false, online: true });
      await page.until("the song", playing);
      expect(loads(page)).toHaveLength(1);
    });
  });

  describe.each(["song", "own"] as const)("the player goes by the id of the %s in an ad", (adIds) => {
    test("paused_it_is_not_cut_and_goes_on", async () => {
      const page = await openPage({ adIds });
      page.eval((l) => l.load("lineaadbef1", true, 0, 1));
      while (!page.player.classList.contains("ad-showing")) await page.dom.advance(5);
      page.eval((l) => l.pause());
      await page.run(3_000);
      expect(page.last()).toMatchObject({ again: null, song: { ad: true, state: PAUSED } });
      page.eval((l) => l.play());
      await page.until("the song", playing);
      expect(loads(page)).toHaveLength(1);
      expect(page.sounds.filter((s) => s.ad).reduce((ms, s) => ms + s.toMs! - s.fromMs, 0)).toBe(5_000);
    });

    test("two_before_and_two_after_play_to_their_end_and_the_song_ends_once", async () => {
      const page = await settled({ adIds });
      page.eval((l) => l.load("lineatwoads", true, 0, 1));
      await page.until("the end", ended);
      await page.run(5_000);
      expect(page.last().song).toMatchObject({ ends: 1, timeS: 10, title: "Linea two ads and two" });
      expect(page.sounds.map((s) => [s.ad, Math.round((s.toMs! - s.fromMs) / 1000)])).toEqual([[true, 6], [false, 10], [true, 5]]);
      expect(page.read.every((s) => s.again === null && s.song?.title !== "An ad")).toBe(true);
    });

    test("the_second_of_two_that_does_not_start_is_no_pause", async () => {
      const page = await openPage({ adIds });
      page.window.ytmusicFake.adsHeld = [false, true];
      page.eval((l) => l.load("lineatwoads", true, 0, 1));
      await page.until("asked again", (s) => s.again !== null);
      expect(page.last()).toMatchObject({ again: "stopped", song: { ad: true, state: UNSTARTED } });
      expect(page.read.some((s) => s.song?.state === PAUSED)).toBe(false);
      await page.until("the song", playing);
    });

    test.each([false, true])("of_a_list_the_page_opens_is_stopped_with_the_list (at once: %p)", async (adAtOnce) => {
      const page = await openPage({ adIds, adAtOnce });
      page.eval((l) => l.load(TWO, true, 0, 1));
      await page.until("playing", playing);
      const n = page.eval((l) => l.open("RDlineaads"));
      expect((await answer(page, n)).state).toBe("done");
      const from = page.read.length;
      await page.run(8_000); // nobody loads the list
      expect(page.read.slice(from).some((s) => s.song!.ad)).toBe(false);
      const ads = page.sounds.filter((s) => s.ad);
      expect(ads).toHaveLength(adAtOnce ? 1 : 0);
      if (adAtOnce) expect(ads[0].toMs! - ads[0].fromMs).toBeLessThanOrEqual(POLL_MS);
      expect(playing(page.last())).toBe(true);
      expect(page.last().song).toMatchObject({ loadId: 1, videoId: TWO });
    });
  });

  test.each(["song", "own"] as const)("of_a_song_of_the_pages_own_queue_is_silenced_with_it (by the id of the %s)", async (adIds) => {
    const page = await openPage({ adIds, adAtOnce: true, signedIn: true, pageQueue: ["lineaadbef1"] });
    await page.run(3_000); // the account's last song is back, and is what was there before Linea's
    expect(page.player.getVideoData().video_id).toBe("lineaadbef1");
    page.eval((l) => l.load(ONE, true, 18_000, 1));
    await page.until("the end", ended);
    await page.run(5_000);
    // The end is the song's, and the page's next ad is not told.
    expect(page.last().song).toMatchObject({ videoId: ONE, state: ENDED, ends: 1, ad: false });
    expect(page.sounds.filter((s) => s.ad).every((s) => s.toMs! - s.fromMs <= POLL_MS)).toBe(true);
    expect(page.sounds.filter((s) => s.ad)).not.toEqual([]);
    expect(heard(page).filter((what) => what !== "ad over lineaadbef1")).toEqual([ONE]);
  });

  test.each(["song", "own"] as const)("of_a_list_that_starts_with_the_song_before_is_stopped_with_it (by the id of the %s)", async (adIds) => {
    const page = await openPage({ adIds, adAtOnce: true });
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the song before", playing);
    page.eval((l) => l.load(TWO, true, 0, 2));
    await page.until("playing", (s) => playing(s) && s.song!.loadId === 2);
    const from = page.sounds.length;
    page.eval((l) => l.open("RDlineaads"));
    await page.run(8_000); // nobody loads the list
    const ads = page.sounds.slice(from).filter((s) => s.ad);
    expect(ads.map((s) => s.toMs! - s.fromMs <= POLL_MS)).toEqual([true]);
    expect(page.last().song).toMatchObject({ loadId: 2, videoId: TWO, state: PLAYING, ad: false });
  });

  test("of_the_song_before_is_not_told_as_the_next_ones", async () => {
    const page = await openPage();
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the ad", (s) => s.song?.ad === true);
    page.eval((l) => l.load(ONE, true, 0, 2));
    for (let ms = 0; ms < 100; ms += 10) {
      expect(page.eval((l) => l.snapshot()).song).toMatchObject({ loadId: 2, ad: false });
      await page.dom.advance(10);
    }
    await page.until("playing", playing);
    expect(heard(page)).toEqual(["ad over lineaadbef1", ONE]);
  });

  test("one_with_no_video_yet_is_not_playing", async () => {
    const page = await openPage();
    page.window.ytmusicFake.adsHeld = [true];
    const video = page.player.querySelector("video")!;
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    video.remove();
    await page.run(2_000);
    expect(page.last()).toMatchObject({ again: null, song: { ad: true, state: UNSTARTED } });
    page.player.querySelector(".html5-video-container")!.append(video);
    await page.until("the song", playing);
    expect(page.read.filter((s) => s.again).map((s) => s.again)).toEqual(["stopped"]);
  });

  test("a_song_refused_after_its_ad_is_asked_for_again", async () => {
    const page = await openPage();
    page.eval((l) => l.load("linearefuad", true, 0, 1));
    await page.until("the song", playing);
    expect(page.read.filter((s) => s.again).map((s) => s.again)).toEqual(["refused"]);
    expect(page.last().song!.failures).toBe(0);
  });

  test("a_seek_does_not_reach_an_ad", async () => {
    const page = await openPage();
    page.eval((l) => l.load("lineaadbef1", true, 0, 1));
    await page.until("the ad", (s) => s.song?.ad === true);
    page.eval((l) => l.seek(5_000));
    expect(page.calls.some((call) => call.name === "seekTo")).toBe(false);
  });

  test("the_pages_own_skip_button_works", async () => {
    const page = await openPage();
    page.eval((l) => (l.only(true, ROUND, true), l.load("lineaadbef1", true, 0, 1)));
    await page.until("the ad", (s) => s.song?.ad === true);
    page.player.querySelector(".ytp-ad-skip-button")!.click();
    await page.run(500);
    expect(playing(page.last())).toBe(true);
  });
});

describe("a song that does not play", () => {
  test.each([[300, true], [300, false]])("told_%p_ms_after_its_error_it_is_the_same_one (playing: %p)", async (errorLagMs, play) => {
    const page = await openPage({ errorLagMs });
    page.eval((l) => l.load("lineagone01", play, 0, 1));
    const failed = await page.until("failed", (s) => s.song!.failures > 0, 2_000);
    expect(failed).toMatchObject({ again: null, song: { failures: 1, status: "ERROR" } });
    expect(loads(page)).toHaveLength(1);
  });


  test.each([
    ["lineablock1", false, "UNPLAYABLE"],
    ["lineaprivat", false, "LOGIN_REQUIRED"],
    ["lineaprivat", true, "ERROR"],
    ["lineagone01", false, "ERROR"],
  ])("%s (signed in: %p) is told by its status, once", async (id, signedIn, status) => {
    const page = signedIn ? await settled() : await openPage();
    page.eval((l) => l.load(id, true, 0, 1));
    const failed = await page.until("failed", (s) => s.song!.failures > 0, 2_000);
    expect(failed).toMatchObject({ again: null, song: { loadId: 1, videoId: id, state: UNSTARTED, status, failures: 1 } });
    await page.run(5_000);
    expect(page.last().song).toMatchObject({ failures: 1, status });
    expect(loads(page)).toHaveLength(1);
    page.eval((l) => l.seek(3_000));
    await page.run(1_000);
    expect(loads(page)).toHaveLength(1);
    // A play tries it again, and it fails again.
    page.eval((l) => l.play());
    await page.run(3_000);
    expect(page.last().song).toMatchObject({ loadId: 1, failures: 2, status });
    page.eval((l) => l.load(ONE, true, 0, 2));
    await page.until("the next one", playing);
    expect(page.last().song).toMatchObject({ failures: 0, status: null });
  });

  test("an_error_with_no_code_is_one_all_the_same", async () => {
    const page = await openPage();
    const { getVideoData } = page.player;
    page.player.getVideoData = () => ({ ...getVideoData(), errorCode: null });
    page.eval((l) => l.load("lineagone01", true, 0, 1));
    const failed = await page.until("failed", (s) => s.song!.failures > 0, 2_000);
    expect(failed.song!.status).toBe("ERROR");
  });

  test("a_refused_stream_is_never_a_bad_song_whatever_the_status_says", async () => {
    const page = await openPage();
    page.player.getPlayerResponse = () => ({ playabilityStatus: { status: "ERROR" } });
    page.eval((l) => l.load("linearefusx", true, 0, 1));
    await page.run(10_000);
    expect(page.last()).toMatchObject({ gaveUp: "refused", song: { failures: 0 } });
  });

  test("a_song_refused_in_passing_is_asked_for_again_and_is_not_a_bad_one", async () => {
    const page = await openPage();
    page.eval((l) => l.load("linearefus2", true, 6_000, 1));
    await page.until("playing", playing);
    expect(page.read.filter((s) => s.again).map((s) => s.again)).toEqual(["refused", "refused"]);
    expect(page.last().song).toMatchObject({ loadId: 1, failures: 0, status: null });
    expect(loads(page).every((call) => call.startSeconds === 6)).toBe(true);
  });

  test("refused_five_more_times_it_is_given_up_with_no_word_against_the_song", async () => {
    const page = await openPage();
    page.eval((l) => l.load("linearefusx", true, 0, 1));
    await page.run(20_000);
    expect(loads(page)).toHaveLength(6);
    expect(page.last()).toMatchObject({ again: null, gaveUp: "refused", song: { failures: 0, status: null, state: UNSTARTED } });
    page.eval((l) => l.play());
    await page.run(2_000);
    expect(loads(page).length).toBeGreaterThan(6);
  });

  test("a_slow_load_is_given_longer_each_time_and_plays", async () => {
    const page = await openPage({ slowMs: 1_500 });
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    expect(page.read.some((s) => s.gaveUp)).toBe(false);
    expect(loads(page).length).toBeLessThanOrEqual(3);
  });

  test("a_load_that_never_starts_is_asked_for_five_more_times_and_stays_unstarted", async () => {
    const page = await openPage();
    page.eval((l) => l.load("lineastuck1", true, 0, 1));
    await page.run(20_000);
    expect(loads(page)).toHaveLength(6);
    expect(page.last()).toMatchObject({ again: null, gaveUp: "stopped", song: { state: UNSTARTED, failures: 0 } });
  });

  test("with_no_network_the_song_waits_and_goes_on_when_it_is_back", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.run(5_000);
    Object.assign(page.network, { down: true, online: false });
    await page.run(5_000);
    expect(page.last()).toMatchObject({ online: false, again: null, song: { state: BUFFERING } });
    Object.assign(page.network, { down: false, online: true });
    await page.until("playing", playing);
    expect(loads(page)).toHaveLength(1);
  });
});

describe("only the video", () => {
  const isOnly = (page: Page) => page.player.matches(":popover-open") && page.dom.root.classList.contains("linea-video");

  test("the_player_is_in_the_top_layer_and_the_rest_is_hidden", async () => {
    const page = await openPage();
    expect(page.eval((l) => l.snapshot()).only).toBe(false);
    page.eval((l) => l.only(true, ROUND, true));
    expect(page.eval((l) => l.snapshot()).only).toBe(true);
    expect(isOnly(page)).toBe(true);
    expect(page.dom.root.classList.contains("linea-round")).toBe(true);
    page.eval((l) => l.only(true, SQUARE, true)); // Linux: the corners are the widget's own
    expect(page.dom.root.classList.contains("linea-round")).toBe(false);
    page.eval((l) => l.only(false, SQUARE, true));
    expect(isOnly(page)).toBe(false);
    expect(page.eval((l) => l.snapshot()).only).toBe(false);
    // As it was: a closed popover is not drawn.
    expect([page.player.popover, page.player.classList.contains("linea-player")]).toEqual([null, false]);
  });

  test("where_the_clip_does_not_go_only_an_ad_is_drawn", async () => {
    const page = await openPage();
    const covered = () => page.dom.root.classList.contains("linea-cover");
    page.eval((l) => l.only(true, ROUND, false));
    expect([isOnly(page), covered()]).toEqual([true, true]);
    page.eval((l) => l.only(true, ROUND, true));
    expect([isOnly(page), covered()]).toEqual([true, false]);
    page.eval((l) => (l.only(true, ROUND, false), l.only(false, SQUARE, false)));
    expect(covered()).toBe(false);
  });

  test("where_the_processor_draws_the_page_a_clip_nobody_sees_is_not_drawn_once_it_gave_its_first_frame", async () => {
    for (const soft of [true, false]) {
      const page = await openPage({}, true, ORIGIN, false, { __LINEA_SOFT: soft });
      const rests = () => page.dom.root.classList.contains("linea-rest");
      page.eval((l) => (l.only(true, ROUND, false), l.load(ONE, true, 0, 1)));
      expect(rests()).toBe(false); // its frames are still what says that it is there
      await page.until("its first frame", (s) => s.song?.frame === true);
      expect(rests()).toBe(soft);
      page.eval((l) => l.only(true, ROUND, true));
      expect(rests()).toBe(false);
      page.eval((l) => l.only(true, ROUND, false));
      expect(rests()).toBe(soft);
      page.eval((l) => l.load(SONG, true, 0, 2));
      expect(rests()).toBe(false); // the next one's
    }
  });

  test("asked_before_the_page_has_a_player_it_holds_once_it_does", async () => {
    const page = await openPage();
    const { parent } = page.player;
    page.player.remove();
    page.eval((l) => l.only(true, ROUND, true));
    expect(page.eval((l) => l.snapshot())).toMatchObject({ only: false, ready: false });
    parent!.append(page.player);
    await page.dom.advance(0);
    expect(isOnly(page)).toBe(true);
  });

  test("what_the_page_undoes_is_done_again_at_the_next_reading", async () => {
    const page = await openPage();
    page.eval((l) => l.only(true, ROUND, true));
    page.player.hidePopover();
    page.player.className = "html5-video-player";
    expect(page.eval((l) => l.snapshot()).only).toBe(true);
    expect(page.player.classList.contains("linea-player")).toBe(true);
  });

  test("it_holds_when_the_page_moves_its_player", async () => {
    const page = await openPage();
    page.eval((l) => (l.only(true, ROUND, true), l.load(ONE, true, 0, 1)));
    await page.until("playing", playing);
    const host = page.dom.root.querySelector("ytmusic-player")!;
    const { parent } = host;
    page.eval((l) => l.home(true));
    expect(host.parent).not.toBe(parent);
    await page.dom.advance(0);
    expect(isOnly(page)).toBe(true);
  });

  test("nothing_shows_until_the_first_new_frame", async () => {
    const page = await openPage();
    const waits = () => page.dom.root.classList.contains("linea-wait");
    page.eval((l) => (l.only(true, ROUND, true), l.load(ONE, true, 0, 1)));
    expect(waits()).toBe(true);
    const first = await page.until("a frame", (s) => s.song!.frame);
    expect(playing(first)).toBe(true);
    expect(waits()).toBe(false);
    page.eval((l) => l.load(TWO, true, 0, 2));
    expect(waits()).toBe(true);
    expect(page.eval((l) => l.snapshot()).song!.frame).toBe(false);
    await page.until("the next one's frame", (s) => s.song!.frame);
    await page.until("the end", ended);
    expect(waits()).toBe(true);
  });

  test("the_last_songs_frames_are_not_the_next_ones", async () => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    const { frame } = (await page.until("a frame", (s) => s.song!.frame)).song!;
    expect(frame).toBe(true);
    // The count goes on from song to song, and the next one's picture is late.
    (page.player.querySelector("video") as any).getVideoPlaybackQuality = () => ({ totalVideoFrames: 500 });
    page.eval((l) => l.load(TWO, true, 0, 2));
    await page.until("playing", playing);
    await page.run(2_000);
    expect(page.last().song!.frame).toBe(false);
  });

  test("looks_for_the_first_frame_only_while_there_may_be_one", async () => {
    const page = await openPage();
    let looks = 0;
    const video = page.player.querySelector("video") as any;
    const { getVideoPlaybackQuality } = video;
    video.getVideoPlaybackQuality = () => ((looks += 1), getVideoPlaybackQuality());
    page.eval((l) => l.load(SONG, true, 0, 1));
    await page.run(1_000);
    looks = 0;
    await page.run(5_000);
    expect(looks).toBe(20); // the readings, and nothing else
    page.eval((l) => l.load(ONE, true, 0, 2));
    await page.until("a frame", (s) => s.song!.frame);
    looks = 0;
    await page.run(5_000);
    expect(looks).toBe(20);
  });

  test("the_first_frame_shows_at_once_with_no_reading_in_between", async () => {
    const page = await openPage();
    await page.run(500);
    const video = page.player.querySelector("video") as any;
    const { getVideoPlaybackQuality } = video;
    let looks = 0;
    video.getVideoPlaybackQuality = () => ((looks += 1), getVideoPlaybackQuality());
    page.eval((l) => l.load(ONE, true, 0, 1));
    while (page.player.getPlayerState() !== PLAYING) await page.dom.advance(1);
    const from = page.dom.now;
    expect(page.dom.root.classList.contains("linea-wait")).toBe(true);
    while (page.dom.root.classList.contains("linea-wait")) await page.dom.advance(1);
    expect(page.dom.now - from).toBeLessThan(100);
    // With none to come yet, one look at a time; and hidden, none at all.
    video.getVideoPlaybackQuality = () => ((looks += 1), { totalVideoFrames: 0 });
    page.eval((l) => l.load(TWO, true, 0, 2));
    await page.run(1_000);
    looks = 0;
    await page.run(1_000);
    expect(looks).toBeWithin(50, 70);
    page.dom.hidden = true;
    await page.run(250);
    looks = 0;
    await page.run(5_000);
    expect(looks).toBe(20); // the readings
  });

  test("a_player_that_fails_once_does_not_stop_the_looking", async () => {
    const page = await openPage();
    const video = page.player.querySelector("video") as any;
    const { getVideoPlaybackQuality } = video;
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.dom.advance(640);
    while (page.player.getPlayerState() !== PLAYING) await page.dom.advance(1);
    // It throws in a look between two readings.
    let throws = 0;
    video.getVideoPlaybackQuality = () => {
      throws += 1;
      throw new Error("boom");
    };
    const from = page.dom.now;
    while (throws === 0 && page.dom.now - from < 200) await page.dom.advance(1).catch(() => {});
    expect(throws).toBe(1);
    video.getVideoPlaybackQuality = () => ({ totalVideoFrames: 0 });
    await page.run(POLL_MS); // the next reading, with no frame yet, starts the looks again
    video.getVideoPlaybackQuality = getVideoPlaybackQuality;
    await page.dom.advance(50); // and with no other one
    expect(page.dom.root.classList.contains("linea-wait")).toBe(false);
  });

  test("a_song_with_no_clip_has_no_frame", async () => {
    const page = await openPage();
    page.eval((l) => (l.only(true, ROUND, true), l.load(SONG, true, 0, 1)));
    await page.run(5_000);
    expect(page.last()).toMatchObject({ only: true, song: { state: PLAYING, clip: false, frame: false } });
  });
});

/** The Home's sections are on the page. */
const drawn = (page: Page, contents: unknown[]) => void Object.assign(page.dom.root.querySelector("ytmusic-browse-response ytmusic-section-list-renderer")!, { data: { contents } });

describe("what the page gives", () => {
  const envelope = (shelves: unknown[]) => ({
    contents: { singleColumnBrowseResultsRenderer: { tabs: [{ tabRenderer: { content: { sectionListRenderer: { contents: shelves } } } }] } },
  });
  const shelvesOf = (signedIn: boolean) => homeSections(signedIn, ORIGIN);

  test.each([true, false])("the_first_home_is_the_one_in_the_page (signed in: %p)", async (signedIn) => {
    const page = await openPage({ signedIn, drawsAtMs: 1_000 });
    const n = page.eval((l) => l.home(false));
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    expect(await answer(page, n)).toEqual({ state: "done", signedIn, more: true, answer: envelope(shelvesOf(signedIn)) });
    expect(page.requests).toEqual([]);
  });

  test("the_first_home_is_whichever_comes_first_the_pages_or_one_it_is_answered", async () => {
    // Drawn late, with every ask of the page's left with no answer meanwhile.
    const late = await openPage({ signedIn: true, drawsAtMs: 4_000, silentMs: 60_000 });
    const drawn = late.eval((l) => l.home(false));
    await late.run(3_750);
    expect(late.eval((l) => l.answers(drawn))).toEqual({ state: "waiting" });
    expect(await answer(late, drawn, 1_000)).toMatchObject({ state: "done", signedIn: true });
    // Never drawn: asked for every 3 s of the one wait, until it is answered.
    const never = await openPage({ signedIn: true, drawsAtMs: 100_000, silentMs: 5_000 });
    expect(await answer(never, never.eval((l) => l.home(false)), 7_000)).toMatchObject({ state: "done", signedIn: true });
    expect(never.requests).toHaveLength(2);
    // One given up on is no reason to wait again: the next ask is made at once.
    const over = await openPage({ signedIn: true, drawsAtMs: 100_000, silentMs: 11_000 });
    expect(await answer(over, over.eval((l) => l.home(false)), 11_000)).toEqual({ state: "failed" });
    await over.run(5_000);
    expect(await answer(over, over.eval((l) => l.home(false)), 1_000)).toMatchObject({ state: "done", signedIn: true });
    // A new one is asked for at once, and then the same.
    const again = await openPage({ signedIn: true, silentMs: 5_000 });
    expect(await answer(again, again.eval((l) => l.home(true)), 7_000)).toMatchObject({ state: "done", signedIn: true });
    expect(again.requests).toHaveLength(3);
  });

  test("asked_again_it_is_the_pages_own_request_and_the_music_goes_on", async () => {
    const page = await settled({ silentMs: 0 });
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    const n = page.eval((l) => l.home(true));
    const got = await answer(page, n);
    expect(got).toEqual({ state: "done", signedIn: true, more: true, answer: envelope([{ musicTastebuilderShelfRenderer: {} }, ...shelvesOf(true)]) });
    expect(page.requests).toEqual([{ path: "/youtubei/v1/browse", body: { browseId: "FEmusic_home" }, token: null, credentials: "same-origin" }]);
    await page.run(3_000);
    expect(heard(page)).toEqual([ONE]);
    expect(playing(page.last())).toBe(true);
    // Given once: the page keeps no copy.
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
  });

  test.each([false, true])("one_with_no_answer_fails_in_ten_seconds (asked of YouTube: %p)", async (again) => {
    // The shelves are never drawn, or the answer never comes.
    const page = await openPage({ signedIn: true, silentMs: 60_000, drawsAtMs: 15_000 });
    const n = page.eval((l) => l.home(again));
    await page.run(9_750);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    await page.run(250);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
    await page.run(10_000);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
  });

  const titles = (got: any): string[] => got.answer.contents.singleColumnBrowseResultsRenderer.tabs[0].tabRenderer.content.sectionListRenderer.contents.flatMap((s: any) => s.musicCarouselShelfRenderer?.header.musicCarouselShelfBasicHeaderRenderer.title.runs[0].text ?? []);
  const asked = (page: Page, ask: (l: Page["linea"]) => number) => answer(page, page.eval(ask), 12_000);
  const MORE = [["Mixes para você", "Álbuns", "Vídeos novos"], ["Para relaxar"]];

  test.each([false, true])("the_home_goes_on_to_its_end_and_so_does_the_music (a new one: %p)", async (again) => {
    const page = await settled({ silentMs: 0 });
    page.eval((l) => (l.only(true, ROUND, true), l.load(ONE, true, 0, 1)));
    await page.until("playing", playing);
    expect(await asked(page, (l) => l.home(again))).toMatchObject({ state: "done", more: true });
    const second = await asked(page, (l) => l.more());
    expect(second).toMatchObject({ state: "done", signedIn: true, more: true });
    expect(second.answer).toEqual(envelope(moreShelves("token-of-part-2", ORIGIN).map((shelf) => ({ musicCarouselShelfRenderer: shelf }))));
    const third = await asked(page, (l) => l.more());
    expect([titles(second), titles(third), third.more]).toEqual([...MORE, false]);
    // After the last there is nothing, and nothing is asked for.
    const calls = page.requests.length;
    const none = await asked(page, (l) => l.more());
    expect([none.state, none.more, titles(none), page.requests.length]).toEqual(["done", false, [], calls]);
    expect(page.requests.filter((r) => r.token).map((r) => r.token)).toEqual(["token-of-part-2", "token-of-part-3"]);
    expect(heard(page)).toEqual([ONE]);
    expect(playing(page.last())).toBe(true);
    expect(JSON.stringify([second, third])).not.toContain("token-of");
  });

  test("shelves_the_page_asked_for_by_itself_are_not_lost_nor_given_twice", async () => {
    const page = await openPage();
    await page.run(1_000);
    page.window.ytmusicFake.goOn(); // before Linea asks for anything
    await page.run(1_000);
    const first = await asked(page, (l) => l.home(false));
    expect([titles(first), first.more]).toEqual([["Músicas para começar", "Vídeos em alta"], true]);
    expect(titles(await asked(page, (l) => l.more()))).toEqual(MORE[0]);
    page.window.ytmusicFake.goOn();
    await page.run(1_000);
    const last = await asked(page, (l) => l.more());
    expect([titles(last), last.more]).toEqual([MORE[1], false]);
    expect(page.requests.filter((r) => r.token)).toHaveLength(2);
  });

  test("more_of_a_home_that_was_not_given_fails", async () => {
    const page = await openPage();
    await page.run(1_000);
    expect(await asked(page, (l) => l.more())).toEqual({ state: "failed" });
    await asked(page, (l) => l.home(false));
    expect((await asked(page, (l) => l.home(true))).state).toBe("done"); // another one: what follows is of it
    expect(titles(await asked(page, (l) => l.more()))).toEqual(MORE[0]);
  });

  test("more_with_no_network_fails_and_the_next_one_goes_on", async () => {
    const page = await openPage();
    await asked(page, (l) => l.home(false));
    page.network.down = true;
    const n = page.eval((l) => l.more());
    await page.run(1_000);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
    page.network.down = false;
    expect(titles(await asked(page, (l) => l.more()))).toEqual(MORE[0]);
  });

  test("hidden_the_page_plays_on_and_its_home_goes_on_too", async () => {
    const page = await openPage();
    await asked(page, (l) => l.home(false));
    page.dom.hidden = true;
    page.eval((l) => l.load(ONE, true, 0, 1));
    expect(titles(await asked(page, (l) => l.more()))).toEqual(MORE[0]);
    await page.until("playing", playing);
    expect(page.last().song).toMatchObject({ state: PLAYING, frame: false });
    expect(loads(page)).toHaveLength(1);
    page.dom.hidden = false;
    await page.run(1_000);
    expect(page.last().song!.frame).toBe(true);
  });

  test("more_is_asked_of_youtube_music_once_and_with_no_mark_in_sight", async () => {
    const page = await openPage();
    await asked(page, (l) => l.home(false));
    const mark = page.window.document.querySelector("yt-next-continuation");
    let scrolls = 0;
    mark.addEventListener("fake-in-sight", () => (scrolls += 1));
    page.window.ytmusicFakeAnswer = new Promise(() => {});
    const calls = page.requests.length;
    const n = page.eval((l) => l.more());
    for (let reads = 0; reads < 8; reads += 1) {
      expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
      await page.run(POLL_MS);
    }
    expect([scrolls, ...page.requests.slice(calls).map((r) => r.token)]).toEqual([0, "token-of-part-2"]);
    page.window.ytmusicFakeAnswer = undefined;
    mark.remove();
    expect(titles(await asked(page, (l) => l.more()))).toEqual(MORE[0]);
  });

  test("more_comes_from_the_pages_client_even_when_it_asks_nothing_of_the_window", async () => {
    const [page, other] = [await openPage(), await openPage()];
    await asked(page, (l) => l.home(false));
    const clientOf = (of: Page) => of.window.document.querySelector("ytmusic-app").networkManager;
    const client = clientOf(page);
    const { fetch } = client;
    // The client has the answer already: the window's `fetch`, where Linea listens, hears of nothing.
    const has = await clientOf(other).fetch("/browse?continuation=token-of-part-2", {});
    const calls = page.requests.length;
    client.fetch = async () => has;
    expect(titles(await asked(page, (l) => l.more()))).toEqual(MORE[0]);
    expect(page.requests).toHaveLength(calls);
    client.fetch = async () => Promise.reject(new Error("offline"));
    const n = page.eval((l) => l.more());
    await page.run(POLL_MS);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
    client.fetch = fetch;
    expect(titles(await asked(page, (l) => l.more()))).toEqual(MORE[1]);
  });

  test("more_fails_at_once_in_a_page_with_no_client_of_the_network", async () => {
    const page = await openPage();
    await asked(page, (l) => l.home(false));
    page.window.document.querySelector("ytmusic-app").networkManager = undefined;
    const n = page.eval((l) => l.more());
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
  });

  test("each_part_is_the_one_after_the_last_and_comes_once", async () => {
    const page = await openPage();
    await asked(page, (l) => l.home(false));
    const post = (token: string) => page.window.fetch(new page.window.Request(`/youtubei/v1/browse?continuation=${token}`, { method: "POST", body: "{}" }));
    post("token-of-part-3"); // of some other list
    await page.run(500);
    post("token-of-part-2");
    post("token-of-part-2");
    await page.run(500);
    post("token-of-part-3");
    await page.run(500);
    const second = await asked(page, (l) => l.more());
    const third = await asked(page, (l) => l.more());
    expect([titles(second), second.more, titles(third), third.more]).toEqual([MORE[0], true, MORE[1], false]);
  });

  test("a_home_the_page_fails_to_get_by_itself_leaves_the_one_asked_for_waiting", async () => {
    const page = await openPage({ drawsAtMs: 2_000 });
    const n = page.eval((l) => l.home(false));
    page.network.down = true;
    page.window.fetch(new page.window.Request("/youtubei/v1/browse", { method: "POST", body: JSON.stringify({ browseId: "FEmusic_home" }) })).catch(() => {});
    await page.run(1_000);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    expect((await answer(page, n)).state).toBe("done");
  });

  test("a_new_home_is_not_the_one_before_and_says_whose_it_is", async () => {
    const page = await openPage();
    await asked(page, (l) => l.home(false));
    const n = page.eval((l) => l.home(true));
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    expect(await answer(page, n)).toMatchObject({ state: "done", signedIn: false });
  });

  test("an_answer_after_its_time_is_none", async () => {
    const page = await openPage();
    await page.run(500);
    const [late, body] = [Promise.withResolvers<object>(), { contents: {} }];
    page.window.ytmusicFakeAnswer = late.promise;
    const n = page.eval((l) => l.radio(ONE));
    await page.run(10_000);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
    late.resolve({ ok: true, json: async () => body });
    await page.run(1_000);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
  });

  test("an_answer_the_page_reads_at_once_is_heard_too", async () => {
    const page = await openPage();
    await page.run(1_000);
    page.window.document.querySelector("ytmusic-app").remove(); // only the requests below
    page.dom.body.append(page.window.document.createElement("ytmusic-app"));
    const asks = [page.eval((l) => l.open("RDlineamix")), page.eval((l) => l.home(true))];
    for (const [path, body] of [["next", { playlistId: "RDlineamix" }], ["browse", { browseId: "FEmusic_home" }]] as const) {
      const answered = await page.window.fetch(new page.window.Request(`/youtubei/v1/${path}`, { method: "POST", body: JSON.stringify(body) }));
      await answered.json();
    }
    await page.run(500);
    expect(asks.map((n) => page.eval((l) => l.answers(n)).state)).toEqual(["done", "done"]);
  });

  test("a_song_comes_with_its_clip_and_nothing_else_of_the_two", async () => {
    const page = await settled({ silentMs: 0 });
    const { answer: got } = await answer(page, page.eval((l) => l.open("RDlineamix")));
    const entries = got.contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs[0].tabRenderer.content.musicQueueRenderer.content.playlistPanelRenderer.contents;
    const { playlistPanelVideoWrapperRenderer: both } = entries.find((entry: object) => "playlistPanelVideoWrapperRenderer" in entry);
    expect([both.primaryRenderer.playlistPanelVideoRenderer.videoId, ...both.counterpart.map((one: any) => one.counterpartRenderer.playlistPanelVideoRenderer.videoId)]).toEqual(["lineasong02", CLIPS.lineasong02]);
    expect(Object.keys(both.counterpart[0])).toEqual(["counterpartRenderer", "segmentMap"]);
    expect(both.counterpart[0].segmentMap.segment).toEqual([{ primaryVideoStartTimeMilliseconds: "0", counterpartVideoStartTimeMilliseconds: String(CLIP_OPENING_MS), durationMilliseconds: "20000" }]);
    expect(JSON.stringify(got)).not.toContain("tracking");
  });

  test("a_list_the_page_asks_for_once_more_is_not_given_twice", async () => {
    const page = await openPage();
    await page.run(1_000);
    const post = () => page.window.fetch("/youtubei/v1/next", { method: "POST", body: JSON.stringify({ playlistId: "RDlineamix" }) });
    const body = await (await post()).json();
    page.window.document.querySelector("ytmusic-app").remove(); // only the requests below
    page.dom.body.append(page.window.document.createElement("ytmusic-app"));
    const n = page.eval((l) => l.open("RDlineamix"));
    const late = Promise.withResolvers<object>();
    page.window.ytmusicFakeAnswer = late.promise;
    post(); // on its way when the next one's answer comes
    await page.run(250);
    page.window.ytmusicFakeAnswer = undefined;
    post();
    expect((await answer(page, n)).state).toBe("done");
    const other: object = { ok: true, json: async () => body, clone: () => other };
    late.resolve(other);
    post();
    await page.run(500);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
  });

  test("a_list_opened_again_before_it_comes_has_the_same_answer", async () => {
    const page = await openPage();
    await page.run(1_000);
    page.window.document.querySelector("ytmusic-app").remove(); // only the request below
    page.dom.body.append(page.window.document.createElement("ytmusic-app"));
    const first = page.eval((l) => l.open("RDlineamix"));
    page.window.fetch("/youtubei/v1/next", { method: "POST", body: JSON.stringify({ playlistId: "RDlineamix" }) });
    const second = page.eval((l) => l.open("RDlineamix"));
    expect((await answer(page, second)).state).toBe("done");
    expect(page.eval((l) => l.answers(first))).toEqual({ state: "failed" });
  });

  test("with_no_page_to_go_anywhere_an_ask_fails_at_once", async () => {
    const page = await openPage();
    page.window.document.querySelector("ytmusic-app").remove();
    for (const ask of [(l: Page["linea"]) => l.home(true), (l: Page["linea"]) => l.open("RDlineamix")]) {
      expect(page.eval((l) => l.answers(ask(l)))).toEqual({ state: "failed" });
    }
  });

  test("a_request_of_the_pages_that_cannot_be_read_is_let_be", async () => {
    const page = await openPage();
    const lost: unknown[] = [];
    const hear = (why: unknown) => lost.push(why);
    process.on("unhandledRejection", hear);
    page.window.ytmusicFakeAnswer = { ok: true };
    page.window.fetch(new page.window.Request("/youtubei/v1/next", { method: "POST", body: "no JSON" })).catch(() => {});
    await page.run(500);
    // Nor does whatever goes wrong with what it was answered reach the page.
    const other: object = { ok: true, json: async () => ({ get contents() { throw new Error("boom"); } }), clone: () => other };
    page.window.ytmusicFakeAnswer = other;
    const n = page.eval((l) => l.open("RDlineamix"));
    await page.run(500);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    process.off("unhandledRejection", hear);
    expect(lost).toEqual([]);
  });

  test("a_home_with_no_mark_is_whole", async () => {
    const page = await openPage();
    page.window.ytmusicFake.nextShelves = null;
    expect(await asked(page, (l) => l.home(false))).toMatchObject({ state: "done", more: false });
  });

  test("one_the_page_never_answers_waits_and_the_next_one_is_its_own", async () => {
    const page = await openPage({ signedIn: true, silentMs: 5_000 });
    const lost = page.eval((l) => l.home(true));
    await page.run(6_000);
    expect(page.eval((l) => l.answers(lost))).toEqual({ state: "waiting" });
    const next = page.eval((l) => l.home(true));
    expect((await answer(page, next)).state).toBe("done");
    expect(page.eval((l) => l.answers(lost))).toEqual({ state: "failed" });
  });

  const goHome = { path: "browse", body: { browseId: "FEmusic_home" } };
  const goList = { path: "next", body: { playlistId: "RDlineamix" } };
  /** What a page may send: the way seen (a `Request`), and the others that `fetch` takes. */
  const WAYS = {
    "a request": (page: Page, url: string, body: string, signal: AbortSignal) => [new page.window.Request(url, { method: "POST", body, signal })],
    "a request and more": (page: Page, url: string, body: string, signal: AbortSignal) => [new page.window.Request(url, { method: "POST", body: "{}" }), { body, signal }],
    "a stream": (_: Page, url: string, body: string, signal: AbortSignal) => [url, { method: "POST", body: new Response(body).body, duplex: "half", signal }],
  };

  test.each(Object.keys(WAYS) as (keyof typeof WAYS)[])("the_pages_request_goes_as_it_was_and_is_answered (%s)", async (way) => {
    const page = await openPage();
    await page.run(1_000);
    page.window.ytmusicFakeAnswer = new Promise(() => {}); // the page's own go nowhere
    const waiting = page.eval((l) => [l.open("RDlineamix"), l.home(true)]);
    await page.run(500);
    page.window.ytmusicFakeAnswer = undefined;
    for (const { path, body } of [goList, goHome]) {
      const args = WAYS[way](page, `/youtubei/v1/${path}`, JSON.stringify(body), new AbortController().signal);
      const answered = await page.window.fetch(...args);
      const { args: went, whole } = page.sent.at(-1)!;
      expect(went).toHaveLength(args.length);
      expect(went.every((arg, at) => arg === args[at])).toBe(true);
      expect(whole).toBe(true);
      expect(page.requests.at(-1)!.body).toEqual(body);
      expect((await answered.json()).contents).toBeDefined(); // the page still has its answer
    }
    await page.run(500);
    expect(waiting.map((n) => page.eval((l) => l.answers(n)).state)).toEqual(["done", "done"]);
  });

  test("a_page_that_sends_streams_is_steered_all_the_same", async () => {
    const page = await openPage({ streams: true });
    expect(titles(await asked(page, (l) => l.home(true)))).toEqual(["Músicas para começar", "Vídeos em alta"]);
    expect(titles(await asked(page, (l) => l.more()))).toEqual(MORE[0]);
    expect((await asked(page, (l) => l.open("RDlineamix"))).state).toBe("done");
  });

  test("an_answer_nobody_waits_for_is_not_even_copied", async () => {
    const page = await openPage();
    await page.run(1_000);
    expect((await asked(page, (l) => l.open("RDlineamix"))).state).toBe("done");
    expect((await asked(page, (l) => l.home(true))).state).toBe("done");
    page.sent.length = 0;
    let copies = 0;
    const other: object = { ok: true, json: async () => ({}), clone: () => ((copies += 1), other) };
    page.window.ytmusicFakeAnswer = other;
    const post = (address: string) => page.window.fetch(address, { method: "POST", body: "{}" });
    const all = ["/youtubei/v1/browse", "/youtubei/v1/next", "/youtubei/v1/browse?continuation=of-another", "/youtubei/v1/next?continuation=token-of-part-2", "/youtubei/v1/player", "/elsewhere"];
    for (const address of all) post(address);
    await page.run(500);
    expect([page.sent.length, copies]).toEqual([all.length, 0]);
    // Of an ask that waits, only what may be its answer.
    page.eval((l) => l.open("RDlineamix"));
    await page.run(500);
    copies = 0;
    for (const address of all) post(address);
    await page.run(500);
    expect(copies).toBe(1);
  });

  test("the_rest_of_a_list_is_not_the_list", async () => {
    const page = await openPage();
    page.window.ytmusicFakeAnswer = new Promise(() => {});
    const n = page.eval((l) => l.open("RDlineamix"));
    await page.run(500);
    page.window.ytmusicFakeAnswer = undefined;
    page.window.fetch("/youtubei/v1/next?continuation=x", { method: "POST", body: JSON.stringify(goList.body) });
    await page.run(500);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    page.window.fetch("/youtubei/v1/next", { method: "POST", body: JSON.stringify(goList.body) });
    await page.run(500);
    expect(page.eval((l) => l.answers(n)).state).toBe("done");
  });

  test("a_request_the_page_calls_off_leaves_the_ask_waiting", async () => {
    const page = await openPage({ rushes: "abort", homeMs: [2_000, 500] });
    await page.run(1_000);
    const first = page.eval((l) => l.home(true));
    await page.run(500);
    const second = page.eval((l) => l.home(true)); // the page calls off the first one's
    await page.run(250);
    expect(page.eval((l) => l.answers(first))).toEqual({ state: "failed" }); // another took its place
    expect(page.eval((l) => l.answers(second))).toEqual({ state: "waiting" });
    expect((await answer(page, second)).state).toBe("done");
  });

  test("more_the_page_calls_off_is_still_waited_for", async () => {
    const page = await openPage();
    await asked(page, (l) => l.home(false));
    const { fetch } = page.window;
    page.window.ytmusicFakeAnswer = new Promise(() => {}); // only the requests below are answered
    const n = page.eval((l) => l.more());
    await page.run(POLL_MS);
    page.window.ytmusicFakeAnswer = undefined;
    const off = new AbortController();
    const url = "/youtubei/v1/browse?continuation=token-of-part-2";
    for (const [input, init] of [[url, { method: "POST", body: "{}", signal: off.signal }], [new page.window.Request(url, { method: "POST", body: "{}", signal: off.signal })]] as const) {
      fetch(input, init).catch(() => {});
    }
    off.abort();
    await page.run(500);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    fetch(url, { method: "POST", body: "{}" });
    expect(titles(await answer(page, n))).toEqual(MORE[0]);
  });

  test("a_new_home_is_never_the_one_the_page_came_with", async () => {
    const page = await openPage({ homeMs: [3_000], drawsAtMs: 500 });
    const n = page.eval((l) => l.home(true)); // before its shelves are there
    await page.run(1_000);
    page.window.ytmusicFake.goOn(); // the page asks for the next ones first
    await page.run(1_000);
    expect(page.requests.map((r) => r.token)).toEqual([null, "token-of-part-2"]);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    expect(JSON.stringify(await answer(page, n))).toContain("musicTastebuilderShelfRenderer"); // only a new one has it
  });

  test("a_new_home_is_not_the_new_one_before_it_either", async () => {
    const page = await openPage({ homeMs: [0, 2_000] });
    await page.run(1_000);
    expect((await asked(page, (l) => l.home(true))).state).toBe("done");
    const n = page.eval((l) => l.home(true));
    await page.run(1_000);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    expect((await answer(page, n)).state).toBe("done");
  });

  test("two_homes_asked_for_at_once_are_one_request_and_the_last_ask_has_it", async () => {
    const page = await openPage({ homeMs: [500] });
    await page.run(1_000);
    const [first, second] = page.eval((l) => [l.home(true), l.home(true)]);
    expect((await answer(page, second)).state).toBe("done");
    expect(page.eval((l) => l.answers(first))).toEqual({ state: "failed" });
    expect(page.requests).toHaveLength(1);
  });

  test("a_home_that_comes_late_takes_nothing_from_a_newer_one", async () => {
    const page = await openPage({ rushes: "both", homeMs: [3_000, 500] });
    await page.run(1_000);
    page.eval((l) => l.home(true));
    await page.run(1_000);
    const second = page.eval((l) => l.home(true));
    expect((await answer(page, second)).state).toBe("done");
    expect(titles(await asked(page, (l) => l.more()))).toEqual(MORE[0]);
    await page.run(3_000); // the first one's comes, and its next part would be the second once more
    const third = await asked(page, (l) => l.more());
    expect([titles(third), third.more]).toEqual([MORE[1], false]);
  });

  // Linea goes on from the first part, of the page's Home of now; with none it has nothing to go on from.
  test.each([[1, MORE[0]], [2, MORE[0]], [0, null]])("a_home_that_comes_after_its_time_is_the_pages_from_then_on (parts Linea had: %p)", async (parts, next) => {
    const page = await openPage({ homeMs: [11_000], drawsAtMs: parts ? 200 : 100_000 });
    if (parts > 0) await asked(page, (l) => l.home(false));
    if (parts > 1) await asked(page, (l) => l.more());
    const late = page.eval((l) => l.home(true));
    await page.run(10_000);
    expect(page.eval((l) => l.answers(late))).toEqual({ state: "failed" });
    await page.run(2_000);
    const more = await asked(page, (l) => l.more());
    expect(next ? titles(more) : more).toEqual(next ?? { state: "failed" });
  });

  test("a_home_the_page_gets_by_itself_serves_the_ask_that_waits_for_the_first", async () => {
    const page = await openPage({ drawsAtMs: 100_000 });
    const n = page.eval((l) => l.home(false));
    await page.run(500);
    page.window.fetch("/youtubei/v1/browse", { method: "POST", body: JSON.stringify(goHome.body) });
    expect(titles(await answer(page, n))).toEqual(["Músicas para começar", "Vídeos em alta"]);
  });

  test("a_radio_is_asked_with_no_account_and_leaves_the_music_alone", async () => {
    const page = await settled();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    const n = page.eval((l) => l.radio(SONG));
    const got = await answer(page, n);
    expect(got).toMatchObject({ state: "done", signedIn: false });
    const panel = got.answer.contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs[0].tabRenderer.content.musicQueueRenderer.content.playlistPanelRenderer;
    expect(panel.contents[0].playlistPanelVideoRenderer.videoId).toBe(SONG);
    expect(page.requests).toHaveLength(1);
    expect(page.requests[0]).toMatchObject({ path: "/youtubei/v1/next", credentials: "omit", body: { videoId: SONG, playlistId: `RDAMVM${SONG}` } });
    expect(page.requests[0].body.context).toEqual({ client: { clientName: "WEB_REMIX", clientVersion: "1.20261213.16.00", hl: "pt", gl: "BR" } });
    await page.run(3_000);
    expect(heard(page)).toEqual([ONE]);
    expect(loads(page)).toHaveLength(1);
  });

  test.each(["OLAK5uy_lineaalbum", "PLlineaplaylist", "RDlineamix"])("a_list_%s_opens_with_nothing_of_the_pages_heard", async (id) => {
    const page = await settled();
    page.eval((l) => l.load(TWO, true, 0, 1));
    await page.until("playing", playing);
    const n = page.eval((l) => l.open(id));
    const got = await answer(page, n);
    expect(got).toMatchObject({ state: "done", signedIn: true });
    const first = got.answer.contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs[0].tabRenderer.content.musicQueueRenderer.content.playlistPanelRenderer.contents[0];
    await page.run(1_500); // past the moment in which the page plays the first one itself
    expect(new Set(heard(page))).toEqual(new Set([TWO]));
    page.eval((l) => l.load(first.playlistPanelVideoRenderer.videoId, true, 0, 2));
    await page.run(5_000);
    expect(new Set(heard(page))).toEqual(new Set([TWO, first.playlistPanelVideoRenderer.videoId]));
    expect(playing(page.last())).toBe(true);
    expect(page.last().song!.loadId).toBe(2);
  });

  test("the_other_recordings_are_asked_with_the_session_and_leave_the_music_alone", async () => {
    const page = await settled({ silentMs: 0 });
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    const [asked, calls] = [page.requests.length, page.calls.length];
    const got = await answer(page, page.eval((l) => l.pairs(["lineasong02", TWO, "gone"])));
    expect(got).toMatchObject({ state: "done", signedIn: true });
    const [both, alone] = got.answer.queueDatas.map((data: any) => data.content);
    const { primaryRenderer, counterpart } = both.playlistPanelVideoWrapperRenderer;
    expect(primaryRenderer.playlistPanelVideoRenderer.videoId).toBe("lineasong02");
    expect(counterpart[0].counterpartRenderer.playlistPanelVideoRenderer.videoId).toBe(CLIPS.lineasong02);
    expect(counterpart[0].segmentMap.segment[0].counterpartVideoStartTimeMilliseconds).toBe(String(CLIP_OPENING_MS));
    expect(alone.playlistPanelVideoRenderer.videoId).toBe(TWO);
    // Only what is read of it leaves the page.
    expect(Object.keys(got.answer)).toEqual(["queueDatas"]);
    expect(JSON.stringify(got)).not.toMatch(/tracking|logged_in/);
    expect(page.requests.slice(asked)).toMatchObject([{ path: "/youtubei/v1/music/get_queue", credentials: "same-origin", body: { videoIds: ["lineasong02", TWO, "gone"] } }]);
    await page.run(3_000);
    expect(heard(page)).toEqual([ONE]);
    expect(page.calls).toHaveLength(calls);
    expect(playing(page.last())).toBe(true);
  });

  test("with_no_account_or_no_client_of_the_pages_the_other_recordings_are_not_asked_for", async () => {
    const nobodys = await openPage();
    await nobodys.run(1_000);
    const changed = await settled({ silentMs: 0 });
    changed.window.document.querySelector("ytmusic-app").networkManager = undefined;
    for (const page of [nobodys, changed]) {
      const asked = page.requests.length;
      expect(page.eval((l) => l.answers(l.pairs([ONE])))).toEqual({ state: "failed" });
      expect(page.requests).toHaveLength(asked);
    }
    // The session is over, and the page does not know it yet: the answer says so.
    const over = await settled({ silentMs: 0 });
    const nobody = { queueDatas: [], responseContext: { serviceTrackingParams: [{ service: "GFEEDBACK", params: [{ key: "logged_in", value: "0" }] }] } };
    over.window.ytmusicFakeAnswer = { ok: true, json: async () => nobody };
    expect(await answer(over, over.eval((l) => l.pairs([ONE])), 1_000)).toMatchObject({ state: "done", signedIn: false });
    const odd = await settled({ silentMs: 0 });
    for (const body of [null, {}, { queueDatas: "no" }]) {
      odd.window.ytmusicFakeAnswer = { ok: true, json: async () => body };
      expect(await answer(odd, odd.eval((l) => l.pairs([ONE])), 1_000)).toEqual({ state: "failed" });
    }
  });

  test("what_the_account_thinks_of_a_song_is_read_and_changed_and_the_music_goes_on", async () => {
    const page = await settled({ silentMs: 0 });
    page.ratings.set(ONE, "LIKE").set(CLIPS.lineasong02, "DISLIKE");
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    const [asked, calls] = [page.requests.length, page.calls.length];
    const says = async (id: string) => (await answer(page, page.eval((l) => l.rating(id)))).answer;
    expect(await says(ONE)).toEqual({ videoId: ONE, rating: "liked" });
    // A song and its clip have each its own.
    expect(await says("lineasong02")).toEqual({ videoId: "lineasong02", rating: "none" });
    expect(await says(CLIPS.lineasong02)).toEqual({ videoId: CLIPS.lineasong02, rating: "disliked" });
    for (const [rating, path] of [["disliked", "dislike"], ["none", "removelike"], ["liked", "like"]] as const) {
      expect(await answer(page, page.eval((l) => l.rate("lineasong02", rating)))).toEqual({ state: "done", signedIn: true, answer: { videoId: "lineasong02", rating } });
      expect(page.requests.at(-1)).toMatchObject({ path: `/youtubei/v1/like/${path}`, credentials: "same-origin", body: { target: { videoId: "lineasong02" } } });
      expect(await says("lineasong02")).toEqual({ videoId: "lineasong02", rating });
    }
    expect([page.ratings.get(ONE), page.ratings.get(CLIPS.lineasong02)]).toEqual(["LIKE", "DISLIKE"]);
    expect(page.requests[asked]).toMatchObject({ path: "/youtubei/v1/next", credentials: "same-origin", body: { videoId: ONE } });
    await page.run(3_000);
    expect(heard(page)).toEqual([ONE]);
    expect(page.calls).toHaveLength(calls);
    expect(playing(page.last())).toBe(true);
  });

  test("a_rating_asked_with_a_radio_and_a_list_on_their_way_is_no_answer_of_theirs", async () => {
    const page = await settled({ silentMs: 0 });
    page.ratings.set(ONE, "LIKE");
    const asks = page.eval((l) => ({ radio: l.radio(ONE), open: l.open("RDlineamix"), rating: l.rating(ONE) }));
    const [radio, open, rating] = [await answer(page, asks.radio), await answer(page, asks.open), await answer(page, asks.rating)];
    expect(rating.answer).toEqual({ videoId: ONE, rating: "liked" });
    const panelOf = (got: any) => got.answer.contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs[0].tabRenderer.content.musicQueueRenderer.content.playlistPanelRenderer;
    const ids = (got: any) => panelOf(got).contents.flatMap((entry: any) => entry.playlistPanelVideoRenderer?.videoId ?? entry.playlistPanelVideoWrapperRenderer?.primaryRenderer.playlistPanelVideoRenderer.videoId ?? []);
    expect(ids(open)).toEqual([...PAGE_CATALOG.lists.find((list) => list.id === "RDlineamix")!.videoIds]);
    expect(ids(radio).length).toBeGreaterThan(1);
  });

  test("a_rating_that_cannot_be_read_or_changed_says_it_failed", async () => {
    const nobodys = await openPage();
    await nobodys.run(1_000);
    const changed = await settled({ silentMs: 0 });
    changed.window.document.querySelector("ytmusic-app").networkManager = undefined;
    for (const page of [nobodys, changed]) {
      const asked = page.requests.length;
      expect(page.eval((l) => l.answers(l.rating(ONE)))).toEqual({ state: "failed" });
      expect(page.eval((l) => l.answers(l.rate(ONE, "liked")))).toEqual({ state: "failed" });
      expect(page.requests).toHaveLength(asked);
    }
    const page = await settled({ silentMs: 0 });
    const gives = (body: unknown) => void (page.window.ytmusicFakeAnswer = { ok: true, json: async () => body });
    const button = (given: object) => ({ playerOverlays: { playerOverlayRenderer: { actions: [{ likeButtonRenderer: { target: { videoId: ONE }, likeStatus: "LIKE", ...given } }] } } });
    const read = () => page.eval((l) => l.rating(ONE));
    for (const body of [null, {}, button({ target: { videoId: TWO } }), button({ likeStatus: "SOMETHING" }), button({ likeStatus: undefined })]) {
      gives(body);
      expect(await answer(page, read(), 1_000)).toEqual({ state: "failed" });
    }
    gives(button({ likesAllowed: false }));
    expect((await answer(page, read(), 1_000)).answer).toEqual({ videoId: ONE, rating: null });
    // A refusal that comes as any other answer is one too.
    for (const body of [null, {}, { error: { code: 401 } }, { responseContext: {}, error: { code: 400 } }]) {
      gives(body);
      expect(await answer(page, page.eval((l) => l.rate(ONE, "liked")), 1_000)).toEqual({ state: "failed" });
    }
  });

  test("another_song_chosen_while_a_list_opens_is_looked_after", async () => {
    const page = await openPage({ signedIn: true });
    await page.run(500);
    page.window.ytmusicFakeAnswer = new Promise(() => {});
    page.eval((l) => (l.open("RDlineamix"), l.load(ONE, true, 0, 1)));
    await page.run(5_000);
    expect(page.read.some((s) => s.again === "replaced")).toBe(true);
    expect(playing(page.last())).toBe(true);
  });

  test("what_the_page_asks_for_on_its_own_is_not_the_answer", async () => {
    const page = await openPage();
    await page.run(1_000);
    const { fetch, Request } = page.window;
    const post = (path: string, body: object, query = "") => fetch(new Request(`/youtubei/v1/${path}?${query}prettyPrint=false`, { method: "POST", body: JSON.stringify(body) })).catch(() => {});
    page.window.document.querySelector("ytmusic-app").remove(); // the page does not go: only its own requests
    page.dom.body.append(page.window.document.createElement("ytmusic-app"));
    // One asked for with an address that is none is the page's own affair.
    expect(() => page.window.fetch(Object.create(null)).catch(() => {})).not.toThrow();
    const waiting = { open: page.eval((l) => l.open("RDlineamix")), home: page.eval((l) => l.home(true)) };
    const still = () => Object.values(waiting).map((n) => page.eval((l) => l.answers(n)).state);
    // Another list, another page in the very shape of the Home, more of some other page.
    page.window.ytmusicFakeAnswer = undefined;
    post("next", { playlistId: `RDAMVM${ONE}` });
    await page.run(500);
    const body = envelope(shelvesOf(false));
    const other = { ok: true, json: async () => body, clone: () => other };
    page.window.ytmusicFakeAnswer = other;
    post("browse", { browseId: "FEmusic_explore" });
    post("browse", {}, "continuation=of-another&type=next&");
    await page.run(500);
    expect(still()).toEqual(["waiting", "waiting"]);
    // Nor is one of them that fails.
    page.window.ytmusicFakeAnswer = Promise.reject(new Error("AbortError"));
    post("next", { playlistId: "PLother" });
    post("next", {}, "continuation=x&");
    post("browse", { browseId: "FEmusic_library" });
    await page.run(500);
    expect(still()).toEqual(["waiting", "waiting"]);
    page.window.ytmusicFakeAnswer = undefined;
    post("next", { playlistId: "RDlineamix" });
    post("browse", { browseId: "FEmusic_home" });
    await page.run(500);
    expect(still()).toEqual(["done", "done"]);
  });

  test("a_page_that_changed_fails_the_ask_and_nothing_else", async () => {
    const page = await openPage();
    await page.run(1_000);
    const { get } = page.window.ytcfg;
    for (const context of [undefined, {}]) {
      page.window.ytcfg.get = (key: string) => (key === "INNERTUBE_CONTEXT" ? context : get(key));
      expect(page.eval((l) => l.answers(l.radio(ONE)))).toEqual({ state: "failed" });
    }
    page.window.ytcfg = undefined;
    expect(page.eval((l) => l.answers(l.radio(ONE)))).toEqual({ state: "failed" });
    const homeWith = (content: unknown) => ({ contents: { singleColumnBrowseResultsRenderer: { tabs: [{ tabRenderer: { endpoint: { browseEndpoint: { browseId: "FEmusic_home" } }, content } }] } } });
    for (const body of [null, {}, { contents: null }, "no", homeWith(undefined), homeWith({ sectionListRenderer: { contents: {} } })]) {
      const odd = { ok: true, json: async () => body, clone: () => odd };
      page.window.ytmusicFakeAnswer = odd;
      expect(await answer(page, page.eval((l) => l.radio(ONE)), 1_000)).toEqual({ state: "failed" });
      const both = page.eval((l) => [l.open("RDlineamix"), l.home(true)]);
      await page.run(10_000);
      expect(both.map((n) => page.eval((l) => l.answers(n)))).toEqual([{ state: "failed" }, { state: "failed" }]);
    }
    drawn(page, [{ musicCarouselShelfRenderer: { contents: [{ musicResponsiveListItemRenderer: { flexColumns: {} } }, null] } }, null]);
    expect((await answer(page, page.eval((l) => l.home(false)))).state).toBe("done");
  });

  test("of_a_podcasts_row_its_title_and_where_it_leads_leave_the_page", async () => {
    const page = await openPage({ drawsAtMs: 100_000 });
    const [title, onTap] = [{ runs: [{ text: "An episode" }] }, { watchEndpoint: { videoId: ONE } }];
    drawn(page, [{ musicCarouselShelfRenderer: { contents: [{ musicMultiRowListItemRenderer: { title, onTap, description: { runs: [{ text: ACCOUNT_NAME }] }, playbackProgress: {} } }] } }]);
    const { answer: got } = await answer(page, page.eval((l) => l.home(false)));
    const [section] = got.contents.singleColumnBrowseResultsRenderer.tabs[0].tabRenderer.content.sectionListRenderer.contents;
    expect(section.musicCarouselShelfRenderer.contents).toEqual([{ musicMultiRowListItemRenderer: { title, onTap } }]);
  });

  test("a_drawn_section_that_is_no_shelf_is_named_and_nothing_else", async () => {
    const page = await openPage({ drawsAtMs: 100_000 });
    drawn(page, [{ musicImmersiveCarouselShelfRenderer: { header: ACCOUNT_NAME } }, { musicCarouselShelfRenderer: { contents: [] } }]);
    const { answer: got } = await answer(page, page.eval((l) => l.home(false)));
    const contents = got.contents.singleColumnBrowseResultsRenderer.tabs[0].tabRenderer.content.sectionListRenderer.contents;
    expect(contents).toEqual([{ musicImmersiveCarouselShelfRenderer: {} }, { musicCarouselShelfRenderer: { contents: [] } }]);
  });

  test.each([false, true])("a_paused_song_stays_so_when_a_list_that_starts_with_it_is_not_loaded (it opens: %p)", async (opens) => {
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    page.eval((l) => l.pause());
    await page.run(2_000);
    const from = page.sounds.length;
    // An answer that names no list is none to Linea, and the page plays it all the same.
    const body = await (await page.window.fetch("/youtubei/v1/next", { method: "POST", body: JSON.stringify({ playlistId: "RDlineamix" }) })).json();
    if (!opens) page.window.ytmusicFakeAnswer = { ok: true, json: async () => body, clone: () => ({ json: async () => ({}) }) };
    const n = page.eval((l) => l.open("RDlineamix"));
    expect((await answer(page, n, 12_000)).state).toBe(opens ? "done" : "failed");
    await page.run(5_000);
    expect(page.last()).toMatchObject({ again: null, song: { loadId: 1, videoId: ONE, state: PAUSED } });
    expect(page.sounds.slice(from).every((s) => s.toMs! - s.fromMs <= POLL_MS)).toBe(true);
    expect(page.player.getPlayerState()).toBe(PAUSED);
  });

  test("a_list_nobody_plays_gives_the_song_back_where_it_was", async () => {
    const page = await settled();
    page.eval((l) => l.load(TWO, true, 5_000, 1));
    await page.until("playing", playing);
    await page.run(2_000);
    const n = page.eval((l) => l.open("RDlineamix"));
    expect((await answer(page, n)).state).toBe("done");
    await page.run(6_000);
    expect(playing(page.last())).toBe(true);
    expect(page.last().song).toMatchObject({ loadId: 1, videoId: TWO });
    expect(page.last().song!.timeS).toBeGreaterThan(7);
    expect(new Set(heard(page))).toEqual(new Set([TWO]));
  });

  // The answer to it names no list at all (measured).
  test("a_list_the_page_does_not_have_fails_in_its_time", async () => {
    const page = await openPage();
    const n = page.eval((l) => l.open("PLnot-a-list"));
    await page.run(9_750);
    expect(page.requests).toHaveLength(1);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    await page.run(250);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
  });

  test("with_no_network_an_ask_fails", async () => {
    const page = await openPage();
    page.network.down = true;
    for (const ask of [(l: Page["linea"]) => l.home(true), (l: Page["linea"]) => l.radio(ONE), (l: Page["linea"]) => l.open("RDlineamix")]) {
      expect(await asked(page, ask)).toEqual({ state: "failed" });
    }
  });

  // What linea-core reads (`home::shelves`, `radio::songs`, over these very files) is all kept.
  test.each(["ytm-home-account", "ytm-home-signed-out", "ytm-next-album", "ytm-next-radio"])("the_fixture_%s_comes_out_whole", async (name) => {
    const fixture = JSON.parse(readFileSync(join(import.meta.dir, `../../../crates/linea-core/src/youtube/fixtures/${name}.json`), "utf8"));
    const page = await openPage();
    const home = name.startsWith("ytm-home");
    const noisy = structuredClone(fixture);
    noisy.responseContext = { visitorData: "x" };
    if (home) noisy.contents.singleColumnBrowseResultsRenderer.tabs[0].tabRenderer.endpoint = { browseEndpoint: { browseId: "FEmusic_home" } };
    else noisy.contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs[0].tabRenderer.content.musicQueueRenderer.content.playlistPanelRenderer.playlistId = "PLx";
    const answered = { ok: true, json: async () => noisy, clone: () => answered };
    page.window.ytmusicFakeAnswer = answered;
    const n = page.eval((l) => (home ? l.home(true) : l.open("PLx")));
    const got = await answer(page, n);
    // All but the line under a person's playlist.
    for (const shelf of home ? fixture.contents.singleColumnBrowseResultsRenderer.tabs[0].tabRenderer.content.sectionListRenderer.contents : []) {
      for (const { musicTwoRowItemRenderer: card } of shelf.musicCarouselShelfRenderer?.contents ?? []) {
        if (card && LINE_STAYS.includes(card.title.runs[0].text)) delete card.subtitle;
      }
    }
    expect(got.answer).toEqual(fixture);
  });
});

describe("what leaves the page", () => {
  // Under a playlist YouTube Music writes its owner, who may be the account, and nothing tells that name from an
  // artist's. Only of the lists it makes itself (`RD…`), and of an album, the line is known to name no person.
  const listed = (playlistId: string, page: string | null, fromSong: boolean) => {
    const plays = fromSong ? { watchEndpoint: { videoId: ONE, playlistId } } : { watchPlaylistEndpoint: { playlistId } };
    const opens = { browseEndpoint: { browseId: "x", browseEndpointContextSupportedConfigs: { browseEndpointContextMusicConfig: { pageType: page } } } };
    const subtitle = { runs: [{ text: ACCOUNT_NAME }] };
    return {
      musicTwoRowItemRenderer: {
        title: { runs: [{ text: "A list" }] },
        subtitle,
        navigationEndpoint: page ? opens : plays,
        thumbnailOverlay: { musicItemThumbnailOverlayRenderer: { content: { musicPlayButtonRenderer: { playNavigationEndpoint: plays } } } },
      },
    };
  };
  test.each([
    ["PLown", "MUSIC_PAGE_TYPE_PLAYLIST", false],
    ["LM", "MUSIC_PAGE_TYPE_PLAYLIST", false],
    ["PLown", null, false],
    ["PLown", "MUSIC_PAGE_TYPE_USER_CHANNEL", false],
    ["RDCLAK5uy_x", "MUSIC_PAGE_TYPE_PLAYLIST", true],
    ["RDTMAK5uy_x", null, true],
    ["OLAK5uy_x", "MUSIC_PAGE_TYPE_ALBUM", true],
    ["PLown", "MUSIC_PAGE_TYPE_PLAYLIST", false, true],
    ["RDTMAK5uy_x", "MUSIC_PAGE_TYPE_PLAYLIST", true, true],
  ])("the_line_under_a_list (%s, %s): %p (from a song of it: %p)", async (id, pageType, leaves, fromSong = false) => {
    const page = await openPage({ drawsAtMs: 100_000 });
    drawn(page, [{ musicCarouselShelfRenderer: { contents: [listed(id, pageType, fromSong)] } }]);
    const got = JSON.stringify(await answer(page, page.eval((l) => l.home(false))));
    expect(got).toContain("A list");
    expect(got.includes(ACCOUNT_NAME)).toBe(leaves);
  });

  test.each([
    ["watchEndpoint", { videoId: ONE }, true],
    ["watchPlaylistEndpoint", { playlistId: "PLown" }, false],
  ])("the_line_of_a_row (%s): %p", async (kind, to, leaves) => {
    const page = await openPage({ drawsAtMs: 100_000 });
    const column = (run: object) => ({ musicResponsiveListItemFlexColumnRenderer: { text: { runs: [run] } } });
    drawn(page, [{ musicCarouselShelfRenderer: { contents: [{ musicResponsiveListItemRenderer: { flexColumns: [column({ text: "A row", navigationEndpoint: { [kind]: to } }), column({ text: ACCOUNT_NAME })] } }] } }]);
    const got = JSON.stringify(await answer(page, page.eval((l) => l.home(false))));
    expect(got).toContain("A row");
    expect(got.includes(ACCOUNT_NAME)).toBe(leaves);
  });

  // The one reading reading.rs is tested with: what either side adds or renames breaks here, or there.
  const { song: SONG_READ, ...READ } = JSON.parse(readFileSync(join(import.meta.dir, "snapshot.json"), "utf8"));
  const [KEYS, SONG_KEYS] = [[...Object.keys(READ), "song"].sort(), Object.keys(SONG_READ).sort()];

  test("what_is_no_list_where_one_is_expected_takes_nothing_with_it", async () => {
    const page = await openPage();
    page.window.ytmusicFakeAnswer = undefined;
    const row = (runs: unknown) => ({ musicResponsiveListItemRenderer: { flexColumns: [{ musicResponsiveListItemFlexColumnRenderer: { text: { runs } } }, { musicResponsiveListItemFlexColumnRenderer: { text: { runs: [{ text: ACCOUNT_NAME }] } } }] } });
    const card = (navigationEndpoint: unknown) => ({ musicTwoRowItemRenderer: { subtitle: { runs: [{ text: ACCOUNT_NAME }] }, navigationEndpoint } });
    const contents = [row({}), row("x"), row(null), row([null, { text: "A row", navigationEndpoint: null }]), card(null), card({ watchPlaylistEndpoint: { playlistId: 5 } }), card({ watchPlaylistEndpoint: null })];
    for (const tracking of [undefined, {}, "x", [null], [{ params: {} }], [{ params: "x" }], [{ params: [null] }]]) {
      const tab = { endpoint: { browseEndpoint: { browseId: "FEmusic_home" } }, content: { sectionListRenderer: { contents: [{ musicCarouselShelfRenderer: { contents } }] } } };
      const body = { responseContext: { serviceTrackingParams: tracking }, contents: { singleColumnBrowseResultsRenderer: { tabs: [{ tabRenderer: tab }] } } };
      const other: object = { ok: true, json: async () => body, clone: () => other };
      page.window.ytmusicFakeAnswer = other;
      const got = await answer(page, page.eval((l) => l.home(true)));
      expect(got).toMatchObject({ state: "done", signedIn: false });
      expect(JSON.stringify(got)).toContain("A row");
      expect(JSON.stringify(got)).not.toContain(ACCOUNT_NAME);
    }
  });

  test("of_the_account_only_whether_there_is_one", async () => {
    const page = await openPage({ signedIn: true, restorePlays: true, silentMs: 0 });
    page.eval((l) => l.only(true, ROUND, true));
    await page.run(3_000);
    page.eval((l) => l.load(ONE, true, 14_000, 1));
    await page.run(12_000);
    const answers = [];
    for (const ask of [(l: Page["linea"]) => l.home(false), (l: Page["linea"]) => l.radio(ONE), (l: Page["linea"]) => l.home(true), (l: Page["linea"]) => l.open("RDlineamix")]) {
      answers.push(await answer(page, page.eval(ask)));
    }
    expect(answers.map((a) => a.state)).toEqual(["done", "done", "done", "done"]);
    for (const snapshot of page.read) {
      expect(Object.keys(snapshot).sort()).toEqual(KEYS);
      expect(snapshot.signedIn).toBe(true);
      if (snapshot.song) {
        expect(Object.keys(snapshot.song).sort()).toEqual(SONG_KEYS);
        expect(snapshot.song.videoId).toBe(ONE);
      }
    }
    const everything = JSON.stringify([page.read, answers]);
    for (const secret of [ACCOUNT_NAME, "account.png", "account-id", "visitor", "tracking", "pagelast001", "The last song of the account"]) expect(everything).not.toContain(secret);
  });

  test("the_app_puts_the_script_together_as_the_tests_do", () => {
    const app = readFileSync(join(import.meta.dir, "mod.rs"), "utf8");
    expect(app).toContain(String.raw`concat!("(() => {\n\"use strict\";\n", include_str!("song.js"), include_str!("picture.js"), include_str!("page.js"), include_str!("audio.js"), "})();\n")`);
  });

  test("on_another_origin_or_in_a_frame_there_is_nothing", async () => {
    const elsewhere = await openPage({}, true, "https://accounts.google.com");
    expect(elsewhere.window.__linea).toBeUndefined();
    const framed = await openPage({}, true, ORIGIN, true);
    expect(framed.window.__linea).toBeUndefined();
  });
});
