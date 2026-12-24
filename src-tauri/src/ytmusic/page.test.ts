// Linea's script in the YouTube Music page (page.js), over a page that misbehaves as the real one was measured to
// (tests/media/ytmusic-fake-page.js), on a clock of its own. The Rust side's reading every 250 ms is played by
// tests/media/ytmusic-page.ts.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { ACCOUNT_NAME, homeShelves, moreShelves } from "../../../tests/media/ytmusic-fake";
import { jsonResponse, openPage, ORIGIN, POLL_MS, type Page, type Snapshot } from "../../../tests/media/ytmusic-page";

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
    const page = await openPage();
    page.eval((l) => l.load(ONE, true, 0, 1));
    await page.until("playing", playing);
    page.window.ytmusicFakeAnswer = new Promise(() => {});
    page.eval((l) => l.open("RDlineamix"));
    page.player.classList.add("ad-showing");
    for (const [name, value] of Object.entries({ paused: true, readyState: 4 })) Object.defineProperty(page.player.querySelector("video")!, name, { value });
    await page.run(5_000);
    expect(page.read.every((s) => s.again === null)).toBe(true);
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
    page.eval((l) => (l.only(true, 10), l.load("lineaadbef1", true, 0, 1)));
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
    page.eval((l) => l.only(true, 10));
    expect(page.eval((l) => l.snapshot()).only).toBe(true);
    expect(isOnly(page)).toBe(true);
    expect(page.dom.root.classList.contains("linea-round")).toBe(true);
    page.eval((l) => l.only(true, 0)); // Linux: the corners are the widget's own
    expect(page.dom.root.classList.contains("linea-round")).toBe(false);
    page.eval((l) => l.only(false, 0));
    expect(isOnly(page)).toBe(false);
    expect(page.eval((l) => l.snapshot()).only).toBe(false);
    // As it was: a closed popover is not drawn.
    expect([page.player.popover, page.player.classList.contains("linea-player")]).toEqual([null, false]);
  });

  test("asked_before_the_page_has_a_player_it_holds_once_it_does", async () => {
    const page = await openPage();
    const { parent } = page.player;
    page.player.remove();
    page.eval((l) => l.only(true, 10));
    expect(page.eval((l) => l.snapshot())).toMatchObject({ only: false, ready: false });
    parent!.append(page.player);
    await page.dom.advance(0);
    expect(isOnly(page)).toBe(true);
  });

  test("what_the_page_undoes_is_done_again_at_the_next_reading", async () => {
    const page = await openPage();
    page.eval((l) => l.only(true, 10));
    page.player.hidePopover();
    page.player.className = "html5-video-player";
    expect(page.eval((l) => l.snapshot()).only).toBe(true);
    expect(page.player.classList.contains("linea-player")).toBe(true);
  });

  test("it_holds_when_the_page_moves_its_player", async () => {
    const page = await openPage();
    page.eval((l) => (l.only(true, 10), l.load(ONE, true, 0, 1)));
    await page.until("playing", playing);
    const { parent } = page.player;
    page.eval((l) => l.home(true));
    expect(page.player.parent).not.toBe(parent);
    await page.dom.advance(0);
    expect(isOnly(page)).toBe(true);
  });

  test("nothing_shows_until_the_first_new_frame", async () => {
    const page = await openPage();
    const waits = () => page.dom.root.classList.contains("linea-wait");
    page.eval((l) => (l.only(true, 10), l.load(ONE, true, 0, 1)));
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
    video.getVideoPlaybackQuality = undefined;
    await page.run(1_000);
    expect(page.last().song).toMatchObject({ state: PLAYING, frame: false });
    video.getVideoPlaybackQuality = getVideoPlaybackQuality;
    await page.until("a frame", (s) => s.song!.frame);
  });

  test("a_song_with_no_clip_has_no_frame", async () => {
    const page = await openPage();
    page.eval((l) => (l.only(true, 10), l.load(SONG, true, 0, 1)));
    await page.run(5_000);
    expect(page.last()).toMatchObject({ only: true, song: { state: PLAYING, clip: false, frame: false } });
  });
});

