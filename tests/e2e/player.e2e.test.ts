// Linea's own YouTube player end to end, in the background, on Linux, macOS and Windows: the real
// frame (player::frame, from http://localhost) runs the fake `YT.Player` (yt-fake.js, LINEA_YT_FAKE=1),
// the searches go to a local InnerTube and Data API (tests/media/youtube-fake.ts) and the lyrics to a
// local LRCLIB (tests/media/lrclib-fake.ts). Driven by the control CLI only.
//
// Its own app instance (the lyric sources and the searches are the fakes for the app's whole life).
// LINEA_E2E_PLAYER=1 selects it, and then a missing piece of the setup fails it:
//   LINEA_E2E=1 LINEA_E2E_PLAYER=1 LINEA_YT_FAKE=1 \
//     LINEA_LRCLIB_URL=http://127.0.0.1:47913 LINEA_NETEASE_URL=http://127.0.0.1:47913 \
//     LINEA_INNERTUBE_URL=http://127.0.0.1:47914 LINEA_DATA_API_URL=http://127.0.0.1:47914 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/player.e2e.test.ts"
// On macOS and Windows, `bun scripts/run-app.ts bun test tests/e2e/player.e2e.test.ts` in place of
// run-linux.sh (CI only: it opens the app's window).
// Lines starting with `MEASURE` are the per-OS measurements (origins, resize events) the plan records.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { type FakeLyrics, startLrclibFake } from "../media/lrclib-fake";
import { CATALOG, startYouTubeFake, type YouTubeFake } from "../media/youtube-fake";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 47900);
const ctl = (...argv: string[]) => run(argv, { port });

type Player = {
  queue: { videoId: string; unplayable?: string | null }[];
  current: number | null;
  status: { status: string; reason?: string };
  shown: boolean;
  visible: boolean;
  frameReady: boolean;
};
type State = {
  nowPlaying: { source: string; title: string; videoId?: string | null; playing?: boolean } | null;
  positionMs: number | null;
  activeLine: number | null;
  lyrics: { status: string };
  player: Player | null;
  control: { openedUrls: string[]; windows: number };
};
const state = async () => (await ctl("state")).output as State;
const windowInfo = async () => (await ctl("window")).output as { width: number; height: number; visible: boolean };

/** Every wait below is for a state or an event; this limit only stops a hang, it is not a budget. */
const HANG = 60_000;
const TEST_LIMIT = 4 * HANG;

async function until(condition: () => Promise<boolean>, timeoutMs = HANG): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(100);
  }
  return false;
}

/** A JavaScript expression in the app's page, as a string. */
async function evaluate(expression: string): Promise<string> {
  const out = await ctl("eval", expression);
  return (out.output as { value?: string } | null)?.value ?? "";
}

const surface = () => evaluate("document.getElementById('linea')?.dataset.surface ?? ''");
const surfaceIs = (name: string) => until(async () => (await surface()) === name);
const playerIs = (status: string, videoId?: string) =>
  until(async () => {
    const s = await state();
    return s.player?.status.status === status && (videoId === undefined || s.nowPlaying?.videoId === videoId);
  });

function video(id: string) {
  const found = CATALOG.find((v) => v.videoId === id);
  if (!found) throw new Error(`${id} is not in the catalog`);
  return found;
}

/** `player add` of a catalog video, as a search result. */
async function add(id: string) {
  const v = video(id);
  expect((await ctl("player", "add", "--id", v.videoId, "--title", v.title, "--channel", v.channel, "--duration", String(v.durationS * 1000))).code).toBe(0);
}

/** The mode open with the frame up. */
async function openMode() {
  expect((await ctl("player", "open")).code).toBe(0);
  expect(await surfaceIs("youtube")).toBe(true);
  expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
}

