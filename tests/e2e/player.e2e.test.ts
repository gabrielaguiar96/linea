// Linea's own YouTube player end to end, in the background, on Linux, macOS and Windows: the real
// frame (player::frame, from http://localhost) runs the fake `YT.Player` (yt-fake.js, LINEA_YT_FAKE=1),
// the searches go to a local YouTube Music (tests/media/youtube-fake.ts) and the lyrics to a
// local LRCLIB (tests/media/lrclib-fake.ts). Driven by the control CLI only.
//
// Its own app instance (the lyric sources and the searches are the fakes for the app's whole life).
// LINEA_E2E_PLAYER=1 selects it, and then a missing piece of the setup fails it:
//   LINEA_E2E=1 LINEA_E2E_PLAYER=1 LINEA_YT_FAKE=1 \
//     LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
//     LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/player.e2e.test.ts"
// On macOS and Windows, `bun scripts/run-app.ts bun test tests/e2e/player.e2e.test.ts` in place of
// run-linux.sh (CI only: it opens the app's window).
// Lines starting with `MEASURE` are the per-OS measurements (origins, resize events) the plan records.
//
// Waits are for a state or an event, with one kind of exception: a check that something does NOT
// happen (the clock stays frozen while paused, a popup opens no second window, no late or stray resize
// event follows a landing) has no event to wait for, so it watches for a fixed time; an event after
// that window would be missed, which is why those windows are generous (`QUIET_MS`).
// Every test starts from the same state (`reset`): no track, an empty queue, the mode closed, the bar
// released, the window shown as the mini-player that nothing playing is (320 × 528), and the mode's
// remembered size at its default, so each one also passes alone (`bun test … -t <name>`). The size
// before the mini-player comes back when a track plays, so a test that waits for a surface sizes the
// window itself once its track plays.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { launchChrome } from "../media/cdp";
import { startLrclibFake } from "../media/lrclib-fake";
import { startToneServer } from "../media/tone-server";
import { COMPACT_DEBOUNCE_MS, COMPACT_SIZES } from "../../src/lib/autoCompact";
import { STRINGS } from "../../src/lib/i18n";
import { PLAYER_DEFAULT_SIZE, besideHeight } from "../../src/player/layout";
import { RESULT_CARD_HEIGHT } from "../../src/player/searchFit";
import { along, cutAtTop, lineOn, nextStep, nextTop, preferMotion, saidStep, saidTop, twoMovements } from "./line-step";
import { THE_CURE, lineaE2ELyrics } from "./lyrics-fake";
import { SYNC_PILL_BAND } from "../../src/lib/syncPill";
import { type Pill, PILL_PROBE, clear } from "./pill-probe";
import { RECORDER, type Resize, between, resizes, windowIsWith } from "./resize-recorder";
import { CATALOG, startYouTubeFake, type YouTubeFake } from "../media/youtube-fake";
import { okWith } from "./ctl-ok";
import { cornerAt, insets, invoked as invokedIn, placedOnScreen } from "./screen-place";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
/** `ctl` that must work: a failure says the app's answer. */
const ctlOk = okWith(ctl);

type Player = {
  queue: { videoId: string; unplayable?: string | null }[];
  current: number | null;
  status: { status: string; reason?: string };
  shown: boolean;
  visible: boolean;
  frameReady: boolean;
};
type State = {
  nowPlaying: { source: string; title: string; videoId?: string | null; playing?: boolean; positionAtMs?: number } | null;
  positionMs: number | null;
  activeLine: number | null;
  lyrics: { status: string };
  player: Player | null;
  control: { openedUrls: string[]; windows: number; pid: number };
};
const state = async () => (await ctl("state")).output as State;
const windowInfo = async () => (await ctl("window")).output as { width: number; height: number; visible: boolean; minimized: boolean };

/** Every wait below is for a state or an event; this limit only stops a hang, it is not a budget. */
const HANG = 60_000;
/** The bound of one step the app takes at once (a hide: the player stops and the frame leaves the
 *  page), measured from the command; a hang is not waited for. */
const STEP_MS = 5_000;
/** How long a check that nothing happens watches (see the header). */
const QUIET_MS = 1_000;
/** `control::log::EXIT_LINE`: a control build's stderr line when `RunEvent::Exit` runs. */
const EXIT_LINE = "linea: RunEvent::Exit";
/** `player::window::POPUP_GAP_MS`. */
const POPUP_GAP_MS = 5_000;
/** `linea_core::player::UNSTARTED_LIMIT_MS`: how long a load stays unstarted before it is the anti-bot screen. */
const UNSTARTED_LIMIT_MS = 10_000;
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
  await ctlOk("player", "add", "--id", v.videoId, "--title", v.title, "--channel", v.channel, "--duration", String(v.durationS * 1000));
}

/** The mode open, with nothing asked of the player yet: no frame is mounted (`the_empty_mode…`). */
async function openMode() {
  await ctlOk("player", "open");
  expect(await surfaceIs("youtube")).toBe(true);
}

/** `body` with the app's next `resize_window` held (`hold.rs`), the gap a slow machine has there: `before` the window is
 *  asked, or `after` it has its size and before the page knows. It ends with `release`, or with the body whatever
 *  comes of it. */
async function holding(at: "before" | "after", body: (release: () => Promise<unknown>) => Promise<void>) {
  const release = () => ctlOk("hold", "--end");
  await ctlOk("hold", `--${at}`);
  try {
    await body(release);
  } finally {
    await release();
  }
}
const isHeld = () => until(async () => ((await ctl("hold")).output as { resizeHeld: boolean }).resizeHeld);

/** `body` with the page at the size it had, as on a slow machine: it sees the window's new size when it is over. Not a
 *  listener that stops the event: Chromium calls the window's own listeners in the order they were added, so the app's
 *  would hear it first. */
async function seeingLate(body: () => Promise<void>) {
  await evaluate(`(() => {
    const seen = { innerWidth, innerHeight };
    window.__seen = Object.keys(seen).map((key) => [key, Object.getOwnPropertyDescriptor(window, key)]);
    for (const key in seen) Object.defineProperty(window, key, { configurable: true, get: () => seen[key] });
    return 'late';
  })()`);
  try {
    await body();
  } finally {
    await evaluate("(() => { for (const [key, own] of window.__seen) Object.defineProperty(window, key, own); window.dispatchEvent(new Event('resize')); return 'on time'; })()");
  }
}

/** The system's player on a track with lyrics, whatever the window's size. */
async function playTheCure() {
  await ctlOk("fake", "--title", THE_CURE.title, "--artist", THE_CURE.artist, "--duration", String(THE_CURE.durationMs), "--position", "15000");
  await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
}

/** The regular window at `COLUMN`, on a system track's lyrics: they stay when the player stops. */
async function systemColumn() {
  await playTheCure();
  // The mini-player lets go first, to the size from before it: a mode opened sooner goes back to that one.
  expect(await until(async () => (await windowInfo()).height !== COMPACT_SIZES.idle.height)).toBe(true);
  expect(await windowAt(COLUMN)).toBe(true);
  expect(await surfaceIs("column")).toBe(true);
}

/** The mode open with a video playing, so with its frame up. */
async function openPlaying(id = "lineaplay01") {
  await add(id);
  await ctlOk("player", "play", "0");
  expect(await surfaceIs("youtube")).toBe(true);
  expect(await playerIs("playing", id)).toBe(true);
}

/** The mode's first size (`PLAYER_DEFAULT_SIZE`). */
const PLAYER_DEFAULT: [number, number] = [PLAYER_DEFAULT_SIZE.width, PLAYER_DEFAULT_SIZE.height];
/** The window a test sizes itself to for the regular window's surfaces (one column). */
const COLUMN = { width: 600, height: 600 };
const settingsFile = () => join(process.env.LINEA_CONFIG_DIR ?? "", "settings.json");

/** The window at `size`, asked again while something else (the mini-player letting go) still moves it. */
async function windowAt(size: { width: number; height: number }): Promise<boolean> {
  return until(async () => {
    const w = await windowInfo();
    if (w.width === size.width && w.height === size.height) return true;
    await ctlOk("window", "--size", `${size.width}x${size.height}`);
    return false;
  });
}

/** The mode's surface, read in one evaluation: the size its layout was computed from
 *  (`data-player-size`) and the page's inner size. */
const LAID_OUT = `JSON.stringify([document.querySelector('[data-player-size]')?.dataset.playerSize ?? '', innerWidth, innerHeight])`;
const laidOutIs = (read: string, size: { width: number; height: number }) =>
  read === JSON.stringify([`${size.width}x${size.height}`, size.width, size.height]);

/** The mode's surface laid out at `size`. The window's size and `innerWidth` land before the layout:
 *  it comes from a ResizeObserver, a frame or more later (on Windows, bands of 75 and 76 px were read
 *  with the page already at 1100 × 600), so a layout is read only once it says the size itself. */
async function laidOutAt(size: { width: number; height: number }): Promise<boolean> {
  return until(async () => laidOutIs(await evaluate(LAID_OUT), size));
}

/** The window at `size`, without asking for it (`windowIsWith`). */
const windowIs = windowIsWith(until, windowInfo);

const invoked = <T>(command: string, args: Record<string, unknown> = {}) => invokedIn<T>(evaluate, command, args);

/** The biggest window the screen holds, in whole pixels of the page. Read as the test's own: the app's `window_now`
 *  tells of a drag only once. */
async function screenRoom(): Promise<{ width: number; height: number }> {
  const { window, area } = await placedOnScreen(evaluate);
  // Windows lays its screens out in real pixels, over the window's own scale in the page.
  const scale = process.platform === "win32" ? window.scale : area.scale;
  return { width: Math.floor(area.width / scale), height: Math.floor(area.height / scale) };
}

/** The window's sizes since `from` and what the app answers about it: said by a fit that did not come. */
async function fitReport(from: number): Promise<string> {
  const window = { label: "main" };
  const asks = { room: await screenRoom(), maximized: await invoked("plugin:window|is_maximized", window), fullscreen: await invoked("plugin:window|is_fullscreen", window) };
  return JSON.stringify({ window: await windowInfo(), events: between(await resizes(evaluate), from), asks });
}

/** How far each side of the window is inside the work area, in the desktop's own units. */
async function onScreen(): Promise<{ left: number; top: number; right: number; bottom: number }> {
  const { window, area } = await placedOnScreen(evaluate);
  return insets(window, area, process.platform);
}

const same = (a: readonly number[], b: readonly number[]) => a.every((n, i) => Math.abs(n - b[i]) <= 1);

/** The mode's border dragged to `width` × `height` and let go: once the window hugs its content, the size it has is the
 *  one remembered. */
async function rememberedAfter(width: number, height: number): Promise<{ width: number; height: number }> {
  await ctlOk("window", "--drag", `${width}x${height}`);
  expect(await until(async () => {
    const now = await windowInfo();
    const kept = existsSync(settingsFile()) ? settings().lastPlayerSize : null;
    return besideHeight(now.width) === now.height && kept !== null && same(kept, [now.width, now.height]);
  })).toBe(true);
  return windowInfo();
}

/** Every test starts here: no fake track, an empty queue, the mode closed and its remembered size back
 *  at its default, the bar released, and the window shown as the mini-player of nothing playing. */
async function reset() {
  // A test that ran out of time let go of nothing.
  await ctlOk("hold", "--end");
  await ctlOk("fake", "--clear");
  await ctlOk("player", "clear");
  if (!(await windowInfo()).visible) await ctlOk("player", "open");
  if ((await state()).player?.shown) await ctlOk("player", "leave");
  expect(await until(async () => (await surface()) !== "youtube" && (await state()).player?.shown === false)).toBe(true);
  // The mode's remembered size: the one its border was last dragged to.
  const kept = existsSync(settingsFile()) ? settings().lastPlayerSize : null;
  if (kept !== null && !same(kept, PLAYER_DEFAULT)) {
    await ctlOk("player", "open");
    expect(await until(async () => {
      const now = await windowInfo();
      return now.width >= 480 && laidOutIs(await evaluate(LAID_OUT), now);
    })).toBe(true);
    // A drag to the size it has is none.
    const { width, height } = await windowInfo();
    if (same([width, height], PLAYER_DEFAULT)) await rememberedAfter(1000, 480);
    await rememberedAfter(...PLAYER_DEFAULT);
    expect(settings().lastPlayerSize).toEqual(PLAYER_DEFAULT);
    await ctlOk("player", "leave");
    expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
  }
  // A bar left locked (a test that failed on it): nothing playing there is the bar, never the
  // mini-player. Dragged taller than a bar, it is released, as at the end of `bar_to_player_and_back…`.
  if (existsSync(settingsFile()) && settings().dockLocked) {
    const { width, height } = await windowInfo();
    await ctlOk("window", "--drag", `${width}x${height === 400 ? 401 : 400}`);
    expect(await until(async () => !settings().dockLocked)).toBe(true);
  }
  // Nothing playing is the mini-player.
  expect(await surfaceIs("idle")).toBe(true);
  expect(await windowIs(COMPACT_SIZES.idle)).toBe(true);
}

/** The search tab with `query` typed and searched, as a person does it (no synthetic input events
 *  beyond the input's own `input`). */
async function searchInUi(query: string) {
  await ctlOk("click", "[data-player-tab=search]");
  expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-search-input]'))")) === "true")).toBe(true);
  await evaluate(
    `(() => { const input = document.querySelector('[data-search-input]'); input.value = ${JSON.stringify(query)}; input.dispatchEvent(new Event('input', { bubbles: true })); return 'typed'; })()`,
  );
  await ctlOk("click", "[data-action=search]");
}

