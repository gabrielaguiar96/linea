// The YouTube Music page as Linea's player, end to end, in the background: the page is a local fake that misbehaves as
// the real one does (tests/media/ytmusic-fake.ts), in the app's own second webview; the searches and the lyrics are
// local fakes too. Driven by the control CLI only. What was heard is what the page itself says (`sounds`).
//
// Its own app instance (the page is the fake for the app's whole life). LINEA_E2E_YTMUSIC=1 selects it, and then a
// missing piece of the setup fails it:
//   LINEA_E2E=1 LINEA_E2E_YTMUSIC=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
//     LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
//     LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/ytmusic.e2e.test.ts"
// On a Mac, `LINEA_BACKGROUND=1` and `bun scripts/run-app.ts` in place of run-linux.sh.
import { afterAll, beforeAll, describe, expect } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { besideHeight } from "../../src/player/layout";
import { QUEUE_ROW } from "../../src/player/queue";
import { NOW_UNDER } from "../../src/player/queueFollow";
import { STRINGS } from "../../src/lib/i18n";
import { startLrclibFake } from "../media/lrclib-fake";
import { startYouTubeFake, type YouTubeFake } from "../media/youtube-fake";
import { PAGE_CATALOG, type Sound, startYtmusicFake, type YtmusicFake } from "../media/ytmusic-fake";
import { capture } from "../extension/screen";
import { okWith } from "./ctl-ok";
import { type Kept, keptApart } from "./kept-apart";
import { GIVEN, LEFT_BEHIND, NOTE_ANIMATIONS, NOTE_VALUES, screenMemory } from "./kept-in-memory";
import { preferMotion } from "./line-step";
import { INTERLUDE_SONG, ROWS_SONG, lineaE2ELyrics } from "./lyrics-fake";
import { partedTest } from "./parts";
import type { AdRoom } from "../../src/player/immersive";
import { clipColumnSize, cornerAt, immersiveSizeOn, insets, placedOnScreen, screenRoom } from "./screen-place";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
const ctlOk = okWith(ctl);
const test = partedTest();

/** One line wide, the next one not. */
const LONG_SONG = lineaE2ELyrics("Linea long song", 120, "Linea Long");
LONG_SONG.lrc = LONG_SONG.lrc.replace(/linea long song (line \d*[02468])$/gm, "$1");
/** One line in two rows, the next one in one. */
const WRAPPED_SONG = lineaE2ELyrics("Linea wrapped song", 120);
WRAPPED_SONG.lrc = WRAPPED_SONG.lrc.replace(/linea wrapped song (line \d*[02468])$/gm, "$1").replace(/(linea wrapped song line \d+)$/gm, "$1 has more words than a row holds");

type Box = { x: number; y: number; width: number; height: number };

/** The most the spring between two forms goes in one frame, of a way of `way` px: 3.2 ways a second at its fastest. A frame
 *  held up counts as the longest the spring takes for one (`LATE_FRAME_MS`, Playing.svelte), as the page's own clock, read at
 *  another moment of the frame, may have it longer than this does: 86 px of 535 in 38 ms on GitHub's Windows. */
const fastest = (way: number, seconds: number) => way * 4 * (seconds > 0.025 ? 0.05 : 0.02) + 6;
type State = {
  nowPlaying: { source: string; title: string; videoId?: string | null; playing?: boolean } | null;
  positionMs: number | null;
  activeLine: number | null;
  player: { queue: { videoId: string }[]; current: number | null; status: { status: string; reason?: string }; shown: boolean; frameReady: boolean } | null;
  control: { openedUrls: string[]; windows: number };
};

/** `linea_media::own::OWN_MARK`, which `ytmusic/mod.rs` checks against the page's. */
const OWN_MARK = "\u2063\u2064\u2063";

/** Every wait is for a state; this only stops a hang. */
const HANG = 40_000;
const TEST_LIMIT = 4 * HANG;
/** Past the 4.5 s in which a load that does not hold was given up. */
const SLOW_MS = 6_000;
const state = async () => (await ctl("state")).output as State;
const evaluate = async (expression: string) => ((await ctl("eval", expression)).output as { value?: string } | null)?.value ?? "";
/** The value of an expression in the YouTube Music page, and where the page is in the window. */
const page = async <T>(expression: string) => {
  const { code, output } = await ctl("player", "page", expression);
  if (code !== 0) throw new Error(`the page did not answer ${expression}: ${JSON.stringify(output)}`);
  return output as { value: T; at: Box; movedAtMs: number; kept: Kept };
};

/** Past the page's reading (250 ms) and the state's: a key that did something shows by then. */
const QUIET_KEY_MS = 1_000;

async function until(condition: () => Promise<boolean>, timeoutMs = HANG): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(100);
  }
  return false;
}
const playerIs = (status: string, videoId?: string) =>
  until(async () => {
    const s = await state();
    return s.player?.status.status === status && (videoId === undefined || s.nowPlaying?.videoId === videoId);
  });

/** Where Linea's screen keeps the video, and what shows there. */
const PLACE = `JSON.stringify((() => { const e = document.querySelector('[data-yt-place]'); if (!e) return null; const r = e.getBoundingClientRect(); return { box: { x: r.x, y: r.y, width: r.width, height: r.height }, cover: !!e.querySelector('img') && !('filled' in e.dataset), text: e.innerText.trim().replace(/\\s+/g, " ") }; })())`;
const place = async () => JSON.parse((await evaluate(PLACE)) || "null") as { box: Box; cover: boolean; text: string } | null;
const near = (a: Box, b: Box) => (["x", "y", "width", "height"] as const).every((key) => Math.abs(a[key] - b[key]) <= 1);
const inPlace = async () => {
  const [{ at }, kept] = [await page("1"), await place()];
  return kept !== null && near(at, kept.box);
};
const outOfSight = async () => (await page("1")).at.x < -1000;

async function add(id: string, clip?: string) {
  const inCatalog = (videoId: string) => {
    const video = PAGE_CATALOG.videos.find((v) => v.videoId === videoId);
    if (!video) throw new Error(`${videoId} is not in the page's catalog`);
    return video;
  };
  const video = inCatalog(id);
  const picture = video.kind === "song" ? ["--song", "--thumbnail", `${innertubeUrl}/yt3/lineasong01=w544-h544-l90-rj`] : [];
  const pair = clip ? ["--pair", clip, "--pair-duration", String(inCatalog(clip).durationS * 1000), "--pair-thumbnail", `${innertubeUrl}/vi/lineaplay01/hq720.jpg`] : [];
  await ctlOk("player", "add", "--id", id, "--title", video.title, "--channel", video.channel, "--duration", String(video.durationS * 1000), ...picture, ...pair);
}
async function play(...ids: string[]) {
  for (const id of ids) await add(id);
  await ctlOk("player", "play", "0");
}
/** The window's screen, its size, and the time the song is at. */
const surface = () => evaluate("document.getElementById('linea')?.dataset.surface ?? ''");
const windowIs = (width: number, height: number) =>
  until(async () => {
    const { output } = await ctl("window");
    return (output as { width: number; height: number }).width === width && (output as { height: number }).height === height;
  });
/** The window has a form's own size, with every piece in its place: not on its way there. */
const settled = async () => (await evaluate("String(!!document.querySelector('[data-form-moving]') || !!document.getElementById('linea').style.width)")) === "false";
/** All of it at one reading: out of the mini-player the screen is already the form's before the window goes there, and the
 *  window has the biggest size of the way from its start. */
const screenIs = async (wanted: string, width: number, height: number) => {
  const there = async () => {
    const { output } = await ctl("window");
    const now = output as { width: number; height: number };
    return now.width === width && now.height === height && (await surface()) === wanted && (await settled());
  };
  if (await until(there)) return true;
  throw new Error(`not ${wanted} at ${width}x${height}: ${JSON.stringify([await surface(), (await ctl("window")).output])}`);
};
/** One column with the clip and the lyrics on it, as it first is: its size, for whoever goes on from it. */
async function immersiveIs(ad: AdRoom | null = null, asked?: { width: number; height: number }) {
  const size = await immersiveSizeOn(evaluate, ad, asked);
  expect(await screenIs("immersive", size.width, size.height)).toBe(true);
  return size;
}
/** What the settings on the disk say. */
const saved = (name: string) => JSON.parse(readFileSync(join(process.env.LINEA_CONFIG_DIR!, "settings.json"), "utf8"))[name] as unknown;
/** A size dragged is kept a moment after the border is let go, and a form asked for before that forgets the drag:
 *  what comes after a drag waits for this, or the form is the size of before it. */
const keeps = (name: string, { width, height }: { width: number; height: number }) => until(async () => JSON.stringify(saved(name)) === JSON.stringify([width, height]));
/** The button beside the queue's: the lyrics on the clip, or under it. */
async function lyricsGo(where: "on" | "under") {
  const lit = () => evaluate("document.querySelector('[data-action=lyricsOnVideo]')?.getAttribute('aria-pressed') ?? ''");
  expect(await until(async () => ["true", "false"].includes(await lit()))).toBe(true);
  if ((await lit()) !== String(where === "on")) await ctlOk("click", "[data-action=lyricsOnVideo]");
  expect(await until(async () => (await lit()) === String(where === "on"))).toBe(true);
}
/** And with the lyrics under it, from the size it is asked for. */
async function clipColumnIs(asked?: { width: number; height: number }, ad = false) {
  const size = await clipColumnSize(evaluate, asked, ad);
  expect(await screenIs("clipColumn", size.width, size.height)).toBe(true);
  return size;
}
/** Two columns with the clip that plays: where most of these tests look at the page. The app stays in them. */
async function showTheClip() {
  if ((await surface()) === "youtube") return;
  expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-action=twoColumns]'))")) === "true")).toBe(true);
  await ctlOk("click", "[data-action=twoColumns]");
  if (await until(async () => (await surface()) === "youtube")) return;
  throw new Error(`no clip in two columns: ${JSON.stringify([await surface(), (await ctl("window")).output, await state()]).slice(0, 3_000)}`);
}
/** `LINEA_FORMS_SHOTS=<dir>` keeps a picture of the screen, to look at. */
async function shot(name: string) {
  const [dir, display] = [process.env.LINEA_FORMS_SHOTS, process.env.DISPLAY];
  if (!dir || !display) return;
  await Bun.sleep(700);
  Bun.spawnSync(["ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-video_size", "1280x800", "-i", display, "-frames:v", "1", join(dir, `${name}.png`)]);
}
/** The recording the next song starts with, as a run starts: the song. The last one asked for stays, whoever asked. */
async function musicFirst() {
  const saved = () => {
    const file = join(process.env.LINEA_CONFIG_DIR!, "settings.json");
    return existsSync(file) ? (JSON.parse(readFileSync(file, "utf8")) as { playerView?: string }).playerView : undefined;
  };
  if (saved() !== "video") return;
  await add("lineasonglg", "lineaplay01");
  await ctlOk("player", "play", "0");
  expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-view=music]'))")) === "true")).toBe(true);
  await ctlOk("click", "[data-view=music]");
  expect(await until(async () => saved() === "music")).toBe(true);
  await ctlOk("player", "clear");
}
/** Nobody plays, and the window is in a tall form: a test that failed in the bar leaves the next ones a way on. */
async function reset() {
  if ((await surface()) === "bar") {
    await ctlOk("click", "[data-action=expand]");
    expect(await until(async () => (await surface()) !== "bar")).toBe(true);
  }
  await ctlOk("fake", "--clear");
  await ctlOk("player", "clear");
  await ctlOk("player", "autoplay", "off"); // the queue is what the test puts in it
  await ctlOk("player", "open");
  await musicFirst();
  await ctlOk("player", "leave");
  expect(await until(async () => (await state()).player?.shown === false)).toBe(true);
  expect(await until(async () => heard().every((sound) => sound.toMs !== null))).toBe(true);
  mark = heard().length;
}

const { LINEA_LRCLIB_URL: lrclibUrl, LINEA_INNERTUBE_URL: innertubeUrl, LINEA_YTMUSIC_URL: ytmusicUrl } = process.env;
let ytmusic: YtmusicFake | null = null;
/** How many sounds the tests before this one made. */
let mark = 0;
const heard = (): Sound[] => ytmusic!.sounds();
const sounds = () => heard().slice(mark);
/** What Linea says in the video's place, and that its button is there. */
const says = (key: "ytmusicOffline" | "ytmusicCrashed" | "ytmusicRefused") => {
  const messages = Object.values(STRINGS).map((words) => `${words[key]} ${words.retry}`);
  return until(async () => messages.includes((await place())?.text ?? ""));
};
const failedWith = (reason: string, timeoutMs = HANG) =>
  until(async () => {
    const status = (await state()).player?.status;
    return status?.status === "failed" && status.reason === reason;
  }, timeoutMs);
/** Plays on from about `fromMs`, never from the start. */
const goesOnFrom = (fromMs: number) =>
  until(async () => {
    const { player, positionMs } = await state();
    return player?.status.status === "playing" && (positionMs ?? 0) > fromMs - 1_500 && (positionMs ?? 0) < fromMs + 4_000;
  });
/** The page dies as its song plays: the app opens another by itself. */
async function pageDies() {
  await ctlOk("player", "crash");
  expect(await until(async () => (await ctl("player", "page", "1")).code !== 0)).toBe(true);
}
/** With nothing playing: the page's webview is gone, and none comes until something asks for it. It is the crash that says so,
 *  which only a webview can take: one that is still opening may answer no more than none does. */
async function noPage() {
  expect(await until(async () => (await ctl("player", "crash")).code !== 0)).toBe(true);
}
/** The picture the clip has in two columns as they first are, and in a window of 1280 x 780: by the pixels of the screen, which
 *  a Mac's own has twice of. */
const pictures = async () =>
  (await page<number>("window.devicePixelRatio")).value > 1
    ? ([{ quality: "hd720", best: "1280x720@30" }, { quality: "hd1080", best: "1920x1080@30" }] as const)
    : ([{ quality: "medium", best: "640x360@30" }, { quality: "large", best: "853x480@30" }] as const);
/** Songs and ads, by turns: one is over when the next starts. */
const oneAtATime = () => sounds().every((sound, i, all) => i === 0 || (all[i - 1].toMs !== null && all[i - 1].toMs! <= sound.fromMs));

