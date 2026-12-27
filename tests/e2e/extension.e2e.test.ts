// The browser's extension, the very one that ships, with the app, end to end: a Chrome with it loaded plays a local YouTube
// (tests/extension/watch-fake.ts), the app sees the track by the system's own player and the extension says the rest.
// Its own app instance, with the lyrics from a local fake; LINEA_E2E_EXTENSION=1 selects it, and then a missing piece of the
// setup fails it:
//   LINEA_E2E=1 LINEA_E2E_EXTENSION=1 LINEA_LRCLIB_URL=http://127.0.0.1:17910 LINEA_NETEASE_URL=http://127.0.0.1:17910 \
//     LINEA_INNERTUBE_URL=http://127.0.0.1:17914 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 CHROME=<path> sh scripts/headless/run-linux.sh "bun test tests/e2e/extension.e2e.test.ts"
import { afterAll, afterEach, beforeAll, describe, expect, test } from "bun:test";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { askingPage, idOf, launchWithExtension, launchWithout, openPanel, pageOf, PANEL, targetsOf, type ExtBrowser, type ExtOptions } from "../extension/harness";
import { boxOf, capture, magenta } from "../extension/screen";
import { startWatchFake, type WatchFake } from "../extension/watch-fake";
import { connect } from "../media/cdp";
import { startLrclibFake } from "../media/lrclib-fake";
import { startYouTubeFake, type YouTubeFake } from "../media/youtube-fake";
import { startYtmusicFake } from "../media/ytmusic-fake";
import { okWith } from "./ctl-ok";

const EXTENSION = join(import.meta.dir, "../../extension");
const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
const ctlOk = okWith(ctl);

interface State {
  nowPlaying: { source: string; title: string; artist: string; videoId?: string | null; playing: boolean; durationMs?: number | null } | null;
  positionMs: number | null;
  activeLine: number | null;
  lyrics: { status: string; origin: string | null; document: { synced: boolean; lines: { text: string; timestampMs?: number }[] } | null; sync: { status: string; reason?: string } | null };
  browser: { bridge: string; tabs: number; matchedTab: number | null; attached: boolean; attachBlocked: string | null } | null;
}
const state = async () => (await ctlOk("state")) as State;

const [ONE, TWO, THREE, FOUR, FIVE, SIX, SEVEN, EIGHT] = [
  { id: "lineaext001", title: "Linea extension one", artist: "Linea E2E" },
  { id: "lineaext002", title: "Linea extension two", artist: "Linea E2E" },
  // Only YouTube Music has its lyrics.
  { id: "lineaext003", title: "Linea extension three", artist: "Linea E2E" },
  // LRCLIB is down for it until the test lets it up; YouTube Music has its lyrics too, with no times.
  { id: "lineaext004", title: "Linea extension four", artist: "Linea E2E" },
  // Only YouTube Music has their lyrics, the same; somebody wrote captions for the first one's video.
  { id: "lineaextcc1", title: "Linea extension five", artist: "Linea E2E" },
  { id: "lineaextcc2", title: "Linea extension six", artist: "Linea E2E" },
  // The audio sync has heard both, by their videos' ids. LRCLIB has the lyrics of the first, 3 s late; only YouTube Music
  // those of the second, with no times.
  { id: "lineaext007", title: "Linea extension seven", artist: "Linea E2E" },
  { id: "lineaext008", title: "Linea extension eight", artist: "Linea E2E" },
];
const SUNG = ["The morning came over the water", "And nobody said a word to me", "We carried the boats to the shore", "Until the evening took them away", "The lights went out one by one", "And I went home with the tide"];
/** Those lines as somebody wrote them in the captions: one every 4 s, from the video's start. */
const CAPTIONS = {
  wireMagic: "pb3",
  events: [
    ...SUNG.map((line, i) => ({ tStartMs: 500 + i * 4_000, dDurationMs: 3_500, segs: [{ utf8: `♪ ${line.toLowerCase()} ♪` }] })),
    { tStartMs: 500 + SUNG.length * 4_000, dDurationMs: 30_000, segs: [{ utf8: "[applause]" }] },
  ],
};
const SONG_MS = 240_000;
/** Where the audio of the videos the sync has heard says each of those lines. */
const heardAt = (line: number) => 2_000 + line * 5_000;
/** The model the app hears with. */
const MODEL = /MODEL_SHA256: &str = "(\w{64})"/.exec(readFileSync(join(import.meta.dir, "../../crates/linea-sync/src/asr/provision.rs"), "utf8"))![1];
/** What was heard of a video, all of it, as a session of before left it (`crates/linea-sync/src/session/cache.rs`): the next
 *  one needs no audio and no model, as long as it hears with the same one, in the same language. */
function heard(id: string): void {
  const words = SUNG.flatMap((line, i) => line.split(" ").map((text, n) => ({ text, start_ms: heardAt(i) + n * 300, end_ms: heardAt(i) + n * 300 + 250 })));
  const dir = join(process.env.LINEA_CACHE_DIR!, "sync", "words");
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, `${id}.json`), JSON.stringify({ model: MODEL, language: "en", duration_ms: SONG_MS, covered: [[0, SONG_MS]], words, quiet: [] }));
}
const stamp = (ms: number) => `[${String(Math.floor(ms / 60_000)).padStart(2, "0")}:${(ms / 1000 % 60).toFixed(2).padStart(5, "0")}]`;
const LATE_LRC = SUNG.map((line, i) => `${stamp(heardAt(i) + 3_000)}${line}`).join("\n");
/** Each line's time against the voice's, the worst of them. */
const offTheVoice = (s: State) => Math.max(...s.lyrics.document!.lines.map((line, i) => Math.abs((line.timestampMs ?? Number.POSITIVE_INFINITY) - heardAt(i))));
const LRC = Array.from({ length: 200 }, (_, i) => `[${String(Math.floor(i / 60)).padStart(2, "0")}:${String(i % 60).padStart(2, "0")}.00] line ${i + 1}`).join("\n");

let browser: ExtBrowser | undefined;
/** What the browser's own page says it plays: the system may say otherwise. */
const itsPage = () => browser?.page.evaluate<string>("((v) => v ? JSON.stringify([v.paused ? 'paused' : 'playing', v.currentTime, v.duration, v.readyState, navigator.mediaSession.playbackState]) : 'no video')(document.querySelector('video'))").catch(String);