/** Whether the first `n` search results each have their picture drawn (every `img` of the card loaded
 *  and decoded; a card with no `img` is a blank plate, not drawn). */
const ROW_ART_DRAWN = (n: number) =>
  `String((() => { const rows = [...document.querySelectorAll('[data-result-index]')].slice(0, ${n}); return rows.length === ${n} && rows.every((r) => { const imgs = [...r.querySelectorAll('[data-thumb] img')]; return imgs.length > 0 && imgs.every((i) => i.complete && i.naturalWidth > 0); }); })())`;

/** Where each search card's ＋ sits in a card narrower than `SEARCH.addBesideMin` (the panel beside the
 *  video at 960 wide): inside its card, at its right (within the card's 10 px padding), centred on the
 *  title's row (its centre between the title's top and bottom), with the subtitle under it; and each card
 *  keeps its one height (`RESULT_CARD_HEIGHT`), never taller for a ＋ wrapped below the text. In a card
 *  under 296 px (the panel at 810 wide), the ＋ is under the text, on its left edge (`underText`), and the title has the
 *  whole width. With the layout and the panel's width. */
const ADD_PLACEMENT = `JSON.stringify({ layout: document.querySelector('[data-player-layout]')?.dataset.playerLayout ?? '', panel: Math.round(document.querySelector('[data-result-index]')?.closest('.yt__panel')?.getBoundingClientRect().width ?? -1), cards: [...document.querySelectorAll('[data-result-index]')].map((li) => { const card = li.firstElementChild.getBoundingClientRect(); const add = li.querySelector('[data-action=resultAdd]').getBoundingClientRect(); const title = li.querySelector('[data-title]').getBoundingClientRect(); const detail = li.querySelector('[data-kind]').parentElement; const sub = detail.getBoundingClientRect(); const mid = (add.top + add.bottom) / 2; const st = getComputedStyle(detail); const ctx = document.createElement('canvas').getContext('2d'); ctx.font = st.font; const m = ctx.measureText(detail.textContent); const inkTop = sub.top + (parseFloat(st.lineHeight) - m.fontBoundingBoxAscent - m.fontBoundingBoxDescent) / 2 + m.fontBoundingBoxAscent - m.actualBoundingBoxAscent; return { height: Math.round(card.height), inside: add.left >= card.left && add.right <= card.right && add.top >= card.top && add.bottom <= card.bottom, right: Math.round(card.right - add.right), titleRow: mid >= title.top && mid <= title.bottom && add.left >= title.right, underAdd: sub.top >= title.bottom - 0.5 && inkTop >= add.bottom - 0.5, underText: add.top >= sub.bottom - 0.5 && Math.abs(add.left - title.left) <= 0.5 }; }) })`;

/** Every card's ＋ where `ADD_PLACEMENT` wants it: inside its card, 10 px from its right, on the title's row,
 *  and the detail right under the title with its ink clear of the ＋ (`underAdd`). */
function expectAddPlacement(seen: { layout: string; cards: { height: number; inside: boolean; right: number; titleRow: boolean; underAdd: boolean; underText: boolean }[] }, layout: string, count: number) {
  expect(seen.layout).toBe(layout);
  expect(seen.cards).toEqual(Array(count).fill({ height: RESULT_CARD_HEIGHT, inside: true, right: 10, titleRow: true, underAdd: true, underText: false }));
}

/** Elements inside a glass card (a search result's or a queue item's, `backdrop-filter`) that carry a
 *  CSS `filter`: WebKitGTK's software path paints such a nested filter as a transparent block at the
 *  window's top-left (measured over the ✕ in the real-YouTube captures), so there must be none. */
const CARD_FILTERS = `JSON.stringify([...document.querySelectorAll('[data-result-index] *, [data-queue-index] *')].filter((e) => getComputedStyle(e).filter !== 'none').map((e) => e.tagName + '.' + (e.getAttribute('class') ?? '')))`;

/** Each search result's length, and whether it is whole: never cut to "…" (`scrollWidth` within its
 *  box) and inside its card; the channel's name gives way instead. With the layout. */
const RESULT_LENGTHS = `JSON.stringify({ layout: document.querySelector('[data-player-layout]')?.dataset.playerLayout ?? '', lengths: [...document.querySelectorAll('[data-result-index]')].map((r) => { const d = r.querySelector('[data-duration]'); if (!d) return null; const box = r.getBoundingClientRect(); const b = d.getBoundingClientRect(); return [d.textContent.trim(), d.scrollWidth <= d.clientWidth + 0.5 && b.width > 0 && b.right <= box.right + 0.5]; }) })`;

type Landing = { width: number; height: number };

/** The page's clock, the recorder's time base (`RECORDER`). */
const now = async () => Number(await evaluate("Math.round(performance.now())"));
const at = ([, w, h]: Resize, size: Landing) => w === size.width && h === size.height;

/** No resize for `QUIET_MS`: whatever the last step caused is in, before the next step's mark, so a
 *  late event of one step is never counted in the next. */
async function quiet(): Promise<void> {
  expect(await until(async () => (await now()) - ((await resizes(evaluate)).at(-1)?.[0] ?? 0) >= QUIET_MS)).toBe(true);
}

/** A step's own events until the window is at `end` (an event there), then quiet. */
async function landsAt(from: number, end: Landing): Promise<void> {
  expect(await until(async () => between(await resizes(evaluate), from).some((event) => at(event, end)))).toBe(true);
  await quiet();
}

/**
 * The window landed in one step: before its first event at `end`, only echoes (the size it started
 * from, with the page still on the surface it started on: nothing moved yet); from that event on,
 * only `end`. A size on the way, or a bounce back after landing, fails.
 */
function landedInOneStep(events: Resize[], start: Landing & { surface: string }, end: Landing): boolean {
  const landing = events.findIndex((event) => at(event, end));
  if (landing < 0) return false;
  return events.slice(0, landing).every((event) => at(event, start) && event[3] === start.surface) && events.slice(landing).every((event) => at(event, end));
}

function settings(): { dockLocked: boolean; lastPlayerSize: [number, number] | null } {
  return JSON.parse(readFileSync(settingsFile(), "utf8"));
}

/** One line every 2 s from 1 s, so a clock that moves shows a line within 2 s. */
const lyricsFor = lineaE2ELyrics;

const lrclibUrl = process.env.LINEA_LRCLIB_URL;
const innertubeUrl = process.env.LINEA_INNERTUBE_URL;