/** Nothing from an earlier test: no fake track, no key, an empty queue, the window shown, the mode closed. */
async function reset() {
  expect((await ctl("fake", "--clear")).code).toBe(0);
  expect((await ctl("player", "key", "--clear")).code).toBe(0);
  expect((await ctl("player", "clear")).code).toBe(0);
  if (!(await windowInfo()).visible) expect((await ctl("player", "open")).code).toBe(0);
  if ((await state()).player?.shown) expect((await ctl("player", "leave")).code).toBe(0);
  expect(await until(async () => (await surface()) !== "youtube" && (await state()).player?.shown === false)).toBe(true);
}

/** The search tab with `query` typed and searched, as a person does it (no synthetic input events
 *  beyond the input's own `input`). */
async function searchInUi(query: string) {
  expect((await ctl("click", "[data-player-tab=search]")).code).toBe(0);
  expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-search-input]'))")) === "true")).toBe(true);
  await evaluate(
    `(() => { const input = document.querySelector('[data-search-input]'); input.value = ${JSON.stringify(query)}; input.dispatchEvent(new Event('input', { bubbles: true })); return 'typed'; })()`,
  );
  expect((await ctl("click", "[data-action=search]")).code).toBe(0);
}

/** A resize recorder in the page: every `resize` event, with the window's inner size. */
const RECORD_RESIZES = `(() => { window.__lineaResizes = []; if (!window.__lineaResizeHooked) { window.__lineaResizeHooked = true; window.addEventListener('resize', () => window.__lineaResizes.push([Math.round(performance.now()), innerWidth, innerHeight, document.getElementById('linea')?.dataset.surface ?? ''])); } return 'recording'; })()`;
const resizes = async () => JSON.parse((await evaluate("JSON.stringify(window.__lineaResizes ?? [])")) || "[]") as Resize[];

type Resize = [number, number, number, string];
type WindowSize = { width: number; height: number };

/** The window landed in one step: no resize the page saw was at a size on the way, only at the size it
 *  started from (an echo with nothing moved) or at the size it ended at, which is the last one. */
function landedInOneStep(events: Resize[], start: WindowSize, end: WindowSize): boolean {
  const at = ([, w, h]: Resize, size: WindowSize) => w === size.width && h === size.height;
  return events.length > 0 && at(events.at(-1)!, end) && events.every((event) => at(event, start) || at(event, end));
}

const now = async () => Number(await evaluate("Math.round(performance.now())"));

function settings(): { dockLocked: boolean; lastPlayerSize: [number, number] | null } {
  return JSON.parse(readFileSync(join(process.env.LINEA_CONFIG_DIR ?? "", "settings.json"), "utf8"));
}

/** One line every 2 s from 1 s, so a clock that moves shows a line within 2 s. */
function lyricsFor(title: string, durationS: number): FakeLyrics {
  const lines = [];
  for (let s = 1; s < durationS; s += 2) lines.push(`[00:${String(s).padStart(2, "0")}.00] ${title.toLowerCase()} line ${(s + 1) / 2}`);
  return { title, artist: "Linea E2E", durationMs: durationS * 1000, lrc: lines.join("\n") };
}

const lrclibUrl = process.env.LINEA_LRCLIB_URL;
const innertubeUrl = process.env.LINEA_INNERTUBE_URL;