/** The app's state once it is `wanted`, looked at every 50 ms; what it was last, if it never is, and what the page was. */
async function until(what: string, wanted: (s: State) => boolean, limitMs = 10_000): Promise<State> {
  const deadline = Date.now() + limitMs;
  for (;;) {
    const now = await state();
    if (wanted(now)) return now;
    if (Date.now() > deadline) throw new Error(`not in ${limitMs} ms: ${what}; the last: ${JSON.stringify({ ...now, lyrics: now.lyrics.status })}; the page: ${await itsPage()}`);
    await Bun.sleep(50);
  }
}
interface Place {
  x: number;
  y: number;
  outerWidth: number;
  outerHeight: number;
}
/** Of the app's window: what the screen's pixels are to the desktop's units. */
const scaleOf = async () => ((await ctlOk("window")) as { scaleFactor: number }).scaleFactor;
const place = async (): Promise<Place> => {
  const { x, y, outerWidth, outerHeight } = (await ctlOk("window")) as Place;
  return { x, y, outerWidth, outerHeight };
};
/** The window's place once it rests: the same for `ms`, past the mini-player's wait. */
async function rests(ms = 1_800): Promise<Place> {
  let [last, since] = [await place(), Date.now()];
  while (Date.now() - since < ms) {
    await Bun.sleep(100);
    const now = await place();
    if (JSON.stringify(now) !== JSON.stringify(last)) [last, since] = [now, Date.now()];
  }
  return last;
}
const surface = async () => ((await ctlOk("eval", "document.getElementById('linea').dataset.surface")) as { value: string }).value;
/** How long until the window is on the video, or off it. */
async function until_attached(on: boolean, limitMs: number): Promise<number> {
  const since = Date.now();
  await until(on ? "the lyrics are on the video" : "the lyrics are off the video", (s) => s.browser?.attached === on, limitMs);
  return Date.now() - since;
}
/** The window is back where it was, with its own screen in it. */
async function is_back(home: Place): Promise<void> {
  const deadline = Date.now() + 1_500;
  while (Date.now() < deadline && (JSON.stringify(await place()) !== JSON.stringify(home) || (await surface()) === "attached")) await Bun.sleep(50);
  expect(await place()).toEqual(home);
  expect(await surface()).not.toBe("attached");
}

/** Edge says, some 3 s after it opens, that an extension came from a folder, in a balloon that takes the focus from the page
 *  (docs/spikes/extension-gate.md, note 6). One from the store has none: it comes and goes before the strip is asked for. */
async function past_the_balloon(): Promise<void> {
  if (!/msedge/i.test(process.env.CHROME ?? "")) return;
  const { page } = browser!;
  const front = () => page.evaluate<boolean>("document.hasFocus()");
  for (const since = Date.now(); Date.now() - since < 6_000 && (await front()); ) await Bun.sleep(100);
  await page.send("Page.bringToFront");
  for (const since = Date.now(); Date.now() - since < 2_000 && !(await front()); ) await Bun.sleep(100);
  expect(await front()).toBe(true);
}

/** Every state in the next `ms`. */
async function during(ms: number): Promise<State[]> {
  const [seen, end] = [[] as State[], Date.now() + ms];
  while (Date.now() < end) {
    seen.push(await state());
    await Bun.sleep(50);
  }
  return seen;
}

// The CI's Mac has 1024 x 768 for the two windows, one over the other: the browser's is as the gate's.
const OPENS = [900, 640] as const;
const HOME = { width: 380, height: 600, top: 40 };