describe.if(process.env.LINEA_E2E_PLAYER === "1")("YouTube player, in the background", () => {
  let lyrics: { stop: () => void } | null = null;
  let youtube: YouTubeFake | null = null;
  beforeAll(() => {
    if (!lrclibUrl || process.env.LINEA_NETEASE_URL !== lrclibUrl) throw new Error("LINEA_LRCLIB_URL and LINEA_NETEASE_URL must name one local fake (AGENTS.md)");
    if (!innertubeUrl) throw new Error("LINEA_INNERTUBE_URL must name the local YouTube Music (AGENTS.md)");
    if (process.env.LINEA_YT_FAKE !== "1") throw new Error("the app must run with LINEA_YT_FAKE=1");
    if (!process.env.LINEA_CONFIG_DIR) throw new Error("the app must run with its own LINEA_CONFIG_DIR (run-linux.sh, run-app.ts)");
    const sync = readFileSync(join(import.meta.dir, "../media/fixtures/sync-fixture.lrc"), "utf8");
    lyrics = startLrclibFake(Number(new URL(lrclibUrl).port), [
      THE_CURE,
      lyricsFor("Linea player one", 20),
      lyricsFor("Linea player two", 20),
      lyricsFor("Linea player ad", 30),
      lyricsFor("Linea stalled ad", 30),
      // The system player's song (MPRIS, a 120 s tone in Chrome) of the regular window's search.
      {
        title: "Linea system song",
        artist: "Linea E2E",
        durationMs: 120_000,
        lrc: Array.from({ length: 59 }, (_, i) => `[${String(Math.floor((1 + 2 * i) / 60)).padStart(2, "0")}:${String((1 + 2 * i) % 60).padStart(2, "0")}.00] linea system song line ${i + 1}`).join("\n"),
      },
      { title: "Linea sync fixture", artist: "Linea E2E", durationMs: 44_000, lrc: sync },
      // Lyrics without timing (the sync, with no audio here, leaves them so): the pill that stays.
      { title: "Linea sync plain", artist: "Linea E2E", durationMs: 44_000, lrc: sync, plain: true },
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
    // The frame is mounted by the first video asked for.
    await add("lineaplay01");
    await ctlOk("player", "play", "0");
    expect(await surfaceIs("youtube")).toBe(true);
    const frameSrc = () => evaluate("document.querySelector('iframe[data-yt-player]')?.getAttribute('src') ?? ''");
    expect(await until(async () => /^http:\/\/localhost:\d+\/yt-frame\.html$/.test(await frameSrc()))).toBe(true);
    const src = await frameSrc();
    // frame -> page: the frame's `ready` reached `player_frame_ready` through the page's origin check.
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    // page -> frame: a `Load` passes the frame's origin check, and its reports come back.
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    // The origins each side sees, for the record (the probe is answered to "*").
    await evaluate("(() => { document.querySelector('iframe[data-yt-player]').contentWindow.postMessage({ linea: 1, test: 'probe' }, '*'); return 'sent'; })()");
    expect(await until(async () => (await evaluate("String(!!window.__lineaProbe)")) === "true")).toBe(true);
    const page = await evaluate("location.origin");
    const fromFrame = JSON.parse(await evaluate("JSON.stringify(window.__lineaFrameOrigins)")) as Record<string, number>;
    const probe = JSON.parse(await evaluate("JSON.stringify(window.__lineaProbe)")) as { seen: string; origin: string; ancestor: string | null; referrer: string; parentOrigin: string | null };
    console.log(`MEASURE origins ${process.platform}: ${JSON.stringify({ page, src, frameMessagesByOrigin: fromFrame, frameSeesPageAs: probe.seen, frameOrigin: probe.origin, ancestor: probe.ancestor, referrer: probe.referrer, frameParentOrigin: probe.parentOrigin })}`);
    expect(Object.keys(fromFrame)).toEqual([probe.origin]);
    expect(probe.seen).toBe(probe.parentOrigin!);
  }, TEST_LIMIT);

  test("search_queue_play_and_the_player_owns_the_clock", async () => {
    await reset();
    await openMode();
    const before = youtube!.searchHits();
    const found = await ctl("player", "search", "linea player");
    expect(found.code).toBe(0);
    const results = (found.output as { results: { videoId: string; kind: string; durationMs: number }[] }).results;
    expect(results.map((r) => r.videoId)).toEqual(["lineaplay01", "lineaplay02", "lineablock1", "lineaadvid1"]);
    expect(results.map((r) => r.kind)).toEqual(["video", "video", "video", "video"]);
    // The length comes from YouTube Music's queue call (`music/get_queue`), not from the search.
    expect(results.map((r) => r.durationMs)).toEqual([20_000, 20_000, 20_000, 30_000]);
    expect(youtube!.searchHits()).toBe(before + 1);
    // The same search in the UI: the thumbnails that start playback are at least 120 × 70.
    await searchInUi("linea player");
    expect(await until(async () => (await evaluate("String(document.querySelectorAll('[data-result-index]').length)")) === "4")).toBe(true);
    const thumbs = JSON.parse(
      await evaluate("JSON.stringify([...document.querySelectorAll('[data-result-index] [data-thumb]')].map((e) => { const r = e.getBoundingClientRect(); return [r.width, r.height]; }))"),
    ) as [number, number][];
    console.log(`MEASURE thumbnails ${process.platform}: ${JSON.stringify(thumbs)}`);
    expect(thumbs).toHaveLength(4);
    for (const [w, h] of thumbs) expect(w >= 120 && h >= 70).toBe(true);
    // Each video's frame (`i.ytimg.com`'s shape, served by the fake: the largest, 800 × 450) comes
    // through the app's `data:` command and is drawn.
    expect(await until(async () => (await evaluate(ROW_ART_DRAWN(4))) === "true", 10_000)).toBe(true);
    expect(await evaluate("JSON.stringify([...document.querySelectorAll('[data-result-index] [data-thumb] img')].map((i) => [i.naturalWidth, i.naturalHeight]))")).toBe(JSON.stringify(Array(4).fill([800, 450])));
    // Beside the video (the mode's first size), the card's text column is narrow: the badge, the
    // channel and the length share one line, and the length stays whole.
    expect(JSON.parse(await evaluate(RESULT_LENGTHS))).toEqual({ layout: "beside", lengths: [["· 0:20", true], ["· 0:20", true], ["· 0:20", true], ["· 0:30", true]] });
    // Each card says it is a video, as YouTube Music does, and has its ＋ (the queue is right here).
    expect(await evaluate("JSON.stringify([...document.querySelectorAll('[data-result-index] [data-kind]')].map((e) => e.dataset.kind))")).toBe(JSON.stringify(["video", "video", "video", "video"]));
    expect(await evaluate("String(document.querySelectorAll('[data-result-index] [data-action=resultAdd]').length)")).toBe("4");
    // Its ＋ at the card's right, on the title's row, and no card taller for it.
    const placed = JSON.parse(await evaluate(ADD_PLACEMENT));
    console.log(`MEASURE add ${process.platform} 960x480: ${JSON.stringify(placed)}`);
    expectAddPlacement(placed, "beside", 4);
    // "Play" on the first result: added next and played, in one step; the lyrics' 3 s run from the click.
    const sent = Date.now();
    await ctlOk("click", '[data-result-index="0"] [data-action=resultPlay]');
    expect(await until(async () => {
      const s = await state();
      return s.nowPlaying?.source === "linea:youtube" && s.nowPlaying.videoId === "lineaplay01";
    }, 3_000)).toBe(true);
    const waited = await ctl("wait", "--state", "found", "--timeout", String(Math.max(1, 3_000 - (Date.now() - sent))));
    expect(waited.code).toBe(0);
    console.log(`MEASURE lyrics ${process.platform}: found ${Date.now() - sent} ms after the play click`);
    expect(Date.now() - sent).toBeLessThan(3_000);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    // The clock moves: how far over one second (a rate, so a fixed second by nature).
    const first = (await state()).positionMs ?? 0;
    await Bun.sleep(1_000);
    expect(((await state()).positionMs ?? 0) - first).toBeGreaterThan(500);
    expect(await until(async () => (await state()).activeLine !== null, 5_000)).toBe(true);
    // The lyrics tab shows it.
    await ctlOk("click", "[data-player-tab=lyrics]");
    expect(await until(async () => (await evaluate("String(!!document.querySelector('[data-active=\"true\"]'))")) === "true", 5_000)).toBe(true);
  }, TEST_LIMIT);

  test("the_first_play_after_entering_the_mode_is_not_lost", async () => {
    await reset();
    await add("lineaplay02");
    const closed = await state();
    expect(closed.player?.shown).toBe(false);
    // The mode is closed: playing opens it, and the `Load` waits for the frame's late `onReady`.
    await ctlOk("player", "play", "0");
    expect(await surfaceIs("youtube")).toBe(true);
    expect(await playerIs("playing", "lineaplay02")).toBe(true);
    expect((await state()).nowPlaying?.playing).toBe(true);
  }, TEST_LIMIT);

  test("the_empty_mode_opens_on_the_search_with_the_empty_cover", async () => {
    // Nothing in the queue: the search in the panel, and the empty cover where the video goes, with no
    // player mounted under it (nothing is ever drawn over one). The first video asked for mounts it.
    await reset();
    await openMode();
    const probe = "JSON.stringify({ search: !!document.querySelector('[data-search-input]'), empty: !!document.querySelector('[data-yt-empty]'), frame: !!document.querySelector('iframe[data-yt-player]') })";
    const seen = async () => JSON.parse(await evaluate(probe)) as { search: boolean; empty: boolean; frame: boolean };
    expect(await until(async () => (await seen()).search)).toBe(true);
    expect(await seen()).toEqual({ search: true, empty: true, frame: false });
    expect((await state()).player?.frameReady).toBe(false);
    await add("lineaplay01");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect(await seen()).toEqual({ search: true, empty: false, frame: true });
    // The queue emptied: the player stays, and the empty cover never comes back over it.
    await ctlOk("player", "clear");
    expect(await until(async () => (await state()).player?.queue.length === 0)).toBe(true);
    await Bun.sleep(QUIET_MS);
    expect(await seen()).toEqual({ search: true, empty: false, frame: true });
  }, TEST_LIMIT);

  test("without_lyrics_the_panel_shows_what_comes_next", async () => {
    await reset();
    for (const [id, title] of [["lineaplay01", "zzqx linea sem letra"], ["lineaplay02", ""], ["lineaadvid1", ""]] as const) {
      if (title === "") await add(id);
      else await ctlOk("player", "add", "--id", id, "--title", title, "--channel", "Ninguém", "--duration", "20000");
    }
    await ctlOk("player", "play", "0");
    await ctlOk("wait", "--state", "not-found", "--timeout", String(HANG));
    const probe = "JSON.stringify({ says: document.querySelector('[data-queue-intro]')?.textContent.trim() ?? null, header: document.querySelector('[data-queue-header]')?.textContent.trim() ?? null, rows: [...document.querySelectorAll('[data-queue-index]')].map((e) => Number(e.dataset.queueIndex)) })";
    type Panel = { says: string | null; header: string | null; rows: number[] };
    const seen: { panel: Panel | null } = { panel: null };
    expect(await until(async () => {
      seen.panel = JSON.parse(await evaluate(probe)) as Panel;
      return seen.panel.says !== null;
    })).toBe(true);
    expect([STRINGS.en.noLyrics, STRINGS["pt-BR"].noLyrics] as string[]).toContain(seen.panel!.says!);
    expect(seen.panel!.header).toMatch(/· 2$/);
    expect(seen.panel!.rows).toEqual([1, 2]);
    // The rows' own actions: removing one, then the other, leaves the sentence alone.
    await ctlOk("click", '[data-queue-index="1"] [data-action=queueRemove]');
    expect(await until(async () => (JSON.parse(await evaluate(probe)) as Panel).rows.length === 1)).toBe(true);
    await ctlOk("click", '[data-queue-index="1"] [data-action=queueRemove]');
    expect(await until(async () => {
      const now = JSON.parse(await evaluate(probe)) as Panel;
      return now.rows.length === 0 && now.says === null;
    })).toBe(true);
    const alone = await evaluate("document.querySelector('.yt__panel')?.textContent.trim() ?? ''");
    expect([STRINGS.en.noLyrics, STRINGS["pt-BR"].noLyrics] as string[]).toContain(alone);
  }, TEST_LIMIT);

  test("the_video_is_never_covered", async () => {
    await reset();
    await openPlaying();
    for (const [size, mode] of [["1100x600", "beside"], ["520x700", "below"]] as const) {
      await ctlOk("window", "--size", size);
      const probe = `(() => { const f = document.querySelector('iframe[data-yt-player]'); const s = document.querySelector('[data-player-layout]'); const layout = s?.dataset.playerLayout ?? ''; const laidOut = s?.dataset.playerSize ?? ''; if (!f) return JSON.stringify({ layout, laidOut, hits: -1 }); const r = f.getBoundingClientRect(); let hits = 0; for (let i = 0; i < 5; i += 1) for (let j = 0; j < 5; j += 1) { if (document.elementFromPoint(r.left + (r.width * (i + 0.5)) / 5, r.top + (r.height * (j + 0.5)) / 5) === f) hits += 1; } const b = document.querySelector('.yt [data-backdrop-veil]'); const backdropFirst = !!b && (b.compareDocumentPosition(f) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0; const backdropZ = b ? getComputedStyle(b).zIndex : null; return JSON.stringify({ layout, laidOut, hits, backdropFirst, backdropZ, x: r.left, y: r.top, width: r.width, height: r.height, innerWidth, innerHeight }); })()`;
      type Grid = { layout: string; laidOut: string; hits: number; backdropFirst: boolean; backdropZ: string | null; x: number; y: number; width: number; height: number; innerWidth: number; innerHeight: number };
      const seen: { grid: Grid | null } = { grid: null };
      // Settled: the requested layout, laid out at the size asked for (`laidOutAt`: the window's size
      // lands before the layout), and the same box twice in a row.
      expect(await until(async () => {
        const a = JSON.parse(await evaluate(probe)) as Grid;
        await Bun.sleep(300);
        const b = JSON.parse(await evaluate(probe)) as Grid;
        seen.grid = b;
        return a.layout === mode && a.laidOut === size && JSON.stringify(a) === JSON.stringify(b);
      })).toBe(true);
      const grid = seen.grid!;
      console.log(`MEASURE grid ${process.platform} ${size}: ${JSON.stringify(grid)} window ${JSON.stringify(await windowInfo())}`);
      expect(grid.hits).toBe(25);
      // `elementFromPoint` does not see a layer with `pointer-events: none`: the backdrop (which has it)
      // must come before the frame in the document and set no z-index, so it can only paint under it.
      expect(grid.backdropFirst).toBe(true);
      expect(grid.backdropZ).toBe("auto");
      expect(grid.width).toBeGreaterThanOrEqual(480);
      expect(grid.height).toBeGreaterThanOrEqual(270);
    }
  }, TEST_LIMIT);

  test("the_video_area_wears_the_thumbnail_and_its_bands_drag", async () => {
    await reset();
    // A `data:` thumbnail, as the rig's: the fake catalog's videos have none.
    const thumbnail =
      "data:image/svg+xml;utf8," +
      encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" fill="#8f1d1d"/><circle cx="210" cy="88" r="52" fill="#d9d4cf"/></svg>');
    const v = video("lineaplay01");
    await ctlOk("player", "add", "--id", v.videoId, "--title", v.title, "--channel", v.channel, "--duration", String(v.durationS * 1000), "--thumbnail", thumbnail);
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await ctlOk("window", "--size", "1100x600");
    // The window's one background, the thumbnail blurred (`Backdrop`, read for this very thumbnail).
    const surface = `(() => { const s = document.querySelector('[data-player-layout]'); return JSON.stringify({ layout: s?.dataset.playerLayout ?? '', tinted: s?.dataset.playerTinted ?? '', filled: s?.dataset.playerBackdrop ?? '' }); })()`;
    expect(await until(async () => (await evaluate(surface)) === JSON.stringify({ layout: "beside", tinted: "true", filled: "true" }))).toBe(true);
    // The bands drag: each is a drag region, the topmost element at its centre, and clear of the video;
    // the video is still the topmost element at all 25 points.
    const probe = `(() => { const f = document.querySelector('iframe[data-yt-player]'); const r = f.getBoundingClientRect(); let hits = 0; for (let i = 0; i < 5; i += 1) for (let j = 0; j < 5; j += 1) if (document.elementFromPoint(r.left + (r.width * (i + 0.5)) / 5, r.top + (r.height * (j + 0.5)) / 5) === f) hits += 1; const bands = [...document.querySelectorAll('[data-player-band]')].map((b) => { const q = b.getBoundingClientRect(); const clear = q.right <= r.left || r.right <= q.left || q.bottom <= r.top || r.bottom <= q.top; return { drag: b.hasAttribute('data-tauri-drag-region'), top: document.elementFromPoint(q.left + q.width / 2, q.top + q.height / 2) === b, clear, height: q.height }; }); return JSON.stringify({ hits, bands }); })()`;
    // Read once laid out at 1100 × 600, in the same evaluation as the bands (`laidOutAt`): "beside"
    // already holds while the window is still growing, and the page's size lands before its layout
    // (measured on Windows: bands of 75 and 76 px with a page about 1009 px wide, then again with the
    // page already at 1100 × 600).
    type Bands = { hits: number; laidOut: string; bands: { drag: boolean; top: boolean; clear: boolean; height: number }[] };
    const sized = `(() => { const out = JSON.parse(${probe}); out.laidOut = ${LAID_OUT}; return JSON.stringify(out); })()`;
    const seen: { read: Bands | null } = { read: null };
    expect(await until(async () => {
      seen.read = JSON.parse(await evaluate(sized)) as Bands;
      return laidOutIs(seen.read.laidOut, { width: 1100, height: 600 });
    })).toBe(true);
    const read = seen.read!;
    console.log(`MEASURE bands ${process.platform} 1100x600: ${JSON.stringify(read)}`);
    expect(read.hits).toBe(25);
    // A size the program gave, so nothing fits it: the panel gives way to 320 and the video grows (748 × 421),
    // and of the 46 px left a third is over the video and the rest under the strip; then the 16 px left and
    // right of the video and the strip with its 13 px gap (`playerLayout`).
    expect(read.bands).toEqual([
      { drag: true, top: true, clear: true, height: 15 },
      { drag: true, top: true, clear: true, height: 31 },
      { drag: true, top: true, clear: true, height: 506 },
      { drag: true, top: true, clear: true, height: 506 },
    ]);
  }, TEST_LIMIT);

  test("ended_advances_and_a_blocked_video_is_skipped", async () => {
    await reset();
    for (const id of ["lineaplay01", "lineablock1", "lineaplay02"]) await add(id);
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await ctlOk("action", "seek", "19000");
    expect(await until(async () => {
      const s = await state();
      return s.player?.current === 2 && s.player.status.status === "playing" && s.nowPlaying?.videoId === "lineaplay02";
    })).toBe(true);
    expect((await state()).player?.queue[1].unplayable).toBe("embed-blocked");
    // The marked item can still be played on purpose: the mark goes, the video is tried again, and the
    // fake blocks it again, so it is marked again and the queue moves on.
    await ctlOk("click", "[data-player-tab=queue]");
    const playMarked = '[data-queue-index="1"] [data-action=queuePlay]';
    expect(await until(async () => (await evaluate(`String(document.querySelector('${playMarked}')?.disabled)`)) === "false")).toBe(true);
    // The frame's own error report for the blocked video, counted from here.
    expect(
      await evaluate(`(() => {
        window.__lineaBlockErrors = 0;
        if (!window.__lineaBlockWatch) {
          window.__lineaBlockWatch = true;
          window.addEventListener('message', (e) => {
            const f = document.querySelector('iframe[data-yt-player]');
            const s = e.data && e.data.linea === 1 ? e.data.snapshot : null;
            if (f && e.source === f.contentWindow && s && s.videoId === 'lineablock1' && s.error !== null) window.__lineaBlockErrors += 1;
          });
        }
        return 'watching';
      })()`),
    ).toBe("watching");
    await ctlOk("click", playMarked);
    expect(await until(async () => Number(await evaluate("String(window.__lineaBlockErrors)")) >= 1)).toBe(true);
    expect(await until(async () => {
      const s = await state();
      return s.player?.queue[1].unplayable === "embed-blocked" && s.player.current === 2 && s.nowPlaying?.videoId === "lineaplay02";
    })).toBe(true);
  }, TEST_LIMIT);

  test("the_anti_bot_error_stops_the_queue_and_marks_nothing", async () => {
    // YouTube's anti-bot screen: 150 whose errorCode "auth" comes after the error (the fake models the
    // measured lag): the frame waits for the code, so the video is not marked as embed-blocked and the
    // queue stops where it is, saying so.
    await reset();
    for (const id of ["lineaantibt", "lineaplay01"]) await add(id);
    await ctlOk("player", "play", "0");
    expect(await until(async () => {
      const s = await state();
      return s.player?.status.status === "failed" && s.player.status.reason === "anti-bot";
    })).toBe(true);
    const s = await state();
    expect(s.player?.queue.map((item) => item.unplayable ?? null)).toEqual([null, null]);
    expect(s.player?.current).toBe(0);
    // The surface says it as soon as the page has the state.
    expect(await until(async () => (await evaluate("document.querySelector('[data-player-reason]')?.dataset.playerReason ?? ''")) === "anti-bot", STEP_MS)).toBe(true);
  }, TEST_LIMIT);

  test("a_load_that_never_starts_is_the_anti_bot_screen", async () => {
    // The anti-bot screen's second form: the player stays unstarted (-1) with no data and no error.
    // After UNSTARTED_LIMIT_MS from the load the player says failed, anti-bot, and moves nothing.
    await reset();
    for (const id of ["lineastuck1", "lineaplay01"]) await add(id);
    const playedAt = Date.now();
    await ctlOk("player", "play", "0");
    expect(await until(async () => (await state()).player?.status.status === "loading")).toBe(true);
    const failed = await until(async () => {
      const s = await state();
      return s.player?.status.status === "failed" && s.player.status.reason === "anti-bot";
    }, UNSTARTED_LIMIT_MS + STEP_MS);
    const tookMs = Date.now() - playedAt;
    console.log(`MEASURE unstarted ${process.platform}: failed anti-bot ${tookMs} ms after the play command`);
    expect(failed).toBe(true);
    expect(tookMs).toBeGreaterThanOrEqual(UNSTARTED_LIMIT_MS);
    const s = await state();
    expect(s.player?.queue.map((item) => item.unplayable ?? null)).toEqual([null, null]);
    expect(s.player?.current).toBe(0);
    // The surface says it as soon as the page has the state.
    expect(await until(async () => (await evaluate("document.querySelector('[data-player-reason]')?.dataset.playerReason ?? ''")) === "anti-bot", STEP_MS)).toBe(true);
  }, TEST_LIMIT);

  test("the_strip_says_loading_and_the_video_stays_visible", async () => {
    // lineastuck1 stays unstarted with no data (the anti-bot screen's second form): while the player
    // says loading, the strip under the video says it, and the frame is still the topmost element at
    // all 25 points of the video (the same probe as `the_video_is_never_covered`).
    await reset();
    await openMode();
    for (const id of ["lineastuck1", "lineaplay01"]) await add(id);
    await ctlOk("player", "play", "0");
    const probe = `(() => { const s = document.querySelector('[data-player-layout]'); const status = s?.dataset.playerStatus ?? ''; const note = document.querySelector('.yt__strip [data-player-note]')?.textContent.trim() ?? null; const f = document.querySelector('iframe[data-yt-player]'); if (!f) return JSON.stringify({ status, note, hits: -1 }); const r = f.getBoundingClientRect(); let hits = 0; for (let i = 0; i < 5; i += 1) for (let j = 0; j < 5; j += 1) { if (document.elementFromPoint(r.left + (r.width * (i + 0.5)) / 5, r.top + (r.height * (j + 0.5)) / 5) === f) hits += 1; } return JSON.stringify({ status, note, hits, width: r.width, height: r.height }); })()`;
    type Read = { status: string; note: string | null; hits: number; width?: number; height?: number };
    const seen: { read: Read | null } = { read: null };
    // The loading text, in whichever language the runner's system has.
    const loading = [STRINGS.en.playerLoading, STRINGS["pt-BR"].playerLoading];
    // Read in one evaluation while loading lasts (UNSTARTED_LIMIT_MS from the load).
    const settled = await until(async () => {
      seen.read = JSON.parse(await evaluate(probe)) as Read;
      return seen.read.status === "loading" && loading.includes(seen.read.note ?? "") && seen.read.hits === 25;
    }, UNSTARTED_LIMIT_MS - 1_000);
    // Logged before any verdict, so a failure still says what the strip and the frame were.
    console.log(`MEASURE loading strip ${process.platform}: ${JSON.stringify(seen.read)}`);
    expect(settled).toBe(true);
    const read = seen.read!;
    expect(loading).toContain(read.note ?? "");
    expect(read.width).toBeGreaterThanOrEqual(480);
    expect(read.height).toBeGreaterThanOrEqual(270);
  }, TEST_LIMIT);

  test("a_load_that_starts_after_the_anti_bot_limit_plays_with_a_running_clock", async () => {
    // lineastuckp stays unstarted with no data for 15 s, then plays (a load frozen past the limit, or
    // an ad that holds -1): the app first says failed, anti-bot, and then the video's PLAYING ends the
    // failure. The player is playing, its clock runs, and nothing is marked.
    await reset();
    for (const id of ["lineastuckp", "lineaplay01"]) await add(id);
    const playedAt = Date.now();
    await ctlOk("player", "play", "0");
    const failed = await until(async () => {
      const s = await state();
      return s.player?.status.status === "failed" && s.player.status.reason === "anti-bot";
    }, UNSTARTED_LIMIT_MS + STEP_MS);
    expect(failed).toBe(true);
    const failedMs = Date.now() - playedAt;
    const playing = await until(async () => (await state()).player?.status.status === "playing", 15_000 + STEP_MS);
    const playingMs = Date.now() - playedAt;
    console.log(`MEASURE late start ${process.platform}: failed anti-bot ${failedMs} ms, playing ${playingMs} ms after the play command`);
    expect(playing).toBe(true);
    const first = await state();
    expect(first.nowPlaying?.videoId).toBe("lineastuckp");
    expect(first.nowPlaying?.playing).toBe(true);
    expect(first.player?.current).toBe(0);
    expect(first.player?.queue.map((item) => item.unplayable ?? null)).toEqual([null, null]);
    // The clock runs: a later reading is further on.
    expect(await until(async () => ((await state()).positionMs ?? 0) >= (first.positionMs ?? 0) + 1_000, STEP_MS)).toBe(true);
    expect(await until(async () => (await evaluate("document.querySelector('[data-player-reason]')?.dataset.playerReason ?? ''")) === "", STEP_MS)).toBe(true);
  }, TEST_LIMIT);

  test("a_late_error_of_the_previous_video_never_marks_the_next", async () => {
    // lineaslower's error fires 3 s after its load; the next video is played before that, and the
    // fake delivers the error after that load, with lineaslower's data (an error already on its way).
    // It is that load's error: the next item is neither marked nor skipped.
    await reset();
    for (const id of ["lineaslower", "lineaplay01"]) await add(id);
    // The frame up first (the good video, playing), so each play's load reaches it at once; the frame's
    // error reports counted.
    await ctlOk("player", "play", "1");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect(
      await evaluate(`(() => {
        window.__lineaLateErrors = [];
        if (!window.__lineaLateWatch) {
          window.__lineaLateWatch = true;
          window.addEventListener('message', (e) => {
            const f = document.querySelector('iframe[data-yt-player]');
            const s = e.data && e.data.linea === 1 ? e.data.snapshot : null;
            if (f && e.source === f.contentWindow && s && s.error !== null) window.__lineaLateErrors.push([s.videoId, s.loadId]);
          });
        }
        return 'watching';
      })()`),
    ).toBe("watching");
    const startedAt = Date.now();
    await ctlOk("player", "play", "0");
    await ctlOk("player", "play", "1");
    // Both plays within lineaslower's 3 s, so its error is still on its way when the next load goes.
    expect(Date.now() - startedAt).toBeLessThan(3_000);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    // The late error did reach the page, about lineaslower (otherwise this test proves nothing).
    expect(await until(async () => (await evaluate("JSON.stringify(window.__lineaLateErrors)")).includes('"lineaslower"'))).toBe(true);
    // Nothing is marked, now or a moment later (a check that nothing happens: see the header).
    await Bun.sleep(QUIET_MS);
    const s = await state();
    expect(s.player?.queue.map((item) => item.unplayable ?? null)).toEqual([null, null]);
    expect(s.player?.current).toBe(1);
    expect(s.player?.status.status).toBe("playing");
  }, TEST_LIMIT);

  test("hiding_the_window_stops_the_player_and_frees_the_clock", async () => {
    await reset();
    await add("lineaplay01");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    // One step of the app: the player stops, the clock is free and the frame is gone from the page (so
    // nothing is left there to play the video's sound), all seen in one look within STEP_MS of the hide.
    const hidAt = Date.now();
    await ctlOk("window", "--hide");
    const hidden = await until(async () => {
      const s = await state();
      if (s.player?.shown !== false || s.player.status.status !== "idle" || s.nowPlaying !== null) return false;
      return (await evaluate("String(document.querySelector('iframe[data-yt-player]') === null && document.getElementById('linea')?.dataset.surface !== 'youtube')")) === "true";
    }, STEP_MS);
    console.log(`MEASURE hide ${process.platform}: player idle, clock free and frame gone ${Date.now() - hidAt} ms after the hide command`);
    expect(hidden).toBe(true);
    expect((await windowInfo()).visible).toBe(false);
  }, TEST_LIMIT);

  // A control build that cannot take its control port ends at once and says why: alive, no one could drive it, and its
  // runner would wait for it until its own limit.
  test("an_app_whose_control_port_is_taken_ends_at_once", async () => {
    const bin = process.env.APP ?? process.env.LINEA_APP_BIN ?? join(import.meta.dir, `../../target/debug/linea${process.platform === "win32" ? ".exe" : ""}`);
    const config = mkdtempSync(join(tmpdir(), "linea-taken-config-"));
    const cache = mkdtempSync(join(tmpdir(), "linea-taken-cache-"));
    // This suite's own port, which its app holds.
    const second = Bun.spawn([bin], {
      env: { ...process.env, LINEA_CONTROL_PORT: String(port), LINEA_CONFIG_DIR: config, LINEA_CACHE_DIR: cache, LINEA_SYNC_OFFLINE: "1" },
      stdin: "ignore",
      stdout: "ignore",
      stderr: "pipe",
    });
    const stderr = new Response(second.stderr).text();
    try {
      const code = await Promise.race([second.exited, Bun.sleep(STEP_MS).then(() => "still running")]);
      expect(code).toBe(1);
      expect(await stderr).toContain(`Linea cannot start: the control server cannot listen on 127.0.0.1:${port}`);
      // The first one still answers, and it is the same.
      expect((await state()).control.windows).toBe(1);
    } finally {
      if (second.exitCode === null && second.signalCode === null) second.kill("SIGKILL");
      await second.exited;
      rmSync(config, { recursive: true, force: true });
      rmSync(cache, { recursive: true, force: true });
    }
  }, TEST_LIMIT);

  // SIGTERM (the session's end on Linux, a `kill`) ends the app through its normal exit (`app.exit`),
  // which saves where the video was; the process exits with 143 by itself, not killed by the signal.
  // A second app instance of its own (its own control port, config and cache), so this suite's app
  // stays up. Unix only: Windows has no SIGTERM.
  test.if(process.platform !== "win32")("a_sigterm_saves_the_position_and_exits_143", async () => {
    const bin = process.env.APP ?? process.env.LINEA_APP_BIN ?? join(import.meta.dir, "../../target/debug/linea");
    const config = mkdtempSync(join(tmpdir(), "linea-sigterm-config-"));
    const cache = mkdtempSync(join(tmpdir(), "linea-sigterm-cache-"));
    const sigPort = port + 16;
    const second = Bun.spawn([bin], {
      env: { ...process.env, LINEA_CONTROL_PORT: String(sigPort), LINEA_CONFIG_DIR: config, LINEA_CACHE_DIR: cache, LINEA_SYNC_OFFLINE: "1" },
      stdin: "ignore",
      stdout: "ignore",
      stderr: "pipe",
    });
    // Its stderr, read whole (it ends when the process does).
    const stderr = new Response(second.stderr).text();
    const ctl2 = (...argv: string[]) => run(argv, { port: sigPort });
    const state2 = async () => (await ctl2("state")).output as State;
    try {
      // Its control port answers once it is up (refused until then).
      const up = await until(async () => (await ctl2("state").catch(() => ({ code: -1 }))).code === 0);
      if (!up) {
        // Say why before failing: whether it died or hung, and the end of what it printed.
        const exited = second.exitCode !== null || second.signalCode !== null;
        if (!exited) second.kill("SIGKILL");
        await second.exited;
        console.log(`SIGTERM second app never answered on ${sigPort}: ${exited ? `exited ${second.exitCode} (signal ${second.signalCode})` : "still running, killed"}\n${(await stderr).split("\n").slice(-40).join("\n")}`);
      }
      expect(up).toBe(true);
      const v = video("lineaplay01");
      expect((await ctl2("player", "add", "--id", v.videoId, "--title", v.title, "--channel", v.channel, "--duration", String(v.durationS * 1000))).code).toBe(0);
      expect((await ctl2("player", "play", "0")).code).toBe(0);
      expect(await until(async () => {
        const s = await state2();
        return s.player?.status.status === "playing" && (s.positionMs ?? 0) >= 2_000;
      })).toBe(true);
      const before = (await state2()).positionMs ?? 0;
      const readAt = Date.now();
      second.kill("SIGTERM");
      const code = await second.exited;
      const elapsed = Date.now() - readAt;
      console.log(`MEASURE sigterm ${process.platform}: exit ${code} (signal ${second.signalCode}) ${elapsed} ms after the signal`);
      expect(second.signalCode).toBeNull();
      expect(code).toBe(143);
      // Through the app's own exit path: `RunEvent::Exit` ran (a control build says so on stderr,
      // `control::log::EXIT_LINE`); an exit from the signal's thread never gets there.
      expect((await stderr).split("\n")).toContain(EXIT_LINE);
      const saved = JSON.parse(readFileSync(join(config, "queue.json"), "utf8")) as { current: number | null; positionMs: number; items: { videoId: string }[] };
      expect(saved.items.map((item) => item.videoId)).toEqual(["lineaplay01"]);
      expect(saved.current).toBe(0);
      // Where the video was when the signal came: past the last reading, and no further than the
      // time the exit took.
      expect(saved.positionMs).toBeGreaterThanOrEqual(before - 250);
      expect(saved.positionMs).toBeLessThanOrEqual(before + elapsed + 1_000);
    } finally {
      if (second.exitCode === null && second.signalCode === null) second.kill("SIGKILL");
      await second.exited;
      rmSync(config, { recursive: true, force: true });
      rmSync(cache, { recursive: true, force: true });
    }
  }, TEST_LIMIT);

  test("minimizing_keeps_the_frame_itself_playing", async () => {
    // The player's own status says playing from the core's side; this checks the frame's own report too,
    // so the video in the page goes on, not only the app's idea of it. Xvfb has no window manager:
    // nothing minimizes a window there, so on Linux this is a declared known gap.
    if (process.platform === "linux") {
      console.log("KNOWN GAP minimize linux: Xvfb has no window manager, no window ever reads minimized");
      return;
    }
    // The background run on a Mac (scripts/run-app.ts): a minimized window goes to the person's own Dock.
    if (process.env.LINEA_BACKGROUND === "1") {
      console.log("KNOWN GAP minimize background: the window would show in the Dock of the Mac's owner; CI checks it");
      return;
    }
    await reset();
    await add("lineaplay01");
    expect(
      await evaluate(`(() => {
        window.__lineaFrameState = null;
        if (!window.__lineaFrameStateWatch) {
          window.__lineaFrameStateWatch = true;
          window.addEventListener('message', (e) => {
            const f = document.querySelector('iframe[data-yt-player]');
            const s = e.data && e.data.linea === 1 ? e.data.snapshot : null;
            if (f && e.source === f.contentWindow && s && s.videoId === 'lineaplay01') window.__lineaFrameState = s.state;
          });
        }
        return 'watching';
      })()`),
    ).toBe("watching");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect(await until(async () => (await evaluate("String(window.__lineaFrameState)")) === "1")).toBe(true);
    try {
      await ctlOk("window", "--minimize");
      expect(await until(async () => (await windowInfo()).minimized, 10_000)).toBe(true);
      const from = (await state()).positionMs ?? 0;
      expect(await until(async () => ((await state()).positionMs ?? 0) >= from + 3_000, 10_000)).toBe(true);
      expect((await state()).player?.status.status).toBe("playing");
      // YT.PlayerState.PLAYING, in the frame's own snapshot.
      expect(await evaluate("String(window.__lineaFrameState)")).toBe("1");
      // A play asked for there plays there: the window stays minimized.
      expect((await ctl("action", "play")).code).toBe(0);
      await Bun.sleep(QUIET_MS);
      expect((await windowInfo()).minimized).toBe(true);
      console.log(`MEASURE minimize ${process.platform}: the frame goes on playing`);
    } finally {
      // Opening the mode shows the window; `reset` only reopens a window that is not visible.
      await ctl("player", "open");
      await until(async () => {
        const w = await windowInfo();
        return w.visible && !w.minimized;
      });
    }
  }, TEST_LIMIT);

  test("leaving_the_mode_pauses_and_coming_back_shows_it_paused", async () => {
    await reset();
    await add("lineaplay01");
    await ctlOk("player", "play", "0");
    expect(await until(async () => {
      const s = await state();
      return s.player?.status.status === "playing" && (s.positionMs ?? 0) > 3_000;
    })).toBe(true);
    await ctlOk("player", "leave");
    expect(await until(async () => (await state()).player?.status.status === "paused" && (await surface()) !== "youtube")).toBe(true);
    const left = (await state()).positionMs ?? 0;
    // Nothing moves it while left (a check that nothing happens: see the header).
    await Bun.sleep(QUIET_MS);
    expect((await state()).positionMs).toBe(left);
    await ctlOk("player", "open");
    expect(await surfaceIs("youtube")).toBe(true);
    expect(await until(async () => (await state()).player?.frameReady === true)).toBe(true);
    // The frame cues the video where it was left, and reads 0 while cued: a report taken by the new
    // frame (stamped after it was ready) still says that point.
    const readyAt = Date.now();
    expect(await until(async () => ((await state()).nowPlaying?.positionAtMs ?? 0) >= readyAt)).toBe(true);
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
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await ctlOk("window", "--hide");
    expect(await until(async () => (await state()).player?.shown === false)).toBe(true);
    const refused = await ctl("action", "play");
    expect(refused.code).toBe(1);
    expect(refused.output).toEqual({ error: "not applied" });
    await ctlOk("player", "play", "0");
    expect(await until(async () => (await windowInfo()).visible)).toBe(true);
    expect(await surfaceIs("youtube")).toBe(true);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
  }, TEST_LIMIT);

  test("the_next_line_comes_and_lights_in_one_movement_in_both_places", async () => {
    await reset();
    console.log(`MEASURE motion ${process.platform}: the machine asks for ${await preferMotion(evaluate, "full")}`);
    await systemColumn();
    /** From the third line on the list moves (`leadBlank`): the page, not the app, is on the second one. The app may be
     *  there first, and the step noted then was the one into it, for which the list has nowhere to go. */
    const further = (text: string) => until(async () => (await evaluate(lineOn(text))) === "true" && Number(await evaluate("[...document.querySelectorAll('[data-line]')].findIndex((line) => line.dataset.active === 'true')")) >= 1);
    expect(await further("the cure line")).toBe(true);
    const column = await nextStep(evaluate);
    console.log(`MEASURE line step ${process.platform} column: ${saidStep(column)}`);
    expect(twoMovements(column)).toEqual([]);
    // The fake system player does not stop when asked to: it goes, or it would still be what plays.
    await reset();
    await openPlaying();
    expect(await further("linea player one line")).toBe(true);
    const beside = await nextStep(evaluate);
    console.log(`MEASURE line step ${process.platform} YouTube mode: ${saidStep(beside)}`);
    expect(twoMovements(beside)).toEqual([]);
    // Asked for less motion, the same change goes straight there.
    await preferMotion(evaluate, "reduced");
    const still = await nextStep(evaluate);
    expect(still.went).toBe("reduced-motion");
    expect(along(still).filter(({ slid, lit }) => slid > 0.01 && slid < 0.99 || lit > 0.01 && lit < 0.99)).toEqual([]);
    await preferMotion(evaluate, "full");
    await Bun.sleep(1_000);
    const top = await nextTop(evaluate);
    console.log(`MEASURE top ${process.platform} YouTube mode: ${saidTop(top)}`);
    expect(cutAtTop(top)).toEqual([]);
    await preferMotion(evaluate, null);
  }, TEST_LIMIT);

  test("a_hidden_window_is_a_hidden_page", async () => {
    await reset();
    await systemColumn();
    const page = (hidden: boolean) => until(async () => (await evaluate("String(document.hidden)")) === String(hidden), 5_000);
    /** How many frames the page draws in a second. */
    const frames = async () => {
      await evaluate("(() => { window.__lineaFrames = 0; const frame = () => { window.__lineaFrames++; window.__lineaDraws = requestAnimationFrame(frame); }; frame(); return ''; })()");
      await Bun.sleep(1_000);
      return Number(await evaluate("(cancelAnimationFrame(window.__lineaDraws), String(window.__lineaFrames))"));
    };
    expect(await page(false)).toBe(true);
    const seen = await frames();
    await ctlOk("window", "--hide");
    const hidden = await page(true);
    const unseen = await frames();
    console.log(`MEASURE hidden ${process.platform}: the page ${hidden ? "knows" : "does not know"}; ${seen} frames in a second on screen, ${unseen} hidden`);
    expect(hidden).toBe(true);
    await ctlOk("window", "--show");
    expect(await page(false)).toBe(true);
    expect(await frames()).toBeGreaterThan(unseen);
  }, TEST_LIMIT);

  test("a_window_hidden_while_it_comes_back_stays_hidden", async () => {
    if (process.platform === "linux" || process.env.LINEA_BACKGROUND === "1") {
      console.log(`KNOWN GAP minimize ${process.platform}: nothing minimizes here (see minimizing_pauses_the_frame_itself)`);
      return;
    }
    await reset();
    await ctlOk("window", "--minimize");
    expect(await until(async () => (await windowInfo()).minimized)).toBe(true);
    // The Mac takes a while to bring a window back from the Dock.
    await Bun.sleep(1_000);
    await ctlOk("window", "--show");
    await ctlOk("window", "--hide");
    await Bun.sleep(2_500);
    const { visible } = await windowInfo();
    await ctlOk("window", "--show");
    expect(visible).toBe(false);
    expect(await until(async () => (await windowInfo()).visible)).toBe(true);
  }, TEST_LIMIT);

  test("an_ad_never_moves_the_active_line", async () => {
    await reset();
    await add("lineaadvid1");
    await ctlOk("player", "play", "0");
    expect(await until(async () => (await state()).nowPlaying?.videoId === "lineaadvid1")).toBe(true);
    const started = Date.now();
    await ctlOk("wait", "--state", "found", "--timeout", "3000");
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

  test("an_ad_that_says_playing_never_moves_the_line_nor_the_clock", async () => {
    // The adversarial ad: the player says PLAYING through the 5 s ad while the content's time stands
    // at 0. The clock must hold there (no run ahead and snap back at every report), the first line
    // (1 s) must never show, and once the content plays the clock only moves forward.
    // The window is timed from the frame's own start of the ad (its first PLAYING snapshot, by the
    // frame's clock), not from when a poll saw it: on a loaded machine a poll, or the wait for the
    // lyrics, can come seconds late, and the window would run past the ad.
    await reset();
    await add("lineaadply1");
    expect(
      await evaluate(`(() => {
        window.__lineaAdStart = null;
        if (!window.__lineaAdWatch) {
          window.__lineaAdWatch = true;
          window.addEventListener('message', (e) => {
            const f = document.querySelector('iframe[data-yt-player]');
            const s = e.data && e.data.linea === 1 ? e.data.snapshot : null;
            if (f && e.source === f.contentWindow && s && s.videoId === 'lineaadply1' && s.state === 1 && window.__lineaAdStart === null) window.__lineaAdStart = s.nowMs;
          });
        }
        return 'watching';
      })()`),
    ).toBe("watching");
    await ctlOk("player", "play", "0");
    let adStart = 0;
    expect(await until(async () => (adStart = Number(await evaluate("String(window.__lineaAdStart ?? 0)"))) > 0, 10_000)).toBe(true);
    // [ms since the ad started, position, active line, player status, clock moving, lyrics status]
    const during: [number, number | null, number | null, string | undefined, boolean | undefined, string][] = [];
    // The ad lasts 5 s from `adStart`: the window ends 0.5 s before that, so it stays inside the ad.
    while (Date.now() < adStart + 4_500) {
      const s = await state();
      during.push([Date.now() - adStart, s.positionMs, s.activeLine, s.player?.status.status, s.nowPlaying?.playing, s.lyrics.status]);
      await Bun.sleep(100);
    }
    // Still in the ad: the mode is open, and its own transport (the strip under the video) shows
    // "pause" while the player says playing and its clock holds: the split `transportPlaying` rules
    // (also covered by `src/lib/state.test.ts`).
    expect(await surface()).toBe("youtube");
    expect(await evaluate("document.querySelector('.yt__strip [data-action=playPause]')?.dataset.playing ?? 'none'")).toBe("true");
    // Two reports a snapshot apart (250 ms) show the stand; from 700 ms on, the clock holds still. The
    // line check means something only once the lyrics are there: the held samples are those with
    // the lyrics found (a local fake: found well inside the ad).
    const split = during.filter(([t, , , , , lyrics]) => t >= 700 && lyrics === "found");
    const held = split.map(([, p]) => p);
    console.log(`MEASURE stalled ad ${process.platform}: ${during.length} samples from the ad's start (${split.length} held with lyrics), positions ${JSON.stringify([...new Set(during.map(([, p]) => p))])}, load ${process.platform === "linux" ? readFileSync("/proc/loadavg", "utf8").trim() : "n/a"}`);
    console.log(`MEASURE stalled ad samples ${process.platform}: ${JSON.stringify(during)}`);
    expect(during.every(([, , line]) => line === null)).toBe(true);
    expect(during.every(([, p]) => (p ?? 0) < 1_000)).toBe(true);
    expect(held.length).toBeGreaterThan(10);
    expect(new Set(held).size).toBe(1);
    // The split that rule answers: the player says playing while the clock it gives stands.
    expect(split.every(([, , , status, moving]) => status === "playing" && moving === false)).toBe(true);
    // The content: its lines come, and its clock never goes back.
    expect(await until(async () => (await state()).activeLine !== null, 10_000)).toBe(true);
    const after: number[] = [];
    for (let i = 0; i < 20; i += 1) {
      after.push((await state()).positionMs ?? 0);
      await Bun.sleep(100);
    }
    const back = Math.max(0, ...after.slice(1).map((p, i) => after[i] - p));
    console.log(`MEASURE stalled ad ${process.platform}: after the ad, largest step back ${back} ms`);
    expect(back).toBeLessThanOrEqual(150);
  }, TEST_LIMIT);

  test("a_song_is_marked_as_a_song_and_its_square_art_shown_whole", async () => {
    await reset();
    await openMode();
    const found = await ctl("player", "search", "linea song");
    expect(found.code).toBe(0);
    expect((found.output as { results: { videoId: string; kind: string }[] }).results).toMatchObject([{ videoId: "lineasong01", kind: "song" }]);
    await searchInUi("linea song");
    expect(await until(async () => (await evaluate("String(document.querySelectorAll('[data-result-index]').length)")) === "1")).toBe(true);
    // The badge says "Song" (or "Música"), and the card keeps YouTube's 128 × 72.
    expect(await evaluate("document.querySelector('[data-result-index] [data-kind]')?.dataset.kind ?? ''")).toBe("song");
    expect(await evaluate("document.querySelector('[data-result-index] [data-kind]')?.textContent ?? ''")).toMatch(/^(Song|Música)$/);
    // Its square art, in the shape YouTube Music gives a song's (`yt3.googleusercontent.com`'s
    // `=w544-h544-l90-rj`, served by the fake), comes through the app's `data:` command and is drawn:
    // whole (`contain`) in the 128 × 72 card, over its own blur.
    // The blur is the art drawn small on a canvas and back up (`songArt.ts`), never a CSS `filter`
    // inside the glass card.
    expect(await until(async () => (await evaluate("String(document.querySelectorAll('[data-result-index] [data-thumb] img').length)")) === "2", 10_000)).toBe(true);
    expect(await until(async () => (await evaluate(ROW_ART_DRAWN(1))) === "true", 10_000)).toBe(true);
    const art = JSON.parse(
      await evaluate(
        "(() => { const t = document.querySelector('[data-result-index] [data-thumb]'); const sq = t.querySelector('img[data-square]'); const bd = t.querySelector('img[data-song-backdrop]'); const r = t.getBoundingClientRect(); const s = sq.getBoundingClientRect(); const b = bd.getBoundingClientRect(); return JSON.stringify({ src: sq.src.slice(0, 22), natural: [sq.naturalWidth, sq.naturalHeight], fit: getComputedStyle(sq).objectFit, box: [Math.round(r.width), Math.round(r.height)], square: [Math.round(s.width), Math.round(s.height)], backdrop: { natural: [bd.naturalWidth, bd.naturalHeight], box: [Math.round(b.width), Math.round(b.height)], fit: getComputedStyle(bd).objectFit } }); })()",
      ),
    );
    console.log(`MEASURE song art ${process.platform}: ${JSON.stringify(art)}`);
    expect(art).toEqual({
      src: "data:image/png;base64,",
      natural: [544, 544],
      fit: "contain",
      box: [128, 72],
      square: [128, 72],
      backdrop: { natural: [48, 48], box: [128, 72], fit: "cover" },
    });
    expect(JSON.parse(await evaluate(CARD_FILTERS))).toEqual([]);
    expect(youtube!.pictureHits()).toContain("/yt3/lineasong01=w544-h544-l90-rj");
    // A narrow card: beside at 810 × 423 (the panel's 298 px column, which gives way so the video keeps
    // its 16 px inset), where the badge, the channel and the length share the subtitle's line. The length
    // stays whole.
    expect(await windowAt({ width: 810, height: 423 })).toBe(true);
    expect(await laidOutAt({ width: 810, height: 423 })).toBe(true);
    expect(await until(async () => (JSON.parse(await evaluate(RESULT_LENGTHS)) as { layout: string }).layout === "beside")).toBe(true);
    await Bun.sleep(300);
    expect(JSON.parse(await evaluate(RESULT_LENGTHS))).toEqual({ layout: "beside", lengths: [["· 0:20", true]] });
    // The ＋ goes under the text in the narrow card (the panel's 298 px), which keeps its height.
    const narrow = JSON.parse(await evaluate(ADD_PLACEMENT));
    console.log(`MEASURE add ${process.platform} 810x423: ${JSON.stringify(narrow)}`);
    expect(narrow.panel).toBe(298);
    expect(narrow.layout).toBe("beside");
    expect(narrow.cards).toMatchObject([{ height: RESULT_CARD_HEIGHT, inside: true, titleRow: false, underText: true }]);
    // Chosen, it plays as any video does.
    await ctlOk("click", '[data-result-index="0"] [data-action=resultPlay]');
    expect(await playerIs("playing", "lineasong01")).toBe(true);
  }, TEST_LIMIT);

  test("the_pill_never_covers_a_line", async () => {
    await reset();
    await openMode();
    // Timed lyrics: with no audio (LINEA_SYNC_OFFLINE=1) their sync ends `unavailable`, and the pill
    // says the timing is the lyrics source's as a 4 s cue (the regular window's rule too).
    expect(await windowAt({ width: 1100, height: 600 })).toBe(true);
    // The empty mode opens on the search: the pill is over the lyrics, on their own tab.
    await ctlOk("click", "[data-player-tab=lyrics]");
    await add("lineaplay01");
    await ctlOk("player", "play", "0");
    // Watched for from the play on: the player's page is only mounted now (the mode was empty), and the
    // cue may be over by the time the video plays.
    // While the sync is still trying, the pill says so: a slow machine shows that one first.
    let cue: Pill | null = null;
    const pills: Pill[] = [];
    expect(await until(async () => {
      const now = JSON.parse(await evaluate(PILL_PROBE)) as Pill | null;
      if (now === null || now.text === null) return false;
      pills.push(now);
      if ([STRINGS.en.syncUnavailable, STRINGS["pt-BR"].syncUnavailable].includes(now.text)) cue = now;
      return cue !== null;
    }, 15_000)).toBe(true);
    console.log(`MEASURE pill cue ${process.platform}: ${JSON.stringify(cue)} after ${pills.length - 1} of the sync`);
    expect(pills.filter((pill) => !clear(pill))).toEqual([]);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    // The cue goes, and the lyrics are drawn up to the top, over the band it left.
    expect(await until(async () => (JSON.parse(await evaluate(PILL_PROBE)) as Pill).text === null, 15_000)).toBe(true);
    expect(cue!.scrollerTop).toBe(SYNC_PILL_BAND);
    expect((JSON.parse(await evaluate(PILL_PROBE)) as Pill).scrollerTop).toBe(0);
    // Lyrics without timing: the pill stays ("no timing"), beside the video and below it, and no
    // line is ever under it, the current one centred or not.
    await add("lineasyncpl");
    await ctlOk("player", "play", "1");
    expect(await playerIs("playing", "lineasyncpl")).toBe(true);
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    for (const [size, mode] of [[{ width: 1100, height: 600 }, "beside"], [{ width: 520, height: 700 }, "below"]] as const) {
      expect(await windowAt(size)).toBe(true);
      expect(await laidOutAt(size)).toBe(true);
      const seen: { pill: Pill | null } = { pill: null };
      expect(await until(async () => {
        const layout = await evaluate("document.querySelector('[data-player-layout]')?.dataset.playerLayout ?? ''");
        seen.pill = JSON.parse(await evaluate(PILL_PROBE)) as Pill | null;
        return layout === mode && seen.pill !== null && [STRINGS.en.unsynced, STRINGS["pt-BR"].unsynced].includes(seen.pill.text ?? "");
      }, 15_000)).toBe(true);
      await Bun.sleep(300);
      const pill = JSON.parse(await evaluate(PILL_PROBE)) as Pill;
      console.log(`MEASURE pill ${process.platform} ${mode}: ${JSON.stringify(pill)}`);
      expect(clear(pill)).toBe(true);
    }
  }, TEST_LIMIT);

  test("a_popup_from_the_frame_opens_no_window", async () => {
    await reset();
    await openPlaying();
    const url = "https://www.youtube.com/watch?v=lineaplay01";
    const before = (await state()).control.openedUrls.filter((u) => u === url).length;
    expect(await evaluate("(() => { const f = document.querySelector('iframe[data-yt-player]'); f.contentWindow.postMessage({ linea: 1, test: 'open' }, new URL(f.src).origin); return 'sent'; })()")).toBe("sent");
    expect(await until(async () => (await state()).control.openedUrls.filter((u) => u === url).length > before)).toBe(true);
    // No window follows (a check that nothing happens: see the header).
    await Bun.sleep(QUIET_MS);
    expect((await state()).control.windows).toBe(1);
  }, TEST_LIMIT);

  test("popups_with_no_gesture_open_the_browser_at_most_once_per_gap", async () => {
    // Two popups from the frame's script, back to back, with no gesture (the control CLI makes no
    // input event): the first opens the browser, the second is within POPUP_GAP_MS (5 s) and does not.
    await reset();
    await openPlaying();
    // Past the gap of any popup an earlier test opened.
    await Bun.sleep(POPUP_GAP_MS);
    const url = "https://www.youtube.com/watch?v=lineaplay01";
    const before = (await state()).control.openedUrls.filter((u) => u === url).length;
    const open = "(() => { const f = document.querySelector('iframe[data-yt-player]'); const to = new URL(f.src).origin; f.contentWindow.postMessage({ linea: 1, test: 'open' }, to); f.contentWindow.postMessage({ linea: 1, test: 'open' }, to); return 'sent'; })()";
    expect(await evaluate(open)).toBe("sent");
    expect(await until(async () => (await state()).control.openedUrls.filter((u) => u === url).length > before)).toBe(true);
    // The second never opens (a check that nothing happens: see the header).
    await Bun.sleep(QUIET_MS);
    const after = await state();
    expect(after.control.openedUrls.filter((u) => u === url).length).toBe(before + 1);
    expect(after.control.windows).toBe(1);
  }, TEST_LIMIT);

  test("a_command_asked_while_a_popup_opens_runs_once", async () => {
    // WebView2 may let a request under way as a window is asked for go on to the network: the app had already done the
    // command, its answer was lost and Tauri asked for it again (`tauri.windows.conf.json`).
    await reset();
    await openPlaying();
    const result = { videoId: "lineaplay02", title: "Once", channel: "Linea", durationMs: 20_000, thumbnailUrl: null, kind: "video" };
    const asked = 200;
    // The page keeps the first 250 it loads, of every test before this one.
    await evaluate("(() => { performance.clearResourceTimings(); return 'cleared'; })()");
    await evaluate(`(() => { const f = document.querySelector('iframe[data-yt-player]'); const to = new URL(f.src).origin; window.__answered = 0; for (let i = 0; i < ${asked}; i += 1) setTimeout(() => { if (i % 5 === 0) f.contentWindow.postMessage({ linea: 1, test: 'open' }, to); window.__TAURI_INTERNALS__.invoke('player_add', { result: ${JSON.stringify(result)}, next: false, play: false }).then(() => { window.__answered += 1; }); }, Math.floor(i / 5) * 50 + (i % 5)); return 'asked'; })()`);
    expect(await until(async () => (await evaluate("String(window.__answered)")) === String(asked))).toBe(true);
    expect((await state()).player?.queue.length).toBe(1 + asked);
    // The load misses it at times: no command took that way at all.
    expect(await evaluate("String(performance.getEntriesByType('resource').filter((e) => e.name.startsWith('http://ipc.localhost')).length)")).toBe("0");
  }, TEST_LIMIT);

  test("transport_from_the_lyrics_drives_the_player", async () => {
    await reset();
    await add("lineaplay01");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    await ctlOk("player", "leave");
    expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
    expect(await windowAt(COLUMN)).toBe(true);
    expect(await until(async () => (await state()).player?.status.status === "paused" && (await surface()) === "column")).toBe(true);
    // The lyrics' own play button: the mode opens again before the player plays.
    await ctlOk("click", "[data-action=playPause]");
    expect(await surfaceIs("youtube")).toBe(true);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
  }, TEST_LIMIT);

  test("the_strip_transport_drives_the_player", async () => {
    await reset();
    await add("lineaplay01");
    await add("lineaplay02");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    // The strip under the video: pause, play again, the next item, then back; the button follows the player.
    const button = ".yt__strip [data-action=playPause]";
    await ctlOk("click", button);
    expect(await playerIs("paused", "lineaplay01")).toBe(true);
    expect(await until(async () => (await evaluate(`document.querySelector('${button}')?.dataset.playing ?? ''`)) === "false")).toBe(true);
    await ctlOk("click", button);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await ctlOk("click", ".yt__strip [data-action=next]");
    expect(await playerIs("playing", "lineaplay02")).toBe(true);
    expect((await state()).player?.current).toBe(1);
    // ⏮: the last playable item before the current one (`Queue::previous`), not a rewind of this one.
    await ctlOk("click", ".yt__strip [data-action=previous]");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    expect((await state()).player?.current).toBe(0);
  }, TEST_LIMIT);

  test("the_window_hugs_the_content_once_the_border_is_released", async () => {
    await reset();
    // From the mini-player of nothing playing, where leaving goes back to.
    await openMode();
    const opened = { width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] };
    expect(await windowIs(opened)).toBe(true);
    // The sizes come from the screen's own work area (the CI's Mac and Windows have 1024 × 768 screens).
    const room = await screenRoom();
    const wide = Math.min(1100, room.width - 24);
    // Dragged wider: the height follows.
    const wider = { width: wide, height: besideHeight(wide) };
    await evaluate(RECORDER);
    const from = await now();
    await ctlOk("window", "--drag", `${wide}x480`);
    const fitted = await windowIs(wider);
    console.log(`MEASURE fit ${process.platform}: ${await fitReport(from)}`);
    expect(fitted).toBe(true);
    // Dragged shorter only: the width follows.
    const { width, height } = await rememberedAfter(wide, 440);
    expect(height).toBe(440);
    // A size the program gave is not fitted: the controls stack under the progress instead.
    await ctlOk("window", "--size", "960x600");
    expect(await laidOutAt({ width: 960, height: 600 })).toBe(true);
    await Bun.sleep(QUIET_MS);
    expect(await windowIs({ width: 960, height: 600 })).toBe(true);
    expect(await evaluate("document.querySelector('[data-strip-shape]')?.dataset.stripShape ?? ''")).toBe("stack");
    // Nor remembered: the mode opens at the size the person dragged it to.
    await ctlOk("player", "leave");
    expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
    await openMode();
    expect(await windowIs({ width, height })).toBe(true);
    expect(settings().lastPlayerSize).toEqual([width, height]);
    // Left right after the release, before the fit: the window goes back, and nothing resizes it after.
    await ctlOk("window", "--drag", `${wide}x500`);
    await ctlOk("player", "leave");
    expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
    const back = COMPACT_SIZES.idle;
    expect(await windowIs(back)).toBe(true);
    await Bun.sleep(QUIET_MS);
    expect(await windowIs(back)).toBe(true);
  }, TEST_LIMIT);

  test("a_window_dragged_past_its_screen_hugs_the_content_at_the_biggest_size_there", async () => {
    await reset();
    await openMode();
    // Open is its size too: the surface changes first (a drag before that is the next test's).
    expect(await windowIs({ width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] })).toBe(true);
    const room = await screenRoom();
    await evaluate(RECORDER);
    const from = await now();
    await ctlOk("window", "--drag", `${room.width + 60}x480`);
    const fitted = await windowIs({ width: room.width, height: besideHeight(room.width) });
    console.log(`MEASURE fit past the screen ${process.platform}: ${await fitReport(from)}`);
    expect(fitted).toBe(true);
  }, TEST_LIMIT);

  test("a_border_dragged_while_the_mode_opens_hugs_the_content_too", async () => {
    await reset();
    const room = await screenRoom();
    const wide = Math.min(1100, room.width - 24);
    // The mode has its size and has not finished opening: the border is dragged and released before the page hears
    // of it, and the page sees that drag's size.
    await holding("after", async () => {
      await openMode();
      expect(await windowIs({ width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] })).toBe(true);
      expect(await isHeld()).toBe(true);
      await ctlOk("window", "--drag", `${wide}x480`);
      expect(await until(async () => Math.abs(Number(await evaluate("String(innerWidth)")) - wide) <= 1)).toBe(true);
    });
    expect(await windowIs({ width: wide, height: besideHeight(wide) })).toBe(true);
  }, TEST_LIMIT);

  test("a_mode_hidden_while_it_opens_keeps_the_size_it_remembers", async () => {
    await reset();
    const room = await screenRoom();
    const wide = Math.min(1100, room.width - 24);
    await openMode();
    expect(await windowIs({ width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] })).toBe(true);
    const kept = await rememberedAfter(wide, 480);
    await ctlOk("player", "leave");
    expect(await windowIs(COMPACT_SIZES.idle)).toBe(true);
    // Not even the same size is saved: where a hidden window takes the mode's size (macOS, Windows), that is the one.
    const savedAt = statSync(settingsFile()).mtimeMs;
    await holding("before", async (release) => {
      await openMode();
      expect(await isHeld()).toBe(true);
      // An event of the regular window comes while the mode opens, and the page sees the mode's only once it is closed.
      await evaluate("(() => { window.dispatchEvent(new Event('resize')); return 'late'; })()");
      await seeingLate(async () => {
        await ctlOk("window", "--hide");
        expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
        await release();
        // The opening and the leave have had their time.
        await Bun.sleep(QUIET_MS);
      });
    });
    expect(statSync(settingsFile()).mtimeMs).toBe(savedAt);
    await openMode();
    expect(await windowIs({ width: kept.width, height: kept.height })).toBe(true);
  }, TEST_LIMIT);

  test("a_mode_closed_while_minimized_remembers_and_goes_back_to_real_sizes", async () => {
    // Windows says 0 × 0 of a minimized window, or 160 × 28.
    if (process.platform === "linux" || process.env.LINEA_BACKGROUND === "1") {
      console.log(`KNOWN GAP minimize ${process.platform}: nothing minimizes here (see minimizing_pauses_the_frame_itself)`);
      return;
    }
    await reset();
    await systemColumn();
    await openMode();
    expect(await windowIs({ width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] })).toBe(true);
    const kept = await rememberedAfter(1000, 480);
    await ctlOk("window", "--minimize");
    expect(await until(async () => (await windowInfo()).minimized)).toBe(true);
    await ctlOk("window", "--hide");
    expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
    await Bun.sleep(QUIET_MS);
    // Back from the tray: at the size asked for while it was minimized.
    await ctlOk("window", "--show");
    expect(await until(async () => !(await windowInfo()).minimized)).toBe(true);
    expect(await windowIs(COLUMN)).toBe(true);
    // Opened while it is minimized: the mode has its size, and leaving goes back to the column's.
    await ctlOk("window", "--minimize");
    expect(await until(async () => (await windowInfo()).minimized)).toBe(true);
    await openMode();
    expect(await windowIs({ width: kept.width, height: kept.height })).toBe(true);
    await ctlOk("player", "leave");
    expect(await windowIs(COLUMN)).toBe(true);
    // Closed while minimized and opened again before the window had the column's size: it goes back to that one.
    await openMode();
    expect(await windowIs({ width: kept.width, height: kept.height })).toBe(true);
    await ctlOk("window", "--minimize");
    expect(await until(async () => (await windowInfo()).minimized)).toBe(true);
    await ctlOk("window", "--hide");
    expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
    await Bun.sleep(QUIET_MS);
    await openMode();
    expect(await windowIs({ width: kept.width, height: kept.height })).toBe(true);
    await ctlOk("player", "leave");
    expect(await windowIs(COLUMN)).toBe(true);
    expect(settings().lastPlayerSize).toEqual([kept.width, kept.height]);
  }, TEST_LIMIT);

  test("a_mode_opened_as_the_app_starts_leaves_the_locked_bar_a_bar", async () => {
    // Its own app, closed as a bar: the mode is asked for before the page has read the settings.
    const bin = process.env.APP ?? process.env.LINEA_APP_BIN ?? join(import.meta.dir, `../../target/debug/linea${process.platform === "win32" ? ".exe" : ""}`);
    const config = mkdtempSync(join(tmpdir(), "linea-bar-config-"));
    const cache = mkdtempSync(join(tmpdir(), "linea-bar-cache-"));
    const saved = { dockLocked: true, lastTallSize: [600, 600], lastPlayerSize: [1000, besideHeight(1000)] };
    writeFileSync(join(config, "settings.json"), JSON.stringify(saved));
    const second = Bun.spawn([bin], {
      env: { ...process.env, LINEA_CONTROL_PORT: String(port + 17), LINEA_CONFIG_DIR: config, LINEA_CACHE_DIR: cache, LINEA_SYNC_OFFLINE: "1" },
      stdin: "ignore",
      stdout: "ignore",
      stderr: "ignore",
    });
    const ctl2 = (...argv: string[]) => run(argv, { port: port + 17 });
    const size2 = async () => {
      const { width, height } = (await ctl2("window")).output as { width: number; height: number };
      return [width, height];
    };
    try {
      expect(await until(async () => (await ctl2("player", "open").catch(() => ({ code: -1 }))).code === 0)).toBe(true);
      expect(await until(async () => same(await size2(), saved.lastPlayerSize))).toBe(true);
      // Nothing makes it a bar inside the mode, nor its size the bar's.
      await Bun.sleep(QUIET_MS);
      expect(same(await size2(), saved.lastPlayerSize)).toBe(true);
      expect((await ctl2("player", "leave")).code).toBe(0);
      expect(await until(async () => (await size2())[1] === 70)).toBe(true);
      await Bun.sleep(QUIET_MS);
      expect((await size2())[1]).toBe(70);
      expect(JSON.parse(readFileSync(join(config, "settings.json"), "utf8"))).toMatchObject(saved);
    } finally {
      if (second.exitCode === null && second.signalCode === null) second.kill("SIGKILL");
      await second.exited;
      rmSync(config, { recursive: true, force: true });
      rmSync(cache, { recursive: true, force: true });
    }
  }, TEST_LIMIT);

  test("a_mode_left_and_opened_again_at_once_moves_the_window_once_and_goes_back", async () => {
    await reset();
    await systemColumn();
    await evaluate(RECORDER);
    const from = await now();
    await holding("before", async () => {
      await openMode();
      expect(await isHeld()).toBe(true);
      await ctlOk("player", "leave");
      expect(await surfaceIs("column")).toBe(true);
      await openMode();
    });
    const opened = { width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] };
    expect(await windowIs(opened)).toBe(true);
    await Bun.sleep(QUIET_MS);
    // The sizes it went through; an event at the size it already had (Windows sent one once) is no move.
    const sizes = between(await resizes(evaluate), from).map(([, width, height]) => `${width}x${height}`);
    expect(sizes.filter((size, i) => size !== sizes[i - 1])).toEqual([`${opened.width}x${opened.height}`]);
    await ctlOk("player", "leave");
    expect(await windowIs(COLUMN)).toBe(true);
  }, TEST_LIMIT);

  test("a_mode_closed_with_the_window_and_opened_again_goes_back_to_the_size_before_it", async () => {
    // The window is hidden in the mode: it goes back out of sight, where the page sees no resize.
    await reset();
    await systemColumn();
    for (let round = 0; round < 2; round += 1) {
      await openMode();
      expect(await windowIs({ width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] })).toBe(true);
      await ctlOk("window", "--hide");
      expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
      // Opened again at once, while the window still goes back, or after.
      if (round % 2 === 1) await Bun.sleep(QUIET_MS);
      await openMode();
      expect(await windowIs({ width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] })).toBe(true);
      await ctlOk("player", "leave");
      expect(await windowIs(COLUMN)).toBe(true);
      expect(await surfaceIs("column")).toBe(true);
    }
  }, TEST_LIMIT);

  test("a_mode_opened_again_before_the_page_saw_it_leave_goes_back_to_the_size_before_it", async () => {
    await reset();
    await systemColumn();
    const opened = { width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] };
    await openMode();
    expect(await laidOutAt(opened)).toBe(true);
    // For `quiet`, below.
    await evaluate(RECORDER);
    // The window goes back and the page has not heard of it yet: its resize events come late.
    await seeingLate(async () => {
      await ctlOk("player", "leave");
      expect(await windowIs(COLUMN)).toBe(true);
      await openMode();
      expect(await windowIs(opened)).toBe(true);
    });
    await ctlOk("player", "leave");
    expect(await windowIs(COLUMN)).toBe(true);
    await quiet();
    expect(await windowInfo()).toMatchObject(COLUMN);
  }, TEST_LIMIT);

  test("a_window_that_grows_at_the_screens_corner_stays_on_the_screen", async () => {
    await reset();
    // Nothing playing, in the bottom right corner, as the person leaves it.
    const idle = COMPACT_SIZES.idle;
    const corner = async () => {
      const { window, area } = await placedOnScreen(evaluate);
      const { x, y } = cornerAt(window, area, process.platform);
      await ctlOk("window", "--at", `${x},${y}`);
      // Moved: its sides by the work area's, give or take a rounded point (two pixels at 200%).
      expect(await until(async () => {
        const { right, bottom } = await onScreen();
        return Math.abs(right) <= 2 && Math.abs(bottom) <= 2;
      })).toBe(true);
    };
    const whole = async () => {
      const at = await onScreen();
      return Math.min(at.left, at.top, at.right, at.bottom) >= -1;
    };
    await corner();
    // Its search: the mini-player grows.
    await ctlOk("click", "[data-player-tab=search]");
    expect(await windowIs(COMPACT_SIZES.open)).toBe(true);
    expect(await until(whole)).toBe(true);
    await ctlOk("click", "[data-player-tab=search]");
    expect(await windowIs(idle)).toBe(true);
    await corner();
    // The YouTube mode opens.
    await openMode();
    expect(await windowIs({ width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] })).toBe(true);
    const landed = await until(whole);
    console.log(`MEASURE corner ${process.platform}: ${JSON.stringify(await onScreen())}`);
    expect(landed).toBe(true);
  }, TEST_LIMIT);

  test("bar_to_player_and_back_keeps_the_bar_locked", async () => {
    await reset();
    await evaluate(RECORDER);
    await add("lineaplay01");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
    await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
    await ctlOk("player", "leave");
    // Back where the mode was entered from (the size before the mini-player): the column, at a size of its own.
    expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
    expect(await windowAt(COLUMN)).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
    await quiet();
    const column = { ...(await windowInfo()), surface: "column" };
    // The window's own "shrink to the bar".
    const dockAt = await now();
    await ctlOk("click", "[data-action=dock]");
    expect(await surfaceIs("bar")).toBe(true);
    expect(await until(async () => existsSync(settingsFile()) && settings().dockLocked)).toBe(true);
    const bar = { width: column.width, height: 70 };
    await landsAt(dockAt, bar);
    const openAt = await now();
    await ctlOk("player", "open");
    expect(await surfaceIs("youtube")).toBe(true);
    const player = { width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] };
    await landsAt(openAt, player);
    const leaveAt = await now();
    await ctlOk("player", "leave");
    expect(await surfaceIs("bar")).toBe(true);
    await landsAt(leaveAt, bar);
    const endAt = await now();
    const all = await resizes(evaluate);
    const [docked, entered, left] = [between(all, dockAt, openAt), between(all, openAt, leaveAt), between(all, leaveAt, endAt)];
    console.log(`MEASURE resizes ${process.platform} bar: dock at ${dockAt} ${JSON.stringify(docked)} open at ${openAt} ${JSON.stringify(entered)} leave at ${leaveAt} ${JSON.stringify(left)} window ${JSON.stringify(await windowInfo())}`);
    expect(await surface()).toBe("bar");
    expect(settings().dockLocked).toBe(true);
    expect(landedInOneStep(docked, column, bar)).toBe(true);
    expect(landedInOneStep(entered, { ...bar, surface: "bar" }, player)).toBe(true);
    expect(landedInOneStep(left, { ...player, surface: "youtube" }, bar)).toBe(true);
    // A tall size that is nobody's drag leaves it locked; the person's does not.
    await ctlOk("window", "--size", "600x600");
    expect(await windowIs(COLUMN)).toBe(true);
    await quiet();
    expect([settings().dockLocked, await surface()]).toEqual([true, "bar"]);
    await ctlOk("window", "--drag", "600x580");
    expect(await until(async () => !settings().dockLocked && (await surface()) === "column")).toBe(true);
  }, TEST_LIMIT);

  test("mini_player_to_player_and_back", async () => {
    await reset();
    await evaluate(RECORDER);
    try {
      await ctlOk("fake", "--title", "zzqx linea sem letra", "--artist", "Ninguém", "--duration", "180000", "--position", "0");
      await ctlOk("wait", "--state", "not-found", "--timeout", String(HANG));
      expect(await surfaceIs("nolyrics")).toBe(true);
      const mini = { ...COMPACT_SIZES.nolyrics };
      expect(await until(async () => {
        const { width, height } = await windowInfo();
        return width === mini.width && height === mini.height;
      })).toBe(true);
      await quiet();
      const openAt = await now();
      await ctlOk("player", "open");
      expect(await surfaceIs("youtube")).toBe(true);
      const player = { width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] };
      await landsAt(openAt, player);
      const leaveAt = await now();
      await ctlOk("player", "leave");
      expect(await surfaceIs("nolyrics")).toBe(true);
      await landsAt(leaveAt, mini);
      const endAt = await now();
      const all = await resizes(evaluate);
      const [entered, left] = [between(all, openAt, leaveAt), between(all, leaveAt, endAt)];
      console.log(`MEASURE resizes ${process.platform} mini: open at ${openAt} ${JSON.stringify(entered)} leave at ${leaveAt} ${JSON.stringify(left)} window ${JSON.stringify(await windowInfo())}`);
      expect(landedInOneStep(entered, { ...mini, surface: "nolyrics" }, player)).toBe(true);
      expect(landedInOneStep(left, { ...player, surface: "youtube" }, mini)).toBe(true);
    } finally {
      await ctl("fake", "--clear");
    }
  }, TEST_LIMIT);

  test("lyrics_gone_right_after_the_mode_closed_with_the_window_give_back_the_size_before_it", async () => {
    // GTK gives a hidden window no size until it is shown: when the mini-player asks for the size to give back, the
    // window still has the mode's, and the column's is only on its way.
    await reset();
    await systemColumn();
    await openMode();
    expect(await windowIs({ width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] })).toBe(true);
    await ctlOk("window", "--hide");
    expect(await until(async () => (await surface()) !== "youtube")).toBe(true);
    await ctlOk("fake", "--title", "zzqx linea sem letra", "--artist", "Ninguém", "--duration", "180000", "--position", "0");
    await ctlOk("wait", "--state", "not-found", "--timeout", String(HANG));
    await Bun.sleep(COMPACT_DEBOUNCE_MS + QUIET_MS);
    await ctlOk("window", "--show");
    expect(await windowIs(COMPACT_SIZES.nolyrics)).toBe(true);
    await playTheCure();
    expect(await windowIs(COLUMN)).toBe(true);
    expect(await surfaceIs("column")).toBe(true);
  }, TEST_LIMIT);

  test("a_result_chosen_in_the_mini_player_opens_the_mode_in_one_step", async () => {
    // Nothing playing (320 × 300), the search open (320 × 528): the window goes straight to the YouTube mode,
    // never back to 320 × 300 on the way.
    await reset();
    await evaluate(RECORDER);
    await searchInUi("linea player");
    const open = { ...COMPACT_SIZES.open };
    expect(await windowIs(open)).toBe(true);
    expect(await until(async () => (await evaluate("String(document.querySelectorAll('[data-result-index]').length)")) !== "0")).toBe(true);
    await quiet();
    const chosenAt = await now();
    await ctlOk("click", '[data-result-index="0"] [data-action=resultPlay]');
    expect(await surfaceIs("youtube")).toBe(true);
    const player = { width: PLAYER_DEFAULT[0], height: PLAYER_DEFAULT[1] };
    await landsAt(chosenAt, player);
    const events = between(await resizes(evaluate), chosenAt, await now());
    console.log(`MEASURE resizes ${process.platform} chosen: ${JSON.stringify(events)}`);
    expect(landedInOneStep(events, { ...open, surface: "idle" }, player)).toBe(true);
  }, TEST_LIMIT);

  test("a_window_reopened_right_after_it_hides_stays_open_and_plays", async () => {
    // The hide comes from another thread than the show: the show must never pass in front of it, nor the hide's own
    // end be read as a minimize, which pauses.
    await reset();
    await add("lineaplay01");
    for (let round = 0; round < 6; round += 1) {
      await ctlOk("player", "play", "0");
      await ctlOk("wait", "--player", "playing", "--timeout", String(STEP_MS));
      await ctlOk("window", "--hide");
      await ctlOk("player", "play", "0");
      await ctlOk("wait", "--player", "playing", "--timeout", String(STEP_MS));
      // Two readings of the window later (4 Hz), it is still there.
      await Bun.sleep(600);
      const { player } = await state();
      expect([player?.shown, player?.visible, player?.status.status]).toEqual([true, true, "playing"]);
      expect(await evaluate("document.visibilityState")).toBe("visible");
    }
  }, TEST_LIMIT);

  test("a_queue_title_cut_in_a_narrow_list_shows_whole_in_a_wide_one", async () => {
    await reset();
    const whole = "Linea player one, the long one";
    await ctlOk("player", "add", "--id", "lineaplay01", "--title", whole, "--channel", "E2E", "--duration", "20000");
    await openMode();
    await ctlOk("click", "[data-player-tab=queue]");
    const row = () => evaluate("(() => { const t = document.querySelector('[data-queue-index=\"0\"] .row__title'); return t ? JSON.stringify([t.textContent, t.getAttribute('aria-label')]) : ''; })()");
    // 810 wide: the channel shows whole there too, so nothing but the title's own room changes after.
    expect(await windowAt({ width: 810, height: 423 })).toBe(true);
    expect(await laidOutAt({ width: 810, height: 423 })).toBe(true);
    // Cut: the shown text ends in "…" and the whole one is its name.
    expect(await until(async () => (await row()).endsWith(`…",${JSON.stringify(whole)}]`))).toBe(true);
    // Below the video the list has the window's width.
    expect(await windowAt({ width: 520, height: 700 })).toBe(true);
    expect(await laidOutAt({ width: 520, height: 700 })).toBe(true);
    const grown = await until(async () => (await row()) === JSON.stringify([whole, null]), 10_000);
    console.log(`MEASURE queue title ${process.platform}: ${await row()}`);
    expect(grown).toBe(true);
  }, TEST_LIMIT);

  // The system player is MPRIS here: a tone in Chrome, in the runner's own D-Bus session, with no
  // audio output (tests/media/cdp.ts).
  test.if(process.platform === "linux")("a_result_chosen_in_the_regular_window_pauses_the_system_player_and_plays", async () => {
    await reset();
    const tone = startToneServer({ seconds: 120 });
    const browser = await launchChrome(tone.url("Linea system song", "Linea E2E"));
    try {
      // The tone plays, the app reads it over MPRIS, and the regular window shows its lyrics.
      expect(await until(async () => {
        const reading = await browser.media();
        if (reading?.paused) await browser.evaluate("document.querySelector('audio').play().then(() => 'ok')");
        return reading !== null && !reading.paused;
      })).toBe(true);
      expect(await until(async () => {
        const now = (await state()).nowPlaying;
        return now?.source.startsWith("mpris:") === true && now.playing === true;
      })).toBe(true);
      await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
      expect(await windowAt(COLUMN)).toBe(true);
      expect(await surfaceIs("column")).toBe(true);
      // The bar: ✕, —, ≡, the dock and 🔍, and no ♫ (nor the key's ⚙, which went with the key).
      const tabs = JSON.parse(await evaluate("JSON.stringify([...document.querySelectorAll('[data-player-tab]')].map((e) => e.dataset.playerTab))"));
      expect(tabs).toEqual(["queue", "search"]);
      for (const action of ["hideWindow", "minimize", "dock"]) expect(await evaluate(`String(!!document.querySelector('[data-action=${action}]'))`)).toBe("true");
      expect(await evaluate("String(!!document.querySelector('[data-action=leavePlayer]'))")).toBe("false");
      // The bar is over the cover column and above the lyrics: their rectangle starts under it.
      const overlap = await evaluate(
        "(() => { const bar = document.querySelector('[data-regular-chrome]').getBoundingClientRect(); const body = document.querySelector('.ptc__body').getBoundingClientRect(); return String(body.top < bar.bottom && body.bottom > bar.top && body.left < bar.right && body.right > bar.left); })()",
      );
      expect(overlap).toBe("false");

      // 🔍 in the regular window, the search typed as a person does, and "Play" on the first result.
      await searchInUi("linea player");
      expect(await until(async () => (await evaluate("String(document.querySelectorAll('[data-result-index]').length)")) === "4")).toBe(true);
      // Each result has its ＋ here too (spec 5.2, item 10). It adds to Linea's queue and nothing else:
      // the ＋ shows ✓, the window stays the column, the mode stays closed and the system player plays on.
      expect(await evaluate("String(document.querySelectorAll('[data-result-index] [data-action=resultAdd]').length)")).toBe("4");
      const before = await state();
      await ctlOk("click", '[data-result-index="1"] [data-action=resultAdd]');
      expect(await until(async () => JSON.stringify((await state()).player?.queue.map((item) => item.videoId)) === JSON.stringify(["lineaplay02"]))).toBe(true);
      expect(await until(async () => (await evaluate("String(document.querySelector('[data-result-index=\"1\"] [data-action=resultAdd]')?.hasAttribute('data-added'))")) === "true")).toBe(true);
      await Bun.sleep(500);
      const added = await state();
      expect({ shown: added.player?.shown, status: added.player?.status, current: added.player?.current }).toEqual({ shown: false, status: before.player?.status, current: null });
      expect(added.nowPlaying?.source.startsWith("mpris:")).toBe(true);
      expect(await surfaceIs("column")).toBe(true);
      expect((await browser.media())?.paused).toBe(false);
      await ctlOk("click", '[data-result-index="0"] [data-action=resultPlay]');

      // The YouTube mode, the system player paused, and the result playing.
      expect(await surfaceIs("youtube")).toBe(true);
      expect(await until(async () => (await browser.media())?.paused === true)).toBe(true);
      expect(await playerIs("playing", "lineaplay01")).toBe(true);
      const chosen = await state();
      expect(chosen.nowPlaying?.source).toBe("linea:youtube");
      // The chosen one went in next, before the one the ＋ added.
      expect(chosen.player?.queue.map((item) => item.videoId)).toEqual(["lineaplay01", "lineaplay02"]);
    } finally {
      await browser.close();
      tone.stop();
    }
  }, TEST_LIMIT);

  // The same choice through the control CLI (`player choose`), with no click: the command the page
  // calls, given the result, does the whole of it.
  test.if(process.platform === "linux")("player_choose_from_the_cli_pauses_the_system_player_and_plays", async () => {
    await reset();
    const tone = startToneServer({ seconds: 120 });
    const browser = await launchChrome(tone.url("Linea system song", "Linea E2E"));
    try {
      expect(await until(async () => {
        const reading = await browser.media();
        if (reading?.paused) await browser.evaluate("document.querySelector('audio').play().then(() => 'ok')");
        return reading !== null && !reading.paused;
      })).toBe(true);
      expect(await until(async () => {
        const now = (await state()).nowPlaying;
        return now?.source.startsWith("mpris:") === true && now.playing === true;
      })).toBe(true);
      await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
      expect(await windowAt(COLUMN)).toBe(true);
      expect(await surfaceIs("column")).toBe(true);
      const chosen = await ctl("player", "choose", "--id", "lineaplay02", "--title", "Linea player two", "--channel", "Linea E2E", "--duration", "20000");
      expect(chosen.code).toBe(0);
      expect(await surfaceIs("youtube")).toBe(true);
      expect(await until(async () => (await browser.media())?.paused === true)).toBe(true);
      expect(await playerIs("playing", "lineaplay02")).toBe(true);
      const after = await state();
      expect(after.nowPlaying?.source).toBe("linea:youtube");
      expect(after.player?.queue.map((item) => item.videoId)).toEqual(["lineaplay02"]);
    } finally {
      await browser.close();
      tone.stop();
    }
  }, TEST_LIMIT);
});