describe.if(process.env.LINEA_E2E_PLAYER === "1")("YouTube player, in the background", () => {
  let lyrics: { stop: () => void } | null = null;
  let youtube: YouTubeFake | null = null;
  beforeAll(() => {
    if (!lrclibUrl || process.env.LINEA_NETEASE_URL !== lrclibUrl) throw new Error("LINEA_LRCLIB_URL and LINEA_NETEASE_URL must name one local fake (AGENTS.md)");
    if (!innertubeUrl || process.env.LINEA_DATA_API_URL !== innertubeUrl) throw new Error("LINEA_INNERTUBE_URL and LINEA_DATA_API_URL must name one local fake (AGENTS.md)");
    if (process.env.LINEA_YT_FAKE !== "1") throw new Error("the app must run with LINEA_YT_FAKE=1");
    if (!process.env.LINEA_CONFIG_DIR) throw new Error("the app must run with its own LINEA_CONFIG_DIR (run-linux.sh, run-app.ts)");
    const sync = readFileSync(join(import.meta.dir, "../media/fixtures/sync-fixture.lrc"), "utf8");
    lyrics = startLrclibFake(Number(new URL(lrclibUrl).port), [
      lyricsFor("Linea player one", 20),
      lyricsFor("Linea player two", 20),
      lyricsFor("Linea player ad", 30),
      { title: "Linea sync fixture", artist: "Linea E2E", durationMs: 44_000, lrc: sync },
    ]);
    youtube = startYouTubeFake(Number(new URL(innertubeUrl).port));
  });
  afterAll(() => {
    lyrics?.stop();
    youtube?.stop();
  });

  test("the_frame_loads_inside_the_main_window", async () => {
    await reset();
    // Every message from the frame's window, counted by origin, and the probe's answer.
    await evaluate(
      `(() => { if (!window.__lineaFrameOrigins) { window.__lineaFrameOrigins = {}; window.addEventListener('message', (e) => { const f = document.querySelector('iframe[data-yt-player]'); if (!f || e.source !== f.contentWindow) return; window.__lineaFrameOrigins[e.origin] = (window.__lineaFrameOrigins[e.origin] ?? 0) + 1; if (e.data && e.data.test === 'probe') window.__lineaProbe = e.data; }); } window.__lineaProbe = null; return 'listening'; })()`,
    );
    expect((await ctl("player", "open")).code).toBe(0);
    expect(await surfaceIs("youtube")).toBe(true);
    const src = await evaluate("document.querySelector('iframe[data-yt-player]')?.getAttribute('src') ?? ''");
    expect(await until(async () => /^http:\/\/localhost:\d+\/yt-frame\.html$/.test(await evaluate("document.querySelector('iframe[data-yt-player]')?.getAttribute('src') ?? ''")))).toBe(true);
    // frame -> page: the frame's `ready` reached `player_frame_ready` through the page's origin check.
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    // page -> frame: a `Load` passes the frame's origin check, and its reports come back.
    await add("lineaplay01");
    expect((await ctl("player", "play", "0")).code).toBe(0);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    // The origins each side sees, for the record (the probe is answered to "*").
    await evaluate("(() => { document.querySelector('iframe[data-yt-player]').contentWindow.postMessage({ linea: 1, test: 'probe' }, '*'); return 'sent'; })()");
    expect(await until(async () => (await evaluate("String(!!window.__lineaProbe)")) === "true")).toBe(true);
    const page = await evaluate("location.origin");
    const fromFrame = JSON.parse(await evaluate("JSON.stringify(window.__lineaFrameOrigins)")) as Record<string, number>;
    const probe = JSON.parse(await evaluate("JSON.stringify(window.__lineaProbe)")) as { seen: string; origin: string; ancestor: string | null; referrer: string; parentOrigin: string | null };
    console.log(`MEASURE origins ${process.platform}: ${JSON.stringify({ page, src: src || "(set later)", frameMessagesByOrigin: fromFrame, frameSeesPageAs: probe.seen, frameOrigin: probe.origin, ancestor: probe.ancestor, referrer: probe.referrer, frameParentOrigin: probe.parentOrigin })}`);
    expect(Object.keys(fromFrame)).toEqual([probe.origin]);
    expect(probe.seen).toBe(probe.parentOrigin!);
  }, TEST_LIMIT);

  test("search_queue_play_and_the_player_owns_the_clock", async () => {
    await reset();
    await openMode();
    const before = { innertube: youtube!.innertubeHits(), dataApi: youtube!.dataApiHits() };
    const found = await ctl("player", "search", "linea player");
    expect(found.code).toBe(0);
    const ids = (found.output as { results: { videoId: string }[] }).results.map((r) => r.videoId);
    expect(ids).toEqual(["lineaplay01", "lineaplay02", "lineablock1", "lineaadvid1"]);
    expect(youtube!.innertubeHits()).toBe(before.innertube + 1);
    expect(youtube!.dataApiHits()).toBe(before.dataApi);
    // The same search in the UI: the thumbnails that start playback are at least 120 × 70.
    await searchInUi("linea player");
    expect(await until(async () => (await evaluate("String(document.querySelectorAll('[data-result-index]').length)")) === "4")).toBe(true);
    const thumbs = JSON.parse(
      await evaluate("JSON.stringify([...document.querySelectorAll('[data-result-index] .s__thumb')].map((e) => { const r = e.getBoundingClientRect(); return [r.width, r.height]; }))"),
    ) as [number, number][];
    console.log(`MEASURE thumbnails ${process.platform}: ${JSON.stringify(thumbs)}`);
    expect(thumbs).toHaveLength(4);
    for (const [w, h] of thumbs) expect(w >= 120 && h >= 70).toBe(true);
    expect(youtube!.dataApiHits()).toBe(before.dataApi);
    // "Play" on the first result: added next and played, in one step.
    expect((await ctl("click", '[data-result-index="0"] [data-action=resultPlay]')).code).toBe(0);
    expect(await until(async () => {
      const s = await state();
      return s.nowPlaying?.source === "linea:youtube" && s.nowPlaying.videoId === "lineaplay01";
    })).toBe(true);
    const seen = Date.now();
    const waited = await ctl("wait", "--state", "found", "--timeout", "3000");
    expect(waited.code).toBe(0);
    expect(Date.now() - seen).toBeLessThan(3_000);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    const first = (await state()).positionMs ?? 0;
    await Bun.sleep(1_000);
    expect(((await state()).positionMs ?? 0) - first).toBeGreaterThan(500);
    expect(await until(async () => (await state()).activeLine !== null, 5_000)).toBe(true);
    // The lyrics tab shows it.
    expect((await ctl("click", "[data-player-tab=lyrics]")).code).toBe(0);
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-active=\"true\"]'))")) === "true", 5_000)).toBe(true);
  }, TEST_LIMIT);

  test("the_first_play_after_entering_the_mode_is_not_lost", async () => {
    await reset();
    await add("lineaplay02");
    const closed = await state();
    expect(closed.player?.shown).toBe(false);
    // The mode is closed: playing opens it, and the `Load` waits for the frame's late `onReady`.
    expect((await ctl("player", "play", "0")).code).toBe(0);
    expect(await surfaceIs("youtube")).toBe(true);
    expect(await playerIs("playing", "lineaplay02")).toBe(true);
    expect((await state()).nowPlaying?.playing).toBe(true);
  }, TEST_LIMIT);

  test("the_video_is_never_covered", async () => {
    await reset();
    await openMode();
    for (const [size, mode] of [["1100x600", "beside"], ["520x700", "below"]] as const) {
      expect((await ctl("window", "--size", size)).code).toBe(0);
      const probe = `(() => { const f = document.querySelector('iframe[data-yt-player]'); const layout = document.querySelector('[data-player-layout]')?.dataset.playerLayout ?? ''; if (!f) return JSON.stringify({ layout, hits: -1 }); const r = f.getBoundingClientRect(); let hits = 0; for (let i = 0; i < 5; i += 1) for (let j = 0; j < 5; j += 1) { if (document.elementFromPoint(r.left + (r.width * (i + 0.5)) / 5, r.top + (r.height * (j + 0.5)) / 5) === f) hits += 1; } return JSON.stringify({ layout, hits, x: r.left, y: r.top, width: r.width, height: r.height, innerWidth, innerHeight }); })()`;
      type Grid = { layout: string; hits: number; x: number; y: number; width: number; height: number; innerWidth: number; innerHeight: number };
      const seen: { grid: Grid | null } = { grid: null };
      // Settled: the requested layout, and the same box twice in a row.
      expect(await until(async () => {
        const a = JSON.parse(await evaluate(probe)) as Grid;
        await Bun.sleep(300);
        const b = JSON.parse(await evaluate(probe)) as Grid;
        seen.grid = b;
        return a.layout === mode && JSON.stringify(a) === JSON.stringify(b);
      })).toBe(true);
      const grid = seen.grid!;
      console.log(`MEASURE grid ${process.platform} ${size}: ${JSON.stringify(grid)} window ${JSON.stringify(await windowInfo())}`);
      expect(grid.hits).toBe(25);
      expect(grid.width).toBeGreaterThanOrEqual(480);
      expect(grid.height).toBeGreaterThanOrEqual(270);
    }
  }, TEST_LIMIT);

  test("ended_advances_and_a_blocked_video_is_skipped", async () => {
    await reset();
    for (const id of ["lineaplay01", "lineablock1", "lineaplay02"]) await add(id);
    expect((await ctl("player", "play", "0")).code).toBe(0);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect((await ctl("action", "seek", "19000")).code).toBe(0);
    expect(await until(async () => {
      const s = await state();
      return s.player?.current === 2 && s.player.status.status === "playing" && s.nowPlaying?.videoId === "lineaplay02";
    })).toBe(true);
    expect((await state()).player?.queue[1].unplayable).toBe("embed-blocked");
  }, TEST_LIMIT);

  test("hiding_the_window_stops_the_player_and_frees_the_clock", async () => {
    await reset();
    await add("lineaplay01");
    expect((await ctl("player", "play", "0")).code).toBe(0);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect((await ctl("window", "--hide")).code).toBe(0);
    expect(await until(async () => {
      const s = await state();
      return s.player?.shown === false && s.nowPlaying === null;
    })).toBe(true);
    expect((await state()).player?.status.status).toBe("idle");
    expect((await windowInfo()).visible).toBe(false);
  }, TEST_LIMIT);

  test("leaving_the_mode_pauses_and_coming_back_shows_it_paused", async () => {
    await reset();
    await add("lineaplay01");
    expect((await ctl("player", "play", "0")).code).toBe(0);
    expect(await until(async () => {
      const s = await state();
      return s.player?.status.status === "playing" && (s.positionMs ?? 0) > 3_000;
    })).toBe(true);
    expect((await ctl("player", "leave")).code).toBe(0);
    expect(await until(async () => (await state()).player?.status.status === "paused" && (await surface()) !== "youtube")).toBe(true);
    const left = (await state()).positionMs ?? 0;
    await Bun.sleep(1_000);
    expect((await state()).positionMs).toBe(left);
    expect((await ctl("player", "open")).code).toBe(0);
    expect(await surfaceIs("youtube")).toBe(true);
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    // The frame cues the video where it was left, and reads 0 while cued: still that point.
    await Bun.sleep(1_500);
    const back = await state();
    console.log(`MEASURE back ${process.platform}: left ${left} ms, back ${back.positionMs} ms`);
    expect(back.player?.status.status).toBe("paused");
    expect(back.nowPlaying?.videoId).toBe("lineaplay01");
    expect(back.nowPlaying?.playing).toBe(false);
    expect(Math.abs((back.positionMs ?? 0) - left)).toBeLessThanOrEqual(500);
  }, TEST_LIMIT);

  test("playing_from_the_queue_reopens_the_mode", async () => {
    await reset();
    await add("lineaplay01");
    expect((await ctl("player", "play", "0")).code).toBe(0);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect((await ctl("window", "--hide")).code).toBe(0);
    expect(await until(async () => (await state()).player?.shown === false)).toBe(true);
    const refused = await ctl("action", "play");
    expect(refused.code).toBe(1);
    expect(refused.output).toEqual({ error: "not applied" });
    expect((await ctl("player", "play", "0")).code).toBe(0);
    expect(await until(async () => (await windowInfo()).visible)).toBe(true);
    expect(await surfaceIs("youtube")).toBe(true);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
  }, TEST_LIMIT);

  test("an_ad_never_moves_the_active_line", async () => {
    await reset();
    await add("lineaadvid1");
    expect((await ctl("player", "play", "0")).code).toBe(0);
    expect(await until(async () => (await state()).nowPlaying?.videoId === "lineaadvid1")).toBe(true);
    const started = Date.now();
    expect((await ctl("wait", "--state", "found", "--timeout", "3000")).code).toBe(0);
    // Through the ad: the content stays at 0, under its first line (1 s), with no active line.
    const samples: [number, string, number | null, number | null][] = [];
    let last = await state();
    while (Date.now() - started < 15_000) {
      last = await state();
      if (last.player?.status.status === "playing") break;
      samples.push([Date.now() - started, last.player?.status.status ?? "", last.positionMs, last.activeLine]);
      expect(last.positionMs ?? 0).toBeLessThan(500);
      expect(last.activeLine).toBeNull();
      await Bun.sleep(100);
    }
    console.log(`MEASURE ad ${process.platform}: ${samples.length} samples over ${samples.at(-1)?.[0]} ms, statuses ${[...new Set(samples.map((s) => s[1]))].join(",")}`);
    expect(samples.at(-1)![0]).toBeGreaterThanOrEqual(4_000);
    // After the ad, the content plays and its lines come.
    expect(await until(async () => (await state()).activeLine !== null, 10_000)).toBe(true);
  }, TEST_LIMIT);

  test("quota_error_never_falls_back_to_innertube", async () => {
    await reset();
    await openMode();
    try {
      expect((await ctl("player", "key", "quota")).code).toBe(0);
      const innertube = youtube!.innertubeHits();
      const dataApi = youtube!.dataApiHits();
      const cli = await ctl("player", "search", "linea player");
      expect(cli.code).toBe(1);
      expect(cli.output).toEqual({ error: "quota" });
      await searchInUi("linea player");
      expect(await until(async () => (await evaluate("document.querySelector('[data-search-error]')?.dataset.searchError ?? ''")) === "quota")).toBe(true);
      expect(youtube!.dataApiHits()).toBeGreaterThan(dataApi);
      // A refused key is its own error, and never the InnerTube either.
      expect((await ctl("player", "key", "bad")).code).toBe(0);
      expect((await ctl("click", "[data-action=search]")).code).toBe(0);
      expect(await until(async () => (await evaluate("document.querySelector('[data-search-error]')?.dataset.searchError ?? ''")) === "key-rejected")).toBe(true);
      expect(youtube!.innertubeHits()).toBe(innertube);
    } finally {
      await ctl("player", "key", "--clear");
    }
  }, TEST_LIMIT);

  test("a_popup_from_the_frame_opens_no_window", async () => {
    await reset();
    await openMode();
    const url = "https://www.youtube.com/watch?v=lineaplay01";
    const before = (await state()).control.openedUrls.filter((u) => u === url).length;
    expect(await evaluate("(() => { const f = document.querySelector('iframe[data-yt-player]'); f.contentWindow.postMessage({ linea: 1, test: 'open' }, new URL(f.src).origin); return 'sent'; })()")).toBe("sent");
    expect(await until(async () => (await state()).control.openedUrls.filter((u) => u === url).length > before)).toBe(true);
    await Bun.sleep(500);
    expect((await state()).control.windows).toBe(1);
  }, TEST_LIMIT);

  test("transport_from_the_lyrics_drives_the_player", async () => {
    await reset();
    await add("lineaplay01");
    expect((await ctl("player", "play", "0")).code).toBe(0);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect((await ctl("wait", "--state", "found", "--timeout", String(HANG))).code).toBe(0);
    expect((await ctl("player", "leave")).code).toBe(0);
    expect(await until(async () => (await state()).player?.status.status === "paused" && ["column", "wide"].includes(await surface()))).toBe(true);
    // The lyrics' own play button: the mode opens again before the player plays.
    expect((await ctl("click", "[data-action=playPause]")).code).toBe(0);
    expect(await surfaceIs("youtube")).toBe(true);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
  }, TEST_LIMIT);

  test("bar_to_player_and_back_keeps_the_bar_locked", async () => {
    await reset();
    await add("lineaplay01");
    expect((await ctl("player", "play", "0")).code).toBe(0);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect((await ctl("wait", "--state", "found", "--timeout", String(HANG))).code).toBe(0);
    expect((await ctl("player", "leave")).code).toBe(0);
    expect((await ctl("window", "--size", "600x600")).code).toBe(0);
    expect(await surfaceIs("column")).toBe(true);
    await evaluate(RECORD_RESIZES);
    // The window's own "shrink to the bar".
    expect((await ctl("click", "[data-action=dock]")).code).toBe(0);
    expect(await surfaceIs("bar")).toBe(true);
    expect(await until(async () => existsSync(join(process.env.LINEA_CONFIG_DIR ?? "", "settings.json")) && settings().dockLocked)).toBe(true);
    const docked = await resizes();
    const bar = await windowInfo();
    await evaluate(RECORD_RESIZES);
    const openAt = await now();
    expect((await ctl("player", "open")).code).toBe(0);
    expect(await surfaceIs("youtube")).toBe(true);
    expect(await until(async () => (await windowInfo()).height >= 520)).toBe(true);
    await Bun.sleep(1_000);
    const entered = await resizes();
    const player = await windowInfo();
    await evaluate(RECORD_RESIZES);
    const leaveAt = await now();
    expect((await ctl("player", "leave")).code).toBe(0);
    expect(await surfaceIs("bar")).toBe(true);
    expect(await until(async () => (await windowInfo()).height <= 90)).toBe(true);
    // Any late or stray event lands in this second.
    await Bun.sleep(1_500);
    const left = await resizes();
    console.log(`MEASURE resizes ${process.platform} bar: dock ${JSON.stringify(docked)} open at ${openAt} enter ${JSON.stringify(entered)} leave at ${leaveAt} ${JSON.stringify(left)} window ${JSON.stringify(await windowInfo())}`);
    expect(await surface()).toBe("bar");
    expect(settings().dockLocked).toBe(true);
    expect(landedInOneStep(entered, bar, player)).toBe(true);
    expect(landedInOneStep(left, player, bar)).toBe(true);
    // Back to a tall window: dragging the bar taller unlocks it.
    expect((await ctl("window", "--size", "600x600")).code).toBe(0);
    expect(await until(async () => !settings().dockLocked)).toBe(true);
  }, TEST_LIMIT);

  test("mini_player_to_player_and_back", async () => {
    await reset();
    try {
      expect((await ctl("fake", "--title", "zzqx linea sem letra", "--artist", "Ninguém", "--duration", "180000", "--position", "0")).code).toBe(0);
      expect((await ctl("wait", "--state", "not-found", "--timeout", String(HANG))).code).toBe(0);
      expect(await surfaceIs("nolyrics")).toBe(true);
      const mini = async () => {
        const { width, height } = await windowInfo();
        return width === 320 && height === 590;
      };
      expect(await until(mini)).toBe(true);
      const small = await windowInfo();
      await evaluate(RECORD_RESIZES);
      const openAt = await now();
      expect((await ctl("player", "open")).code).toBe(0);
      expect(await surfaceIs("youtube")).toBe(true);
      expect(await until(async () => {
        const { width, height } = await windowInfo();
        return width >= 480 && height >= 520;
      })).toBe(true);
      await Bun.sleep(1_000);
      const entered = await resizes();
      const player = await windowInfo();
      await evaluate(RECORD_RESIZES);
      const leaveAt = await now();
      expect((await ctl("player", "leave")).code).toBe(0);
      expect(await surfaceIs("nolyrics")).toBe(true);
      expect(await until(mini)).toBe(true);
      await Bun.sleep(1_500);
      const left = await resizes();
      console.log(`MEASURE resizes ${process.platform} mini: open at ${openAt} enter ${JSON.stringify(entered)} leave at ${leaveAt} ${JSON.stringify(left)} window ${JSON.stringify(await windowInfo())}`);
      expect(await mini()).toBe(true);
      expect(landedInOneStep(entered, small, player)).toBe(true);
      expect(landedInOneStep(left, player, small)).toBe(true);
    } finally {
      await ctl("fake", "--clear");
    }
  }, TEST_LIMIT);
});