describe.if(process.env.LINEA_E2E_EXTENSION === "1")("the browser's extension, in the background", () => {
  let watch: WatchFake;
  let lyrics: ReturnType<typeof startLrclibFake>;
  let music: YouTubeFake;
  const open = async (url: string, options: ExtOptions = {}) => (browser = await launchWithExtension(EXTENSION, url, { fake: watch, size: [...OPENS], ...options }));

  beforeAll(async () => {
    // Selected: a missing piece of the setup is a failure, not a skip.
    expect(process.env.LINEA_E2E).toBe("1");
    expect(process.env.LINEA_LRCLIB_URL).toBeTruthy();
    expect(process.env.LINEA_NETEASE_URL).toBe(process.env.LINEA_LRCLIB_URL!);
    expect(process.env.LINEA_INNERTUBE_URL).toBeTruthy();
    expect(process.env.LINEA_YTMUSIC_URL).toBeTruthy();
    await ctlOk("fake", "--clear");
    lyrics = startLrclibFake(Number(new URL(process.env.LINEA_LRCLIB_URL!).port), [ONE, TWO, FOUR, SEVEN].map((track) => ({ title: track.title, artist: track.artist, durationMs: SONG_MS, lrc: track === SEVEN ? LATE_LRC : LRC, down: track === FOUR })));
    watch = startWatchFake();
    music = startYouTubeFake(Number(new URL(process.env.LINEA_INNERTUBE_URL!).port), {
      ...Object.fromEntries([THREE, FOUR].map(({ id }) => [id, "invented line one\ninvented line two\ninvented line three"])),
      ...Object.fromEntries([FIVE, SIX, EIGHT].map(({ id }) => [id, SUNG.join("\n")])),
    });
  }, 60_000);
  afterEach(async () => {
    await browser?.close();
    browser = undefined;
    await until("the track is gone with its browser", (s) => s.nowPlaying === null && s.browser?.tabs === 0 && !s.browser.attached);
  }, 30_000);
  afterAll(() => {
    watch?.stop();
    lyrics?.stop();
    music?.stop();
  });

  test("the_extension_enriches_the_browser_track", async () => {
    const { page } = await open(watch.url(ONE.id, ONE));
    // The first browser of the run: what it reads from the disk is not in memory yet (cdp.ts).
    const now = await until("the track has its video's id and its lyrics", (s) => s.nowPlaying?.videoId === ONE.id && s.lyrics.status === "found", 40_000);
    expect(now.nowPlaying).toMatchObject({ title: ONE.title, artist: ONE.artist, playing: true });
    // The system is still who says what plays.
    expect(now.nowPlaying!.source).not.toStartWith("linea:");
    expect(now.browser).toMatchObject({ bridge: "on", tabs: 1 });
    expect(now.browser!.matchedTab).not.toBeNull();
    // Its clock is the video's: each read of the app's between two of the page's.
    await page.evaluate("(document.querySelector('video').currentTime = 60, true)");
    await until("the jump is seen", (s) => (s.positionMs ?? 0) >= 60_000);
    const off: number[] = [];
    for (let i = 0; i < 20; i += 1) {
      const video = () => page.evaluate<number>("document.querySelector('video').currentTime * 1000");
      const [before, said, after] = [await video(), (await state()).positionMs!, await video()];
      off.push(Math.max(before! - said, said - after!, 0));
      await Bun.sleep(100);
    }
    console.log(`position: off by ${Math.round(Math.max(...off))} ms at most, ${Math.round(off.sort((a, b) => a - b)[10])} ms in the middle`);
    expect(off[10]).toBeLessThanOrEqual(150);
    // Found once, for good: the id and each report after it start nothing again.
    expect((await during(2_000)).filter((s) => s.lyrics.status !== "found" || s.nowPlaying?.videoId !== ONE.id)).toEqual([]);
  }, 60_000);

  test("a_video_only_youtube_music_has_the_lyrics_of_shows_them", async () => {
    await open(watch.url(THREE.id, THREE));
    const { lyrics: found } = await until("the video's lyrics are there", (s) => s.nowPlaying?.videoId === THREE.id && s.lyrics.status === "found");
    expect([found.origin, found.document!.synced]).toEqual(["ytm", false]);
    expect(found.document!.lines.map((line) => line.text)).toEqual(["invented line one", "invented line two", "invented line three"]);
  }, 60_000);

  test("lyrics_with_no_times_stay_in_the_window_and_go_on_the_video_once_they_have_them", async () => {
    await open(watch.url(FOUR.id, FOUR));
    const shown = await until("youtube music's stand in for the source that fails", (s) => s.nowPlaying?.videoId === FOUR.id && s.lyrics.status === "found");
    expect([shown.lyrics.origin, shown.lyrics.document!.synced]).toEqual(["ytm", false]);
    await prefers(true);
    const untimed = await during(3_000);
    expect(untimed.filter((s) => s.browser?.attached !== false || s.lyrics.origin !== "ytm")).toEqual([]);
    await past_the_balloon();
    expect((await until("nothing but the lyrics is in the way", (s) => s.browser?.attachBlocked !== "unfocused")).browser!.attachBlocked).toBe("no-lyrics");
    lyrics.release(FOUR.title);
    // At the app's own next try: 30 s apart at the most.
    const timed = await until("the source answers", (s) => s.lyrics.origin === "lrclib", 32_000);
    expect(timed.lyrics.document!.synced).toBe(true);
    await until_attached(true, 1_000);
  }, 90_000);

  test("the_captions_somebody_wrote_time_the_lyrics_and_never_are_them", async () => {
    const dir = mkdtempSync(join(tmpdir(), "linea-captions-"));
    const file = join(dir, "captions.json3");
    writeFileSync(file, JSON.stringify(CAPTIONS));
    try {
      await ctlOk("captions", FIVE.id, "en", file);
      await open(watch.url(SIX.id, SIX));
      await until("the lyrics are there", (s) => s.nowPlaying?.videoId === SIX.id && s.lyrics.status === "found");
      expect((await during(1_500)).filter((s) => s.lyrics.document!.synced || s.browser?.attached)).toEqual([]);
      await browser!.close();
      await until("the track is gone with its browser", (s) => s.nowPlaying === null && s.browser?.tabs === 0);
      await open(watch.url(FIVE.id, FIVE));
      await until("the tab reports", (s) => s.browser?.tabs === 1);
      await prefers(true);
      const timed = await until("the lyrics have the captions' times", (s) => s.nowPlaying?.videoId === FIVE.id && s.lyrics.document?.synced === true);
      expect(timed.lyrics.origin).toBe("ytm");
      expect(timed.lyrics.document!.lines.map((line) => [line.timestampMs, line.text])).toEqual(SUNG.map((line, i) => [500 + i * 4_000, line]));
      await until_attached(true, 3_000);
    } finally {
      rmSync(dir, { recursive: true });
    }
  }, 90_000);

  /** The audio of one video, given to the sync as the page's or yt-dlp's would be. What it is does not matter: all of it was heard. */
  const audioOf = (id: string) => ctlOk("player", "audio", id, join(import.meta.dir, "../media/fixtures/sync-fixture.m4a"));

  test("the_sync_takes_the_video_by_its_id", async () => {
    heard(SEVEN.id);
    await audioOf(SEVEN.id);
    // Without the extension nobody says which video it is: that audio is nobody's.
    const plain = await launchWithout(watch.url(SEVEN.id, SEVEN), { fake: watch });
    try {
      // Nothing waited for this browser to be there, as an extension's worker is waited for (harness.ts).
      await until("it plays", (s) => s.nowPlaying?.title === SEVEN.title, 40_000);
      const alone = await until("the sync has no audio", (s) => s.nowPlaying?.title === SEVEN.title && s.lyrics.sync?.status === "unavailable");
      expect([alone.nowPlaying!.videoId ?? null, alone.lyrics.sync, offTheVoice(alone)]).toEqual([null, { status: "unavailable", reason: "no-equivalent" }, 3_000]);
    } finally {
      await plain.close();
    }
    await until("the track is gone with its browser", (s) => s.nowPlaying === null);
    await open(watch.url(SEVEN.id, SEVEN));
    const known = await until("the video is known", (s) => s.nowPlaying?.videoId === SEVEN.id);
    const synced = known.lyrics.sync?.status === "corrected" ? known : await until("the sync has the video's audio", (s) => s.lyrics.sync?.status === "corrected", 5_000);
    // Kept from the browser before, when the system gave both the same length: the cache's key has it.
    expect(["lrclib", "cache"]).toContain(synced.lyrics.origin!);
    expect(offTheVoice(synced)).toBeLessThanOrEqual(300);
  }, 90_000);

  test("the_audio_times_lyrics_that_had_no_times_and_they_go_on_the_video_then", async () => {
    heard(EIGHT.id);
    await audioOf(EIGHT.id);
    await open(watch.url(EIGHT.id, EIGHT));
    await until("the tab reports", (s) => s.browser?.tabs === 1);
    await prefers(true);
    const seen: State[] = [];
    const timed = await until("the audio gives the times", (s) => (seen.push(s), s.nowPlaying?.videoId === EIGHT.id && s.lyrics.sync?.status === "corrected"));
    expect([timed.lyrics.origin, timed.lyrics.document!.synced]).toEqual(["ytm", true]);
    expect(timed.lyrics.document!.lines.map((line) => line.text)).toEqual(SUNG);
    expect(offTheVoice(timed)).toBeLessThanOrEqual(300);
    // Never before they had times.
    expect(seen.filter((s) => s.browser?.attached && !s.lyrics.document?.synced)).toEqual([]);
    await until_attached(true, 3_000);
  }, 60_000);

  test("two_tabs_only_the_matching_one_enriches", async () => {
    const { page } = await open(watch.url(ONE.id, ONE));
    await until("the first", (s) => s.nowPlaying?.videoId === ONE.id);
    // The other one is in front, plays with no sound, and is not what the system shows.
    await page.send("Target.createTarget", { url: watch.url(TWO.id, { ...TWO, muted: true }) });
    const both = await until("the two report", (s) => s.browser?.tabs === 2);
    const seen = [both, ...(await during(4_000))];
    expect(seen.filter((s) => s.nowPlaying?.videoId !== ONE.id || s.nowPlaying.title !== ONE.title || s.browser?.matchedTab !== both.browser!.matchedTab)).toEqual([]);
    expect(seen.at(-1)!.browser!.tabs).toBe(2);
  }, 60_000);

  test("two_tabs_with_the_same_video_never_take_turns", async () => {
    const { page } = await open(watch.url(ONE.id, ONE));
    await until("the first", (s) => s.nowPlaying?.videoId === ONE.id);
    await page.send("Target.createTarget", { url: watch.url(ONE.id, ONE) });
    await until("the two report", (s) => s.browser?.tabs === 2);
    // Near enough for either to be what the system shows, and far enough for a turn to be seen.
    const at = (await state()).positionMs! / 1000 + 3;
    await page.evaluate(`(document.querySelector("video").currentTime = ${at}, true)`);
    await Bun.sleep(1_500);
    const seen = await during(4_000);
    expect(new Set(seen.map((s) => s.browser!.tabs))).toEqual(new Set([2]));
    expect(new Set(seen.map((s) => s.browser!.matchedTab)).size).toBe(1);
    expect(seen.filter((s, i) => i > 0 && s.positionMs! < seen[i - 1].positionMs! - 250)).toEqual([]);
  }, 60_000);

  test("the_player_owns_the_clock_and_the_extension_is_ignored", async () => {
    const page = startYtmusicFake(Number(new URL(process.env.LINEA_YTMUSIC_URL!).port), {}, process.env.LINEA_INNERTUBE_URL!);
    try {
      await open(watch.url(ONE.id, ONE));
      await until("the tab's track", (s) => s.nowPlaying?.videoId === ONE.id);
      await prefers(true);
      await ctlOk("player", "add", "--id", "lineaplay01", "--title", "Linea player one", "--channel", "Linea E2E", "--duration", "20000");
      await ctlOk("player", "play", "0");
      const ours = await until("Linea's own player plays", (s) => s.nowPlaying?.source.startsWith("linea:") === true && s.nowPlaying.videoId === "lineaplay01" && s.nowPlaying.playing, 40_000);
      expect(ours.browser!.tabs).toBe(1);
      // The tab goes on, and says so: it is not what plays.
      const seen = await during(3_000);
      expect(seen.filter((s) => s.nowPlaying?.videoId !== "lineaplay01" || s.browser?.matchedTab !== null || s.browser.attached)).toEqual([]);
      const positions = seen.map((s) => s.positionMs!);
      expect(positions.filter((at, i) => i > 0 && at < positions[i - 1])).toEqual([]);
    } finally {
      await ctlOk("player", "clear");
      await ctlOk("player", "leave");
      page.stop();
    }
  }, 90_000);

  test("a_short_seek_made_in_linea_is_never_undone", async () => {
    const { page } = await open(watch.url(ONE.id, ONE));
    await until("it plays", (s) => s.nowPlaying?.videoId === ONE.id && (s.positionMs ?? 0) > 1_500);
    for (let i = 0; i < 5; i += 1) {
      // Less than what makes two videos of the two clocks: the tab's last word still matches.
      const to = Math.round((await state()).positionMs! + 3_000);
      await ctlOk("action", "seek", String(to));
      const got = await until("the seek is seen", (s) => s.positionMs! >= to - 50, 2_000);
      const seen = [got, ...(await during(1_200))];
      // Never before where it jumped to. (A little back is the truth: the video may stop for a moment as it seeks, and the
      // system's clock did not know.)
      expect(Math.min(...seen.map((s) => s.positionMs!))).toBeGreaterThanOrEqual(to - 50);
      expect(seen.filter((s) => s.nowPlaying?.videoId !== ONE.id || s.browser?.matchedTab === null)).toEqual([]);
    }
    expect(await page.evaluate<number>("document.querySelector('video').currentTime")).toBeGreaterThan(15);
  }, 60_000);

  test("the_window_says_where_it_is_on_the_screen", async () => {
    // Past the way back from the last test's video.
    await rests();
    await ctlOk("window", "--at", "140,90");
    await Bun.sleep(500);
    const at = (await ctlOk("window")) as { x: number; y: number; width: number; height: number; outerWidth: number; outerHeight: number; scaleFactor: number };
    // Physical pixels, of the whole window, which has no border of the system's.
    expect([at.x, at.y]).toEqual([140 * at.scaleFactor, 90 * at.scaleFactor]);
    expect([at.outerWidth, at.outerHeight]).toEqual([at.width * at.scaleFactor, at.height * at.scaleFactor]);
  }, 30_000);

  test("spa_navigation_never_mixes_videos", async () => {
    const { page } = await open(watch.url(ONE.id, ONE));
    await until("the first", (s) => s.nowPlaying?.videoId === ONE.id);
    // The session is late with the new names, as YouTube's is.
    await page.evaluate(`(fake.navigate(${JSON.stringify(watch.url(TWO.id, TWO))}, 800), true)`);
    const seen = await during(4_000);
    const mixed = seen.filter(({ nowPlaying: np }) => np?.videoId && np.title !== (np.videoId === ONE.id ? ONE : TWO).title);
    expect(mixed).toEqual([]);
    expect(seen.at(-1)!.nowPlaying).toMatchObject({ videoId: TWO.id, title: TWO.title });
  }, 60_000);

  test("an_ad_freezes_the_lyrics", async () => {
    const { page } = await open(watch.url(ONE.id, ONE));
    await until("it plays, with its lyrics", (s) => s.nowPlaying?.videoId === ONE.id && s.lyrics.status === "found" && (s.positionMs ?? 0) > 1_500);
    await page.evaluate("(fake.ad(5_000), true)");
    // By the system or by the tab, whichever is first: on a Mac it is the system as often as not.
    await until("the ad is told", (s) => s.nowPlaying?.playing === false);
    const seen = await during(3_000);
    // The video's own names, stopped where it was, and its lyrics there.
    expect(seen.filter((s) => s.nowPlaying?.title !== ONE.title || s.nowPlaying.playing || s.lyrics.status !== "found")).toEqual([]);
    const places = [...new Set(seen.map((s) => s.positionMs!))];
    console.log(`in the ad the song waits at ${places.join(", then ")} ms`);
    // The two do not see it at the same moment (the page looks for an ad every 100 ms): 93 ms apart at most in 13 ads of the CI's Mac.
    expect(places.length).toBeLessThanOrEqual(2);
    expect(Math.max(...places) - Math.min(...places)).toBeLessThanOrEqual(200);
    const back = await until("the video is back", (s) => s.nowPlaying?.playing === true);
    expect(back.nowPlaying).toMatchObject({ title: ONE.title, videoId: ONE.id });
    expect((await during(3_000)).filter((s) => s.nowPlaying?.title !== ONE.title || s.lyrics.status !== "found")).toEqual([]);
  }, 60_000);

  // --- The lyrics on the video ---
  /** Asked until the app answers, as the extension's page does (options.js): a machine that stands still for a second loses one. */
  const prefers = async (attachToVideo: boolean) => {
    const ask = () => browser!.worker.evaluate(`ask("preferences", { attachToVideo: ${attachToVideo} })`);
    let answer = await ask();
    for (const deadline = Date.now() + 10_000; answer === null && Date.now() < deadline; answer = await ask()) await Bun.sleep(200);
    expect(answer).toEqual({ attachToVideo });
  };
  /** The song in its tab, its lyrics found and the window at rest away from the video. */
  const openAtHome = async (options: Parameters<WatchFake["url"]>[1] = {}, itsBrowser: ExtOptions = {}) => {
    await open(watch.url(ONE.id, { ...ONE, ...options }), itsBrowser);
    // Its first word is heard: the extension is all there.
    await until("the tab reports", (s) => s.browser?.tabs === 1);
    await prefers(false);
    await until("its lyrics are there", (s) => s.nowPlaying?.videoId === ONE.id && s.lyrics.status === "found" && s.browser?.attached === false);
    await rests();
    await ctlOk("window", "--size", `${HOME.width}x${HOME.height}`);
    const right = (await browser!.page.evaluate<number>("screen.availLeft + screen.availWidth"))!;
    await ctlOk("window", "--at", `${Math.min(860, right - HOME.width)},${HOME.top}`);
    const home = await rests();
    const scale = await scaleOf();
    expect([home.outerWidth, home.outerHeight]).toEqual([HOME.width * scale, HOME.height * scale]);
    await past_the_balloon();
    return { page: browser!.page, home };
  };
  /** How far the window is from the left and the foot of the video, as the screen shows it. */
  const off = async () => {
    const { bounds } = await browser!.page.send<{ bounds: { left: number; top: number; width: number; height: number } }>("Browser.getWindowForTarget");
    const [seen, at, scale] = [capture(), await place(), await scaleOf()];
    // In the browser's window: the Mac's Dock has icons of any color.
    const video = boxOf(seen, magenta, 150, { x: bounds.left * scale, y: bounds.top * scale, width: bounds.width * scale, height: bounds.height * scale });
    expect(video).not.toBeNull();
    return { px: Math.max(Math.abs(at.x - video!.x), Math.abs(at.y + at.outerHeight - video!.y - video!.height)), at, video: video! };
  };

  test("the_lyrics_go_on_the_video_and_the_window_comes_back_as_it_was", async () => {
    const { page, home } = await openAtHome();
    await prefers(true);
    console.log(`on the video ${await until_attached(true, 5_000)} ms after it is asked for`);
    await Bun.sleep(400);
    expect(await surface()).toBe("attached");
    const first = await off();
    const scale = await scaleOf();
    expect([first.at.outerWidth, first.at.outerHeight]).toEqual([320 * scale, 72 * scale]);
    expect(first.px).toBeLessThanOrEqual(8);
    // The line of now, or the one after: asked for one after the other, just as a line turns the window may be a moment late.
    const line = async () => {
      const active = (await state()).activeLine!;
      const { value } = (await ctlOk("eval", "document.querySelector('#linea [data-content]').textContent.trim()")) as { value: string };
      return [`line ${active + 1}`, `line ${active + 2}`].includes(value) ? "" : `${value} at ${active + 1}`;
    };
    let wrong = await line();
    for (const deadline = Date.now() + 600; wrong !== "" && Date.now() < deadline; wrong = await line()) await Bun.sleep(50);
    expect(wrong).toBe("");
    // YouTube's own captions would say it twice.
    const captionsHidden = () => page.evaluate<boolean>("document.getElementById('linea-hide-captions') !== null");
    expect(await captionsHidden()).toBe(true);
    // It follows its video, and never takes the browser's focus.
    const { windowId, bounds } = await page.send<{ windowId: number; bounds: { left: number; top: number } }>("Browser.getWindowForTarget");
    await page.send("Browser.setWindowBounds", { windowId, bounds: { left: bounds.left + 90, top: bounds.top + 30 } });
    const kept: [boolean | null, boolean][] = [];
    for (const since = Date.now(); Date.now() - since < 3_000; await Bun.sleep(100)) kept.push([await page.evaluate<boolean>("document.hasFocus()"), (await state()).browser!.attached]);
    expect(kept.filter(([focused, attached]) => !focused || !attached)).toEqual([]);
    const moved = await off();
    expect([moved.video.x - first.video.x, moved.video.y - first.video.y]).toEqual([90 * scale, 30 * scale]);
    expect(moved.px).toBeLessThanOrEqual(8);
    // The person turns it off.
    await prefers(false);
    expect(await until_attached(false, 1_000)).toBeLessThanOrEqual(1_000);
    await is_back(home);
    expect((await state()).browser!.attachBlocked).toBe("off");
    await Bun.sleep(700);
    expect(await captionsHidden()).toBe(false);
    expect(await rests()).toEqual(home);
    await prefers(true);
  }, 90_000);

  test("sent_back_as_soon_as_it_is_there_the_window_has_its_size_again", async () => {
    const { home } = await openAtHome();
    for (const pause of [0, 40, 90, 140, 200, 300]) {
      await prefers(true);
      await until_attached(true, 5_000);
      await Bun.sleep(pause);
      await prefers(false);
      await until_attached(false, 2_000);
      await is_back(home);
      expect(await rests(600)).toEqual(home);
    }
    await prefers(true);
  }, 90_000);

  test("another_window_or_tab_in_front_sends_the_window_back", async () => {
    const { page, home } = await openAtHome();
    await prefers(true);
    for (const [newWindow, why] of [[true, "unfocused"], [false, "hidden"]] as const) {
      await until_attached(true, 5_000);
      await Bun.sleep(400);
      const { targetId } = await page.send<{ targetId: string }>("Target.createTarget", { url: "about:blank", newWindow });
      const took = await until_attached(false, 3_000);
      console.log(`${why}: off the video in ${took} ms`);
      await is_back(home);
      expect((await state()).browser!.attachBlocked).toBe(why);
      await page.send("Target.closeTarget", { targetId });
      await page.send("Page.bringToFront");
    }
    await until_attached(true, 5_000);
  }, 90_000);

  test("an_ad_and_the_full_screen_have_the_video_to_themselves", async () => {
    const { page, home } = await openAtHome();
    await prefers(true);
    await until_attached(true, 5_000);
    await page.evaluate("(fake.ad(4_000), true)");
    await until("the ad has it", (s) => s.browser?.attached === false && s.browser.attachBlocked === "ad", 2_000);
    await is_back(home);
    await until_attached(true, 10_000);
    expect(await page.evaluate<true | string>("document.getElementById('movie_player').requestFullscreen().then(() => true, String)", true)).toBe(true);
    await until("the full screen has it", (s) => s.browser?.attached === false && s.browser.attachBlocked === "fullscreen", 3_000);
    await is_back(home);
    await page.evaluate("document.exitFullscreen().then(() => true)");
    // Not before the browser's window is in its place: on a Mac it is drawn on its way there for up to 1 s.
    console.log(`out of the full screen: on the video in ${await until_attached(true, 5_000)} ms`);
    await Bun.sleep(400);
    expect((await off()).px).toBeLessThanOrEqual(8);
  }, 90_000);

  /** The song is over for the system too, and stays so past two of the Windows reader's managers (`RENEW_MS`). */
  const is_over = async () => {
    await until("nothing plays", (s) => s.nowPlaying === null, 4_000);
    expect((await during(5_000)).filter((s) => s.nowPlaying !== null || s.browser?.attached)).toEqual([]);
  };

  test("with_its_tab_closed_the_lyrics_go_on_the_one_in_front_or_home", async () => {
    const { page, home } = await openAtHome();
    await prefers(true);
    await until_attached(true, 5_000);
    const first = (await state()).browser!.matchedTab!;
    // Of two that play, the browser chooses which one the system hears of.
    await page.evaluate("(document.querySelector('video').pause(), true)");
    await page.send("Target.createTarget", { url: watch.url(ONE.id, ONE) });
    const second = (await until("they are on the second tab", (s) => s.browser?.attached === true && s.browser.matchedTab !== null && s.browser.matchedTab !== first, 8_000)).browser!.matchedTab!;
    const close = (tab: number) => browser!.worker.evaluate(`chrome.tabs.remove(${tab}).then(() => true)`);
    // The one under it has the same video and is in front as soon as this one goes: the lyrics may go straight from one to the
    // other, with no moment off the video.
    let since = Date.now();
    const closed = close(second);
    const left = await until("they left the closed tab", (s) => s.browser?.attached === false || s.browser?.matchedTab === first, 2_000);
    const took = Date.now() - since;
    console.log(`the tab closed: ${left.browser!.attached ? "on the one in front" : "off the video"} in ${took} ms`);
    expect(took).toBeLessThanOrEqual(1_000);
    await closed;
    await page.evaluate("document.querySelector('video').play().then(() => true)");
    await until("they are on the tab in front", (s) => s.browser?.attached === true && s.browser.matchedTab === first);
    const [now, video] = [await state(), (await page.evaluate<number>("document.querySelector('video').currentTime * 1000"))!];
    // By its own clock, and not the closed one's.
    expect(Math.abs(now.positionMs! - video)).toBeLessThanOrEqual(500);
    expect((await during(1_500)).filter((s) => s.browser?.matchedTab !== first)).toEqual([]);
    // Under this one there is nothing to sing.
    await browser!.worker.evaluate("chrome.tabs.create({ url: 'about:blank', active: false }).then(() => true)");
    since = Date.now();
    const last = close(first);
    await until_attached(false, 2_000);
    const silent = Date.now() - since;
    console.log(`the last one closed: off the video in ${silent} ms`);
    expect(silent).toBeLessThanOrEqual(1_000);
    await last;
    await is_back(home);
    await is_over();
  }, 90_000);

  test("with_its_page_loaded_again_the_lyrics_come_back_to_it", async () => {
    const { page } = await openAtHome();
    await prefers(true);
    await until_attached(true, 5_000);
    const since = Date.now();
    await page.send("Page.reload");
    const seen: State[] = [];
    for (let back = 0; back < 20 && Date.now() - since < 15_000; await Bun.sleep(50)) {
      seen.push(await state());
      // 1 s of it, from the first moment past the page's going.
      back = Date.now() - since > 500 && seen.at(-1)!.browser?.attached && seen.at(-1)!.nowPlaying?.playing ? back + 1 : 0;
    }
    const without = seen.filter((s) => s.nowPlaying === null).length;
    console.log(`loaded again: ${seen.length} looks in ${Date.now() - since} ms, ${without} with no song, ${seen.filter((s) => !s.browser?.attached).length} off the video`);
    expect([seen.at(-1)!.browser?.attached, seen.at(-1)!.nowPlaying?.videoId]).toEqual([true, ONE.id]);
  }, 60_000);

  test("with_the_browser_gone_the_lyrics_do_not_stay_behind", async () => {
    const { home } = await openAtHome();
    await prefers(true);
    await until_attached(true, 5_000);
    await Bun.sleep(400);
    const gone = browser!.close();
    browser = undefined;
    const took = await until_attached(false, 4_000);
    console.log(`the browser gone: off the video in ${took} ms`);
    expect(took).toBeLessThanOrEqual(2_500);
    await gone;
    await is_back(home);
    await is_over();
  }, 90_000);

  test("with_the_page_zoomed_or_the_browser_maximized_it_is_on_the_video_too", async () => {
    const { page } = await openAtHome();
    await prefers(true);
    await until_attached(true, 5_000);
    const { windowId } = await page.send<{ windowId: number }>("Browser.getWindowForTarget");
    const zoomed = (zoom: number) => browser!.worker.evaluate(`chrome.tabs.query({ url: "https://www.youtube.com/*" }).then(([tab]) => chrome.tabs.setZoom(tab.id, ${zoom})).then(() => true)`);
    const steps: [string, () => Promise<unknown>][] = [
      ["zoomed in", () => zoomed(1.25)],
      ["zoomed out", () => zoomed(0.8)],
      ["maximized", async () => (await zoomed(1), await page.send("Browser.setWindowBounds", { windowId, bounds: { windowState: "maximized" } }))],
    ];
    for (const [what, step] of steps) {
      await step();
      await Bun.sleep(1_200);
      const { px, at, video } = await off();
      console.log(`${what}: ${px} px off a video of ${video.width} x ${video.height}`);
      const scale = await scaleOf();
      expect([at.outerWidth, at.outerHeight]).toEqual([320 * scale, 72 * scale]);
      expect(px).toBeLessThanOrEqual(8);
    }
  }, 60_000);

  // Beside the page, whatever its side, the browser says nothing of where the page starts: the pointer over it does.
  const beside: [string, ExtOptions, boolean][] = [
    ["a_panel_at_the_right", { beside: [PANEL], preferences: { side_panel: { is_right_aligned: true } } }, true],
    ["a_panel_at_the_left", { beside: [PANEL], preferences: { side_panel: { is_right_aligned: false } } }, true],
    ["the_tabs_at_the_side", { preferences: { vertical_tabs: { enabled: true }, edge: { vertical_tabs: { opened: true, collapsed: false } } } }, false],
  ];
  for (const [what, options, panel] of beside) {
    test(`with_${what}_it_is_on_the_video_once_the_pointer_moves_over_the_page`, async () => {
      const { page, home } = await openAtHome({}, options);
      await prefers(true);
      if (panel) {
        await until_attached(true, 5_000);
        await openPanel(browser!);
      } else {
        // The page came back from behind the consent's tab, and the browser told it then where the pointer is: a new one knows nothing.
        // It is waited for: the app can say already of the page that goes that no place is known, and the pointer would move over that one.
        await page.evaluate("(window.goes = true)");
        await page.send("Page.reload");
        const deadline = Date.now() + 10_000;
        while (!(await page.evaluate<boolean>("!window.goes && document.readyState === 'complete' && document.querySelector('video')?.paused === false").catch(() => false)) && Date.now() < deadline) await Bun.sleep(50);
      }
      await until("no place is known", (s) => s.browser?.attached === false && s.browser.attachBlocked === "place", 5_000);
      await is_back(home);
      const move = (x: number, y: number) => page.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
      await move(200, 200);
      await move(230, 220);
      // Windows takes the song of the page from before away only by then, and gives the new one's up to 5 s after it plays (measured).
      const took = await until_attached(true, panel ? 5_000 : 15_000);
      await Bun.sleep(1_200);
      const { px } = await off();
      const at = await page.evaluate<string>("JSON.stringify([outerWidth, innerWidth])");
      console.log(`${what}: ${px} px off the video, ${took} ms after the pointer moved, window and page ${at}`);
      expect(px).toBeLessThanOrEqual(8);
    }, 60_000);
  }

  test("the_next_video_finds_the_window_still_there", async () => {
    const { page } = await openAtHome();
    await prefers(true);
    await until_attached(true, 5_000);
    await Bun.sleep(400);
    const there = await place();
    await page.evaluate(`(fake.navigate(${JSON.stringify(watch.url(TWO.id, TWO))}, 800), true)`);
    const [seen, places] = [[] as State[], [] as Place[]];
    for (const since = Date.now(); Date.now() - since < 4_000; await Bun.sleep(50)) [seen[seen.length], places[places.length]] = [await state(), await place()];
    expect(seen.filter((s) => s.browser?.attached !== true)).toEqual([]);
    expect(places.filter((at) => JSON.stringify(at) !== JSON.stringify(there))).toEqual([]);
    expect(seen.at(-1)!.nowPlaying).toMatchObject({ videoId: TWO.id, title: TWO.title });
  }, 60_000);

  test("hidden_by_the_person_on_the_video_the_window_is_back_in_its_place", async () => {
    const { home } = await openAtHome();
    await prefers(true);
    await until_attached(true, 5_000);
    await Bun.sleep(400);
    await ctlOk("window", "--hide");
    await until("the hidden window is off the video", (s) => s.browser?.attached === false && s.browser.attachBlocked === "window-hidden", 2_000);
    // Past what the app waits for a page out of sight.
    await Bun.sleep(1_500);
    await prefers(false);
    await ctlOk("window", "--show");
    expect(await rests()).toEqual(home);
    expect(await surface()).not.toBe("attached");
    await prefers(true);
  }, 60_000);

  test("from_the_mini_player_the_window_goes_back_to_the_persons_size", async () => {
    const mini = await rests();
    expect([mini.outerWidth, mini.outerHeight]).not.toEqual([380, 600]);
    await open(watch.url(ONE.id, ONE));
    // Its own, whatever a test before left.
    await prefers(true);
    await until_attached(true, 15_000);
    await Bun.sleep(400);
    expect((await off()).px).toBeLessThanOrEqual(8);
    await prefers(false);
    await until_attached(false, 2_000);
    const back = await rests();
    expect(await surface()).toBe("column");
    expect(back.outerHeight).toBeGreaterThan(220);
    await prefers(true);
  }, 60_000);

  // As the release: whoever opens Linea again, with the lyrics on the video, gets the one that runs (src-tauri/src/instance.rs).
  test("another_start_leaves_the_extension_to_the_app_that_runs", async () => {
    if (process.env.LINEA_ONE_INSTANCE !== "1") throw new Error("the app of this run must be the only one: LINEA_ONE_INSTANCE=1");
    const bin = process.env.APP ?? process.env.LINEA_APP_BIN;
    if (!bin) throw new Error("the runner says which app it opened: APP or LINEA_APP_BIN");
    const { page } = await open(watch.url(ONE.id, ONE));
    await prefers(true);
    await until_attached(true, 10_000);
    const pid = async () => ((await ctlOk("state")) as { control: { pid: number } }).control.pid;
    const first = await pid();
    const second = Bun.spawn([bin], { env: { ...process.env, LINEA_CONTROL_PORT: String(port + 1) }, stdio: ["ignore", "ignore", "ignore"] });
    const late = setTimeout(() => second.kill("SIGKILL"), 20_000);
    expect(await second.exited).toBe(0);
    clearTimeout(late);
    const kept = await during(2_000);
    expect(await pid()).toBe(first);
    expect(kept.filter((s) => s.browser?.bridge !== "on" || s.browser.tabs !== 1 || s.nowPlaying?.videoId !== ONE.id)).toEqual([]);
    console.log(`after another start: on the video in ${kept.filter((s) => s.browser?.attached).length} of ${kept.length} looks`);
    // Where the start brought the window to the front, the browser gets it back by the person's press on the page: macOS and
    // Windows give it to no program that asks.
    if (process.platform !== "linux") return;
    await page.send("Page.bringToFront");
    await until_attached(true, 5_000);
  }, 60_000);

  test("a_page_cannot_reach_the_bridge", async () => {
    const { page } = await open(watch.url(ONE.id, ONE));
    const before = await until("the first", (s) => s.nowPlaying?.videoId === ONE.id);
    const said = await page.evaluate<string>(
      `fetch("http://127.0.0.1:17931/v1/preferences", { method: "POST", headers: { "Content-Type": "application/json" }, body: '{"attachToVideo":false}' }).then((r) => "answered " + r.status, String)`,
    );
    expect(said).toContain("Failed to fetch");
    expect((await state()).browser!.matchedTab).toBe(before.browser!.matchedTab);
  }, 60_000);

  test("without_the_persons_yes_nothing_is_read_or_sent_and_it_can_be_taken_back", async () => {
    const { page, worker } = await open(watch.url(ONE.id, ONE), { agrees: false });
    await worker.send("Network.enable");
    const sent = () => worker.said<{ request: { url: string } }>("Network.requestWillBeSent").filter(({ request }) => request.url.includes("17931")).length;
    const its = await connect((await targetsOf(page.address)).find(({ url }) => url.startsWith("https://www.youtube.com/watch"))!.webSocketDebuggerUrl);
    try {
      // Every world the page has, those from before included: the extension's own has its origin.
      await its.send("Runtime.enable");
      const inThePage = async () => [
        its.said<{ context: { origin: string } }>("Runtime.executionContextCreated").filter(({ context }) => context.origin === `chrome-extension://${idOf(EXTENSION)}`).length,
        await page.evaluate("typeof window.__lineaPageState"),
      ];
      const asking = await askingPage(page.address, EXTENSION);
      // Chrome loads no media in a tab that is behind when it comes to it, and this page may have opened over it before that:
      // the song starts with its tab in front, as the one of who installs the extension with YouTube open did.
      await page.send("Page.bringToFront");
      await until("the system shows its track", (s) => s.nowPlaying?.title === ONE.title && s.nowPlaying.playing);
      await asking.send("Page.bringToFront");
      expect((await during(4_000)).filter((s) => s.browser?.tabs !== 0 || s.nowPlaying?.videoId)).toEqual([]);
      expect([await inThePage(), sent()]).toEqual([[0, "undefined"], 0]);
      // Its button in the toolbar opens the same page, which asks the same.
      const shown = "['ask', 'off', 'on'].filter((id) => !document.getElementById(id).hidden).join()";
      await asking.evaluate("(document.getElementById('decline').click(), true)", true);
      expect(await asking.evaluate(shown)).toBe("off");
      await asking.evaluate("(location.reload(), true)");
      // It shows nothing until it has read what the person said.
      let now = await asking.evaluate(shown);
      for (const since = Date.now(); now !== "ask" && Date.now() - since < 5_000; now = await asking.evaluate(shown)) await Bun.sleep(50);
      expect(now).toBe("ask");
      expect([await inThePage(), sent()]).toEqual([[0, "undefined"], 0]);

      await asking.evaluate("(document.getElementById('agree').click(), true)", true);
      await page.send("Page.bringToFront");
      await until("the tab that was open is read", (s) => s.browser?.tabs === 1 && s.nowPlaying?.videoId === ONE.id);
      await prefers(true);
      await until_attached(true, 5_000);
      expect([(await inThePage())[1], sent() > 0]).toEqual(["object", true]);
      expect(await asking.evaluate(shown)).toBe("on");

      const since = Date.now();
      await asking.evaluate("(document.getElementById('withdraw').click(), true)", true);
      await until_attached(false, 3_000);
      const took = Date.now() - since;
      console.log(`taken back: off the video in ${took} ms`);
      expect(took).toBeLessThanOrEqual(1_000);
      await until("the app has nothing of the tab's", (s) => s.browser?.tabs === 0, 3_000);
      const last = sent();
      // The song goes on in the window: the system is who says that it plays.
      expect((await during(3_000)).filter((s) => s.browser?.tabs !== 0 || s.nowPlaying?.playing !== true || s.nowPlaying.title !== ONE.title || s.lyrics.status !== "found")).toEqual([]);
      expect(sent()).toBe(last);
      // And a page that opens now has nothing of it either.
      await page.send("Page.reload");
      await Bun.sleep(2_000);
      expect(await page.evaluate("typeof window.__lineaPageState")).toBe("undefined");
      expect([(await state()).browser!.tabs, sent()]).toEqual([0, last]);
      asking.close();
    } finally {
      its.close();
    }
  }, 90_000);

  test("the_extensions_page_changes_the_apps_preference", async () => {
    const { page } = await open(watch.url(ONE.id, ONE));
    await prefers(true);
    // The page as the toolbar's button opens it, new each time: what it shows is what the app keeps.
    const optionsPage = async (press: boolean) => {
      const { targetId } = await page.send<{ targetId: string }>("Target.createTarget", { url: pageOf(EXTENSION) });
      const session = await connect((await targetsOf(page.address)).find((target) => target.id === targetId)!.webSocketDebuggerUrl);
      // Asked again until the app's word is there: a page that is still opening answers nothing, and on a busy machine a
      // browser takes its time (cdp.ts). What it shows instead is what the failure says.
      const reads = async () => {
        const deadline = Date.now() + 20_000;
        for (;;) {
          const [shown, page] = (await session.evaluate<[boolean | null, string]>(`(() => { const it = document.getElementById("attach"); return [it && !it.disabled ? it.checked : null, document.readyState + " " + location.href + " " + document.getElementById("status")?.textContent]; })()`)) ?? [null, "no document"];
          if (shown !== null) return shown;
          if (Date.now() > deadline) throw new Error(`the extension's page never showed the app's word: ${page}`);
          await Bun.sleep(50);
        }
      };
      try {
        const shown = await reads();
        if (!press) return shown;
        await session.evaluate(`(() => { const it = document.getElementById("attach"); it.checked = ${!shown}; it.dispatchEvent(new Event("change")); return true; })()`);
        // Past the page's next question to the app, which would put back what was not taken.
        await Bun.sleep(2_500);
        return await reads();
      } finally {
        session.close();
        await page.send("Target.closeTarget", { targetId });
      }
    };
    expect(await optionsPage(false)).toBe(true);
    expect(await optionsPage(true)).toBe(false);
    expect(await optionsPage(false)).toBe(false);
    expect(await optionsPage(true)).toBe(true);
  }, 120_000);
});