describe("what the page gives", () => {
  const envelope = (shelves: unknown[]) => ({
    contents: { singleColumnBrowseResultsRenderer: { tabs: [{ tabRenderer: { content: { sectionListRenderer: { contents: shelves } } } }] } },
  });
  const shelvesOf = (signedIn: boolean) => homeShelves(signedIn, ORIGIN).map((shelf) => ({ musicCarouselShelfRenderer: shelf }));

  test.each([true, false])("the_first_home_is_the_one_in_the_page (signed in: %p)", async (signedIn) => {
    const page = await openPage({ signedIn, drawsAtMs: 1_000 });
    const n = page.eval((l) => l.home(false));
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    expect(await answer(page, n)).toEqual({ state: "done", signedIn, more: true, answer: envelope(shelvesOf(signedIn)) });
    expect(page.requests).toEqual([]);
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
    page.eval((l) => (l.only(true, 10), l.load(ONE, true, 0, 1)));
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
    // The page goes Home by itself: what follows is of another one.
    page.window.document.querySelector("ytmusic-app").dispatchEvent(new page.window.CustomEvent("yt-navigate", { detail: { endpoint: { browseEndpoint: { browseId: "FEmusic_home" } } } }));
    await page.run(1_000);
    expect(await asked(page, (l) => l.more())).toEqual({ state: "failed" });
    expect((await asked(page, (l) => l.home(false))).state).toBe("done");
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

  test("hidden_the_page_plays_on_and_its_home_does_not_go_on", async () => {
    const page = await openPage();
    await asked(page, (l) => l.home(false));
    page.dom.hidden = true;
    page.eval((l) => l.load(ONE, true, 0, 1));
    expect(await asked(page, (l) => l.more())).toEqual({ state: "failed" });
    expect(page.last().song).toMatchObject({ state: PLAYING, frame: false });
    expect(loads(page)).toHaveLength(1);
    page.dom.hidden = false;
    await page.run(1_000);
    expect(page.last().song!.frame).toBe(true);
    expect(titles(await asked(page, (l) => l.more()))).toEqual(MORE[0]);
  });

  test("the_page_is_scrolled_once_for_each_more", async () => {
    const page = await openPage();
    await asked(page, (l) => l.home(false));
    page.window.ytmusicFakeAnswer = new Promise(() => {});
    let scrolls = 0;
    page.window.document.querySelector("yt-next-continuation").addEventListener("fake-in-sight", () => (scrolls += 1));
    const n = page.eval((l) => l.more());
    for (let reads = 0; reads < 8; reads += 1) {
      expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
      await page.run(POLL_MS);
    }
    expect(scrolls).toBe(1);
  });

  test("more_with_its_mark_out_of_the_page_waits_for_it", async () => {
    const page = await openPage();
    await asked(page, (l) => l.home(false));
    const mark = page.window.document.querySelector("yt-next-continuation");
    const { parent } = mark;
    mark.remove();
    const n = page.eval((l) => l.more());
    await page.run(1_000);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "waiting" });
    parent.append(mark);
    expect(titles(await answer(page, n))).toEqual(MORE[0]);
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

  test("a_list_the_page_asks_for_once_more_is_not_given_twice", async () => {
    const page = await openPage();
    const n = page.eval((l) => l.open("RDlineamix"));
    expect((await answer(page, n)).state).toBe("done");
    page.window.fetch(new page.window.Request("/youtubei/v1/next", { method: "POST", body: JSON.stringify({ playlistId: "RDlineamix" }) }));
    await page.run(500);
    expect(page.eval((l) => l.answers(n))).toEqual({ state: "failed" });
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
    post("next", { continuation: "x" });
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
    for (const body of [null, {}, { contents: null }, "no"]) {
      const odd = { ok: true, json: async () => body, clone: () => odd };
      page.window.ytmusicFakeAnswer = odd;
      for (const ask of [(l: Page["linea"]) => l.open("RDlineamix"), (l: Page["linea"]) => l.home(true)]) expect(await answer(page, page.eval(ask), 1_000)).toEqual({ state: "failed" });
    }
    const shelf: any = page.window.document.createElement("ytmusic-carousel-shelf-renderer");
    shelf.data = { contents: [{ musicResponsiveListItemRenderer: { flexColumns: {} } }, null] };
    page.dom.body.append(shelf);
    expect((await answer(page, page.eval((l) => l.home(false)))).state).toBe("done");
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

  test("a_list_the_page_does_not_have_is_an_empty_one", async () => {
    const page = await openPage();
    const n = page.eval((l) => l.open("PLnot-a-list"));
    const got = await answer(page, n);
    expect(got.state).toBe("done");
    expect(JSON.stringify(got.answer)).toContain('"musicQueueRenderer":{}');
  });

  test("with_no_network_an_ask_fails", async () => {
    const page = await openPage();
    page.network.down = true;
    for (const ask of [(l: Page["linea"]) => l.home(true), (l: Page["linea"]) => l.radio(ONE), (l: Page["linea"]) => l.open("RDlineamix")]) {
      expect(await answer(page, page.eval(ask))).toEqual({ state: "failed" });
    }
  });

  // What linea-core reads (`home::shelves`, `radio::songs`, over these very files) is all kept.
  test.each(["ytm-home-account", "ytm-home-signed-out", "ytm-next-album", "ytm-next-radio"])("the_fixture_%s_comes_out_whole", async (name) => {
    const fixture = JSON.parse(readFileSync(join(import.meta.dir, `../../../crates/linea-core/src/youtube/fixtures/${name}.json`), "utf8"));
    const page = await openPage();
    const home = name.startsWith("ytm-home");
    const noisy = structuredClone(fixture);
    noisy.responseContext = { visitorData: "x" };
    if (!home) noisy.contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs[0].tabRenderer.content.musicQueueRenderer.content.playlistPanelRenderer.playlistId = "PLx";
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
  const listed = (playlistId: string, page: string | null) => {
    const plays = { watchPlaylistEndpoint: { playlistId } };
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
  ])("the_line_under_a_list (%s, %s): %p", async (id, pageType, leaves) => {
    const page = await openPage({ drawsAtMs: 100_000 });
    const shelf: any = page.window.document.createElement("ytmusic-carousel-shelf-renderer");
    shelf.data = { contents: [listed(id, pageType)] };
    page.dom.body.append(shelf);
    const got = JSON.stringify(await answer(page, page.eval((l) => l.home(false))));
    expect(got).toContain("A list");
    expect(got.includes(ACCOUNT_NAME)).toBe(leaves);
  });

  test.each([
    ["watchEndpoint", { videoId: ONE }, true],
    ["watchPlaylistEndpoint", { playlistId: "PLown" }, false],
  ])("the_line_of_a_row (%s): %p", async (kind, to, leaves) => {
    const page = await openPage({ drawsAtMs: 100_000 });
    const shelf: any = page.window.document.createElement("ytmusic-carousel-shelf-renderer");
    const column = (run: object) => ({ musicResponsiveListItemFlexColumnRenderer: { text: { runs: [run] } } });
    shelf.data = { contents: [{ musicResponsiveListItemRenderer: { flexColumns: [column({ text: "A row", navigationEndpoint: { [kind]: to } }), column({ text: ACCOUNT_NAME })] } }] };
    page.dom.body.append(shelf);
    const got = JSON.stringify(await answer(page, page.eval((l) => l.home(false))));
    expect(got).toContain("A row");
    expect(got.includes(ACCOUNT_NAME)).toBe(leaves);
  });

  // The one reading reading.rs is tested with: what either side adds or renames breaks here, or there.
  const { song: SONG_READ, ...READ } = JSON.parse(readFileSync(join(import.meta.dir, "snapshot.json"), "utf8"));
  const [KEYS, SONG_KEYS] = [[...Object.keys(READ), "song"].sort(), Object.keys(SONG_READ).sort()];

  test("of_the_account_only_whether_there_is_one", async () => {
    const page = await openPage({ signedIn: true, restorePlays: true, silentMs: 0 });
    page.eval((l) => l.only(true, 10));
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
    expect(app).toContain(String.raw`concat!("(() => {\n\"use strict\";\n", include_str!("song.js"), include_str!("page.js"), "})();\n")`);
  });

  test("on_another_origin_or_in_a_frame_there_is_nothing", async () => {
    const elsewhere = await openPage({}, true, "https://accounts.google.com");
    expect(elsewhere.window.__linea).toBeUndefined();
    const framed = await openPage({}, true, ORIGIN, true);
    expect(framed.window.__linea).toBeUndefined();
  });
});