describe.if(process.env.LINEA_E2E_YTMUSIC === "1")("the YouTube Music page, in the background", () => {
  let lyrics: { stop: () => void } | null = null;
  let youtube: YouTubeFake | null = null;
  beforeAll(async () => {
    if (!lrclibUrl || process.env.LINEA_NETEASE_URL !== lrclibUrl) throw new Error("LINEA_LRCLIB_URL and LINEA_NETEASE_URL must name one local fake (AGENTS.md)");
    if (!innertubeUrl || !ytmusicUrl) throw new Error("LINEA_INNERTUBE_URL and LINEA_YTMUSIC_URL must name the local fakes (AGENTS.md)");
    const songs = ["Linea player one", "Linea player two", "Linea ad before", "Linea song one", "Linea player long", "Linea long ad"];
    lyrics = startLrclibFake(Number(new URL(lrclibUrl).port), songs.map((title) => lineaE2ELyrics(title, title === "Linea player long" ? 120 : 20)).concat(INTERLUDE_SONG, ROWS_SONG, LONG_SONG, WRAPPED_SONG, lineaE2ELyrics("Linea long song after an ad", 20, "Linea Long"), [1, 2, 3].map((n) => lineaE2ELyrics(`Linea many lines ${n}`, 960))));
    youtube = startYouTubeFake(Number(new URL(innertubeUrl).port));
    ytmusic = startYtmusicFake(Number(new URL(ytmusicUrl).port), {}, innertubeUrl);
    // Every test of the forms goes with the motion whole, whatever the machine asks for; less of it is a test's own.
    console.log(`MEASURE motion ${process.platform}: the machine asks for ${await preferMotion(evaluate, "full")}`);
    await reset();
    await play("lineaplay01");
    await showTheClip();
    // Its screen is there before the page is: the first page of a slow machine is still opening, or is given up for another.
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
  }, TEST_LIMIT);

  // YouTube chooses the picture by the size the page has then.
  test("a_song_is_loaded_with_the_page_at_the_size_of_its_clip_wherever_the_page_is", async () => {
    await reset();
    await play("lineaplong1");
    await showTheClip();
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    const large = async () => {
      await ctlOk("window", "--size", "1280x780");
      expect(await until(async () => (await inPlace()) && (await place())!.box.width > 640)).toBe(true);
      await Bun.sleep(1_200); // the size of the clip is the one it rests at
    };
    await large();
    const clip = (await place())!.box;
    const { width } = clip;
    const loaded = async (id: string, { width, height } = clip) => {
      expect(await playerIs("playing", id)).toBe(true);
      const size = (await page<number[]>(`window.ytmusicFake.calls.findLast((call) => call.videoId === "${id}").size`)).value;
      expect([id, Math.abs(size[0] - width) <= 1, Math.abs(size[1] - height) <= 1, size]).toEqual([id, true, true, size]);
    };
    // Out of sight until its first frame, as every song is.
    await add("lineaplay01");
    await ctlOk("player", "play", "1");
    await loaded("lineaplay01");
    await ctlOk("click", "[data-action=dock]");
    expect(await until(async () => (await surface()) === "bar" && (await outOfSight()))).toBe(true);
    await ctlOk("player", "play", "0");
    await loaded("lineaplong1");
    // In a page that comes anew too.
    await pageDies();
    await ctlOk("player", "play", "1");
    await loaded("lineaplay01");
    await ctlOk("click", "[data-action=expand]");
    expect(await until(async () => (await surface()) === "youtube" && (await settled()))).toBe(true);
    await large();
    // An ad's place over a song's cover is smaller, and no clip's.
    await add("lineasongal");
    await ctlOk("player", "play", "2");
    expect(await until(async () => (await surface()) === "wide" && (await settled()))).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await until(async () => (await surface()) === "column" && (await settled()) && !(await outOfSight()))).toBe(true);
    expect((await page("1")).at.width).toBeLessThan(width - 1);
    await Bun.sleep(1_200);
    await ctlOk("click", "[data-action=dock]");
    expect(await until(async () => (await surface()) === "bar" && (await outOfSight()))).toBe(true);
    await ctlOk("player", "play", "0");
    await loaded("lineaplong1");
    // The clip's place in one column is one: what is asked for there is loaded at its size.
    await ctlOk("click", "[data-action=expand]");
    await immersiveIs();
    expect(await until(inPlace)).toBe(true);
    await Bun.sleep(1_200);
    const small = (await place())!.box;
    expect(small.width).toBeLessThan(width - 1);
    await ctlOk("player", "play", "1");
    await loaded("lineaplay01", small);
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await until(async () => (await surface()) === "youtube" && (await settled()))).toBe(true);
    await large();
    const [, bigger] = await pictures();
    expect(await until(async () => (await page<string>("document.getElementById('movie_player').getPlaybackQuality()")).value === bigger.quality)).toBe(true);
    // From a song to its clip.
    await add("lineasonglg", "lineaplay01");
    await ctlOk("player", "play", "3");
    expect(await playerIs("playing")).toBe(true);
    if ((await state()).nowPlaying?.videoId === "lineaplay01") await ctlOk("click", "[data-view=music]");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    await ctlOk("click", "[data-view=video]");
    await loaded("lineaplay01");
    expect(await until(async () => (await surface()) === "youtube" && (await settled()))).toBe(true);
    await ctlOk("window", "--size", "960x530");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
  }, TEST_LIMIT);

  test("a_clip_that_grows_as_it_plays_gets_a_better_picture_and_the_page_keeps_no_choice", async () => {
    await reset();
    await play("lineaplong1");
    await showTheClip();
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    await Bun.sleep(1_200); // the size of the clip is the one it rests at
    await pageDies(); // one that opens at that size
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    expect(await until(inPlace)).toBe(true);
    const picture = async () => (await page<{ quality: string; best: string; asked: string[]; kept: string | null }>(`((player) => ({ quality: player.getPlaybackQuality(), best: player.getStatsForNerds().resolution.split(" / ")[1], asked: window.ytmusicFake.calls.filter((call) => call.name === "setPlaybackQualityRange").map((call) => call.range[1]), kept: localStorage.getItem("yt-player-quality") }))(document.getElementById("movie_player"))`)).value;
    await Bun.sleep(1_500);
    const [first, bigger] = await pictures();
    expect(await picture()).toEqual({ ...first, asked: [], kept: null });
    const [before, soundsBefore] = [(await state()).positionMs ?? 0, sounds().length];
    await ctlOk("window", "--size", "1280x780");
    expect(await until(async () => (await picture()).asked.length === 2)).toBe(true);
    const { kept, ...after } = await picture();
    expect(after).toEqual({ ...bigger, asked: [bigger.quality, "auto"] });
    expect(JSON.parse(JSON.parse(kept!).data).quality).toBe(0);
    // The song went on: one load, and no other sound.
    expect((await state()).positionMs ?? 0).toBeGreaterThan(before);
    expect((await page<number>("window.ytmusicFake.calls.filter((call) => call.name === 'loadVideoById').length")).value).toBe(1);
    expect(sounds()).toHaveLength(soundsBefore);
    // The page dies with one asked for: the next one finds nothing.
    await page(`(localStorage.setItem("yt-player-quality", JSON.stringify({ data: JSON.stringify({ quality: 144 }) })), 1)`);
    await pageDies();
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    expect(await picture()).toMatchObject({ quality: bigger.quality, kept: null });
    await ctlOk("window", "--size", "960x530");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
  }, TEST_LIMIT);

  test("the_music_plays_on_through_every_form_of_the_window", async () => {
    await reset();
    await play("lineaplong1");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    const one = await immersiveIs();
    await reset();
    // Play opens no other form than the one the window had: its clip is there.
    await play("lineaplong1");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await immersiveIs();
    expect(await until(inPlace)).toBe(true);
    await shot("1-one-video");
    let at = (await state()).positionMs ?? 0;
    const goesOn = async () => {
      const now = await state();
      expect(now.player?.status.status).toBe("playing");
      expect(now.positionMs ?? 0).toBeGreaterThanOrEqual(at);
      expect(sounds()).toHaveLength(1);
      expect(sounds()[0].toMs).toBeNull();
      at = now.positionMs ?? 0;
    };
    await ctlOk("click", "[data-action=dock]");
    expect(await screenIs("bar", one.width, 70)).toBe(true);
    expect(await until(outOfSight)).toBe(true);
    await shot("2-bar");
    await goesOn();
    await ctlOk("click", "[data-action=expand]");
    await immersiveIs();
    expect(await until(inPlace)).toBe(true);
    await goesOn();
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    expect(await until(inPlace)).toBe(true);
    await shot("4-two-video");
    await goesOn();
    await ctlOk("click", "[data-action=dock]");
    expect(await screenIs("bar", 960, 70)).toBe(true);
    expect(await until(outOfSight)).toBe(true);
    await goesOn();
    // The bar goes back to where it came from, clip and all.
    await ctlOk("click", "[data-action=expand]");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    expect(await until(inPlace)).toBe(true);
    await goesOn();
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    expect(await until(inPlace)).toBe(true);
    await goesOn();
    // A song, with its cover: in one column at the size it always had, and in two.
    await reset();
    await play("lineasonglg");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    at = 0;
    expect(await screenIs("column", 600, 600)).toBe(true);
    expect(await outOfSight()).toBe(true);
    await shot("1-one-music");
    await goesOn();
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("wide", 820, 560)).toBe(true);
    expect(await outOfSight()).toBe(true);
    await shot("3-two-music");
    await goesOn();
    await ctlOk("click", "[data-action=dock]");
    expect(await screenIs("bar", 820, 70)).toBe(true);
    await goesOn();
    await ctlOk("click", "[data-action=expand]");
    expect(await screenIs("wide", 820, 560)).toBe(true);
    await goesOn();
  }, TEST_LIMIT);

  test("the_recording_that_plays_is_the_one_lit_and_the_one_every_tall_form_shows", async () => {
    await reset();
    const lit = () => evaluate("document.querySelector('[data-view][aria-pressed=true]')?.dataset.view ?? 'none'");
    // One recording is no choice, whatever was asked for of the song before.
    for (const [index, id, screen] of [["0", "lineaplong1", "youtube"], ["1", "lineasonglg", "wide"]] as const) {
      await add(id);
      await ctlOk("player", "play", index);
      expect(await playerIs("playing", id)).toBe(true);
      if (!["youtube", "wide"].includes(await surface())) await ctlOk("click", "[data-action=twoColumns]");
      expect(await until(async () => (await surface()) === screen && (await settled()))).toBe(true);
      expect(await lit()).toBe("none");
    }
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    await reset();
    await add("lineasonglg", "lineaplay01");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing")).toBe(true);
    expect(await lit()).toBe("music");
    // The clip comes in the form the window has, which grows for it, with no other screen on the way.
    await evaluate("(() => { const seen = window.__surfaces = []; window.__recording = true; const step = () => { if (!window.__recording) return; const now = document.getElementById('linea').dataset.surface; if (seen.at(-1) !== now) seen.push(now); requestAnimationFrame(step); }; step(); return 'on'; })()");
    await ctlOk("click", "[data-view=video]");
    expect(await lit()).toBe("video");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await immersiveIs();
    expect(JSON.parse(await evaluate("(window.__recording = false, JSON.stringify(window.__surfaces))"))).toEqual(["column", "immersive"]);
    expect(await until(inPlace)).toBe(true);
    // It goes with the window from form to form, and the song comes back in the one there is, at the size it had.
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    expect(await lit()).toBe("video");
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    expect(await until(inPlace)).toBe(true);
    expect(await lit()).toBe("video");
    // The page turns black as it loads the song: it has left by then, and the clip's still is in its place until the cover
    // takes it (never the song's square, nor nothing).
    await page("(() => { const { calls } = window.ytmusicFake; calls.push = (call) => Array.prototype.push.call(calls, { ...call, atMs: Date.now() }); return 1; })()");
    await evaluate(`(() => { const t = window.__TAURI_INTERNALS__; window.__left = 0; void t.invoke("plugin:event|listen", { event: "linea://video-seen", target: { kind: "Any" }, handler: t.transformCallback(({ payload }) => { if (!payload && !window.__left) window.__left = Date.now(); }) });
      const seen = window.__stills = []; window.__recording = true; const step = () => { if (!window.__recording) return; const place = document.querySelector('[data-yt-place]'); if (window.__left && place) { const img = place.querySelector('img'); seen.push(img ? img.naturalWidth / img.naturalHeight : 0); } requestAnimationFrame(step); }; requestAnimationFrame(step); return 'on'; })()`);
    await Bun.sleep(300);
    await ctlOk("click", "[data-view=music]");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    expect(await screenIs("column", 600, 600)).toBe(true);
    const stills = JSON.parse(await evaluate("(window.__recording = false, JSON.stringify(window.__stills))")) as number[];
    // Put away once for it, and nowhere since: by the app's own clock, for the window hears of it later than it is so.
    const { value: loadedAt, movedAtMs: left, at } = await page<number>(`window.ytmusicFake.calls.findLast((call) => call.videoId === "lineasonglg" && call.name === "loadVideoById").atMs`);
    expect(at.x).toBeLessThan(-1000);
    console.log(`MEASURE clip to music ${process.platform}: the page left ${loadedAt - left} ms before the song's load, ${stills.length} frames with the still`);
    expect(left).toBeGreaterThan(0);
    expect(loadedAt).toBeGreaterThanOrEqual(left);
    expect(stills.length).toBeGreaterThan(0);
    expect(stills.filter((ratio) => Math.abs(ratio - 16 / 9) > 0.02)).toEqual([]);
    expect(await until(outOfSight)).toBe(true);
    expect(await lit()).toBe("music");
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("wide", 820, 560)).toBe(true);
    await ctlOk("click", "[data-view=video]");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    await ctlOk("click", "[data-view=music]");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    expect(await screenIs("wide", 820, 560)).toBe(true);
    expect(oneAtATime()).toBe(true);
  }, TEST_LIMIT);

  test("every_piece_goes_to_the_next_form_without_a_jump_even_turned_back_midway", async () => {
    await reset();
    await play("lineaplong1");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await showTheClip();
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    await lyricsGo("under");
    await clipColumnIs();
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-line][data-active=true]'))")) === "true")).toBe(true);

    const pieces = { screen: ".playing", cover: ".cover", title: ".text", progress: ".progress-place", transport: ".transport-place", line: "[data-line][data-active=true]" };
    type Frame = { t: number; moving: boolean; stepping: boolean; line: string | null; window: [number, number]; at: Record<string, [number, number, number, number] | null> };
    /** Where every piece is drawn at each frame, from `clicks` until everything is in its place again. */
    const recorded = async (...clicks: string[]): Promise<Frame[]> => {
      await evaluate(`(() => { const frames = window.__frames = []; window.__recording = true; const pieces = ${JSON.stringify(pieces)};
        const step = () => { if (!window.__recording) return; const at = {};
          for (const name in pieces) { const r = document.querySelector(pieces[name])?.getBoundingClientRect(); at[name] = r ? [r.x, r.y, r.width, r.height] : null; }
          frames.push({ t: performance.now(), moving: !!document.querySelector("[data-form-moving]"), stepping: !!document.querySelector("[data-stepping]"), line: document.querySelector(pieces.line)?.dataset.line ?? null, window: [innerWidth, innerHeight], at });
          requestAnimationFrame(step); };
        requestAnimationFrame(step); return "on"; })()`);
      for (const [i, click] of clicks.entries()) {
        if (i > 0) expect(await until(async () => (await evaluate("String(window.__frames.filter((f) => f.moving).length > 3)")) === "true")).toBe(true);
        await ctlOk("click", click.startsWith("[") ? click : `[data-action=${click}]`);
      }
      expect(await until(async () => (await evaluate("String(window.__frames.some((f) => f.moving) && !window.__frames.at(-1).moving)")) === "true" && (await settled()))).toBe(true);
      await Bun.sleep(100); // a frame or more with the window's own size
      return JSON.parse(await evaluate("(window.__recording = false, JSON.stringify(window.__frames))")) as Frame[];
    };
    /** How far each piece goes from one form to the other, by side: turned back early it covers little of that, at the
     *  speed of the whole. */
    let ways: Record<string, number> = {};
    const goesSmoothly = (name: string, frames: Frame[], looked = Object.keys(pieces)) => {
      const jumps: string[] = [];
      const seen: string[] = [];
      for (const piece of looked) {
        const boxes = frames.map((frame) => frame.at[piece]);
        // Nothing goes and comes back.
        if (boxes.includes(null)) jumps.push(`${piece} is gone in ${boxes.filter((box) => box === null).length} of ${boxes.length} frames`);
        for (const side of [0, 1, 2, 3]) {
          const values = boxes.map((box) => box?.[side] ?? Number.NaN);
          const way = Math.max(ways[piece + side] ?? 0, Math.max(...values) - Math.min(...values));
          ways[piece + side] = way;
          let most = 0;
          for (let i = 1; i < frames.length; i++) {
            // Another line is another place, and the list goes there by its own step.
            if (piece === "line" && (frames[i].line !== frames[i - 1].line || frames[i].stepping || frames[i - 1].stepping)) continue;
            // This reads a frame before or after the piece moves.
            const seconds = Math.max(frames[i].t - frames[i - 1].t, i > 1 ? frames[i - 1].t - frames[i - 2].t : 0) / 1000;
            const step = Math.abs(values[i] - values[i - 1]);
            most = Math.max(most, step);
            if (step > fastest(way, seconds)) jumps.push(`${piece} ${"xywh"[side]} ${Math.round(values[i - 1])} -> ${Math.round(values[i])} in ${Math.round(seconds * 1000)} ms, frame ${i}`);
          }
          if (side < 2) seen.push(`${piece} ${"xy"[side]} ${Math.round(most)}/${Math.round(way)}`);
        }
      }
      // The window holds all of it the whole way.
      const cut = frames.filter(({ window, at }) => at.screen !== null && (at.screen[2] > window[0] + 1 || at.screen[3] > window[1] + 1)).length;
      console.log(`MEASURE form ${name} ${process.platform}: ${frames.filter((f) => f.moving).length} frames; biggest step/way: ${seen.join(", ")}`);
      expect(jumps).toEqual([]);
      expect(cut).toBe(0);
      const { window, at } = frames.at(-1)!;
      expect(at.screen!.map(Math.round)).toEqual([0, 0, ...window]);
    };

    goesSmoothly("one to the clip", await recorded("twoColumns"));
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    expect(await until(inPlace)).toBe(true);
    goesSmoothly("the clip to one", await recorded("oneColumn"));
    await clipColumnIs();
    expect(await until(inPlace)).toBe(true);
    goesSmoothly("turned back midway", await recorded("twoColumns", "oneColumn"));
    // Both forms keep their own size, not the one that held the two on the way.
    await clipColumnIs();
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    expect((await state()).player?.status.status).toBe("playing");
    // And with the lyrics on the clip, whose two lines are not the list's.
    const all = ["screen", "cover", "title", "progress", "transport"];
    await ctlOk("click", "[data-action=oneColumn]");
    await clipColumnIs();
    ways = {};
    goesSmoothly("the lyrics onto the clip", await recorded("lyricsOnVideo"), all);
    await immersiveIs();
    expect(await until(inPlace)).toBe(true);
    goesSmoothly("the clip with its lyrics to two", await recorded("twoColumns"), all);
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    goesSmoothly("and back to it", await recorded("oneColumn"), all);
    await immersiveIs();
    goesSmoothly("the lyrics under it, and on it midway", await recorded("lyricsOnVideo", "lyricsOnVideo"), all);
    await immersiveIs();
    expect((await state()).player?.status.status).toBe("playing");
    expect(sounds()).toHaveLength(1);
    expect(sounds()[0].toMs).toBeNull();

    // Music and Video, in one column: the cover becomes the clip and back, with the window growing under it. (The two
    // recordings of the test have each its own words, so no line goes from one to the other.)
    await reset();
    await add("lineasonglg", "lineaplong1");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    ways = {};
    goesSmoothly("music to video", await recorded("[data-view=video]"), all);
    await immersiveIs();
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    expect(await until(inPlace)).toBe(true);
    goesSmoothly("video to music", await recorded("[data-view=music]"), all);
    expect(await screenIs("column", 600, 600)).toBe(true);
    goesSmoothly("video, and music midway", await recorded("[data-view=video]", "[data-view=music]"), all);
    expect(await screenIs("column", 600, 600)).toBe(true);
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    expect(await until(outOfSight)).toBe(true);
    expect(oneAtATime()).toBe(true);
  }, TEST_LIMIT);

  test("one_column_with_the_clip_hugs_it_and_keeps_a_size_of_its_own", async () => {
    await reset();
    await add("lineasonglg", "lineaplong1");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    if ((await surface()) !== "column") await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    await ctlOk("click", "[data-view=video]");
    await lyricsGo("under");
    await clipColumnIs();
    await ctlOk("click", "[data-view=music]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    const press = (view: "music" | "video") => ctlOk("click", `[data-view=${view}]`);
    // A cover's column narrower than the clip may be grows for it, and is as narrow again after.
    await ctlOk("window", "--drag", "400x560");
    expect(await keeps("lastColumnSize", { width: 400, height: 560 })).toBe(true);
    await press("video");
    const least = await clipColumnIs({ width: 400, height: 560 });
    expect(least.width).toBe(480);
    expect(await until(inPlace)).toBe(true);
    expect((await place())!.box).toMatchObject({ x: 0, width: 480, height: 270 });
    await shot("clip-column-480");
    await press("music");
    expect(await screenIs("column", 400, 560)).toBe(true);
    await press("video");
    await clipColumnIs({ width: 400, height: 560 });
    // A border dragged lower than what hugs the clip and its lyrics, once released; the cover's size is another.
    await ctlOk("window", "--drag", "560x500");
    const hugged = await clipColumnIs({ width: 560, height: 500 });
    expect(await keeps("lastColumnClipSize", hugged)).toBe(true);
    expect(saved("lastColumnSize")).toEqual([400, 560]);
    expect(await until(inPlace)).toBe(true);
    await ctlOk("click", "[data-action=dock]");
    expect(await screenIs("bar", hugged.width, 70)).toBe(true);
    await ctlOk("click", "[data-action=expand]");
    await clipColumnIs({ width: 560, height: 500 });
    await press("music");
    expect(await screenIs("column", 400, 560)).toBe(true);
    await press("video");
    await clipColumnIs({ width: 560, height: 500 });
    // Past the width of one column the border makes it two, and back.
    await ctlOk("window", "--drag", "960x530");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    await ctlOk("window", "--drag", "600x600");
    expect(await keeps("lastColumnClipSize", await clipColumnIs())).toBe(true);
    // As the other tests find it.
    await lyricsGo("on");
    await immersiveIs();
    await press("music");
    expect(await screenIs("column", 400, 560)).toBe(true);
    await ctlOk("window", "--drag", "600x600");
    expect(await keeps("lastColumnSize", { width: 600, height: 600 })).toBe(true);
    expect(await screenIs("column", 600, 600)).toBe(true);
  }, TEST_LIMIT);

  test("a_clip_with_no_lyrics_keeps_its_place_in_one_column_and_a_song_takes_the_cover_back", async () => {
    await reset();
    await play("lineaplong1", "pagenext001", "lineasong01", "lineasong02");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    const words = () => evaluate("document.querySelector('.playing')?.innerText ?? ''");
    await ctlOk("player", "play", "1");
    expect(await playerIs("playing", "pagenext001")).toBe(true);
    await ctlOk("wait", "--state", "not-found", "--timeout", String(HANG));
    const saysNone = () => until(async () => { const now = await words(); return Object.values(STRINGS).some((one) => now.includes(one.noLyrics) || now.includes(one.noLyricsShort)); });
    // Told once on the clip, and for as long as it plays under it.
    expect(await saysNone()).toBe(true);
    await immersiveIs();
    expect(await until(inPlace)).toBe(true);
    await shot("immersive-no-lyrics");
    await lyricsGo("under");
    await clipColumnIs();
    expect([await saysNone(), await until(inPlace)]).toEqual([true, true]);
    await shot("clip-column-no-lyrics");
    await lyricsGo("on");
    await immersiveIs();
    // No clip: the cover's column, at its size, with nothing left where the video was.
    await ctlOk("player", "play", "2");
    expect(await playerIs("playing", "lineasong01")).toBe(true);
    expect(await screenIs("column", 600, 600)).toBe(true);
    expect([await until(outOfSight), await place()]).toEqual([true, null]);
    await ctlOk("player", "play", "1");
    await immersiveIs();
    expect(await until(inPlace)).toBe(true);
    // Nor lyrics: the mini-player, and from it the clip has its room again.
    await ctlOk("player", "play", "3");
    expect(await screenIs("nolyrics", 320, 488)).toBe(true);
    await ctlOk("player", "play", "0");
    await immersiveIs();
    expect(await until(inPlace)).toBe(true);
  }, TEST_LIMIT);

  test("in_one_column_the_lyrics_are_in_the_middle_and_each_row_goes_there_by_itself", async () => {
    await reset();
    await ctlOk("fake", "--title", ROWS_SONG.title, "--artist", ROWS_SONG.artist, "--duration", String(ROWS_SONG.durationMs), "--position", "63000", "--paused");
    await ctlOk("wait", "--state", "found", "--timeout", "10000");
    // The window grows from "nothing playing" to the form it had.
    expect(await until(async () => ((await ctl("window")).output as { width: number }).width > 320 && ["column", "wide"].includes(await surface()) && (await settled()))).toBe(true);
    if ((await surface()) !== "column") await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-line][data-active=true]'))")) === "true")).toBe(true);

    type Row = { x: number; y: number; width: number };
    type Seen = { t: number; moving: boolean; window: number; text: [number, number]; lines: Record<string, Row[]>; bar: [string, number] | null };
    // Every row of text drawn in the lyrics' box now, by line; and where the text's box starts and ends.
    const SEEN = `(() => { const scroller = document.querySelector('[data-lyrics-scroller]'); if (!scroller) return { t: performance.now(), moving: !!document.querySelector('[data-form-moving]'), window: innerWidth, text: [0, 0], lines: {}, bar: null }; const box = scroller.getBoundingClientRect(); const scale = box.width / scroller.offsetWidth; const pad = parseFloat(getComputedStyle(scroller).paddingLeft) * scale; const lines = {};
      for (const line of scroller.querySelectorAll('[data-line]')) { const at = line.getBoundingClientRect(); if (at.bottom < box.top || at.top > box.bottom) continue; const range = document.createRange(); range.selectNodeContents(line); const rows = [];
        for (const r of range.getClientRects()) { if (r.width < 1) continue; const row = rows.find((o) => Math.abs(o.y - r.top) < r.height / 2); if (!row) rows.push({ x: r.left, y: r.top, width: r.width }); else { const right = Math.max(row.x + row.width, r.right); row.x = Math.min(row.x, r.left); row.width = right - row.x; } }
        lines[line.dataset.line] = rows; }
      return { t: performance.now(), moving: !!document.querySelector('[data-form-moving]'), window: innerWidth, text: [box.left + pad, box.right - pad], lines, bar: ((bar, line) => bar && line ? [line.dataset.line, bar.getBoundingClientRect().left] : null)(document.querySelector('.bar-line'), scroller.querySelector('[data-active=true]')) }; })()`;
    const seen = async () => JSON.parse(await evaluate(`JSON.stringify(${SEEN})`)) as Seen;
    /** Where every row is at rest: in the middle of the window, or at its own start. */
    const atRest = (name: string, now: Seen, centred: boolean) => {
      console.log(`MEASURE rows ${process.platform} ${name}: ${JSON.stringify([now.window, now.text.map(Math.round), Object.values(now.lines).map((rows) => rows.map((r) => [Math.round(r.x), Math.round(r.width)]))])}`);
      const rows = Object.values(now.lines).flat();
      expect(rows.length).toBeGreaterThan(3);
      for (const row of rows) {
        const [left, right] = [row.x - now.text[0], now.text[1] - row.x - row.width];
        expect(Math.abs(centred ? row.x + row.width / 2 - now.window / 2 : Math.min(left, right))).toBeLessThanOrEqual(1.5);
      }
    };
    /** How far each row goes from one form to the other: turned back early it covers little of that, at the speed of the whole. */
    const ways: Record<string, number> = {};
    const recorded = async (name: string, ...clicks: string[]) => {
      const [dir, display] = [process.env.LINEA_FORMS_SHOTS, process.env.DISPLAY];
      const film = dir && display ? Bun.spawn(["ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-framerate", "12", "-video_size", "1280x800", "-i", display, "-t", "2.5", join(dir, `centre-${name}-%02d.png`)]) : null;
      await evaluate(`(() => { const seen = window.__seen = []; window.__recording = true; const step = () => { if (!window.__recording) return; seen.push(${SEEN}); requestAnimationFrame(step); }; requestAnimationFrame(step); return "on"; })()`);
      for (const [i, click] of clicks.entries()) {
        if (i > 0) expect(await until(async () => (await evaluate("String(window.__seen.filter((f) => f.moving).length > 6)")) === "true")).toBe(true);
        await ctlOk("click", `[data-action=${click}]`);
      }
      expect(await until(async () => (await evaluate("String(window.__seen.some((f) => f.moving) && !window.__seen.at(-1).moving)")) === "true" && (await settled()))).toBe(true);
      await Bun.sleep(100);
      const frames = JSON.parse(await evaluate("(() => { window.__recording = false; return JSON.stringify(window.__seen); })()")) as Seen[];
      await film?.exited;
      const jumps: string[] = [];
      let [most, furthest] = [0, 0];
      const middle = (row: Row) => row.x + row.width / 2;
      for (const id of new Set(frames.flatMap((frame) => Object.keys(frame.lines)))) {
        for (const row of Array(Math.max(...frames.map((frame) => frame.lines[id]?.length ?? 0))).keys()) {
          const middles = frames.flatMap((frame) => (frame.lines[id]?.[row] ? [middle(frame.lines[id][row])] : []));
          ways[id + row] = Math.max(ways[id + row] ?? 0, Math.max(...middles) - Math.min(...middles));
          furthest = Math.max(furthest, ways[id + row]);
        }
        for (let i = 1; i < frames.length; i++) {
          const [before, now] = [frames[i - 1].lines[id], frames[i].lines[id]];
          if (!before || !now) continue;
          // The rows of a line are the same all the way.
          if (before.length !== now.length) jumps.push(`line ${id}: ${before.length} rows, then ${now.length}, frame ${i}`);
          else
            for (const [row, at] of now.entries()) {
              const seconds = Math.max(frames[i].t - frames[i - 1].t, i > 1 ? frames[i - 1].t - frames[i - 2].t : 0) / 1000;
              const step = Math.abs(middle(at) - middle(before[row]));
              most = Math.max(most, step);
              if (step > fastest(ways[id + row], seconds)) jumps.push(`line ${id} row ${row}: ${Math.round(before[row].x)} -> ${Math.round(at.x)} in ${Math.round(seconds * 1000)} ms, frame ${i}`);
            }
        }
      }
      // The bar's line starts where the current one's first row does, all the way.
      for (const [i, { bar, lines }] of frames.entries()) if (bar && lines[bar[0]]?.length > 0 && Math.abs(bar[1] - lines[bar[0]][0].x) > 2) jumps.push(`the bar's line at ${Math.round(bar[1])}, the row at ${Math.round(lines[bar[0]][0].x)}, frame ${i}`);
      // The last frame of the way and the first at rest: the rows go back to plain text where they were.
      const landing = frames.map((frame) => frame.moving).lastIndexOf(true);
      for (const [id, rows] of Object.entries(frames[landing + 1]?.lines ?? {}))
        for (const [row, at] of rows.entries()) {
          const was = frames[landing].lines[id]?.[row];
          if (was && Math.abs(was.x - at.x) > 2) jumps.push(`line ${id} row ${row} lands ${Math.round(at.x - was.x)} px away`);
        }
      console.log(`MEASURE rows ${process.platform} ${name}: ${frames.filter((f) => f.moving).length} frames, biggest step ${Math.round(most)} px, furthest ${Math.round(furthest)} px`);
      expect(jumps).toEqual([]);
    };

    atRest("one", await seen(), true);
    await shot("centre-one-600");
    await recorded("to-two", "twoColumns");
    expect(await until(async () => (await surface()) === "wide")).toBe(true);
    atRest("two", await seen(), false);
    await shot("centre-two");
    await recorded("to-one", "oneColumn");
    atRest("one again", await seen(), true);
    await recorded("turned-back", "twoColumns", "oneColumn");
    atRest("turned back", await seen(), true);
    // To the bar the current line goes to the bar's, and comes back from it.
    await ctlOk("fake", "--title", ROWS_SONG.title, "--artist", ROWS_SONG.artist, "--duration", String(ROWS_SONG.durationMs), "--position", "59000", "--paused");
    expect(await until(async () => (await evaluate("document.querySelector('[data-line][data-active=true]')?.textContent.trim() ?? ''")).startsWith("the words"))).toBe(true);
    // Once the list has gone to it.
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-lyrics-scroller]:is([data-stepping], [data-moving])'))")) === "false")).toBe(true);
    await recorded("to-the-bar", "dock");
    await recorded("from-the-bar", "expand");
    expect(await screenIs("column", 600, 600)).toBe(true);
    // To the bar while the list still goes to its new line: the bar's line is over that one all the way, on a machine
    // whose every frame is late too. Read after every piece has its place of the frame.
    // How many of its frames fall while the list rolls is the machine's: it goes there again until there are enough.
    for (const [busyMs, enough] of [[0, 4], [60, 2]]) {
      type Frame = { rolls: boolean; line: string; apart: number };
      const rolling: Frame[] = [];
      const rolls = () => rolling.filter((frame) => frame.rolls).length;
      let entrances = 0;
      for (; entrances < 6 && rolls() < enough; entrances++) {
        if ((await surface()) === "bar") await ctlOk("click", "[data-action=expand]");
        expect(await screenIs("column", 600, 600)).toBe(true);
        await ctlOk("fake", "--title", ROWS_SONG.title, "--artist", ROWS_SONG.artist, "--duration", String(ROWS_SONG.durationMs), "--position", "55000", "--playing");
        // The click is the page's own, as `linea-ctl click` makes it: from outside it would not fall in a frame of the roll.
        await evaluate(`(() => { const seen = window.__rolling = []; let clicked = false, moved = false; const from = performance.now(); const step = () => {
          const [list, bar, line, dock] = ['[data-lyrics-scroller]', '.bar-line', '[data-line][data-active=true]', '[data-action=dock]'].map((at) => document.querySelector(at));
          const rolls = !!document.querySelector('[data-stepping]');
          const moving = !!document.querySelector('[data-form-moving]');
          moved ||= clicked && moving;
          if (clicked) for (const until = performance.now() + ${busyMs}; performance.now() < until; );
          if (!clicked && rolls && performance.now() - from > 1000) { clicked = true; dock.click(); }
          if (clicked && bar && line && list && getComputedStyle(list).visibility !== 'hidden') seen.push({ rolls, line: line.dataset.line, apart: bar.getBoundingClientRect().top - line.getBoundingClientRect().top });
          if (!moved || moving) next(); else window.__rolled = true; }; const next = () => requestAnimationFrame(() => setTimeout(step)); window.__rolled = false; next(); return 'on'; })()`);
        expect(await until(async () => (await evaluate("String(window.__rolled)")) === "true")).toBe(true);
        rolling.push(...(JSON.parse(await evaluate("JSON.stringify(window.__rolling)")) as Frame[]));
      }
      const furthest = Math.max(...rolling.map(({ apart }) => Math.abs(apart)));
      console.log(`MEASURE bar over a rolling list ${process.platform} ${busyMs} ms busy: ${entrances} entrances, ${rolling.length} frames, ${rolls()} of them rolling, at most ${furthest.toFixed(1)} px apart; ${JSON.stringify(rolling.map(({ apart }) => Math.round(apart)))}`);
      expect(rolls()).toBeGreaterThanOrEqual(enough);
      expect(furthest).toBeLessThan(6);
    }
    // The bar once it is there: the size it takes at its way's end is its own.
    expect(await screenIs("bar", 600, 70)).toBe(true);
    // A line longer than the bar's place ends in the row under it, both from the right for Arabic: its first word is there.
    const inBar = async () => JSON.parse(await evaluate(`JSON.stringify((() => { const bar = document.querySelector('.bar-line'); const text = [...bar.childNodes].find((node) => node.nodeType === 3 && node.data.trim() !== ''); const from = text.data.search(/\\S/); const range = document.createRange(); range.setStart(text, from); range.setEnd(text, from + 1); const [first, box] = [range.getBoundingClientRect(), bar.getBoundingClientRect()]; const end = document.querySelector('[data-bar-row=end]'); return { text: text.data.trim().slice(0, 5), cut: bar.scrollWidth > bar.clientWidth, whole: end === null ? null : bar.textContent.trim() + ' ' + end.textContent.trim(), first: [first.left - box.left, box.right - first.right], box: box.width }; })())`)) as { text: string; cut: boolean; whole: string | null; first: [number, number]; box: number };
    const arabic = ROWS_SONG.lrc.split("\n").findIndex((line) => /[\u0600-\u06ff]/.test(line));
    const atMs = (([, m, s]) => (Number(m) * 60 + Number(s)) * 1000)(/\[(\d+):([\d.]+)\]/.exec(ROWS_SONG.lrc.split("\n")[arabic])!);
    await ctlOk("fake", "--title", ROWS_SONG.title, "--artist", ROWS_SONG.artist, "--duration", String(ROWS_SONG.durationMs), "--position", String(atMs + 300), "--paused");
    await ctlOk("window", "--size", "380x70");
    // Laid out for it: the window's own width comes to the page before the bar is.
    let there = ["", ""];
    await until(async () => {
      there = [await evaluate("document.querySelector('[data-player-size]')?.dataset.playerSize ?? ''"), (await inBar()).text];
      return there[0] === "380x70" && /[\u0600-\u06ff]/.test(there[1]);
    });
    expect(there).toEqual(["380x70", expect.stringMatching(/[\u0600-\u06ff]/)]);
    const long = await inBar();
    console.log(`MEASURE arabic in the bar ${process.platform}: ${JSON.stringify(long)}`);
    await shot("bar-arabic");
    expect(long.cut).toBe(false);
    expect(long.whole).toBe(ROWS_SONG.lrc.split("\n")[arabic].replace(/^\[[^\]]*\]\s*/, "").trim());
    expect(long.first[1]).toBeGreaterThanOrEqual(-0.5);
    expect(long.first[0]).toBeGreaterThan(0);
    await ctlOk("window", "--size", "600x70");
    await ctlOk("click", "[data-action=expand]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    // The line that starts at the right goes to the bar's left with its row, from one column and from two.
    await recorded("arabic-to-the-bar", "dock");
    await recorded("arabic-from-the-bar", "expand");
    await recorded("arabic-to-two", "twoColumns");
    await recorded("arabic-two-to-the-bar", "dock");
    await recorded("arabic-two-from-the-bar", "expand");
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    for (const width of [320, 380, 639]) {
      await ctlOk("window", "--size", `${width}x600`);
      expect(await windowIs(width, 600)).toBe(true);
      expect(await until(async () => (await evaluate("document.querySelector('[data-player-size]')?.dataset.playerSize ?? ''")) === `${width}x600` && (await settled()))).toBe(true);
      atRest(`one at ${width}`, await seen(), true);
      await shot(`centre-one-${width}`);
    }
    await ctlOk("window", "--size", "600x600");
    await ctlOk("fake", "--clear");
  }, TEST_LIMIT);

  test("the_current_line_is_one_on_the_way_to_the_bar_and_to_the_clip_and_back", async () => {
    await reset();
    await play("lineasonglg");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-line][data-active=true]'))")) === "true")).toBe(true);
    // Every two of the list's line, the bar's and the clip's that are seen, one over the other: where the ink of each is at every frame both are seen, with another
    // line that begins on the way, which the list slides to and which is not as wide: in the middle it starts elsewhere. On the clip
    // it wraps by its own width: one that does not wrap alike is never seen twice, and beside the clip none is, nor over it.
    const numberOf = (line: string) => Number(/line\s*(\d+)/.exec(line)?.[1]);
    /** The way by `click`; how many lines were the current one on it, and whether one of the clip's was seen turning into the other.
     *  `soon`: asked for as a line has just begun, with that one still rising into its place and the one before it leaving.
     *  `earlyMs`: how long before the next line begins it is asked for, otherwise. */
    const way = async (click: string, to: string, soon = false, earlyMs = 450) => {
      const from = await surface();
      await evaluate(`(() => { const [both, twice, lines] = [window.__both = [], window.__twice = [], window.__lines = []]; window.__recording = true;
        const at = (el) => { const range = document.createRange(); range.selectNodeContents(el); const { left, right, top } = range.getBoundingClientRect(); return [left, right, top]; };
        const says = () => [["the list", document.querySelector("[data-line][data-active=true]")], ["the clip", [...document.querySelectorAll("[data-caption=current]")].at(-1)], ["the bar", document.querySelector(".bar-line")]].find(([, el]) => el) ?? ["nobody", null];
        const line = () => says()[1]?.textContent.trim();
        const seen = (el, place) => el && Number(getComputedStyle(place).opacity) > 0.05 ? el : null;
        const [first, everyMs] = [line(), 2000];
        let pressed = false;
        const began = performance.now();
        const step = () => { if (!window.__recording) return;
          if (!pressed && line() !== first) { pressed = true; setTimeout(() => { window.__asked = performance.now() - began; document.querySelector("[data-action=${click}]").click(); }, ${soon ? 0 : `everyMs - ${earlyMs}`});
            // As on a slow machine, where they are not over by the way's first frame.
            if (${soon}) for (const one of document.querySelectorAll(".caption .line")) for (const animation of one.getAnimations()) animation.playbackRate = 0.1; }
          const list = seen(document.querySelector("[data-line][data-active=true] > .row"), document.querySelector(".lyrics"));
          const bar = seen(document.querySelector(".bar-line"), document.querySelector(".bar-line"));
          const captions = document.querySelectorAll("[data-caption=current]");
          const clip = seen(captions[captions.length - 1], document.querySelector(".caption-place"));
          const place = document.querySelector(".cover").getBoundingClientRect();
          const nexts = document.querySelectorAll("[data-caption=next]");
          if (document.querySelector("[data-form-moving]") && clip && list && [...nexts].some((one) => Number(getComputedStyle(one).opacity) * Number(getComputedStyle(one.parentElement).opacity) > 0.1)) twice.push(["the next line", nexts[0].textContent.trim(), line()]);
          if (document.querySelector("[data-form-moving]") && clip) {
            const drawn = [...captions].map((one) => getComputedStyle(one.closest(".line")));
            if (drawn.slice(0, -1).some(({ opacity }) => Number(opacity) > 0.05)) twice.push(["the line before", captions[0].textContent.trim(), line()]);
            if (drawn.at(-1).transform !== "none") twice.push(["still rising", line(), drawn.at(-1).transform]);
          }
          if (document.querySelector("[data-form-moving]")) {
            const now = line() || "none";
            if (lines.at(-1)?.line !== now) lines.push({ line: now, by: says()[0], ms: Math.round(performance.now() - began) });
            lines.at(-1).until = Math.round(performance.now() - began);
          }
          // Beside the clip: faint first letters are all that may be over its edge.
          if (document.querySelector("[data-form-moving]") && ${[from, to].includes("youtube")} && list) {
            const row = list.getBoundingClientRect();
            const [seenBy, deep] = [Number(getComputedStyle(document.querySelector(".lyrics")).opacity), Math.min(place.right - row.left, place.bottom - row.top)];
            if (deep * seenBy > 8) twice.push(["over the clip", line(), seenBy, deep]);
          }
          if (document.querySelector("[data-form-moving]") && clip && (list || bar)) {
            const rows = (el) => { const range = document.createRange(); range.selectNodeContents(el); return range.getClientRects(); };
            const other = list ?? bar;
            const [one, two] = [rows(other), rows(clip)];
            const whole = other.textContent.trim() === clip.textContent.trim() && one.length === 1 && two.length === 1;
            const by = (row) => [row.left, row.right, row.top + row.height / 2];
            if (whole) both.push({ line: line(), ms: performance.now() - began, whole, at: [...by(one[0]), ...by(two[0])] });
            else twice.push([list ? "the list's" : "the bar's", line(), other.textContent.trim()]);
          } else if (document.querySelector("[data-form-moving]") && list && bar) {
            // The right ends are the same only with the whole line in one row.
            const [row, all] = [list.textContent.trim(), bar.textContent.trim()];
            if (row !== "" && all.startsWith(row)) both.push({ line: line(), ms: performance.now() - began, at: [...at(list), ...at(bar)].with(4, row === all ? at(bar)[1] : at(list)[1]) });
          }
          // Asked for after the way's own step has asked for its: this one reads what that one leaves to be drawn.
          setTimeout(() => requestAnimationFrame(step)); };
        requestAnimationFrame(step); return "on"; })()`);
      expect(await until(async () => (await surface()) === to && (await settled()))).toBe(true);
      const both = JSON.parse(await evaluate("(window.__recording = false, JSON.stringify(window.__both))")) as { line: string; ms: number; whole?: boolean; at: number[] }[];
      expect(JSON.parse(await evaluate("JSON.stringify(window.__twice)"))).toEqual([]);
      const apart = both.map(({ at: [left, right, top, barLeft, barRight, barTop] }) => [barLeft - left, barRight - right, barTop - top]);
      const most = Math.max(0, ...apart.flat().map(Math.abs));
      console.log(`MEASURE the line by ${click} ${process.platform} to ${to}: at most ${most.toFixed(1)} px apart in ${both.length} frames (left/right/top: ${apart.map((by) => by.map((d) => d.toFixed(1)).join("/")).join(" ")})`);
      expect(most).toBeLessThan(2);
      const onClip = [from, to].includes("immersive");
      // Each once, in the song's order, and never a frame with none: a line that comes back, or a gap between two, is told here.
      const said = JSON.parse(await evaluate("JSON.stringify(window.__lines)")) as { line: string; by: string; ms: number; until: number }[];
      const inOrder = said.every(({ line }, i) => numberOf(line) > 0 && (i === 0 || numberOf(line) === numberOf(said[i - 1].line) + 1));
      expect(inOrder ? [] : said.map(({ line, by, ms, until }) => `${ms}-${until} ms, ${by}: ${line}`)).toEqual([]);
      const asked = Number(await evaluate("String(window.__asked)"));
      const [begins, ends] = onClip ? [said[0]?.ms, said.at(-1)?.until] : [both[0]?.ms, both.at(-1)?.ms];
      return {
        lines: onClip ? said.length : new Set(both.map(({ line }) => line)).size,
        turned: !onClip || both.some((by) => by.whole),
        // How long after it is asked for is the middle of what is counted; none, when none was.
        middleMs: begins === undefined || ends === undefined ? null : (begins + ends) / 2 - asked,
      };
    };
    /** `apart`: no line goes from one to the other. */
    const thereAndBack = async (there: readonly [string, string], back: readonly [string, string], apart = false) => {
      // There and back again until each has had two, each way asked for so that the next line begins in the middle of the one before it,
      // as this machine drew that: a slow one begins it later than the line, and a quick one has it over by then.
      // And on the clip some of the lines wrap as elsewhere, and others do not.
      type Had = { lines: number; turned: boolean; earlyMs: number };
      const none: Had = { lines: 0, turned: apart, earlyMs: 450 };
      const again = async (had: Had, [click, to]: readonly [string, string]): Promise<Had> => {
        const { lines, turned, middleMs } = await way(click, to, false, had.earlyMs);
        return { lines: Math.max(had.lines, lines), turned: had.turned || turned, earlyMs: Math.round(Math.min(1_900, Math.max(100, middleMs ?? had.earlyMs + 200))) };
      };
      let [went, came] = [none, none];
      for (let tries = 0; tries < 6 && !(Math.min(went.lines, came.lines) >= 2 && went.turned && came.turned); tries++) {
        went = await again(went, there);
        came = await again(came, back);
        console.log(`MEASURE lines on the way ${process.platform} ${there[1]} and ${back[1]}, try ${tries + 1}: ${went.lines} and ${came.lines}, the middle ${went.earlyMs} and ${came.earlyMs} ms after it is asked for`);
      }
      // Never fewer than two, and a way of over 2 s has a third in it. On GitHub's Linux the one to the lyrics under the clip takes 2 s.
      expect([went, came].map(({ lines, turned }) => ({ lines: Math.min(lines, 2), turned }))).toEqual([{ lines: 2, turned: true }, { lines: 2, turned: true }]);
    };
    for (const [form, to, wrapped] of [["oneColumn", "column"], ["twoColumns", "wide"], ["twoColumns", "wide", true], ["oneColumn", "column", true]] as const) {
      // In more rows or fewer than the one before, a line rests elsewhere in the list.
      if (wrapped) {
        await reset();
        await elsewhere("Linea wrapped song", 120);
      }
      if ((await surface()) !== to) await ctlOk("click", `[data-action=${form}]`);
      expect(await until(async () => (await surface()) === to && (await settled()))).toBe(true);
      await thereAndBack(["dock", "bar"], ["expand", to]);
    }
    // The clip in one column: its lines to the bar, and to the lyrics under it.
    await reset();
    await play("lineaplong1");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await showTheClip();
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await until(async () => (await surface()) === "immersive" && (await settled()))).toBe(true);
    for (const [there, to, back] of [["dock", "bar", "expand"], ["lyricsOnVideo", "clipColumn", "lyricsOnVideo"], ["twoColumns", "youtube", "oneColumn"]] as const) {
      await way(there, to, true);
      await way(back, "immersive", true);
    }
    await thereAndBack(["dock", "bar"], ["expand", "immersive"]);
    await thereAndBack(["lyricsOnVideo", "clipColumn"], ["lyricsOnVideo", "immersive"]);
    await thereAndBack(["twoColumns", "youtube"], ["oneColumn", "immersive"], true);
  }, 2 * TEST_LIMIT);

  test("the_bar_left_with_nothing_playing_says_so_and_opens_again", async () => {
    await reset();
    await play("lineaplay01");
    await showTheClip();
    await ctlOk("click", "[data-action=dock]");
    expect(await until(async () => (await surface()) === "bar" && (await settled()))).toBe(true);
    await ctlOk("player", "clear");
    await ctlOk("player", "leave");
    const says = () => evaluate("document.querySelector('.playing')?.innerText.trim() ?? ''");
    expect(await until(async () => Object.values(STRINGS).map((words) => words.nothingPlaying).includes(await says()))).toBe(true);
    expect(await surface()).toBe("bar");
    await ctlOk("click", "[data-action=expand]");
    // The mini-player of nothing playing, with its search, its queue and the way Home.
    expect(await until(async () => (await surface()) === "idle")).toBe(true);
    const buttons = await evaluate("JSON.stringify(['[data-player-tab=search]', '[data-player-tab=queue]', '[data-action=home]'].map((at) => !!document.querySelector(at)))");
    expect(JSON.parse(buttons)).toEqual([true, true, true]);
    await play("lineaplay01");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
  }, TEST_LIMIT);

  test("the_window_follows_the_clip_when_the_next_song_has_none", async () => {
    await reset();
    const song = PAGE_CATALOG.videos.find((video) => video.kind === "song" && !video.bad)!.videoId;
    await play("lineaplay01", song);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await showTheClip();
    await ctlOk("action", "next");
    expect(await playerIs("playing", song)).toBe(true);
    expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
    // The choice stays for the next one that has a clip.
    await ctlOk("action", "previous");
    expect(await until(async () => (await state()).nowPlaying?.videoId === "lineaplay01" || (await ctl("action", "previous")).code !== 0)).toBe(true);
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    // In one column too: the cover, at the size of its own.
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    await ctlOk("action", "next");
    expect(await playerIs("playing", song)).toBe(true);
    expect(await screenIs("column", 600, 600)).toBe(true);
    await ctlOk("action", "previous");
    expect(await until(async () => (await state()).nowPlaying?.videoId === "lineaplay01" || (await ctl("action", "previous")).code !== 0)).toBe(true);
    await immersiveIs();
  }, TEST_LIMIT);
  afterAll(() => {
    lyrics?.stop();
    youtube?.stop();
    ytmusic?.stop();
  });

  test("a_song_found_in_the_search_plays_in_the_videos_place", async () => {
    await reset();
    expect(await until(async () => (await surface()) === "idle")).toBe(true);
    await ctlOk("click", "[data-player-tab=search]");
    if (!(await until(async () => (await evaluate("String(!!document.querySelector('[data-search-input]'))")) === "true"))) {
      throw new Error(`no search: ${JSON.stringify([await state(), await evaluate("document.getElementById('linea')?.outerHTML.slice(0, 1500)")])}`);
    }
    await evaluate("(() => { const input = document.querySelector('[data-search-input]'); input.value = 'linea player one'; input.dispatchEvent(new Event('input', { bubbles: true })); return 'typed'; })()");
    await ctlOk("click", "[data-action=search]");
    expect(await until(async () => (await evaluate("String(document.querySelectorAll('[data-result-index]').length)")) === "1")).toBe(true);
    await ctlOk("click", '[data-result-index="0"] [data-action=resultPlay]');
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    // The search gives its place back to the lyrics.
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-search-input]'))")) === "false")).toBe(true);
    await showTheClip();
    // The page is where Linea's screen keeps the video, showing nothing but it; the lyrics go on beside it.
    expect(await until(inPlace)).toBe(true);
    // (`online`: not what a NetworkManager that manages nothing says, `ytmusic/native.rs`.)
    expect((await page("window.__linea.snapshot()")).value).toMatchObject({ only: true, online: true });
    expect((await place())!.cover).toBe(false);
    expect(await until(async () => ((await state()).activeLine ?? -1) >= 1)).toBe(true);
    expect(await evaluate("String(document.querySelectorAll('iframe').length)")).toBe("0");
    // YouTube Music refuses WKWebView's own ("not optimized for your browser").
    if (process.platform === "darwin") expect((await page<string>("navigator.userAgent")).value).toMatch(/^Mozilla\/5\.0 \(Macintosh; Intel Mac OS X 10_15_7\) AppleWebKit\/605\.1\.15 \(KHTML, like Gecko\) Version\/[\d.]+ Safari\/605\.1\.15$/);
    const { control } = await state();
    expect(control).toMatchObject({ openedUrls: [], windows: 1 });
    expect(sounds().map((sound) => sound.videoId)).toEqual(["lineaplay01"]);
  }, TEST_LIMIT);

  test("nothing_of_linea_answers_the_page", async () => {
    await reset();
    await play("lineaplay01");
    expect(await playerIs("playing")).toBe(true);
    await page(`(window.__asked = null, window.__TAURI_INTERNALS__ ? window.__TAURI_INTERNALS__.invoke('player_queue', { op: { op: 'clear' } }).then(() => { window.__asked = 'answered'; }, () => { window.__asked = 'refused'; }) : (window.__asked = 'refused'), 1)`);
    expect(await until(async () => (await page<string | null>("window.__asked")).value !== null)).toBe(true);
    expect((await page<string>("window.__asked")).value).toBe("refused");
    expect((await state()).player?.queue).toHaveLength(1);
  }, TEST_LIMIT);

  test("another_song_takes_over_with_no_sound_of_the_one_before", async () => {
    await reset();
    await play("lineaplay01", "lineaplay02");
    await showTheClip();
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await ctlOk("action", "next");
    expect(await playerIs("playing", "lineaplay02")).toBe(true);
    expect(await until(inPlace)).toBe(true);
    // Back and forth at once: the last one asked for is the one that plays.
    for (const index of ["0", "1", "0"]) await ctlOk("player", "play", index);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await Bun.sleep(2_000);
    expect((await state()).nowPlaying?.videoId).toBe("lineaplay01");
    expect(sounds().at(-1)).toMatchObject({ videoId: "lineaplay01", toMs: null });
    expect(oneAtATime()).toBe(true);
  }, TEST_LIMIT);

  test("the_next_song_is_ready_before_its_turn_and_asked_for_ahead_once", async () => {
    await reset();
    // Another one first: loaded again, the same song has its next one asked for already, by whatever test played the two.
    await play("lineasonglg");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    await ctlOk("player", "clear");
    const from = (await page<number>("window.ytmusicFake.calls.length")).value;
    /** What the page's player was asked for since then: the songs ahead, and the loads. */
    const asked = async (name: string) =>
      (await page<string[]>(`window.ytmusicFake.calls.slice(${from}).filter((c) => c.name === "${name}").map((c) => c.videoId)`)).value;
    const AHEAD = "preloadVideoByPlayerVars";
    await play("lineaplay01", "lineaplay02", "lineasong01", "lineasong02", "lineasonglg");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect(await until(async () => (await asked(AHEAD)).includes("lineaplay02"))).toBe(true);
    // Its natural end: the next one follows, and what was heard is the two of them, whole.
    await ctlOk("action", "seek", "17000");
    expect(await playerIs("playing", "lineaplay02")).toBe(true);
    const [first, second] = sounds().slice(-2);
    expect([first.videoId, second.videoId]).toEqual(["lineaplay01", "lineaplay02"]);
    console.log(`MEASURE change ${process.platform}: ${second.fromMs - first.toMs!} ms from the end of a song to the next one's sound`);
    expect(await asked(AHEAD)).toEqual(["lineaplay02"]);
    // From song to song with no stop: the last one plays, and none of the ones in between was asked for ahead.
    expect(await until(async () => (await asked(AHEAD)).length === 2)).toBe(true);
    for (let i = 0; i < 3; i++) await ctlOk("action", "next");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    await Bun.sleep(2_000);
    expect(sounds().at(-1)).toMatchObject({ videoId: "lineasonglg", toMs: null });
    expect(oneAtATime()).toBe(true);
    expect(await asked(AHEAD)).toEqual(["lineaplay02", "lineasong01"]);
    expect((await asked("loadVideoById")).at(-1)).toBe("lineasonglg");
  }, TEST_LIMIT);

  test("pause_and_seek_and_play_again", async () => {
    await reset();
    await play("lineaplay01");
    await showTheClip();
    expect(await playerIs("playing")).toBe(true);
    expect(await until(inPlace)).toBe(true);
    await ctlOk("action", "pause");
    expect(await playerIs("paused")).toBe(true);
    expect(sounds().at(-1)!.toMs).not.toBeNull();
    const still = (await state()).positionMs!;
    await Bun.sleep(1_500);
    expect((await state()).positionMs).toBe(still);
    expect(await inPlace()).toBe(true); // the paused video stays
    await ctlOk("action", "seek", "12000");
    expect(await until(async () => Math.abs(((await state()).positionMs ?? 0) - 12_000) < 300)).toBe(true);
    await ctlOk("action", "play");
    expect(await playerIs("playing")).toBe(true);
    expect(await until(async () => ((await state()).positionMs ?? 0) > 13_000)).toBe(true);
    expect((await state()).positionMs!).toBeLessThan(16_000);
  }, TEST_LIMIT);

  // As the last song is when Linea opens, or one paused before it came: the player's own seek would play it.
  test("a_seek_in_a_song_that_never_played_leaves_it_paused_there_and_a_play_goes_from_it", async () => {
    await reset();
    await play("lineaplong1");
    await ctlOk("action", "pause");
    expect(await playerIs("paused", "lineaplong1")).toBe(true);
    const from = (await page<number>("window.ytmusicFake.sounds.length")).value;
    await ctlOk("action", "seek", "34500");
    expect((await state()).positionMs).toBe(34_500);
    await Bun.sleep(1_500);
    expect((await page<number>("window.ytmusicFake.sounds.length")).value).toBe(from);
    const still = await state();
    expect([still.player?.status.status, still.positionMs]).toEqual(["paused", 34_500]);
    await ctlOk("action", "play");
    expect(await playerIs("playing")).toBe(true);
    expect(await until(async () => ((await state()).positionMs ?? 0) > 35_000)).toBe(true);
    expect((await state()).positionMs!).toBeLessThan(38_000);
  }, TEST_LIMIT);

  // Pressed in the clip, a webview of its own, or in Linea's: the same three keys do the same, in every form.
  test("the_windows_keys_work_with_the_focus_in_the_page_and_in_every_form_but_an_ad_has_its_own", async () => {
    const F = process.platform === "darwin" ? "{ key: 'f', code: 'KeyF', metaKey: true }" : "{ key: 'f', code: 'KeyF', ctrlKey: true }";
    const pressed = (init: string, on: string) => `(${on}.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...${init} })), '')`;
    const inPage = (init: string) => page(pressed(init, "document.body"));
    const inLinea = (init: string) => evaluate(pressed(init, "(document.activeElement ?? document.body)"));
    const typing = async () => (await evaluate("String(document.activeElement?.matches('[data-search-input]') ?? false)")) === "true";
    const search = async () => (await evaluate("String(!!document.querySelector('[data-search-input]'))")) === "true";
    await reset();
    await play("lineaplong1");
    await showTheClip();
    expect(await playerIs("playing")).toBe(true);
    for (const press of [inPage, inLinea]) {
      await press("{ key: ' ' }");
      expect(await playerIs("paused")).toBe(true);
      await press("{ key: ' ' }");
      expect(await playerIs("playing")).toBe(true);
      await press(F);
      expect(await until(typing)).toBe(true);
      await press("{ key: 'Escape' }");
      expect(await until(async () => !(await search()))).toBe(true);
    }
    // In one column Linea's controls are over the clip, and its page has the presses there; the keyboard may be in either.
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    expect(await until(inPlace)).toBe(true);
    await evaluate("(document.activeElement?.blur(), '')");
    for (const press of [inPage, inLinea]) {
      await press("{ key: ' ' }");
      expect(await playerIs("paused")).toBe(true);
      await press("{ key: ' ' }");
      expect(await playerIs("playing")).toBe(true);
      await press(F);
      expect(await until(typing)).toBe(true);
      await press("{ key: 'Escape' }");
      expect(await until(async () => !(await search()))).toBe(true);
    }
    await inLinea(F);
    expect(await until(typing)).toBe(true);
    await inLinea("{ key: ' ' }"); // a letter there
    await Bun.sleep(QUIET_KEY_MS);
    expect((await state()).player?.status.status).toBe("playing");
    await inLinea("{ key: 'Escape' }");
    expect(await until(async () => !(await search()))).toBe(true);
    // The bar has no room for a search: it opens to the form that has.
    await ctlOk("click", "[data-action=dock]");
    expect(await until(async () => (await surface()) === "bar" && (await settled()))).toBe(true);
    await evaluate("(document.activeElement?.blur(), '')");
    await inLinea("{ key: ' ' }");
    expect(await playerIs("paused")).toBe(true);
    await inLinea(F);
    expect(await until(async () => (await surface()) === "immersive" && (await typing()))).toBe(true);
    await inLinea("{ key: 'Escape' }");
    expect(await until(async () => !(await search()))).toBe(true);

    await reset();
    await play("lineaadlong");
    await showTheClip();
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs({ panel: false });
    expect(await until(async () => sounds().some((sound) => sound.ad && sound.toMs === null))).toBe(true);
    expect(await until(inPlace)).toBe(true);
    const left = "(() => { const event = new KeyboardEvent('keydown', { key: ' ', bubbles: true, cancelable: true }); document.body.dispatchEvent(event); return event.defaultPrevented; })()";
    expect((await page<boolean>(left)).value).toBe(false);
    await inPage(F);
    await Bun.sleep(QUIET_KEY_MS);
    expect([await search(), sounds().some((sound) => sound.ad && sound.toMs === null)]).toEqual([false, true]);
  }, TEST_LIMIT);

  test("a_screen_that_comes_after_the_video_knows_it_is_there", async () => {
    await reset();
    await play("lineaplay01");
    await showTheClip();
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect(await until(inPlace)).toBe(true);
    const covered = () => evaluate("String(document.querySelector('[data-yt-place]')?.classList.contains('frame__cover') ?? 'no place')");
    expect(await covered()).toBe("false");
    await evaluate("(window.__old = true, setTimeout(() => location.reload(), 0), '')");
    expect(await until(async () => (await evaluate("String(window.__old)")) === "undefined" && (await place()) !== null)).toBe(true);
    await preferMotion(evaluate, "full"); // it went with the page
    expect(await until(async () => (await covered()) === "false")).toBe(true);
    expect(await inPlace()).toBe(true);
    expect(sounds()).toHaveLength(1);
  }, TEST_LIMIT);

  test("the_video_goes_where_the_window_keeps_it_bigger_and_smaller", async () => {
    await reset();
    await play("lineaplay01");
    await showTheClip();
    expect(await until(inPlace)).toBe(true);
    for (const size of ["1180x640", "820x450", "700x720"]) {
      await ctlOk("window", "--size", size);
      expect(await until(async () => (await evaluate("innerWidth + 'x' + innerHeight")) === size)).toBe(true);
      expect(await until(inPlace)).toBe(true);
      // The page is born over the window's border, which has to stay where the pointer meets it.
      if (process.platform === "win32") expect((await ctl("window")).output).toMatchObject({ border: true });
    }
    expect((await state()).player?.status.status).toBe("playing");
  }, TEST_LIMIT);

  test("the_window_hugs_the_content_once_a_dragged_border_is_released_with_the_page_in_it", async () => {
    await reset();
    await play("lineaplay01");
    await showTheClip();
    expect(await until(inPlace)).toBe(true);
    await ctlOk("window", "--drag", "1100x700");
    const hugged = async () => {
      const now = (await ctl("window")).output as { width: number; height: number };
      const file = join(process.env.LINEA_CONFIG_DIR!, "settings.json");
      const kept = existsSync(file) ? (JSON.parse(readFileSync(file, "utf8")).lastPlayerSize as [number, number] | null) : null;
      return now.height === besideHeight(now.width) && kept?.[0] === now.width && kept[1] === now.height;
    };
    expect(await until(hugged)).toBe(true);
    expect(await until(inPlace)).toBe(true);
    await ctlOk("window", "--drag", "960x700");
    expect(await until(hugged)).toBe(true);
    expect(await until(inPlace)).toBe(true);
  }, TEST_LIMIT);

  test.if(process.env.LINEA_BACKGROUND !== "1")("minimized_it_plays_on_and_goes_to_the_next_song", async () => {
    await reset();
    await play("lineaplay01", "lineaplay02");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    const minimized = async () => ((await ctl("window")).output as { minimized: boolean }).minimized;
    const form = await surface();
    await ctlOk("window", "--minimize");
    // KNOWN GAP: Xvfb has no window manager to minimize it. There, only that it plays on.
    if (process.platform !== "linux") expect(await until(minimized, 5_000)).toBe(true);
    const [from, at] = [(await state()).positionMs!, Date.now()];
    await Bun.sleep(8_000);
    expect(Math.abs((await state()).positionMs! - from - (Date.now() - at))).toBeLessThan(1_000);
    if (!(await playerIs("playing", "lineaplay02"))) throw new Error(JSON.stringify([await state(), sounds(), await page("[document.hidden, window.__linea.snapshot()]")]));
    expect(oneAtATime()).toBe(true);
    expect(sounds().map((sound) => sound.videoId)).toEqual(["lineaplay01", "lineaplay02"]);
    const [first] = sounds();
    expect(first.toMs! - first.fromMs).toBeGreaterThan(19_000);
    // On Windows a minimized window has a stub's size: it keeps the form it had, to come back in it at once.
    console.log(`MEASURE minimized ${process.platform}: the page has ${await evaluate("innerWidth + ' x ' + innerHeight")}`);
    expect(await surface()).toBe(form);
    await ctlOk("window", "--show");
  }, TEST_LIMIT);

  test("an_ad_is_seen_whole_and_moves_no_line", async () => {
    await reset();
    await play("lineaadbef1");
    await showTheClip();
    expect(await until(async () => sounds().some((sound) => sound.ad))).toBe(true);
    expect(await until(inPlace, 3_000)).toBe(true);
    const during = await state();
    expect(during.positionMs ?? 0).toBeLessThan(500);
    expect(during.activeLine).toBeNull();
    // By the mark the system readers of macOS and Windows know the session for Linea's own, whoever's name it has.
    const artist = async () => (await page<string>("navigator.mediaSession.metadata.artist")).value;
    expect(await artist()).toBe(`Linea advertiser${OWN_MARK}`);
    expect(await until(async () => sounds().some((sound) => !sound.ad))).toBe(true);
    expect(await until(async () => (await artist()) === `Linea E2E${OWN_MARK}`, 2_000)).toBe(true);
    const [ad, song] = sounds();
    expect(ad.ad && !song.ad).toBe(true);
    expect(ad.toMs! - ad.fromMs).toBeGreaterThan(4_800);
    expect(await until(async () => ((await state()).activeLine ?? -1) >= 0)).toBe(true);
  }, TEST_LIMIT);

  test("an_ad_is_seen_in_every_form_and_the_bar_says_it", async () => {
    await reset();
    await play("lineaplong1", "lineaadlong", "lineaplong1");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    await lyricsGo("under");
    await clipColumnIs();
    type Seen = { place: Box | null; lyrics: boolean; words: string; field: Box | null };
    // The list's own visibility, not a line's: a line's passes with the list's step, so it is still `visible` for a moment in a list that is gone.
    const seen = async () =>
      JSON.parse(await evaluate(`JSON.stringify((() => { const box = (e) => { if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height }; };
        const list = document.querySelector('[data-line]'); return { place: box(document.querySelector('[data-ad-place], [data-yt-place]')), lyrics: !!list && getComputedStyle(list.closest('.lyrics')).visibility === 'visible', words: document.getElementById('linea').innerText, field: box(document.querySelector('[data-search-input]')) }; })())`)) as Seen;
    /** The page is where the ad goes, and Linea says it is one. */
    const adIsThere = async () => {
      const now = await seen();
      return now.place !== null && near((await page("1")).at, now.place) && /\b(Ad|Anúncio)(\s|$)/.test(now.words);
    };
    expect(await until(async () => (await seen()).lyrics)).toBe(true);
    await ctlOk("action", "next");
    expect(await until(adIsThere)).toBe(true);
    // Under the top bar, for which the window grew, with the song's lyrics under it.
    await clipColumnIs(undefined, true);
    expect(await until(async () => (await seen()).lyrics && (await inPlace()))).toBe(true);
    expect((await place())!.box.y).toBe(48);
    await shot("ad-1-one-video");
    const searched = async (name: string) => {
      await ctlOk("click", "[data-player-tab=search]");
      expect(await until(async () => (await seen()).field !== null && (await adIsThere()))).toBe(true);
      const over = await seen();
      expect(over.place!.y + over.place!.height).toBeLessThanOrEqual(over.field!.y);
      await shot(name);
      await ctlOk("click", "[data-player-tab=search]");
    };
    await searched("ad-2-one-video-search");
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    expect(await until(adIsThere)).toBe(true);
    await shot("ad-4-two-video");
    await ctlOk("click", "[data-action=dock]");
    expect(await screenIs("bar", 960, 70)).toBe(true);
    expect(await outOfSight()).toBe(true);
    expect((await seen()).words).toMatch(/\b(Ad|Anúncio)(\s|$)/);
    await shot("ad-5-bar");
    await ctlOk("click", "[data-action=expand]");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    await clipColumnIs(undefined, true);
    expect(await until(adIsThere)).toBe(true);
    // On the clip there are no lyrics in it, and the search is beside it.
    await lyricsGo("on");
    await immersiveIs({ panel: false });
    expect(await until(async () => (await adIsThere()) && !(await seen()).lyrics)).toBe(true);
    expect(await evaluate("String(!!document.querySelector('[data-caption]'))")).toBe("false");
    await shot("ad-1-immersive");
    await ctlOk("click", "[data-player-tab=search]");
    await immersiveIs({ panel: true });
    expect(await until(async () => (await seen()).field !== null && (await adIsThere()))).toBe(true);
    const beside = await seen();
    expect(beside.place!.x + beside.place!.width).toBeLessThanOrEqual(beside.field!.x);
    await shot("ad-2-immersive-search");
    await ctlOk("click", "[data-player-tab=search]");
    await immersiveIs({ panel: false });
    expect(await until(adIsThere)).toBe(true);
    // One ad all along; and after it the clip has the place.
    expect(sounds().filter((sound) => sound.ad)).toHaveLength(1);
    expect((await state()).positionMs ?? 0).toBeLessThan(500);
    await ctlOk("action", "next");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await immersiveIs();
    expect(await until(async () => (await inPlace()) && !(await adIsThere()) && (await evaluate("String(!!document.querySelector('[data-caption=current]'))")) === "true")).toBe(true);
    // Before a song it has the lyrics' place in the cover's column, and they wait under it.
    await add("lineasongal");
    await ctlOk("player", "play", "3");
    expect(await screenIs("column", 600, 600)).toBe(true);
    expect(await until(adIsThere)).toBe(true);
    expect((await seen()).lyrics).toBe(false);
    await shot("ad-1-one-music");
    await searched("ad-2-one-music-search");
    await add("lineasonglg");
    await ctlOk("player", "play", "4");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    expect(await until(async () => (await outOfSight()) && (await seen()).place === null && (await seen()).lyrics)).toBe(true);
    // In two columns, the cover's.
    await ctlOk("player", "play", "3");
    expect(await until(adIsThere)).toBe(true);
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("wide", 820, 560)).toBe(true);
    expect(await until(adIsThere)).toBe(true);
    await shot("ad-3-two-music");
  }, TEST_LIMIT);

  test("an_ad_on_the_clip_has_nothing_over_it_and_never_moves_on_the_screen", async () => {
    await reset();
    await play("lineaplong1", "lineaadlong", "lineaplay01");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    if ((await surface()) !== "immersive") await ctlOk("click", "[data-action=oneColumn]");
    // At a size the person dragged it to: the drag that is over holds nothing.
    const first = await immersiveIs();
    const chosen = { width: 720, height: 0 };
    await ctlOk("window", "--drag", "720x405");
    const plain = await immersiveIs(null, chosen);
    expect(await keeps("lastImmersiveSize", plain)).toBe(true);
    expect(await until(inPlace)).toBe(true);
    /** The video's top left corner on the desktop, and the window's. */
    const onDesk = async () => {
      const { window, area } = await placedOnScreen(evaluate);
      const by = process.platform === "win32" ? window.scale : 1;
      const [{ top, left }, { at }] = [insets(window, area, process.platform), await page("1")];
      return { video: [left / by + at.x, top / by + at.y].map(Math.round), top: Math.round(top / by) };
    };
    /** What is drawn where the video is, of the pieces that leave it. */
    const over = () =>
      evaluate(`JSON.stringify((() => { const place = document.querySelector('[data-yt-place], [data-ad-place]').getBoundingClientRect(); return ["[data-optic=top-bar]", ".text", ".progress-place", ".transport-place", "[data-caption]", "[data-clip-shade]"].filter((at) => [...document.querySelectorAll(at)].some((e) => { const r = e.getBoundingClientRect(); const shows = getComputedStyle(e); return r.width > 0 && Number(shows.opacity) > 0 && shows.visibility === "visible" && r.bottom > place.top + 1 && r.top < place.bottom - 1 && r.right > place.left + 1 && r.left < place.right - 1; })); })())`);
    /** Every top and height the window had after `since`: it takes the two at once, or the video is off by the room for a moment. */
    const framesSince = async (since: number) => ((await ctl("window")).output as { seenFrames: number[][] }).seenFrames.filter(([at]) => at >= since).map(([, , y, , height]) => [y, height]);
    const inOneStep = async (since: number, ...known: number[][]) => {
      const odd = (await framesSince(since)).filter(([y, height]) => !known.some((one) => Math.abs(one[0] - y) <= 1 && Math.abs(one[1] - height) <= 1));
      expect(odd).toEqual([]);
    };
    // How often the page was put away, by its own word to the app: as a song goes, and never for the window's way.
    await evaluate(`(() => { const t = window.__TAURI_INTERNALS__; window.__away = 0; void t.invoke("plugin:event|listen", { event: "linea://video-seen", target: { kind: "Any" }, handler: t.transformCallback(({ payload }) => { if (!payload) window.__away += 1; }) }); return ''; })()`);
    const away = async () => Number(await evaluate("(() => { const n = window.__away; window.__away = 0; return String(n); })()"));
    // With room over the window it goes up for the top bar; at the top of the screen, only down; and the same with reduced motion.
    for (const [name, gapTop, motion] of [["with room over it", 60, "full"], ["at the top of the screen", 0, "full"], ["with reduced motion", 60, "reduced"]] as const) {
      await preferMotion(evaluate, motion);
      const { window, area } = await placedOnScreen(evaluate);
      const by = process.platform === "win32" ? window.scale : area.scale;
      await ctlOk("window", "--at", `${Math.round(area.x / by) + 10},${Math.round(area.y / by) + gapTop}`);
      await Bun.sleep(300);
      const before = await onDesk();
      await away();
      const last = async () => (await framesSince(0)).at(-1)!;
      const [asked, small] = [Date.now(), await last()];
      await ctlOk("player", "play", "1");
      const grown = await immersiveIs({ panel: false }, chosen);
      expect(await until(async () => (await inPlace()) && sounds().some((sound) => sound.ad && sound.toMs === null))).toBe(true);
      const during = await onDesk();
      const fits = (await screenRoom(evaluate)).height >= before.top + grown.height - 48;
      console.log(`MEASURE an ad ${name} ${process.platform}: ${JSON.stringify({ plain, grown, before, during, fits })}`);
      if (gapTop > 0 && fits) {
        expect(during.video).toEqual(before.video);
        expect(before.top - during.top).toBe(48);
      } else if (gapTop === 0) expect(during.top).toBe(before.top);
      // The room that its foot has not, its top takes too.
      else expect(before.top - during.top).toBeGreaterThanOrEqual(48);
      // The caption goes in its own time, under the ad.
      expect(await until(async () => (await over()) === "[]") || (await over())).toBe(true);
      expect(await away()).toBeLessThanOrEqual(1);
      const big = await last();
      await inOneStep(asked, small, big);
      const left = Date.now();
      await ctlOk("player", "play", gapTop > 0 ? "2" : "0");
      expect(await playerIs("playing", gapTop > 0 ? "lineaplay01" : "lineaplong1")).toBe(true);
      await immersiveIs(null, chosen);
      expect(await until(inPlace)).toBe(true);
      expect(await onDesk()).toEqual(before);
      await inOneStep(left, small, big);
      expect(await away()).toBeLessThanOrEqual(1);
    }
    await preferMotion(evaluate, "full");
    // Out of sight midway, as a window that is minimized, there are no frames to go by: it is over all the same, and nothing of the
    // window's waits for it. Said by the page itself: only Windows has a window to minimize in every run, and closed, the song ends.
    for (const after of [0, 20, 60]) {
      await evaluate(`(() => { const frame = window.requestAnimationFrame, tall = innerHeight;
        const says = () => document.dispatchEvent(new Event("visibilitychange"));
        window.__hides = "waits";
        const hides = () => { window.__hides = "hidden"; Object.defineProperty(document, "hidden", { get: () => true, configurable: true }); window.requestAnimationFrame = () => 0; says(); };
        const grows = () => { if (innerHeight <= tall + 1) return; removeEventListener("resize", grows); ${after === 0 ? "hides()" : `setTimeout(hides, ${after})`}; };
        addEventListener("resize", grows);
        window.__shows = () => { delete document.hidden; window.requestAnimationFrame = frame; delete window.__shows; says(); return ""; };
        return "on"; })()`);
      await ctlOk("player", "play", "1");
      expect([after, await until(async () => (await evaluate("window.__hides")) === "hidden")]).toEqual([after, true]);
      await Bun.sleep(1_500);
      expect([after, await settled()]).toEqual([after, true]);
      await evaluate("window.__shows()");
      await immersiveIs({ panel: false }, chosen);
      await ctlOk("player", "play", "0");
      expect(await playerIs("playing", "lineaplong1")).toBe(true);
      await immersiveIs(null, chosen);
      expect(await until(inPlace)).toBe(true);
    }
    // Made a bar by its border while it is on, and tall again once it is over: where the person left it is where it stays.
    await ctlOk("player", "play", "1");
    await immersiveIs({ panel: false }, chosen);
    await ctlOk("window", "--drag", "720x90");
    expect(await until(async () => (await surface()) === "bar" && (await settled()))).toBe(true);
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    const top = async () => ((await ctl("window")).output as { y: number }).y;
    // Until the drag is known to be over, and a moment more.
    await Bun.sleep(1_000);
    expect(await surface()).toBe("bar");
    const bar = await top();
    await ctlOk("click", "[data-action=expand]");
    await immersiveIs(null, chosen);
    expect(await until(inPlace)).toBe(true);
    await Bun.sleep(1_000);
    expect(await top()).toBe(bar);
    // As the other tests find it.
    await ctlOk("window", "--drag", `${first.width}x${first.height}`);
    await immersiveIs(null, first);
    expect(await keeps("lastImmersiveSize", first)).toBe(true);
  }, TEST_LIMIT);

  // On Linux what is drawn says it, each time Linea's page is drawn before it has its new size; on the other two only that the still was
  // there for it: the browser draws there, and its pixels are the screen's alone.
  test("as_an_ad_comes_and_as_it_ends_what_is_under_the_clip_stays_where_it_is", async () => {
    await reset();
    await play("lineaplong1", "lineaadlong", "lineaplay01");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    if ((await surface()) !== "immersive") await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    await lyricsGo("under");
    await clipColumnIs();
    const { window, area } = await placedOnScreen(evaluate);
    const by = process.platform === "win32" ? window.scale : area.scale;
    const feet = async () => ((await ctl("window")).output as { seenFeet: [looked: number, off: number] }).seenFeet;
    const stays = async (what: string, goes: () => Promise<unknown>) => {
      const before = await feet();
      await goes();
      expect(await until(inPlace)).toBe(true);
      const [looked, off] = (await feet()).map((times, i) => times - before[i]);
      console.log(`MEASURE under the clip ${what} ${process.platform}: ${JSON.stringify({ looked, off })}`);
      expect([what, looked > 0, off]).toEqual([what, true, 0]);
    };
    // With all the room there is to have over the window, and with less: then it grows up by that, and down by the rest.
    for (const gap of [60, 20]) {
      await ctlOk("window", "--at", `${Math.round(area.x / by) + 10},${Math.round(area.y / by) + gap}`);
      expect(await until(inPlace)).toBe(true);
      for (let time = 0; time < 2; time++) {
        await stays(`as an ad comes, ${gap} px from the top`, async () => {
          await ctlOk("player", "play", "1");
          await clipColumnIs(undefined, true);
        });
        await stays(`as it ends, ${gap} px from the top`, async () => {
          await ctlOk("player", "play", "0");
          expect(await playerIs("playing", "lineaplong1")).toBe(true);
          await clipColumnIs();
        });
      }
    }
    await lyricsGo("on");
    await immersiveIs();
  }, TEST_LIMIT);

  test("lineas_page_is_over_the_clip_where_it_has_controls_and_the_videos_everywhere_else_and_in_an_ad", async () => {
    await reset();
    await play("lineaplong1", "lineaadlong", "lineaplay01");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    if ((await surface()) !== "immersive") await ctlOk("click", "[data-action=oneColumn]");
    /** Whose the point is, by the system, and the keyboard. */
    const asked = async (x: number, y: number) => (await ctl("window", "--under", `${Math.round(x)},${Math.round(y)}`)).output as { under: string; keyboard: string };
    const middleOf = async (selector: string) =>
      JSON.parse(await evaluate(`JSON.stringify((() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); const [x, y] = [r.x + r.width / 2, r.y + r.height / 2]; return { x, y, own: !!document.elementFromPoint(x, y)?.closest(${JSON.stringify(selector)}) }; })())`)) as { x: number; y: number; own: boolean };
    const isOpen = () => evaluate("String('clipThrough' in document.querySelector('.playing').dataset)");
    /** The clip's own green on the screen, at these shares of its place, whatever the screen's profile makes of it: what is there is
     *  the video, and neither its still nor the desktop. A background run is transparent. */
    const isVideo = async (...shares: [number, number][]) => {
      if (process.env.LINEA_BACKGROUND === "1") return true;
      const [{ window }, { at }] = [await placedOnScreen(evaluate), await page("1")];
      return until(async () => {
        const screen = capture();
        const colors = shares.map(([x, y]) => screen.at(Math.round(window.x + (at.x + at.width * x) * window.scale), Math.round(window.y + (at.y + at.height * y) * window.scale)));
        return colors.every(([r, g, b]) => g > 100 && g > r + 60 && g > b + 25);
      }, 10_000);
    };
    /** Every control over the clip is where the presses go, and the clip shows under them. */
    const lineaIsOver = async (what: string, controls: string[]) => {
      expect([what, await until(async () => (await inPlace()) && (await isOpen()) === "true")]).toEqual([what, true]);
      const { at } = await page("1");
      for (const selector of controls) {
        const { x, y, own } = await middleOf(selector);
        expect([what, selector, own, (await asked(x, y)).under]).toEqual([what, selector, true, "linea"]);
      }
      const middle = await asked(at.x + at.width / 2, at.y + at.height / 3);
      expect([what, middle.under]).toEqual([what, "linea"]);
      expect([what, await isVideo([0.5, 0.33], [0.2, 0.4])]).toEqual([what, true]);
      return middle.keyboard;
    };
    const ON_CLIP = ["[data-player-tab=search]", "[data-action=twoColumns]", "[data-action=playPause]", "[data-action=lyricsOnVideo]"];
    await immersiveIs();
    await lineaIsOver("the lyrics on the clip", ON_CLIP);
    // The search goes on having the keyboard through all of an ad.
    await ctlOk("click", "[data-player-tab=search]");
    const typing = () => evaluate("document.activeElement?.tagName ?? ''");
    expect(await until(async () => (await evaluate("(() => { document.querySelector('.playing input')?.focus(); return document.activeElement?.tagName ?? ''; })()")) === "INPUT")).toBe(true);
    const { keyboard } = await asked(5, 5);
    expect(keyboard).toBe("linea");
    const thePageIsOver = async (what: string) => {
      expect([what, await until(async () => (await inPlace()) && (await isOpen()) === "false")]).toEqual([what, true]);
      const { at, value } = await page<string>("document.elementFromPoint(innerWidth / 2, innerHeight / 2)?.tagName ?? ''");
      expect([what, value]).toEqual([what, "VIDEO"]);
      for (const [x, y] of [[0.5, 0.05], [0.5, 0.5], [0.1, 0.5], [0.5, 0.95]]) expect([what, x, y, (await asked(at.x + at.width * x, at.y + at.height * y)).under]).toEqual([what, x, y, "page"]);
      expect([what, await isVideo([0.5, 0.05], [0.5, 0.5], [0.05, 0.5], [0.5, 0.95])]).toEqual([what, true]);
    };
    await ctlOk("player", "play", "1");
    await immersiveIs({ panel: true });
    await thePageIsOver("an ad beside the search");
    expect([await typing(), (await asked(5, 5)).keyboard]).toEqual(["INPUT", keyboard]);
    // The ad is in sight all the way as the search or the queue closes and opens: the app never says that the page went.
    await evaluate(`(() => { const t = window.__TAURI_INTERNALS__; window.__adAway = 0; void t.invoke("plugin:event|listen", { event: "linea://video-seen", target: { kind: "Any" }, handler: t.transformCallback(({ payload }) => { if (!payload) window.__adAway += 1; }) }); return ''; })()`);
    await ctlOk("click", "[data-player-tab=search]");
    await immersiveIs({ panel: false });
    await thePageIsOver("an ad");
    await ctlOk("click", "[data-player-tab=queue]");
    await immersiveIs({ panel: true });
    await thePageIsOver("an ad beside the queue");
    await ctlOk("click", "[data-player-tab=queue]");
    await immersiveIs({ panel: false });
    await thePageIsOver("an ad again");
    expect(await evaluate("String(window.__adAway)")).toBe("0");
    await ctlOk("player", "play", "2");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await immersiveIs();
    expect(await lineaIsOver("after the ad", ON_CLIP)).toBe(keyboard);
    // With the lyrics under it the top bar is over it; and in two columns nothing is.
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await lyricsGo("under");
    await clipColumnIs();
    await lineaIsOver("the lyrics under the clip", ["[data-player-tab=search]", "[data-action=twoColumns]"]);
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    await thePageIsOver("two columns");
    await ctlOk("click", "[data-action=oneColumn]");
    await clipColumnIs();
    await lyricsGo("on");
    await immersiveIs();
    await lineaIsOver("back on the clip", ON_CLIP);
    // The page that dies under Linea's leaves nothing to see through, and the one that comes in its place is under it again.
    await ctlOk("player", "crash");
    expect(await until(async () => (await isOpen()) === "false")).toBe(true);
    // The new page has nobody to answer for it at first, and the song's state may still be the old one's.
    expect(await until(async () => (await ctl("player", "page", "1")).code === 0)).toBe(true);
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await lineaIsOver("another page", ON_CLIP);
  }, TEST_LIMIT);

  test("the_lines_on_the_clip_and_its_bar_go_on_with_the_song_and_the_window_rests_between_them", async () => {
    await preferMotion(evaluate, "full");
    await reset();
    await play("lineaplong1");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    if ((await surface()) !== "immersive") await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    // The page is drawn again only as something changes (`nextChange`): what is seen of the song on the clip is to be among it.
    await evaluate(`(() => {
      const seen = (window.__drawn = { from: performance.now(), frames: new Set(), bar: new Set(), said: new Set(), lines: new Set() });
      const look = () => {
        seen.frames.add(document.timeline.currentTime);
        seen.bar.add(document.querySelector(".progress__track span")?.getBoundingClientRect().width);
        seen.said.add(document.querySelector("[aria-valuetext]")?.getAttribute("aria-valuetext"));
        const line = [...document.querySelectorAll("[data-caption=current]")].at(-1)?.textContent?.trim();
        if (line) seen.lines.add(line);
      };
      seen.watch = new MutationObserver(look);
      seen.watch.observe(document.getElementById("app"), { subtree: true, childList: true, characterData: true, attributes: true });
      return "on";
    })()`);
    await Bun.sleep(9_000);
    const drawn = JSON.parse(await evaluate("(window.__drawn.watch.disconnect(), JSON.stringify({ s: (performance.now() - window.__drawn.from) / 1000, frames: window.__drawn.frames.size, bar: window.__drawn.bar.size, said: window.__drawn.said.size, lines: window.__drawn.lines.size }))")) as { s: number; frames: number; bar: number; said: number; lines: number };
    console.log(`MEASURE redraws immersive ${process.platform}: ${(drawn.frames / drawn.s).toFixed(1)} a second in ${drawn.s.toFixed(1)} s, ${drawn.bar} places of the bar, ${drawn.said} times said, ${drawn.lines} lines`);
    expect(drawn.frames / drawn.s).toBeLessThan(25);
    expect(drawn.bar).toBeGreaterThan(5);
    expect(drawn.said).toBeGreaterThan(5);
    expect(drawn.lines).toBeGreaterThan(1);
  }, TEST_LIMIT);

  test("the_lyrics_go_onto_the_clip_or_under_it_and_each_way_keeps_its_size", async () => {
    await reset();
    await play("lineaplong1");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    if ((await surface()) !== "immersive") await ctlOk("click", "[data-action=oneColumn]");
    const first = await immersiveIs();
    const caption = () => evaluate("document.querySelector('[data-caption=current]')?.textContent?.trim() ?? ''");
    expect(await until(async () => (await caption()) !== "")).toBe(true);
    expect((await place())!.box).toEqual({ x: 0, y: 0, ...first });
    // Dragged, it is 16:9 again once let go: by the width, by the height, and never under its least.
    for (const [to, asked] of [["720x450", { width: 720, height: 0 }], ["720x378", { width: 672, height: 0 }], ["500x300", { width: 640, height: 0 }]] as const) {
      await ctlOk("window", "--drag", to);
      const now = await immersiveIs(null, asked);
      expect(await keeps("lastImmersiveSize", now)).toBe(true);
    }
    // Wider than two columns are at the least, it is still the one it was.
    const wide = { width: Math.min(900, first.width + 100), height: 0 };
    await ctlOk("window", "--drag", `${wide.width}x360`);
    const left = await immersiveIs(null, wide);
    expect(await keeps("lastImmersiveSize", left)).toBe(true);
    // Under it, a size of its own; and the window's right end stays with the hand.
    const right = async () => insets(...(Object.values(await placedOnScreen(evaluate)) as [never, never]), process.platform).right;
    const before = await right();
    await lyricsGo("under");
    await clipColumnIs();
    expect(await until(async () => saved("lyricsOnVideo") === false)).toBe(true);
    expect([await until(async () => (await caption()) === ""), await until(inPlace)]).toEqual([true, true]);
    expect(Math.abs((await right()) - before)).toBeLessThanOrEqual(1);
    await lyricsGo("on");
    await immersiveIs(null, left);
    expect(await until(async () => saved("lyricsOnVideo") === true)).toBe(true);
    expect([saved("lastImmersiveSize"), saved("twoColumns")]).toEqual([[left.width, left.height], false]);
    // The button is only there with the clip in one column.
    const button = () => evaluate("String(!!document.querySelector('[data-action=lyricsOnVideo]'))");
    expect(await button()).toBe("true");
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("youtube", 960, 530)).toBe(true);
    expect(await button()).toBe("false");
    // As the other tests find it.
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs(null, left);
    await ctlOk("window", "--drag", `${first.width}x${first.height}`);
    await immersiveIs(null, first);
    expect(await keeps("lastImmersiveSize", first)).toBe(true);
  }, TEST_LIMIT);

  test("an_ad_keeps_its_place_at_every_frame_from_one_form_to_another", async () => {
    await reset();
    await add("lineasongal");
    await ctlOk("player", "play", "0");
    const adIsThere = async () => {
      const kept = JSON.parse(await evaluate("JSON.stringify((() => { const r = document.querySelector('[data-ad-place]')?.getBoundingClientRect(); return r ? { x: r.x, y: r.y, width: r.width, height: r.height } : null; })())")) as Box | null;
      return kept !== null && near((await page("1")).at, kept);
    };
    expect(await until(adIsThere)).toBe(true);
    for (const [action, form] of [["oneColumn", "column"], ["twoColumns", "wide"], ["oneColumn", "column"]] as const) {
      if ((await surface()) === form) continue;
      await evaluate(`(() => { const seen = window.__ad = []; const step = () => { const moving = !!document.querySelector("[data-form-moving]"); seen.push([moving, !!document.querySelector("[data-ad-place]")]); if (!moving && seen.some(([m]) => m)) return; requestAnimationFrame(step); }; requestAnimationFrame(step); return "on"; })()`);
      await ctlOk("click", `[data-action=${action}]`);
      expect(await until(async () => (await surface()) === form && (await settled()) && (await adIsThere()))).toBe(true);
      const frames = JSON.parse(await evaluate("JSON.stringify(window.__ad)")) as [boolean, boolean][];
      console.log(`MEASURE ad on the way to ${form} ${process.platform}: ${frames.filter(([moving]) => moving).length} frames, gone in ${frames.filter(([, ad]) => !ad).length}`);
      expect(frames.filter(([moving]) => moving).length).toBeGreaterThan(3);
      expect(frames.filter(([, ad]) => !ad)).toEqual([]);
    }
  }, TEST_LIMIT);

  test("the_clip_and_an_ad_are_there_at_every_height_the_window_is_given", async () => {
    await reset();
    await play("lineaplong1", "lineaadlong");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await showTheClip();
    /** Whole in the window, and drawn where the screen keeps it. */
    const there = async (width: number, height: number, top: number) => {
      // Laid out for that size: until then it is the one before's, which may hold too.
      if ((await evaluate("document.querySelector('[data-player-size]')?.dataset.playerSize ?? ''")) !== `${width}x${height}`) return false;
      const [{ at }, kept] = [await page("1"), await place()];
      return kept !== null && near(at, kept.box) && at.width >= 100 && at.x >= 0 && at.y >= top && at.x + at.width <= width + 1 && at.y + at.height <= height + 1;
    };
    for (const ad of [false, true]) {
      if (ad) {
        await ctlOk("window", "--size", "960x530");
        await ctlOk("action", "next");
        expect(await until(async () => sounds().some((sound) => sound.ad && sound.toMs === null))).toBe(true);
      }
      for (const [width, height] of [[960, 400], [960, 300], [800, 230], [640, 300]] as const) {
        await ctlOk("window", "--size", `${width}x${height}`);
        const shown = await until(() => there(width, height, 48), 10_000);
        console.log(`MEASURE clip at ${width}x${height} ${process.platform}${ad ? ", an ad" : ""}: ${JSON.stringify([(await page("1")).at, (await place())?.box])}`);
        expect([ad, width, height, shown]).toEqual([ad, width, height, true]);
        expect(await surface()).toBe("youtube");
      }
      for (const [width, height] of [[600, 560], [480, 420], [400, 360], [360, 300]] as const) {
        await ctlOk("window", "--size", `${width}x${height}`);
        // The first of these in an ad is where the window makes room for it, which is the size it ends at: a size asked for
        // before the room is there would be lost to it.
        const roomy = async () => !ad || height < 560 || ((await settled()) && (await page("1")).at.y + (await page("1")).at.height <= height - 149);
        const shown = await until(async () => (await there(width, height, ad ? 48 : 0)) && (await roomy()), 10_000);
        console.log(`MEASURE clip at ${width}x${height} ${process.platform}${ad ? ", an ad" : ""}: ${JSON.stringify([(await page("1")).at, (await place())?.box])}`);
        expect([ad, width, height, shown]).toEqual([ad, width, height, true]);
        expect(await surface()).toBe("immersive");
      }
    }
    await ctlOk("window", "--size", "960x530");
    expect(await windowIs(960, 530)).toBe(true);
  }, TEST_LIMIT);

  test("a_window_that_would_not_stretch_still_changes_its_form_and_goes_on", async () => {
    await reset();
    await play("lineasonglg");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    // The app's next answer to the page about it is a refusal, once.
    await ctlOk("hold", "--refuse");
    expect(await ctlOk("hold")).toMatchObject({ refuses: true });
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("wide", 820, 560)).toBe(true);
    expect(await ctlOk("hold")).toMatchObject({ refuses: false });
    await ctlOk("window", "--size", "900x600");
    expect(await until(async () => (await evaluate("document.querySelector('[data-player-size]').dataset.playerSize")) === "900x600")).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
  }, TEST_LIMIT);

  test("a_size_given_as_the_forms_way_ends_is_the_one_drawn", async () => {
    await reset();
    await play("lineasonglg");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    const drawn = () => evaluate("JSON.stringify([document.querySelector('[data-player-size]').dataset.playerSize, innerWidth, innerHeight])");
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-form-moving]'))")) === "true")).toBe(true);
    // The window has the form's own size, and the page is not told yet: then it is given another.
    await ctlOk("hold", "--after");
    expect(await until(async () => ((await ctl("hold")).output as { resizeHeld: boolean }).resizeHeld)).toBe(true);
    await ctlOk("window", "--size", "760x423");
    expect(await windowIs(760, 423)).toBe(true);
    await ctlOk("hold", "--end");
    expect(await until(settled)).toBe(true);
    await Bun.sleep(300);
    expect(await drawn()).toBe(JSON.stringify(["760x423", 760, 423]));
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
  }, TEST_LIMIT);

  test("the_choice_of_the_clip_is_at_hand_at_every_width", async () => {
    await reset();
    await add("lineasonglg", "lineaplay01");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    if ((await surface()) !== "column") await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    /** The buttons of the bar that are not whole in the window, or are under another. */
    const outOfReach = async () =>
      JSON.parse(await evaluate(`JSON.stringify([...document.querySelectorAll("[data-optic=top-bar] button")].filter((b) => { const r = b.getBoundingClientRect(); const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2); return r.width < 18 || r.left < 0 || r.right > innerWidth || !b.contains(hit); }).map((b) => b.title))`)) as string[];
    const halves = () => evaluate("JSON.stringify([...document.querySelectorAll('[data-view]')].map((b) => b.getBoundingClientRect().width > 0))");
    for (const width of [639, 401, 400, 380, 379, 360, 320]) {
      await ctlOk("window", "--size", `${width}x600`);
      expect(await until(async () => (await evaluate("document.querySelector('[data-player-size]')?.dataset.playerSize ?? ''")) === `${width}x600`)).toBe(true);
      expect([width, await halves(), await outOfReach()]).toEqual([width, "[true,true]", []]);
    }
    await ctlOk("window", "--size", "600x600");
    // Over the clip too, where they are all as in the cover's column.
    await ctlOk("click", "[data-view=video]");
    const clip = await immersiveIs();
    for (const width of [639, 480, 400, 360]) {
      await ctlOk("window", "--size", `${width}x${clip.height}`);
      expect(await until(async () => (await evaluate("document.querySelector('[data-player-size]')?.dataset.playerSize ?? ''")) === `${width}x${clip.height}` && (await inPlace()))).toBe(true);
      expect([width, await halves(), await outOfReach()]).toEqual([width, "[true,true]", []]);
    }
    await ctlOk("click", "[data-view=music]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    // The mini-player of a song with no lyrics is as narrow as it gets, and no border widens it.
    await reset();
    await add("lineasongad", "lineaplay01");
    await ctlOk("player", "play", "0");
    // The window is as narrow from the start, with nothing playing: the screen may still be as wide as where it was going.
    expect(await screenIs("nolyrics", 320, 488)).toBe(true);
    // The window's size is there a moment before the page is laid out for it.
    await until(async () => (await outOfReach()).length === 0, 2_000);
    expect([await halves(), await outOfReach()]).toEqual(["[true,true]", []]);
  }, TEST_LIMIT);

  test("a_song_is_its_cover_whatever_picture_it_came_with", async () => {
    await reset();
    // With a clip's still for a picture, or none, the page's own word is what counts.
    for (const picture of [["--thumbnail", `${innertubeUrl}/vi/lineasong01/hqdefault.jpg`], []]) {
      await reset();
      await ctlOk("player", "add", "--id", "lineasong01", "--title", "Linea song one", "--channel", "Linea E2E", "--duration", "20000", "--song", ...picture);
      await ctlOk("player", "play", "0");
      expect(await playerIs("playing", "lineasong01")).toBe(true);
      expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-action=twoColumns]'))")) === "true")).toBe(true);
      // The screen may still be the clip's, of what played before.
      expect(await until(async () => ["column", "wide", "bar"].includes(await surface()))).toBe(true);
      if ((await surface()) !== "wide") await ctlOk("click", "[data-action=twoColumns]");
      expect(await until(async () => (await surface()) === "wide" && (await settled()), 10_000)).toBe(true);
    }
  }, TEST_LIMIT);

  test("an_ad_before_a_song_with_no_lyrics_has_the_covers_place", async () => {
    await reset();
    await play("lineaplong1", "lineasongad");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await ctlOk("action", "next");
    expect(await until(async () => (await surface()) === "nolyrics" && (await page("1")).at.x === 0)).toBe(true);
    const at = (await page("1")).at;
    const inside = JSON.parse(await evaluate("JSON.stringify((() => { const r = document.querySelector('[data-ad-place]').getBoundingClientRect(); return [r.width, r.bottom]; })())")) as [number, number];
    expect([at.width, at.y + at.height]).toEqual(inside);
    await shot("ad-6-no-lyrics");
    expect(await until(outOfSight)).toBe(true);
    expect(await evaluate("String(document.querySelector('[data-ad-place]'))")).toBe("null");
  }, TEST_LIMIT);

  test("each_form_keeps_the_size_it_was_dragged_to_and_with_less_motion_they_change_at_once", async () => {
    await reset();
    await play("lineasonglg");
    expect(await playerIs("playing", "lineasonglg")).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    const moved = () => evaluate("String(window.__moved)");
    await evaluate("(() => { window.__moved = 0; new MutationObserver(() => { if (document.querySelector('[data-form-moving]')) window.__moved++; }).observe(document.getElementById('linea'), { subtree: true, attributes: true, attributeFilter: ['data-form-moving'] }); return 'on'; })()");
    // Past the width of one column the border itself makes it two, and back: no spring runs against the hand.
    await ctlOk("window", "--drag", "900x620");
    expect(await screenIs("wide", 900, 620)).toBe(true);
    // Kept once the border is let go, with no change of form to ask for it; a size nobody dragged is not.
    expect(await keeps("lastWideSize", { width: 900, height: 620 })).toBe(true);
    expect(await moved()).toBe("0");
    await ctlOk("window", "--size", "1000x700");
    expect(await screenIs("wide", 1000, 700)).toBe(true);
    await ctlOk("click", "[data-action=dock]");
    expect(await screenIs("bar", 1000, 70)).toBe(true);
    await ctlOk("click", "[data-action=expand]");
    expect(await screenIs("wide", 900, 620)).toBe(true);
    expect(await keeps("lastWideSize", { width: 900, height: 620 })).toBe(true);
    await evaluate("String((window.__moved = 0))");
    // No taller than a screen of 1024 × 768 has room for, with the Mac's bar and Dock on it (684): a form's button goes by that.
    await ctlOk("window", "--drag", "520x680");
    expect(await screenIs("column", 520, 680)).toBe(true);
    expect(await moved()).toBe("0");
    expect(await keeps("lastColumnSize", { width: 520, height: 680 })).toBe(true);
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("wide", 900, 620)).toBe(true);
    expect(await moved()).not.toBe("0");
    await evaluate("String((window.__moved = 0))");
    await preferMotion(evaluate, "reduced");
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 520, 680)).toBe(true);
    await ctlOk("click", "[data-action=dock]");
    expect(await screenIs("bar", 520, 70)).toBe(true);
    await ctlOk("click", "[data-action=expand]");
    expect(await screenIs("column", 520, 680)).toBe(true);
    // Right after a drag too, let go of a moment ago or long over: it is not one taken on the way, for there is no way.
    await ctlOk("window", "--drag", "530x680");
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("wide", 900, 620)).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await until(async () => (await surface()) === "column" && (await settled()))).toBe(true);
    await ctlOk("window", "--drag", "540x670");
    expect(await keeps("lastColumnSize", { width: 540, height: 670 })).toBe(true);
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("wide", 900, 620)).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 540, 670)).toBe(true);
    await ctlOk("window", "--drag", "520x680");
    expect(await keeps("lastColumnSize", { width: 520, height: 680 })).toBe(true);
    expect(await moved()).toBe("0");
    await preferMotion(evaluate, "full");
    // A border taken while the forms change is still the person's: the way does not end over it.
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-form-moving]'))")) === "true")).toBe(true);
    await ctlOk("window", "--drag", "940x640");
    expect(await keeps("lastWideSize", { width: 940, height: 640 })).toBe(true);
    expect(await screenIs("wide", 940, 640)).toBe(true);
    // One the desktop gives it by then (a shortcut that tiles, a window manager) stays as well, and is no size to keep.
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-form-moving]'))")) === "true")).toBe(true);
    await ctlOk("hold", "--before");
    expect(await until(async () => ((await ctl("hold")).output as { resizeHeld: boolean }).resizeHeld)).toBe(true);
    await ctlOk("window", "--size", "560x660");
    expect(await windowIs(560, 660)).toBe(true);
    await ctlOk("hold", "--end");
    expect(await screenIs("column", 560, 660)).toBe(true);
    await Bun.sleep(1_000);
    expect(await screenIs("column", 560, 660)).toBe(true);
    expect(await keeps("lastColumnSize", { width: 520, height: 680 })).toBe(true);
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await screenIs("wide", 940, 640)).toBe(true);
    // Nor does it pull the window from the hand: near the screen's edge the way takes the window back, and stops there.
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 520, 680)).toBe(true);
    const corner = async () => (({ x, y }) => [x, y])((await placedOnScreen(evaluate)).window);
    const { window, area } = await placedOnScreen(evaluate);
    const edge = cornerAt(window, area, process.platform);
    await ctlOk("window", "--at", `${edge.x},${edge.y}`);
    expect(await until(async () => Math.abs((await corner())[0] - (area.x + area.width - window.width)) <= 2)).toBe(true);
    // As the window itself says: its page learns of its place late, once the way is over.
    const left = async () => ((await ctl("window")).output as { x: number }).x;
    const from = await left();
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await until(async () => (await left()) < from - 5)).toBe(true);
    // A hand goes on: one size alone may be lost to a step of the way, or to its end, already asked of the system.
    await ctlOk("window", "--drag", "935x640");
    await ctlOk("hold", "--before");
    await ctlOk("window", "--drag", "930x640");
    const taken = await left();
    await ctlOk("hold", "--end");
    expect(await until(settled)).toBe(true);
    expect(await screenIs("wide", 930, 640)).toBe(true);
    console.log(`MEASURE border taken on a way back into the screen ${process.platform}: from ${from}, ${JSON.stringify([taken, await left()])}`);
    expect(await left()).toBe(taken);
    await ctlOk("window", "--at", "0,0");
    // As the other tests find them.
    await ctlOk("window", "--drag", "820x560");
    expect(await screenIs("wide", 820, 560)).toBe(true);
    expect(await keeps("lastWideSize", { width: 820, height: 560 })).toBe(true);
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 520, 680)).toBe(true);
    await ctlOk("window", "--drag", "600x600");
    expect(await screenIs("column", 600, 600)).toBe(true);
    expect(await keeps("lastColumnSize", { width: 600, height: 600 })).toBe(true);
  }, TEST_LIMIT);

  test("a_bar_dragged_taller_with_the_clip_chosen_hugs_it", async () => {
    await reset();
    await play("lineaplong1");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await showTheClip();
    expect(await until(settled)).toBe(true);
    await ctlOk("click", "[data-action=dock]");
    expect(await until(async () => (await surface()) === "bar" && (await settled()))).toBe(true);
    await ctlOk("window", "--drag", "960x700");
    const hugged = async () => {
      const now = (await ctl("window")).output as { width: number; height: number };
      const { dockLocked, lastPlayerSize } = JSON.parse(readFileSync(join(process.env.LINEA_CONFIG_DIR!, "settings.json"), "utf8"));
      return now.height === besideHeight(now.width) && !dockLocked && lastPlayerSize?.[0] === now.width && lastPlayerSize[1] === now.height;
    };
    expect(await until(async () => (await surface()) === "youtube" && (await hugged()))).toBe(true);
    expect(await until(inPlace)).toBe(true);
    // As the other tests find it.
    await ctlOk("window", "--drag", "960x700");
    await ctlOk("window", "--drag", "960x530");
    expect(await until(async () => ((await ctl("window")).output as { width: number }).width === 960 && (await hugged()))).toBe(true);
  }, TEST_LIMIT);

  test("a_song_with_no_clip_shows_its_cover_whole", async () => {
    await reset();
    await play("lineasong01");
    expect(await playerIs("playing", "lineasong01")).toBe(true);
    await ctlOk("click", "[data-action=twoColumns]");
    // Two columns, with the cover and no choice to make.
    expect(await until(async () => (await surface()) === "wide" && (await evaluate("String(!!document.querySelector('.ptc__cover img'))")) === "true")).toBe(true);
    expect(await evaluate("String(!!document.querySelector('[data-view]'))")).toBe("false");
    expect(await outOfSight()).toBe(true);
    // From a clip to it: the cover is back, and the clip is not left there.
    await add("lineaplay01");
    await ctlOk("player", "play", "1");
    expect(await until(inPlace)).toBe(true);
    await ctlOk("player", "play", "0");
    expect(await until(async () => (await outOfSight()) && (await surface()) === "wide")).toBe(true);
  }, TEST_LIMIT);

  test("the_x_ends_the_sound_and_it_comes_back_paused_where_it_was", async () => {
    await reset();
    await play("lineaplay01");
    expect(await until(async () => ((await state()).positionMs ?? 0) > 3_000)).toBe(true);
    await ctlOk("window", "--hide");
    expect(await until(async () => sounds().at(-1)!.toMs !== null, 2_000)).toBe(true);
    await Bun.sleep(3_000);
    expect(sounds()).toHaveLength(1);
    await ctlOk("window", "--show");
    await ctlOk("player", "open");
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    await Bun.sleep(2_000);
    expect(sounds()).toHaveLength(1); // nothing plays by itself
    await ctlOk("action", "play");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect((await state()).positionMs!).toBeGreaterThan(2_500);
  }, TEST_LIMIT);

  test("a_window_closed_while_the_song_loads_makes_no_sound", async () => {
    await reset();
    await play("lineaplay01");
    await ctlOk("window", "--hide");
    await Bun.sleep(4_000);
    expect(sounds().every((sound) => sound.toMs !== null && sound.toMs - sound.fromMs < 500)).toBe(true);
    await ctlOk("window", "--show");
  }, TEST_LIMIT);

  test("a_refused_song_says_so_in_the_videos_place_and_tries_again", async () => {
    await reset();
    await play("linearefusx", "lineaplay01");
    await add("linearefuso");
    expect(await playerIs("failed")).toBe(true);
    await showTheClip();
    const now = await state();
    expect(now.player).toMatchObject({ current: 0, status: { reason: "ytmusic-refused" } });
    expect(await says("ytmusicRefused")).toBe(true);
    expect(await outOfSight()).toBe(true);
    await ctlOk("click", "[data-action=retryPlayer]");
    expect(await playerIs("loading")).toBe(true);
    expect(await playerIs("failed")).toBe(true);
    // In one column the video has a place as well.
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    expect(await says("ytmusicRefused")).toBe(true);
    expect(await outOfSight()).toBe(true);
    await shot("failed-clip-column");
    // With none, as a song's cover, the artist's line says it, with the same way to try again.
    await ctlOk("player", "play", "2");
    expect(await until(async () => (await surface()) === "nolyrics")).toBe(true);
    expect(await playerIs("failed")).toBe(true);
    const line = Object.values(STRINGS).map((words) => `${words.ytmusicRefused} ${words.retry}`);
    // The screen has the state at its next tick (4 Hz), up to 250 ms after the control server says it failed.
    let read = "";
    await until(async () => line.includes((read = (await evaluate("document.querySelector('[data-no-lyrics]')?.innerText ?? ''")).trim().replace(/\s+/g, " "))));
    expect(line).toContain(read);
    await ctlOk("click", "[data-action=retryPlayer]");
    expect(await playerIs("loading")).toBe(true);
    expect(await playerIs("failed")).toBe(true);
    await shot("failed-no-lyrics");
    await ctlOk("player", "play", "1");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await showTheClip();
  }, TEST_LIMIT);

  for (const [how, next] of [
    [["action", "next"], "lineaplay01"],
    [["player", "play", "1"], "lineasongad"],
  ] as const) {
    test(`during_an_ad_${how.join("_")}_starts_${next}_playing`, async () => {
      await reset();
      await play("lineaadbef1", next);
      expect(await until(async () => sounds().some((sound) => sound.ad))).toBe(true);
      await Bun.sleep(500);
      await ctlOk(...how);
      const seen = new Set<string>();
      expect(await until(async () => {
        const { player, nowPlaying } = await state();
        seen.add(player!.status.status);
        return player!.status.status === "playing" && nowPlaying?.videoId === next && sounds().at(-1)!.videoId === next && !sounds().at(-1)!.ad;
      })).toBe(true);
      expect(seen).not.toContain("paused");
      expect(seen).not.toContain("failed");
      expect(oneAtATime()).toBe(true);
      expect(sounds().some((sound) => sound.videoId === "lineaadbef1" && !sound.ad)).toBe(false);
    }, TEST_LIMIT);
  }

  test("are_you_still_there_is_a_pause_that_play_answers", async () => {
    await reset();
    await play("lineathere1", "lineaplay01");
    expect(await playerIs("playing")).toBe(true);
    expect(await playerIs("paused")).toBe(true);
    expect((await state()).positionMs!).toBeGreaterThan(3_500);
    expect((await page("window.__linea.snapshot()")).value).toMatchObject({ only: true }); // the page's own question is not seen
    await ctlOk("action", "play");
    expect(await playerIs("playing")).toBe(true);
    expect(await until(async () => ((await state()).positionMs ?? 0) > 6_000)).toBe(true);
    // Answered: the song after it is not paused again.
    await ctlOk("action", "next");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect(await until(async () => ((await state()).positionMs ?? 0) > 3_000)).toBe(true);
    expect((await state()).player?.status.status).toBe("playing");
  }, TEST_LIMIT);

  test("with_the_network_gone_linea_says_so_and_goes_on_from_there_once_it_is_back", async () => {
    await reset();
    await play("lineaplay01");
    await showTheClip();
    expect(await until(async () => ((await state()).positionMs ?? 0) > 3_000)).toBe(true);
    try {
      // The system still says there is a network: 20 s of nothing, twice, is what tells.
      ytmusic!.cut(true);
      expect(await failedWith("ytmusic-offline", 2 * HANG)).toBe(true);
      expect(await says("ytmusicOffline")).toBe(true);
      const { positionMs } = await state();
      expect(positionMs!).toBeGreaterThan(2_500);
      ytmusic!.cut(false);
      await ctlOk("click", "[data-action=retryPlayer]");
      expect(await goesOnFrom(positionMs!)).toBe(true);
      // It says there is none: 2 s are enough.
      await page("(Object.defineProperty(navigator, 'onLine', { configurable: true, get: () => false }), 1)");
      ytmusic!.cut(true);
      const cutAt = Date.now();
      expect(await failedWith("ytmusic-offline")).toBe(true);
      expect(Date.now() - cutAt).toBeLessThan(8_000);
      // Back, with nobody asking: it goes on by itself.
      const stopped = await state();
      ytmusic!.cut(false);
      await page("(delete navigator.onLine, 1)");
      expect(await goesOnFrom(stopped.positionMs!)).toBe(true);
    } finally {
      ytmusic!.cut(false);
      await page("(delete navigator.onLine, 1)");
    }
    expect(oneAtATime()).toBe(true);
  }, TEST_LIMIT);

  test("with_nothing_at_the_pages_address_a_song_says_so_soon_and_plays_once_there_is", async () => {
    await reset();
    await noPage();
    ytmusic!.stop();
    try {
      const askedAt = Date.now();
      await play("lineaplay01");
      expect(await failedWith("ytmusic-offline")).toBe(true);
      console.log(`MEASURE with nothing there, said after ${Date.now() - askedAt} ms`);
      expect(Date.now() - askedAt).toBeLessThan(12_000); // each of two pages is given 3 s
    } finally {
      ytmusic = startYtmusicFake(Number(new URL(ytmusicUrl!).port), {}, innertubeUrl);
      mark = 0;
    }
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect(sounds()).toHaveLength(1);
  }, TEST_LIMIT);

  // The driver alone says when the page opens (`driver.rs`): one more try after the first, whoever waits for the page.
  test("with_nothing_at_the_pages_address_the_home_opens_two_pages_says_so_and_comes_back_by_itself", async () => {
    const said = (what: string) => readFileSync(join(process.env.LINEA_CACHE_DIR!, "app.log"), "utf8").split(what).length - 1;
    const [OPENS, FAILS, LEFT] = ["the YouTube Music page opens", "no Home came", "signed out of YouTube Music"];
    const shelves = async () => Number(await evaluate("String(document.querySelectorAll('[data-home] h2').length)"));
    await reset();
    await play("lineaplong1");
    await showTheClip();
    await ctlOk("click", "[data-action=home]");
    expect(await until(async () => (await surface()) === "home" && (await shelves()) >= 2)).toBe(true);
    ytmusic!.stop();
    const [opened, failed, left] = [OPENS, FAILS, LEFT].map(said);
    try {
      // The page goes, what there was of the Home too, and it is asked for again.
      await evaluate("(window.__TAURI_INTERNALS__.invoke('music_sign_out'), '')");
      expect(await until(async () => said(LEFT) > left)).toBe(true);
      const askedAt = Date.now();
      expect(await until(async () => said(FAILS) > failed)).toBe(true);
      console.log(`MEASURE with nothing there, the Home says so after ${Date.now() - askedAt} ms`);
      expect(said(OPENS) - opened).toBe(2);
      expect(Date.now() - askedAt).toBeLessThan(12_000); // each of two pages is given 3 s
      expect(await until(async () => (await evaluate("String(document.querySelector('[data-action=retryHome]') !== null)")) === "true")).toBe(true);
    } finally {
      ytmusic = startYtmusicFake(Number(new URL(ytmusicUrl!).port), {}, innertubeUrl);
      mark = 0;
    }
    expect(await until(async () => (await shelves()) >= 2)).toBe(true); // with nobody asking
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    expect(await until(async () => (await surface()) === "youtube")).toBe(true);
  }, TEST_LIMIT);

  for (const [name, end] of [
    ["hangs", () => page("(setTimeout(() => { for (;;); }, 0), 1)")],
    ["dies", () => ctlOk("player", "crash")],
  ] as const) {
    test(`a_page_that_${name}_as_it_plays_is_replaced_and_only_a_second_one_is_said`, async () => {
      await reset();
      await play("lineaplay01");
      await showTheClip();
      // For good: what went wrong before counts no more.
      expect(await until(async () => ((await state()).positionMs ?? 0) > 7_000)).toBe(true);
      const before = ytmusic!.openings();
      const { positionMs } = await state();
      await end();
      const seen = new Set<string>();
      expect(
        await until(async () => {
          const now = (await state()).player!.status.status;
          seen.add(now);
          return seen.has("loading") && now === "playing";
        }),
      ).toBe(true);
      expect(seen.has("failed")).toBe(false);
      expect(await goesOnFrom(positionMs!)).toBe(true);
      expect(ytmusic!.openings()).toBe(before + 1);
      // Again, before it played for good.
      await end();
      expect(await failedWith("ytmusic-crashed")).toBe(true);
      expect(await says("ytmusicCrashed")).toBe(true);
      const stopped = await state();
      await ctlOk("click", "[data-action=retryPlayer]");
      expect(await goesOnFrom(stopped.positionMs!)).toBe(true);
      expect(await until(inPlace)).toBe(true);
      expect(ytmusic!.openings()).toBe(before + 2);
      expect(oneAtATime()).toBe(true);
    }, TEST_LIMIT);
  }

  // Before the song sounds: it was due already as the page last spoke, and a silent one has its 20 s then, idle or not.
  for (const name of ["with_nothing_playing", "over_another_song"] as const) {
    test(`a_page_that_hangs_as_it_is_given_a_song_${name}_is_replaced_and_the_song_plays`, async () => {
      await reset();
      if (name === "over_another_song") {
        await play("lineaplay01");
        expect(await playerIs("playing", "lineaplay01")).toBe(true);
      }
      expect(await until(async () => (await ctl("player", "page", "window.__linea.snapshot().ready")).code === 0)).toBe(true);
      const before = ytmusic!.openings();
      await page("((player) => { const load = player.loadVideoById; player.loadVideoById = (...args) => { load(...args); setTimeout(() => { for (;;); }, 0); }; return 1; })(document.getElementById('movie_player'))");
      await add("lineaplay02");
      const from = Date.now();
      await ctlOk("player", "play", name === "over_another_song" ? "1" : "0");
      const seen = new Set<string>();
      expect(
        await until(async () => {
          const { status } = (await state()).player!.status;
          seen.add(status);
          return status === "playing" && ((await state()).positionMs ?? 0) > 500 && ytmusic!.openings() > before;
        }),
      ).toBe(true);
      const tookMs = Date.now() - from;
      console.log(`MEASURE hung as it was given a song, ${name}: it plays ${tookMs} ms after the press, by ${[...seen]}`);
      expect([seen.has("failed"), ytmusic!.openings(), (await state()).nowPlaying?.videoId]).toEqual([false, before + 1, "lineaplay02"]);
      expect(tookMs).toBeLessThan(27_000);
    }, TEST_LIMIT);
  }

  // With nothing playing the system may stop the page's process, or take it: nobody is told, and the song stays.
  for (const [name, end] of [
    ["hangs", () => page("(setTimeout(() => { for (;;); }, 0), 1)")],
    ["dies", () => ctlOk("player", "crash")],
  ] as const) {
    test(`a_page_that_${name}_with_its_song_paused_comes_back_for_the_play`, async () => {
      await reset();
      await play("lineaplay01");
      await showTheClip();
      expect(await until(async () => ((await state()).positionMs ?? 0) > 3_000)).toBe(true);
      await ctlOk("action", "pause");
      expect(await playerIs("paused", "lineaplay01")).toBe(true);
      const { positionMs } = await state();
      const before = ytmusic!.openings();
      await end();
      for (const from = Date.now(); Date.now() - from < 24_000; await Bun.sleep(500)) {
        const now = await state();
        expect([now.player!.status.status, now.positionMs, now.nowPlaying?.videoId]).toEqual(["paused", positionMs, "lineaplay01"]);
      }
      await ctlOk("action", "play");
      expect(await goesOnFrom(positionMs!)).toBe(true);
      expect(await until(inPlace)).toBe(true);
      expect(ytmusic!.openings()).toBe(before + 1);
      expect(oneAtATime()).toBe(true);
    }, TEST_LIMIT);
  }

  test("a_page_that_slept_with_its_song_paused_wakes_up_and_plays_on", async () => {
    await reset();
    await play("lineaplay01");
    expect(await until(async () => ((await state()).positionMs ?? 0) > 3_000)).toBe(true);
    await ctlOk("action", "pause");
    expect(await playerIs("paused", "lineaplay01")).toBe(true);
    const { positionMs } = await state();
    const before = ytmusic!.openings();
    await page("(setTimeout(() => { for (const until = Date.now() + 24_000; Date.now() < until; ); }, 0), 1)");
    await Bun.sleep(22_000); // past the 20 s that are the end of a page with its song playing
    expect((await state()).player!.status.status).toBe("paused");
    await ctlOk("action", "play");
    expect(await goesOnFrom(positionMs!)).toBe(true);
    expect(ytmusic!.openings()).toBe(before);
  }, TEST_LIMIT);

  // The real page takes up to 26 s to have a player: nothing is asked of it before, and that it has none is no failure.
  for (const slow of [false, true]) {
    test(`a_page_the_system_opens_again_${slow ? "and_is_slow_to_have_a_player_" : ""}goes_on_with_the_song_by_itself`, async () => {
      await reset();
      await play("lineaplay01");
      await showTheClip();
      expect(await until(async () => ((await state()).positionMs ?? 0) > 5_000)).toBe(true);
      const { positionMs } = await state();
      const before = ytmusic!.openings();
      ytmusic!.options.playerAtMs = slow ? SLOW_MS : 0;
      try {
        await page("(setTimeout(() => location.reload(), 0), 1)");
        const seen = new Set<string>();
        expect(await until(async () => {
          seen.add((await state()).player!.status.status);
          return sounds().length === 2;
        })).toBe(true);
        expect([...seen].filter((status) => !["playing", "loading", "buffering"].includes(status))).toEqual([]);
        expect(await goesOnFrom(positionMs!)).toBe(true);
        expect(await until(inPlace)).toBe(true);
        expect(ytmusic!.openings()).toBe(before + 1);
        expect(sounds().map((sound) => sound.videoId)).toEqual(["lineaplay01", "lineaplay01"]);
      } finally {
        ytmusic!.options.playerAtMs = 0;
      }
    }, TEST_LIMIT);
  }

  test("a_song_asked_for_as_the_page_comes_up_waits_for_its_player", async () => {
    await reset();
    await play("lineaplay01", "lineaplay02");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    const before = ytmusic!.openings();
    ytmusic!.options.playerAtMs = SLOW_MS;
    try {
      await page("(setTimeout(() => location.reload(), 0), 1)");
      // Its script is there, and hears, and there is nothing to load a song in.
      expect(await until(async () => ytmusic!.openings() === before + 1 && (await page<boolean | null>("window.__linea?.snapshot().ready ?? null").catch(() => null))?.value === false)).toBe(true);
      await ctlOk("action", "next");
      const seen = new Set<string>();
      const plays = await until(async () => {
        seen.add((await state()).player!.status.status);
        return sounds().length === 2;
      });
      // Once, on a Mac at a load of 100, nothing came of it for 40 s (2026-12-25): whether the page answers is what tells why.
      if (!plays) throw new Error(JSON.stringify([[...seen], sounds(), await Promise.race([page("[document.visibilityState, performance.now(), window.__linea?.snapshot()]").catch(String), Bun.sleep(5_000).then(() => "the page does not answer")])]));
      expect(seen).not.toContain("failed");
      expect(await playerIs("playing", "lineaplay02")).toBe(true);
      expect(ytmusic!.openings()).toBe(before + 1);
      expect(sounds().map((sound) => sound.videoId)).toEqual(["lineaplay01", "lineaplay02"]);
    } finally {
      ytmusic!.options.playerAtMs = 0;
    }
  }, TEST_LIMIT);

  test("a_song_asked_for_after_the_idle_page_went_opens_another_however_slow", async () => {
    await reset();
    await ctlOk("player", "open");
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    await noPage();
    ytmusic!.options.playerAtMs = SLOW_MS;
    try {
      await play("lineaplay01");
      // Paused, moved and played again before there is a player: it plays from there.
      await ctlOk("action", "pause");
      await ctlOk("action", "seek", "9000");
      await ctlOk("action", "play");
      expect(await playerIs("playing", "lineaplay01")).toBe(true);
      expect(await goesOnFrom(9_000)).toBe(true);
      expect(sounds()).toHaveLength(1);
    } finally {
      ytmusic!.options.playerAtMs = 0;
    }
  }, TEST_LIMIT);

  test("a_page_that_reloads_again_and_again_is_given_up_until_the_person_tries_again", async () => {
    await reset();
    await play("lineaplay01");
    expect(await until(async () => ((await state()).positionMs ?? 0) > 3_000)).toBe(true);
    const before = ytmusic!.openings();
    ytmusic!.options.reloadsAtMs = 1_500;
    try {
      await page("(setTimeout(() => location.reload(), 0), 1)");
      expect(await failedWith("ytmusic-crashed")).toBe(true);
      expect(await says("ytmusicCrashed")).toBe(true);
      const documents = ytmusic!.openings() - before;
      expect(documents).toBeLessThanOrEqual(5); // four, and the one too many
      await Bun.sleep(3_000);
      expect(ytmusic!.openings() - before).toBe(documents);
    } finally {
      ytmusic!.options.reloadsAtMs = null;
    }
    const { positionMs } = await state();
    await ctlOk("click", "[data-action=retryPlayer]");
    expect(await goesOnFrom(positionMs!)).toBe(true);
    expect(oneAtATime()).toBe(true);
  }, TEST_LIMIT);

  for (const early of [false, true]) {
    test(`paused_as_the_page_reloads_it_comes_back_paused_there_and_plays_${early ? "even_asked_before_it_has_a_player" : "when_asked"}`, async () => {
      await reset();
      await play("lineaplay01");
      expect(await until(async () => ((await state()).positionMs ?? 0) > 5_000)).toBe(true);
      const before = ytmusic!.openings();
      await page("(setTimeout(() => location.reload(), 0), 1)");
      await ctlOk("action", "pause");
      const { positionMs } = await state();
      expect(await until(async () => ytmusic!.openings() === before + 1)).toBe(true);
      if (!early) {
        // The song is in the new document, waiting where it was, and nothing sounds.
        expect(await until(async () => (await page<string | null>("window.__linea?.snapshot().song?.videoId ?? null").catch(() => null))?.value === "lineaplay01")).toBe(true);
        await Bun.sleep(1_000);
        expect(await state()).toMatchObject({ nowPlaying: { videoId: "lineaplay01", playing: false }, player: { status: { status: "paused" } } });
        expect(Math.abs((await state()).positionMs! - positionMs!)).toBeLessThan(1_000);
        expect(sounds()).toHaveLength(1);
      }
      await ctlOk("action", "play");
      expect(await until(async () => sounds().length === 2)).toBe(true);
      expect(await goesOnFrom(positionMs!)).toBe(true);
      expect(sounds().map((sound) => sound.videoId)).toEqual(["lineaplay01", "lineaplay01"]);
    }, TEST_LIMIT);
  }

  test("a_list_shows_a_songs_cover_square_and_a_clips_still_wide_in_every_form", async () => {
    await reset();
    // (`innertubeUrl` serves both pictures: the square art, and a still as `i.ytimg.com` has it.)
    for (const id of ["lineaplong1", "lineasong01", "lineasong02", "lineaplay01", "lineaplay02"]) {
      const { title, channel, durationS, kind } = PAGE_CATALOG.videos.find((v) => v.videoId === id)!;
      const picture = kind === "song" ? ["--song", "--thumbnail", `${innertubeUrl}/yt3/lineasong01=w544-h544-l90-rj`] : ["--thumbnail", `${innertubeUrl}/vi/lineaplay01/hq720.jpg`];
      await ctlOk("player", "add", "--id", id, "--title", title, "--channel", channel, "--duration", String(durationS * 1000), ...picture);
    }
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    type Row = { kind: string; height: number; textX: number; box: [number, number]; natural: [number, number]; buttons: number; whole: boolean };
    const ROWS = `JSON.stringify([...document.querySelectorAll('[data-queue-index]')].map((li) => { const row = li.firstElementChild.getBoundingClientRect(); const thumb = li.querySelector('[data-thumb]'); const box = thumb.getBoundingClientRect(); const img = thumb.querySelector('img'); const controls = [...li.querySelectorAll('.row__controls button')]; return { kind: thumb.dataset.thumb, height: row.height, textX: li.querySelector('.row__title').getBoundingClientRect().x - row.x, box: [box.width, box.height], natural: [img?.naturalWidth ?? 0, img?.naturalHeight ?? 0], buttons: controls.length, whole: controls.every((b) => { const r = b.getBoundingClientRect(); return r.width > 0 && r.top >= row.top - 0.5 && r.bottom <= row.bottom + 0.5 && r.right <= row.right + 0.5 && Number(getComputedStyle(b).opacity) === 1; }) }; }))`;
    const queueIn = async (name: string, current = 0) => {
      if ((await evaluate("String(document.querySelectorAll('[data-queue-index]').length)")) === "0") await ctlOk("click", "[data-player-tab=queue]");
      expect(await until(async () => (await settled()) && (JSON.parse(await evaluate(ROWS)) as Row[]).filter((row) => row.natural[0] > 0).length === 5)).toBe(true);
      const rows = JSON.parse(await evaluate(ROWS)) as Row[];
      console.log(`MEASURE queue rows ${process.platform} ${name}: ${JSON.stringify([await surface(), (await ctl("window")).output, rows])}`);
      await shot(`rows-${name}`);
      expect(rows.map((row) => row.kind)).toEqual(["video", "song", "song", "video", "video"]);
      for (const row of rows) {
        expect(row).toMatchObject({ height: QUEUE_ROW, textX: rows[0].textX, whole: true });
        // Nothing of the picture is cut: the box has its shape.
        expect(Math.abs(row.box[0] / row.box[1] - row.natural[0] / row.natural[1])).toBeLessThan(0.05);
      }
      // Up, down and remove, there without a pointer over the row; the current one has the equalizer.
      expect(rows.map((row) => row.buttons)).toEqual([0, 1, 2, 3, 4].map((index) => (index === current ? 0 : 3)));
    };
    await ctlOk("click", "[data-action=oneColumn]");
    await immersiveIs();
    await queueIn("one-video");
    await ctlOk("click", "[data-player-tab=queue]");
    // A song's cover, which waits there, in one column and in two.
    await ctlOk("player", "play", "1");
    expect(await playerIs("playing", "lineasong01")).toBe(true);
    await ctlOk("action", "pause");
    expect(await screenIs("column", 600, 600)).toBe(true);
    await queueIn("one-music", 1);
    await ctlOk("click", "[data-player-tab=queue]");
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await until(async () => (await surface()) === "wide" && (await settled()))).toBe(true);
    await queueIn("two-music", 1);
    await ctlOk("click", "[data-player-tab=queue]");
    await ctlOk("player", "play", "0");
    expect(await until(async () => (await surface()) === "youtube" && (await settled()))).toBe(true);
    await queueIn("two-video");
    for (const [width, height] of [[810, 423], [760, 423], [640, 683]] as const) {
      await ctlOk("window", "--size", `${width}x${height}`);
      expect(await windowIs(width, height)).toBe(true);
      await queueIn(`two-video-${width}`);
    }
    // The search's rows, by the same rule: the still of a clip, then the square of a song.
    const RESULTS = `JSON.stringify([...document.querySelectorAll('[data-result-index]')].map((li) => { const row = li.firstElementChild.getBoundingClientRect(); const thumb = li.querySelector('[data-thumb]'); const box = thumb.getBoundingClientRect(); const img = thumb.querySelector('img'); return { kind: thumb.dataset.thumb, height: row.height, textX: li.querySelector('[data-title]').getBoundingClientRect().x - row.x, box: [box.width, box.height], natural: [img?.naturalWidth ?? 0, img?.naturalHeight ?? 0] }; }))`;
    await ctlOk("click", "[data-player-tab=search]");
    for (const [query, kind, count] of [["linea player", "video", 3], ["linea song", "song", 1]] as const) {
      await evaluate(`(() => { const input = document.querySelector('[data-search-input]'); input.value = '${query}'; input.dispatchEvent(new Event('input', { bubbles: true })); return 'typed'; })()`);
      await ctlOk("click", "[data-action=search]");
      expect(await until(async () => (JSON.parse(await evaluate(RESULTS)) as Row[]).filter((row) => row.kind === kind && row.natural[0] > 0).length === count)).toBe(true);
      for (const row of JSON.parse(await evaluate(RESULTS)) as Row[]) {
        expect(row).toMatchObject({ kind, height: QUEUE_ROW, textX: 78 });
        expect(Math.abs(row.box[0] / row.box[1] - row.natural[0] / row.natural[1])).toBeLessThan(0.05);
      }
      for (const [width, height] of [[760, 423], [960, 530]] as const) {
        await ctlOk("window", "--size", `${width}x${height}`);
        expect(await windowIs(width, height)).toBe(true);
        await shot(`rows-search-${kind}-${width}`);
      }
    }
    await ctlOk("click", "[data-player-tab=search]"); // closed, as it was found
  }, TEST_LIMIT);

  test("the_queue_opens_at_the_song_that_plays_and_goes_with_it_until_it_is_scrolled", async () => {
    await reset();
    const ids = Array.from({ length: 24 }, (_, index) => (index % 2 === 0 ? "lineasong01" : "lineasong02"));
    for (const id of ids) {
      const { title, channel, durationS } = PAGE_CATALOG.videos.find((v) => v.videoId === id)!;
      await ctlOk("player", "add", "--id", id, "--title", title, "--channel", channel, "--duration", String(durationS * 1000), "--thumbnail", `${innertubeUrl}/yt3/lineasong01=w544-h544-l90-rj`);
    }
    await ctlOk("player", "play", "6");
    expect(await playerIs("playing", "lineasong01")).toBe(true);
    await ctlOk("action", "pause");
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await until(async () => ["wide", "youtube"].includes((await surface()) ?? "") && (await settled()))).toBe(true);
    /** How far under the list's top "Now playing" is, the row in it, and where the list stands. */
    const now = async () =>
      JSON.parse(
        await evaluate(
          "(() => { const list = document.querySelector('.queue'); const now = list?.querySelector('[data-queue-section=now]'); return now ? JSON.stringify({ under: Math.round(now.getBoundingClientRect().top - list.getBoundingClientRect().top), index: Number(now.querySelector('[data-queue-index]').dataset.queueIndex), at: list.scrollTop }) : 'null'; })()",
        ),
      ) as { under: number; index: number; at: number } | null;
    const nowIs = (index: number) => until(async () => { const seen = await now(); return seen?.index === index && seen.under === NOW_UNDER; });
    await ctlOk("click", "[data-player-tab=queue]");
    expect(await nowIs(6)).toBe(true);
    // Its picture and its neighbours' are asked for, at the row's size; the far end's, once someone goes there.
    const painted = async (index: number) => (await evaluate(`String(document.querySelector('[data-queue-index="${index}"] img')?.naturalWidth ?? 0)`));
    expect(await until(async () => (await painted(6)) === "120" && (await painted(9)) === "120")).toBe(true);
    expect(await painted(23)).toBe("0");
    await shot("queue-at-now");
    // The next song takes that place.
    await ctlOk("player", "play", "7");
    expect(await nowIs(7)).toBe(true);
    // It has no lyrics: the list goes on to that screen (with the clip, it stays), and is scrolled once there.
    expect(await until(async () => ["nolyrics", "youtube"].includes(await surface()))).toBe(true);
    expect(await nowIs(7)).toBe(true);
    // Scrolled to the first ones played, the list is the person's: the next song does not take it away.
    await evaluate("(() => { document.querySelector('.queue').scrollTop = 0; return 'up'; })()");
    await Bun.sleep(300);
    await ctlOk("player", "play", "8");
    expect(await until(async () => (await now())?.index === 8)).toBe(true);
    expect((await now())!.at).toBe(0);
    // Opened again, it is at the song that plays.
    await ctlOk("click", "[data-player-tab=queue]");
    await ctlOk("click", "[data-player-tab=queue]");
    expect(await nowIs(8)).toBe(true);
    await ctlOk("click", "[data-player-tab=queue]"); // closed, as it was found
  }, TEST_LIMIT);

  test("the_open_queue_stays_at_the_song_that_plays_from_one_form_to_another", async () => {
    await reset();
    for (let index = 0; index < 24; index++) await add(index % 2 === 0 ? "lineasong01" : "lineasong02");
    await ctlOk("player", "play", "12");
    expect(await playerIs("playing", "lineasong01")).toBe(true);
    await ctlOk("action", "pause");
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await screenIs("column", 600, 600)).toBe(true);
    await ctlOk("click", "[data-player-tab=queue]");
    /** Frame by frame, in the list's own pixels: how far under its top "Now playing" is, and where it stands. */
    const LIST_AT = "(() => { const list = document.querySelector('.queue'); const now = list?.querySelector('[data-queue-section=now]'); return now ? [Math.round(now.offsetTop - list.scrollTop), Math.round(list.scrollTop), list.clientHeight] : null; })()";
    const at = async () => JSON.parse(await evaluate(`JSON.stringify(${LIST_AT})`)) as [number, number, number] | null;
    expect(await until(async () => (await at())?.[0] === NOW_UNDER)).toBe(true);
    const goes = async (name: string, wanted: string, width: number, height: number, ...clicks: string[]) => {
      await evaluate(`(() => { const seen = window.__list = []; window.__recording = true; const step = () => { if (!window.__recording) return; seen.push(${LIST_AT}); requestAnimationFrame(step); }; requestAnimationFrame(step); return 'on'; })()`);
      for (const [i, click] of clicks.entries()) {
        if (i > 0) expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-form-moving]'))")) === "true")).toBe(true);
        await ctlOk("click", `[data-action=${click}]`);
      }
      expect(await screenIs(wanted, width, height)).toBe(true);
      await Bun.sleep(200);
      const seen = (JSON.parse(await evaluate("(window.__recording = false, JSON.stringify(window.__list))")) as ([number, number, number] | null)[]).filter((one) => one !== null);
      const range = (k: number) => [Math.min(...seen.map((one) => one[k])), Math.max(...seen.map((one) => one[k]))];
      console.log(`MEASURE queue ${process.platform} ${name}: ${seen.length} frames, under ${range(0)}, at ${range(1)}, tall ${range(2)}`);
      return range;
    };
    const forms: [string, string, number, number, ...string[]][] = [
      ["to two", "wide", 820, 560, "twoColumns"],
      ["to one", "column", 600, 600, "oneColumn"],
      ["turned back", "column", 600, 600, "twoColumns", "oneColumn"],
      ["to the bar", "bar", 600, 70, "dock"],
      ["from the bar", "column", 600, 600, "expand"],
    ];
    for (const [name, wanted, width, height, ...clicks] of forms) {
      const range = await goes(name, wanted, width, height, ...clicks);
      if (wanted === "bar") continue;
      expect([name, (await at())?.[0]]).toEqual([name, NOW_UNDER]);
      expect([name, ...range(0)]).toEqual([name, NOW_UNDER, NOW_UNDER]);
    }
    // It still goes with the music (the next one that has lyrics: without them the window is another): no change of form was taken for the person's scroll.
    await ctlOk("player", "play", "14");
    expect(await until(async () => (await evaluate("document.querySelector('[data-queue-section=now] [data-queue-index]')?.dataset.queueIndex ?? ''")) === "14" && (await at())?.[0] === NOW_UNDER)).toBe(true);
    // Scrolled, it is the person's in the other form too.
    await evaluate("(() => { document.querySelector('.queue').scrollTop = 200; return 'up'; })()");
    await Bun.sleep(200);
    await goes("scrolled, to two", "wide", 820, 560, "twoColumns");
    expect((await at())![1]).toBe(200);
    await ctlOk("click", "[data-player-tab=queue]"); // closed, as it was found
  }, TEST_LIMIT);

  test("the_queue_goes_on_with_similar_songs", async () => {
    await reset();
    await ctlOk("player", "autoplay", "on");
    await play("lineasong01");
    expect(await playerIs("playing", "lineasong01")).toBe(true);
    expect(await until(async () => (await state()).player!.queue.length > 1)).toBe(true);
    const [{ videoId: first }, { videoId: second }] = (await state()).player!.queue;
    expect(first).toBe("lineasong01");
    expect(second).not.toBe(first);
    // The queue says which are the person's and which came by themselves, and has their switch.
    await ctlOk("click", "[data-player-tab=queue]");
    const automatic = () => evaluate("JSON.stringify([document.querySelector('[data-action=autoplay]')?.getAttribute('aria-checked') ?? null, document.querySelectorAll('[data-queue-section=automatic] [data-queue-index]').length, document.querySelectorAll('[data-queue-section=next] [data-queue-index]').length])");
    const came = (await state()).player!.queue.length - 1;
    expect(await until(async () => (await automatic()) === JSON.stringify(["true", came, 0]), 10_000)).toBe(true);
    await ctlOk("click", "[data-action=autoplay]");
    expect(await until(async () => (await automatic()) === JSON.stringify(["false", 0, 0]) && (await state()).player!.queue.length === 1, 10_000)).toBe(true);
    await ctlOk("click", "[data-action=autoplay]");
    expect(await until(async () => (await state()).player!.queue.length > 1 && (await automatic()).startsWith('["true"'))).toBe(true);
    expect((await state()).player!.queue[1].videoId).toBe(second);
    await ctlOk("click", "[data-player-tab=queue]");
    // Asking for them moved nothing of what plays; its end goes on to the first of them.
    expect(sounds()).toHaveLength(1);
    await ctlOk("action", "seek", "18000");
    expect(await playerIs("playing", second)).toBe(true);
    expect(sounds().map((sound) => sound.videoId)).toEqual(["lineasong01", second]);
    expect(oneAtATime()).toBe(true);
  }, TEST_LIMIT);

  test("similar_songs_needed_as_the_page_comes_back_are_asked_for_once_it_is_there", async () => {
    await reset();
    await play("lineaplong1");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    ytmusic!.options.playerAtMs = 3_000;
    try {
      await ctlOk("player", "crash");
      await ctlOk("player", "autoplay", "on");
      // One that failed is asked for again after 30 s.
      const from = Date.now();
      expect(await until(async () => (await state()).player!.queue.length > 1, 15_000)).toBe(true);
      console.log(`MEASURE the similar songs came ${Date.now() - from} ms after the page went`);
    } finally {
      ytmusic!.options.playerAtMs = 0;
      await ctlOk("player", "autoplay", "off");
    }
  }, TEST_LIMIT);

  test("the_page_comes_with_the_search_and_never_for_who_only_follows_another_player", async () => {
    await reset();
    await noPage();
    const before = ytmusic!.openings();
    await ctlOk("fake", "--title", "Linea player two", "--artist", "Linea E2E", "--duration", "20000", "--position", "1000");
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    const size = async () => (await ctl("window")).output as { width: number; height: number };
    expect(await until(async () => {
      const { width, height } = await size();
      if (width === 600 && height === 600) return true;
      await ctlOk("window", "--size", "600x600");
      return false;
    })).toBe(true);
    await Bun.sleep(3_000);
    expect(ytmusic!.openings()).toBe(before);
    await ctlOk("click", "[data-player-tab=search]");
    expect(await until(async () => ytmusic!.openings() === before + 1)).toBe(true);
    expect(await until(async () => (await ctl("player", "page", "window.__linea.snapshot().ready")).code === 0)).toBe(true);
    expect(await outOfSight()).toBe(true);
    expect((await state()).player).toMatchObject({ shown: false });
    expect(sounds()).toEqual([]);
    await ctlOk("click", "[data-player-tab=search]");
  }, TEST_LIMIT);

  test("the_song_and_its_lyrics_are_there_before_the_page_is", async () => {
    await reset();
    await play("lineaplay01", "lineaplay02");
    expect(await until(async () => ((await state()).positionMs ?? 0) > 5_000)).toBe(true);
    await ctlOk("window", "--hide");
    await pageDies();
    expect((await state()).nowPlaying).toBeNull();
    // Every text the mode shows, from its opening on.
    const nothing = JSON.stringify(Object.values(STRINGS).map((words) => words.nothingPlaying));
    await evaluate(`(() => { window.__nothing = 0; window.__looks = new MutationObserver(() => { if (document.querySelector('[data-yt-place]') && ${nothing}.some((words) => document.body.innerText.includes(words))) window.__nothing += 1; }); window.__looks.observe(document.body, { childList: true, subtree: true, characterData: true }); return ''; })()`);
    await ctlOk("window", "--show");
    await ctlOk("player", "open");
    const { nowPlaying, positionMs, player } = await state();
    expect(player!.frameReady).toBe(false);
    expect(nowPlaying).toMatchObject({ source: "linea:youtube", videoId: "lineaplay01", playing: false });
    expect(positionMs!).toBeGreaterThan(4_500);
    // Its lyrics too, at that line, with no sound yet.
    expect(await until(async () => ((await state()).activeLine ?? -1) >= 1)).toBe(true);
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    await ctlOk("action", "next");
    expect((await state()).nowPlaying).toMatchObject({ videoId: "lineaplay02" });
    expect(await playerIs("playing", "lineaplay02")).toBe(true);
    expect(await evaluate("(window.__looks.disconnect(), String(window.__nothing))")).toBe("0");
  }, TEST_LIMIT);

  test("the_page_keeps_nothing_with_what_the_persons_keeps", async () => {
    await reset();
    expect(await until(async () => (await ctl("player", "page", "1")).code === 0)).toBe(true);
    const { kept } = await page("1");
    expect([kept, keptApart(kept, process.env.LINEA_CONFIG_DIR)]).toEqual([kept, true]);
  }, TEST_LIMIT);

  test("out_of_sight_the_page_still_draws_and_gives_the_homes_next_shelves", async () => {
    await reset();
    await play("lineasong01");
    expect(await playerIs("playing", "lineasong01")).toBe(true);
    expect(await outOfSight()).toBe(true);
    expect((await page("document.hidden")).value).toBe(false);
    const answer = async (call: string) => {
      const { value: n } = await page<number>(`window.__linea.${call}`);
      let one = { state: "waiting" } as { state: string; more?: boolean };
      expect(await until(async () => (one = (await page<typeof one>(`(({ state, more }) => ({ state, more }))(window.__linea.answers(${n}))`)).value).state !== "waiting")).toBe(true);
      return one;
    };
    expect(await answer("home(false)")).toEqual({ state: "done", more: true });
    expect((await answer("more()")).state).toBe("done");
    expect((await state()).player?.status.status).toBe("playing");
  }, TEST_LIMIT);

  // What the system itself shows, with a sound that really plays: only where it may be heard. (WebKitGTK makes no session
  // of this page's tone, though it does of the real page; there the readers go by the app's own path, not by the mark.)
  test.if(process.env.LINEA_E2E_SYSTEM === "1")("the_system_shows_the_page_and_linea_never_takes_it_for_another_player", async () => {
    await reset();
    ytmusic!.options.real = true;
    await noPage();
    const probe = Bun.spawn([process.env.LINEA_PROBE_BIN ?? join("target", "debug", "examples", process.platform === "win32" ? "probe.exe" : "probe"), "watch", "60"], { stdin: "pipe", stdout: "pipe", stderr: "pipe" });
    try {
      await play("lineaadbef1", "lineaplay01", "lineaadaft1");
      const seen = { sources: new Set<string>(), statuses: new Set<string>() };
      const watch = async (videoId: string) =>
        until(async () => {
          const { player, nowPlaying } = await state();
          if (nowPlaying) seen.sources.add(nowPlaying.source);
          seen.statuses.add(player!.status.status);
          return player!.status.status === "playing" && nowPlaying?.videoId === videoId && !sounds().at(-1)!.ad;
        });
      expect(await watch("lineaadbef1")).toBe(true);
      await Bun.sleep(1_500);
      await ctlOk("action", "next");
      expect(await watch("lineaplay01")).toBe(true);
      await ctlOk("action", "previous");
      expect(await until(async () => sounds().at(-1)!.ad)).toBe(true);
      await ctlOk("action", "next");
      expect(await watch("lineaplay01")).toBe(true);
      await Bun.sleep(1_500);
      // The system can only show what really sounds.
      const tone = async () => (await page<{ paused: boolean; atS: number; error: string | null }>("(({ paused, currentTime, error }) => ({ paused, atS: currentTime, error: error?.message ?? null, session: navigator.mediaSession.playbackState }))(document.querySelector('audio'))")).value;
      const [before, after] = [await tone(), (await Bun.sleep(1_000), await tone())];
      console.log("MEASURE tone", process.platform, JSON.stringify([before, after]));
      expect(after).toMatchObject({ paused: false, error: null });
      expect(after.atS).not.toBe(before.atS);
      probe.stdin.end();
      const [said, complaint, exit] = await Promise.all([new Response(probe.stdout).text(), new Response(probe.stderr).text(), probe.exited]);
      const lines = said.split("\n").filter(Boolean).map((line) => JSON.parse(line)) as { answered: boolean; nowPlaying: { artist: string; album: string | null; source: string } | null }[];
      const shown = lines.flatMap(({ nowPlaying }) => nowPlaying ?? []);
      // Whether it was read at all, and what of: an empty answer is of the system or of the page, never of a dead probe.
      console.log("MEASURE probe", process.platform, JSON.stringify({ exit, complaint, lines: lines.length, answered: lines.filter((one) => one.answered).length, shown: shown.length }));
      expect({ exit, complaint, answered: lines.some((one) => one.answered) }).toEqual({ exit: 0, complaint: "", answered: true });
      const names = new Set(shown.map((one) => one.artist));
      console.log("MEASURE system session", process.platform, JSON.stringify([...new Set(shown.map((one) => JSON.stringify(one, ["source", "artist", "title", "album"])))]));
      expect([...seen.sources]).toEqual(["linea:youtube"]);
      expect(seen.statuses).not.toContain("paused");
      expect([...names]).toEqual(expect.arrayContaining([`Linea advertiser${OWN_MARK}`, `Linea E2E${OWN_MARK}`]));
      expect([...names].filter((name) => !name.endsWith(OWN_MARK))).toEqual([]);
    } finally {
      probe.kill();
      ytmusic!.options.real = false;
      await ctlOk("player", "clear");
      expect(await until(async () => sounds().every((sound) => sound.toMs !== null))).toBe(true);
      await noPage();
    }
  }, TEST_LIMIT);

  /** Another player's song, with its lyrics on the screen. */
  const elsewhere = async (title: string, durationS = 20) => {
    await ctlOk("fake", "--title", title, "--artist", "Linea E2E", "--duration", String(durationS * 1000), "--position", "2500");
    expect(await until(async () => (await evaluate("document.querySelector('[data-lyrics-scroller] [data-line]')?.textContent ?? ''")).includes(title.toLowerCase()))).toBe(true);
  };
  const tallForm = async () => {
    expect(await until(async () => ["column", "wide"].includes(await surface()) && (await settled()))).toBe(true);
    if ((await surface()) !== "column") await ctlOk("click", "[data-action=oneColumn]");
    expect(await until(async () => (await surface()) === "column" && (await settled()))).toBe(true);
  };
  const lapOfForms = async () => {
    for (const [click, there] of [["twoColumns", "wide"], ["dock", "bar"], ["expand", "wide"], ["oneColumn", "column"]] as const) {
      await ctlOk("click", `[data-action=${click}]`);
      expect(await until(async () => (await surface()) === there && (await settled()))).toBe(true);
    }
  };

  test("no_animation_holds_the_lyrics_of_a_song_that_went", async () => {
    await reset();
    await elsewhere("Linea player one");
    await evaluate(NOTE_ANIMATIONS);
    try {
      for (const title of ["Linea player two", "Linea song one", "Linea player one", "Linea ad before"]) {
        await elsewhere(title);
        // The list goes to its next line: that is an animation too, and the song may go in the middle of it.
        const line = await evaluate("document.querySelector('[data-line][data-active=true]')?.dataset.line ?? ''");
        expect(await until(async () => (await evaluate("document.querySelector('[data-line][data-active=true]')?.dataset.line ?? ''")) !== line)).toBe(true);
      }
      // The bar takes the whole list away, in the middle of a line's step or not.
      await tallForm();
      await lapOfForms();
      await ctlOk("fake", "--clear");
      expect(await until(async () => (await evaluate("String(!document.querySelector('.song'))")) === "true")).toBe(true);
      const { gone, holding } = JSON.parse(await evaluate(LEFT_BEHIND)) as { gone: number; holding: string[] };
      console.log(`MEASURE animations ${process.platform}: ${gone} of what left the page, ${holding.length} still hold it`);
      // One for each list that went, at least: with none the page was not read.
      expect(gone).toBeGreaterThanOrEqual(5);
      expect(holding).toEqual([]);
    } finally {
      await evaluate("(window.__noteNoMore?.(), 'off')");
    }
  }, TEST_LIMIT);

  test("no_animation_holds_the_lines_of_the_clip_that_went", async () => {
    await reset();
    await play("lineaplong1");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    await showTheClip();
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await until(async () => (await surface()) === "immersive" && (await settled()))).toBe(true);
    const sung = () => evaluate("[...document.querySelectorAll('[data-caption=current]')].at(-1)?.textContent ?? ''");
    await evaluate(NOTE_ANIMATIONS);
    try {
      for (let lines = 0; lines < 3; lines++) {
        const line = await sung();
        expect(await until(async () => ![line, ""].includes(await sung()))).toBe(true);
      }
      // The bar takes them all, in the middle of a line's change; and so does the search.
      const line = await sung();
      expect(await until(async () => ![line, ""].includes(await sung()))).toBe(true);
      await ctlOk("click", "[data-action=dock]");
      expect(await until(async () => (await surface()) === "bar" && (await settled()))).toBe(true);
      await ctlOk("click", "[data-action=expand]");
      expect(await until(async () => (await surface()) === "immersive" && (await settled()))).toBe(true);
      await ctlOk("click", "[data-player-tab=search]");
      expect(await until(async () => (await evaluate("String(!document.querySelector('.caption-place'))")) === "true")).toBe(true);
      const { gone, holding } = JSON.parse(await evaluate(LEFT_BEHIND)) as { gone: number; holding: string[] };
      console.log(`MEASURE animations on the clip ${process.platform}: ${gone} of what left the page, ${holding.length} still hold it`);
      expect(gone).toBeGreaterThanOrEqual(20);
      expect(holding).toEqual([]);
      // The search stays open from one song to the next: closed here, the next test has its lyrics.
      await ctlOk("click", "[data-player-tab=search]");
      expect(await until(async () => (await evaluate("String(!!document.querySelector('.caption-place'))")) === "true")).toBe(true);
    } finally {
      await evaluate("(window.__noteNoMore?.(), 'off')");
    }
  }, TEST_LIMIT);

  test("on_the_way_between_two_forms_no_font_nor_inherited_value_is_of_a_single_frame", async () => {
    await reset();
    await elsewhere("Linea player long", 120);
    await tallForm();
    await evaluate(NOTE_VALUES);
    await lapOfForms();
    await lapOfForms();
    // And with nobody singing, the dots, which are as small as the bar's on the way there.
    await ctlOk("fake", "--title", INTERLUDE_SONG.title, "--artist", INTERLUDE_SONG.artist, "--duration", String(INTERLUDE_SONG.durationMs), "--position", "17000");
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-line][data-active=true] .instr'))")) === "true")).toBe(true);
    await lapOfForms();
    await lapOfForms();
    const given = JSON.parse(await evaluate(GIVEN)) as [string, number][];
    console.log(`MEASURE values ${process.platform}: ${JSON.stringify(given.slice(0, 12))}`);
    expect(given.length).toBeGreaterThan(0);
    // The most any has of its own is the title's weight, by tens from 650 to 750 (`WEIGHT_STEP`), and one past each end for
    // the spring. A value for every frame is dozens: two laps are eight flights of a second.
    expect(given.filter(([, values]) => values > 13)).toEqual([]);
  }, TEST_LIMIT);

  // What all of it is for, in the memory itself, as Linux counts it. Warm first, and rested, so that what the engine gives back
  // is back. A list of 480 lines for each song weighs what tells it from the noise.
  const rested = async () => (await Bun.sleep(10_000), screenMemory());
  test.if(process.platform === "linux")("song_after_song_the_memory_of_the_window_stays", async () => {
    await reset();
    const songs = async (count: number) => {
      for (let i = 0; i < count; i++) await elsewhere(`Linea many lines ${(i % 3) + 1}`, 960);
      return rested();
    };
    // GitHub's Ubuntu 24.04: 142 and 164 MB more when each song left its list behind; from -32 to 64 in eleven runs when none
    // does. One reading alone is anything from 200 to 314 MB, by what the engine has given back by then, and one that starts low
    // reads as growth (83). What is left behind goes on growing, as much again: a first growth past the limit is asked for twice.
    const LEAST_MB = 80;
    const read = [await songs(12), await songs(48)];
    const grew = () => read.at(-1)! - read.at(-2)!;
    if (grew() >= LEAST_MB) read.push(await songs(48));
    console.log(`MEASURE memory songs ${process.platform}: ${read.map(Math.round).join(" -> ")} MB, warm and after each 48 songs of 480 lines`);
    expect(grew()).toBeLessThan(LEAST_MB);
  }, TEST_LIMIT);

  test.if(process.platform === "linux")("form_after_form_the_memory_of_the_window_stays", async () => {
    await reset();
    await elsewhere("Linea player long", 120);
    await tallForm();
    const laps = async (count: number) => {
      for (let i = 0; i < count; i++) await lapOfForms();
      return rested();
    };
    const [warm, after] = [await laps(2), await laps(10)];
    console.log(`MEASURE memory forms ${process.platform}: ${Math.round(warm)} -> ${Math.round(after)} MB, warm and after 10 laps of the three forms`);
    // The same machines: 85 MB when every frame had a font and a style of its own, 0 when none has.
    expect(after - warm).toBeLessThan(40);
  }, 2 * TEST_LIMIT);
});
