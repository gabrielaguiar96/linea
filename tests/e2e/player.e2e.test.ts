// Linea's own player with the rest of the window and of the computer, end to end, in the background: the search and its
// cards, the queue and its marks, the lyrics beside the clip, the window at the edges of the screen and out of sight, the
// links of the page, and another player of the system (Chrome over MPRIS). The page that plays is a local fake
// (tests/media/ytmusic-fake.ts), and what it does with a song is ytmusic.e2e's. Driven by the control CLI only.
//
// Its own app instance (the page is the fake for the app's whole life). LINEA_E2E_PLAYER=1 selects it, and then a
// missing piece of the setup fails it:
//   LINEA_E2E=1 LINEA_E2E_PLAYER=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
//     LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
//     LINEA_INNERTUBE_URL=http://127.0.0.1:17914 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/player.e2e.test.ts"
// On a Mac, `LINEA_BACKGROUND=1` and `bun scripts/run-app.ts` in place of run-linux.sh.
// Lines starting with `MEASURE` are what each system measured.
//
// Waits are for a state or an event, but a check that something does NOT happen has no event to wait for: it watches for a
// fixed time (`QUIET_MS`). Every test starts from the same state (`reset`), so each one also passes alone.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { launchChrome } from "../media/cdp";
import { startLrclibFake } from "../media/lrclib-fake";
import { startToneServer } from "../media/tone-server";
import { COMPACT_SIZES } from "../../src/lib/autoCompact";
import { STRINGS } from "../../src/lib/i18n";
import { besideHeight } from "../../src/player/layout";
import { RESULT_CARD_HEIGHT } from "../../src/player/searchFit";
import { THUMB } from "../../src/player/thumb";
import { along, cutAtTop, lineOn, nextStep, nextTop, preferMotion, saidStep, saidTop, twoMovements } from "./line-step";
import { lineaE2ELyrics } from "./lyrics-fake";
import { SYNC_PILL_BAND } from "../../src/lib/syncPill";
import { type Pill, PILL_PROBE, clear } from "./pill-probe";
import { startYouTubeFake, type YouTubeFake } from "../media/youtube-fake";
import { PAGE_CATALOG, startYtmusicFake, type YtmusicFake } from "../media/ytmusic-fake";
import { okWith } from "./ctl-ok";
import { cornerAt, insets, placedOnScreen } from "./screen-place";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
const ctlOk = okWith(ctl);

type Size = { width: number; height: number };
type State = {
  nowPlaying: { source: string; title: string; videoId?: string | null; playing?: boolean } | null;
  positionMs: number | null;
  activeLine: number | null;
  lyrics: { status: string; sync?: { status: string } | null };
  volume: number | null;
  player: { queue: { videoId: string; unplayable?: string | null }[]; current: number | null; status: { status: string; reason?: string }; shown: boolean; visible: boolean; ad: boolean } | null;
  control: { openedUrls: string[]; windows: number };
};
const state = async () => (await ctl("state")).output as State;
const windowInfo = async () => (await ctl("window")).output as Size & { visible: boolean; minimized: boolean };

/** Every wait is for a state; this only stops a hang. */
const HANG = 40_000;
const TEST_LIMIT = 4 * HANG;
const QUIET_MS = 1_000;
/** `player::window::POPUP_GAP_MS`. */
const POPUP_GAP_MS = 5_000;
/** `linea_core::player::MARKS_IN_A_ROW`. */
const MARKS_IN_A_ROW = 5;

async function until(condition: () => Promise<boolean>, timeoutMs = HANG): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(100);
  }
  return false;
}
/** A JavaScript expression in the app's page, as a string. */
const evaluate = async (expression: string) => ((await ctl("eval", expression)).output as { value?: string } | null)?.value ?? "";
/** The same in the page that plays. */
const page = async (expression: string) => ((await ctlOk("player", "page", expression)) as { value: unknown }).value;
const there = async (selector: string) => (await evaluate(`String(!!document.querySelector(${JSON.stringify(selector)}))`)) === "true";

const surface = () => evaluate("document.getElementById('linea')?.dataset.surface ?? ''");
/** The window is a form's screen, with every piece in its place and the window at its own size, the last step of a change. */
const showing = (name: string) =>
  until(async () => (await surface()) === name && !(await there("[data-form-moving]")) && (await evaluate("document.getElementById('linea').style.width")) === "");
const playerIs = (status: string, videoId?: string) =>
  until(async () => {
    const s = await state();
    return s.player?.status.status === status && (videoId === undefined || s.nowPlaying?.videoId === videoId);
  });

/** `player add` of a video of the page's catalog, as a search result. */
async function add(id: string, title?: string) {
  const video = PAGE_CATALOG.videos.find((v) => v.videoId === id);
  if (!video) throw new Error(`${id} is not in the page's catalog`);
  await ctlOk("player", "add", "--id", id, "--title", title ?? video.title, "--channel", video.channel, "--duration", String(video.durationS * 1000));
}
async function openPlaying(...ids: string[]) {
  for (const id of ids) await add(id);
  await ctlOk("player", "play", "0");
  expect(await playerIs("playing", ids[0])).toBe(true);
}

const settings = () => JSON.parse(readFileSync(join(process.env.LINEA_CONFIG_DIR!, "settings.json"), "utf8")) as Record<string, unknown>;
const kept = (name: string) => (existsSync(join(process.env.LINEA_CONFIG_DIR!, "settings.json")) ? JSON.stringify(settings()[name] ?? null) : "null");

/** The screen laid out at `size`: the window's own size lands before it. */
const laidOutAt = ({ width, height }: Size) =>
  until(async () => (await evaluate("JSON.stringify([document.querySelector('[data-player-size]')?.dataset.playerSize ?? '', innerWidth, innerHeight])")) === JSON.stringify([`${width}x${height}`, width, height]));
/** The window at a size nobody dragged it to, laid out. */
async function sized(width: number, height: number) {
  await ctlOk("window", "--size", `${width}x${height}`);
  if (await laidOutAt({ width, height })) return;
  throw new Error(`not laid out at ${width}x${height}: ${JSON.stringify([await surface(), await evaluate("JSON.stringify([document.querySelector('[data-player-size]')?.dataset.playerSize ?? '', innerWidth, innerHeight])"), await windowInfo()])}`);
}
const windowIs = async (size: Size) => {
  if (await until(async () => ((now) => now.width === size.width && now.height === size.height)(await windowInfo()))) return true;
  throw new Error(`the window is not at ${size.width}x${size.height}: ${JSON.stringify(await windowInfo())}`);
};

/** The biggest window the screen holds, in whole pixels of the page. */
async function screenRoom(): Promise<Size> {
  const { window, area } = await placedOnScreen(evaluate);
  // Windows lays its screens out in real pixels, over the window's own scale in the page.
  const scale = process.platform === "win32" ? window.scale : area.scale;
  return { width: Math.floor(area.width / scale), height: Math.floor(area.height / scale) };
}
/** How far each side of the window is inside the work area, in the desktop's own units. */
async function onScreen() {
  const { window, area } = await placedOnScreen(evaluate);
  return insets(window, area, process.platform);
}

const FORMS = { one: { screen: "column", action: "oneColumn", size: { width: 600, height: 600 } }, two: { screen: "youtube", action: "twoColumns", size: { width: 960, height: 530 } } } as const;
/** One column, or two with the clip, at that form's first size. */
async function inForm(form: keyof typeof FORMS) {
  const { screen, action, size } = FORMS[form];
  expect(await until(() => there(`[data-action=${action}]`))).toBe(true);
  await ctlOk("click", `[data-action=${action}]`);
  // Out of the mini-player the window takes the form's size a moment after its screen: a size asked for before that is lost.
  expect(await until(async () => (await windowInfo()).width > COMPACT_SIZES.idle.width)).toBe(true);
  expect(await showing(screen)).toBe(true);
  await sized(size.width, size.height);
}

/** Every test starts here: nobody plays, an empty queue, and the window shown as the mini-player of nothing playing. */
async function reset() {
  await preferMotion(evaluate, null);
  await ctlOk("fake", "--clear");
  await ctlOk("player", "clear");
  await ctlOk("player", "autoplay", "off"); // the queue is what the test puts in it
  await ctlOk("window", "--show");
  // A test that failed in the bar leaves the next ones a way on.
  if ((await surface()) === "bar") await ctlOk("click", "[data-action=expand]");
  await ctlOk("player", "open");
  await ctlOk("player", "leave");
  expect(await until(async () => (await state()).player?.shown === false)).toBe(true);
  // A panel a test left open is closed.
  if (await there("[data-player-tab][aria-selected=true]")) await ctlOk("click", "[data-player-tab][aria-selected=true]");
  expect(await showing("idle")).toBe(true);
  expect(await windowIs(COMPACT_SIZES.idle)).toBe(true);
}
/** The next page to open is as `options` say, and none is open now. */
async function nextPage(options: Partial<YtmusicFake["options"]>) {
  Object.assign(ytmusic!.options, options);
  if ((await ctl("player", "page", "1")).code === 0) await ctlOk("player", "crash");
  expect(await until(async () => (await ctl("player", "page", "1")).code !== 0)).toBe(true);
}

/** The search with `query` typed and searched, as a person does it (no synthetic input beyond the field's own event). */
async function searchInUi(query: string, results: number) {
  if (!(await there("[data-search-input]"))) await ctlOk("click", "[data-player-tab=search]");
  expect(await until(() => there("[data-search-input]"))).toBe(true);
  await evaluate(
    `(() => { const input = document.querySelector('[data-search-input]'); input.value = ${JSON.stringify(query)}; input.dispatchEvent(new Event('input', { bubbles: true })); return 'typed'; })()`,
  );
  await ctlOk("click", "[data-action=search]");
  expect(await until(async () => (await evaluate("String(document.querySelectorAll('[data-result-index]').length)")) === String(results))).toBe(true);
}

/** Whether the first `n` search results each have their picture drawn (every `img` of the card loaded
 *  and decoded; a card with no `img` is a blank plate, not drawn). */
const ROW_ART_DRAWN = (n: number) =>
  `String((() => { const rows = [...document.querySelectorAll('[data-result-index]')].slice(0, ${n}); return rows.length === ${n} && rows.every((r) => { const imgs = [...r.querySelectorAll('[data-thumb] img')]; return imgs.length > 0 && imgs.every((i) => i.complete && i.naturalWidth > 0); }); })())`;

/** Where each search card's ＋ sits in a card narrower than `SEARCH.addBesideMin` (the panel beside the
 *  video at 810 wide): inside its card, at its right (within the card's 10 px padding), centred on the
 *  title (one line or two: its centre between the title's top and bottom), with the subtitle under it; and each card
 *  keeps its one height (`RESULT_CARD_HEIGHT`), never taller for a ＋ wrapped below the text. With the layout and the panel's width. */
const ADD_PLACEMENT = `JSON.stringify({ layout: document.querySelector('[data-player-layout]')?.dataset.playerLayout ?? '', panel: Math.round(document.querySelector('[data-result-index]')?.closest('.lyrics')?.getBoundingClientRect().width ?? -1), cards: [...document.querySelectorAll('[data-result-index]')].map((li) => { const card = li.firstElementChild.getBoundingClientRect(); const add = li.querySelector('[data-action=resultAdd]').getBoundingClientRect(); const title = li.querySelector('[data-title]').getBoundingClientRect(); const detail = li.querySelector('[data-kind]').parentElement; const sub = detail.getBoundingClientRect(); const mid = (add.top + add.bottom) / 2; const st = getComputedStyle(detail); const ctx = document.createElement('canvas').getContext('2d'); ctx.font = st.font; const m = ctx.measureText(detail.textContent); const inkTop = sub.top + (parseFloat(st.lineHeight) - m.fontBoundingBoxAscent - m.fontBoundingBoxDescent) / 2 + m.fontBoundingBoxAscent - m.actualBoundingBoxAscent; return { height: Math.round(card.height), inside: add.left >= card.left && add.right <= card.right && add.top >= card.top && add.bottom <= card.bottom, right: Math.round(card.right - add.right), titleRow: mid >= title.top && mid <= title.bottom && add.left >= title.right, underAdd: sub.top >= title.bottom - 0.5 && inkTop >= add.bottom - 0.5, underText: add.top >= sub.bottom - 0.5 && Math.abs(add.left - title.left) <= 0.5 }; }) })`;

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

/** The same twice, one frame apart, and the window laid out: what a probe reads there has stopped moving. */
async function still(probe: string): Promise<string> {
  let last = "";
  expect(await until(async () => last === (last = await evaluate(probe)))).toBe(true);
  return last;
}

/** Where the clip goes and what is around it: 25 points of its place are its own, and every band and the strip drag. */
const CLIP = `JSON.stringify((() => { const place = document.querySelector('[data-yt-place]'); if (!place) return null; const r = place.getBoundingClientRect(); let own = 0;
  for (let i = 0; i < 5; i += 1) for (let j = 0; j < 5; j += 1) if (place.contains(document.elementFromPoint(r.left + (r.width * (i + 0.5)) / 5, r.top + (r.height * (j + 0.5)) / 5))) own += 1;
  const around = [...document.querySelectorAll('[data-player-band], .yt__strip')].map((e) => { const b = e.getBoundingClientRect(); return { drags: e.hasAttribute('data-tauri-drag-region'), clear: b.bottom <= r.top + 0.5 || b.top >= r.bottom - 0.5 || b.right <= r.left + 0.5 || b.left >= r.right - 0.5 }; });
  return { layout: document.querySelector('[data-player-layout]')?.dataset.playerLayout ?? '', own, width: Math.round(r.width), height: Math.round(r.height), around, tinted: document.querySelector('[data-player-tinted]')?.dataset.playerTinted }; })())`;

const { LINEA_LRCLIB_URL: lrclibUrl, LINEA_INNERTUBE_URL: innertubeUrl, LINEA_YTMUSIC_URL: ytmusicUrl } = process.env;
let youtube: YouTubeFake | null = null;
let ytmusic: YtmusicFake | null = null;

describe.if(process.env.LINEA_E2E_PLAYER === "1")("Linea's player, in the background", () => {
  let lyrics: { stop: () => void } | null = null;
  beforeAll(async () => {
    if (!lrclibUrl || process.env.LINEA_NETEASE_URL !== lrclibUrl) throw new Error("LINEA_LRCLIB_URL and LINEA_NETEASE_URL must name one local fake (AGENTS.md)");
    if (!innertubeUrl || !ytmusicUrl) throw new Error("LINEA_INNERTUBE_URL and LINEA_YTMUSIC_URL must name the local fakes (AGENTS.md)");
    if (!process.env.LINEA_CONFIG_DIR) throw new Error("the app must run with its own LINEA_CONFIG_DIR (run-linux.sh, run-app.ts)");
    const sync = readFileSync(join(import.meta.dir, "../media/fixtures/sync-fixture.lrc"), "utf8");
    lyrics = startLrclibFake(Number(new URL(lrclibUrl).port), [
      lineaE2ELyrics("Linea player one", 20),
      { ...lineaE2ELyrics("Linea player two", 20), lrc: Array.from({ length: 10 }, (_, i) => `[00:${String(1 + 2 * i).padStart(2, "0")}.00] ${i % 2 ? "君の声が聞こえるまで" : "夜の海を歩いていた"}`).join("\n") },
      lineaE2ELyrics("Linea player long", 120),
      lineaE2ELyrics("Linea system song", 120),
      { title: "Linea sync out of order", artist: "Linea Sync", durationMs: 44_000, lrc: sync },
      // Lyrics without timing, whose page gives an audio of no use too: the pill that stays.
      { title: "Linea sync plain", artist: "Linea Sync", durationMs: 44_000, lrc: sync, plain: true },
    ]);
    youtube = startYouTubeFake(Number(new URL(innertubeUrl).port));
    ytmusic = startYtmusicFake(Number(new URL(ytmusicUrl).port), {}, innertubeUrl);
    // The app opens at its Home and stays there until something plays; from then on nothing playing is the mini-player.
    await openPlaying("lineaplay01");
  }, TEST_LIMIT);
  afterAll(() => {
    lyrics?.stop();
    youtube?.stop();
    ytmusic?.stop();
  });

  test("a_result_is_a_whole_card_and_plays_with_its_lyrics_in_3_s", async () => {
    await reset();
    await openPlaying("lineaplay02");
    await inForm("two");
    const before = youtube!.searchHits();
    const found = (await ctlOk("player", "search", "linea player")) as { results: { videoId: string; kind: string; durationMs: number }[] };
    // The length comes from YouTube Music's queue call (`music/get_queue`), not from the search.
    expect(found.results).toMatchObject([
      { videoId: "lineaplay01", kind: "video", durationMs: 20_000 },
      { videoId: "lineaplay02", kind: "video", durationMs: 20_000 },
      { videoId: "lineablock1", kind: "video", durationMs: 20_000 },
    ]);
    expect(youtube!.searchHits()).toBe(before + 1);
    await searchInUi("linea player", 3);
    // Each picture is a 16:9 still, in the songs' column, and the largest there is, through the app's `data:`.
    const thumbs = JSON.parse(await still("JSON.stringify([...document.querySelectorAll('[data-result-index] [data-thumb]')].map((e) => { const r = e.getBoundingClientRect(); return [r.width, r.height]; }))")) as [number, number][];
    expect(thumbs).toHaveLength(3);
    for (const size of thumbs) expect(size).toEqual([THUMB.video.width, THUMB.video.height]);
    expect(await until(async () => (await evaluate(ROW_ART_DRAWN(3))) === "true", 10_000)).toBe(true);
    expect(await evaluate("JSON.stringify([...document.querySelectorAll('[data-result-index] [data-thumb] img')].map((i) => [i.naturalWidth, i.naturalHeight]))")).toBe(JSON.stringify(Array(3).fill([800, 450])));
    expect(JSON.parse(await evaluate(CARD_FILTERS))).toEqual([]);
    // The badge, the channel and the length share one line, and the length stays whole; the ＋ is at the card's right, beside both lines.
    expect(JSON.parse(await evaluate(RESULT_LENGTHS))).toEqual({ layout: "beside", lengths: [["· 0:20", true], ["· 0:20", true], ["· 0:20", true]] });
    const placed = JSON.parse(await evaluate(ADD_PLACEMENT));
    console.log(`MEASURE add ${process.platform} 960x530: ${JSON.stringify(placed)}`);
    expect(placed.layout).toBe("beside");
    expect(placed.cards).toMatchObject(Array(3).fill({ height: RESULT_CARD_HEIGHT, inside: true, right: 10, underText: false }));
    const sent = Date.now();
    await ctlOk("click", '[data-result-index="0"] [data-action=resultPlay]');
    expect(await until(async () => {
      const { nowPlaying, lyrics: found } = await state();
      return nowPlaying?.videoId === "lineaplay01" && found.status === "found";
    }, 3_000)).toBe(true);
    console.log(`MEASURE lyrics ${process.platform}: found ${Date.now() - sent} ms after the click`);
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
  }, TEST_LIMIT);

  test("a_song_is_marked_as_a_song_and_its_square_art_shown_whole", async () => {
    await reset();
    await openPlaying("lineaplong1");
    await inForm("two");
    await searchInUi("linea song", 1);
    expect(await evaluate("document.querySelector('[data-result-index] [data-kind]')?.textContent ?? ''")).toMatch(/^(Song|Música)$/);
    // Whole, filling its square, asked for at the row's own size (`pictureAt`).
    expect(await until(async () => (await evaluate(ROW_ART_DRAWN(1))) === "true", 10_000)).toBe(true);
    const art = JSON.parse(
      await still(
        "(() => { const t = document.querySelector('[data-result-index] [data-thumb]'); const i = t.querySelector('img'); const size = (e) => { const r = e.getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)]; }; return JSON.stringify({ kind: t.dataset.thumb, src: i.src.slice(0, 22), natural: [i.naturalWidth, i.naturalHeight], box: size(t), drawn: size(i) }); })()",
      ),
    );
    expect(art).toEqual({ kind: "song", src: "data:image/png;base64,", natural: [120, 120], box: [56, 56], drawn: [56, 56] });
    expect(JSON.parse(await evaluate(CARD_FILTERS))).toEqual([]);
    expect(youtube!.pictureHits()).toContain("/yt3/lineasong01=w120-h120-l90-rj");
    // In a narrow card the ＋ is on the title's row, the length stays whole and the card keeps its height.
    await sized(810, 423);
    await still(ADD_PLACEMENT);
    expect(JSON.parse(await evaluate(RESULT_LENGTHS))).toEqual({ layout: "beside", lengths: [["· 0:20", true]] });
    const narrow = JSON.parse(await evaluate(ADD_PLACEMENT));
    console.log(`MEASURE add ${process.platform} 810x423: ${JSON.stringify(narrow)}`);
    expect(narrow.panel).toBe(298);
    expectAddPlacement(narrow, "beside", 1);
    await ctlOk("click", '[data-result-index="0"] [data-action=resultPlay]');
    expect(await playerIs("playing", "lineasong01")).toBe(true);
  }, TEST_LIMIT);

  test("nothing_of_linea_is_over_the_clip_and_all_around_it_drags", async () => {
    await reset();
    await openPlaying("lineaplong1");
    await inForm("two");
    for (const [width, height, layout] of [[1100, 600, "beside"], [760, 423, "beside"], [700, 700, "below"]] as const) {
      await sized(width, height);
      const seen = JSON.parse(await still(CLIP)) as { layout: string; own: number; width: number; height: number; around: { drags: boolean; clear: boolean }[]; tinted: string };
      console.log(`MEASURE clip ${process.platform} ${width}x${height}: ${JSON.stringify(seen)}`);
      expect(seen).toMatchObject({ layout, own: 25 });
      expect(seen.width >= 480 && seen.height >= 270).toBe(true);
      expect(seen.around.length).toBeGreaterThan(1);
      expect(seen.around.every(({ drags, clear }) => drags && clear)).toBe(true);
    }
  }, TEST_LIMIT);

  test("beside_the_clip_a_line_reads_under_it_and_nothing_is_over_the_video", async () => {
    await reset();
    await openPlaying("lineaplay02");
    await inForm("two");
    // On the second line, for as long as it takes to look.
    await ctlOk("action", "pause");
    await ctlOk("action", "seek", "3500");
    for (const [width, height, layout] of [[1100, 600, "beside"], [760, 423, "beside"], [700, 700, "below"]] as const) {
      await sized(width, height);
      const seen = JSON.parse(await still(CLIP)) as { layout: string; own: number; around: { clear: boolean }[] };
      expect(seen).toMatchObject({ layout, own: 25 });
      expect(seen.around.every(({ clear }) => clear)).toBe(true);
      // The lit line's own is under it, inside the lyrics.
      const under = `JSON.stringify((() => {
        const line = document.querySelector('[data-line][data-active="true"]');
        const aux = line?.querySelector('[data-aux]');
        if (!aux) return null;
        const [box, at] = [document.querySelector('[data-lyrics-scroller]').getBoundingClientRect(), aux.getBoundingClientRect()];
        return { read: aux.textContent.trim(), inside: at.left >= box.left && at.right <= box.right + 0.5 && at.top >= box.top && at.bottom <= box.bottom + 0.5 };
      })())`;
      expect(await until(async () => (await evaluate(under)).includes("kimi"))).toBe(true);
      expect(JSON.parse(await still(under))).toEqual({ read: "kimi no koe ga kikoeru made", inside: true });
    }
    await sized(810, 423);
  }, TEST_LIMIT);

  test("a_song_ends_into_the_next_and_a_blocked_one_is_marked_and_skipped", async () => {
    await reset();
    await openPlaying("lineaplay01", "lineablock1", "lineaplay02");
    await inForm("two");
    await ctlOk("action", "seek", "19000");
    expect(await playerIs("playing", "lineaplay02")).toBe(true);
    expect((await state()).player).toMatchObject({ current: 2, queue: [{}, { unplayable: "embed-blocked" }, {}] });
    // Played on purpose, the mark goes and it is tried again; refused again, it is marked again and the queue goes on.
    await ctlOk("click", "[data-player-tab=queue]");
    const marked = '[data-queue-index="1"] [data-action=queuePlay]';
    expect(await until(async () => (await evaluate(`String(document.querySelector('${marked}')?.disabled)`)) === "false")).toBe(true);
    const loads = async () => Number(await page("window.ytmusicFake.calls.filter((c) => c.videoId === 'lineablock1').length"));
    const tried = await loads();
    await ctlOk("click", marked);
    expect(await until(async () => (await loads()) > tried)).toBe(true);
    expect(await until(async () => {
      const { player, nowPlaying } = await state();
      return player?.queue[1].unplayable === "embed-blocked" && player.current === 2 && player.status.status === "playing" && nowPlaying?.videoId === "lineaplay02";
    })).toBe(true);
  }, TEST_LIMIT);

  test("the_anti_bot_screen_stops_the_queue_and_leaves_the_rest_of_it", async () => {
    // The page gives every song the same refusal, which it tells of a blocked one too: a run of them is not the songs.
    await reset();
    await nextPage({ antiBot: true });
    try {
      const songs = ["lineaplay01", "lineaplay02", "lineaplong1", "lineasong01", "lineasong02", "lineaadbef1", "lineaadaft1"];
      for (const id of songs) await add(id);
      await ctlOk("player", "play", "0");
      expect(await playerIs("failed")).toBe(true);
      await Bun.sleep(QUIET_MS);
      const { player } = await state();
      expect(player).toMatchObject({ current: MARKS_IN_A_ROW - 1, status: { status: "failed", reason: "unplayable-run" } });
      expect(player!.queue.map((item) => item.unplayable ?? null)).toEqual(songs.map((_, i) => (i < MARKS_IN_A_ROW ? "embed-blocked" : null)));
      await nextPage({ antiBot: false });
      await ctlOk("player", "play", "0");
      expect(await playerIs("playing", "lineaplay01")).toBe(true);
      expect((await state()).player!.queue[0].unplayable ?? null).toBe(null);
    } finally {
      ytmusic!.options.antiBot = false;
    }
  }, TEST_LIMIT);

  test("a_song_that_never_starts_says_loading_and_then_that_it_failed", async () => {
    await reset();
    await openPlaying("lineaplay02", "lineastuck1", "lineaplay01");
    await inForm("two");
    await ctlOk("player", "play", "1");
    const note = () => evaluate("document.querySelector('[data-player-note]')?.textContent.trim() ?? ''");
    expect(await until(async () => ([STRINGS.en.playerLoading, STRINGS["pt-BR"].playerLoading] as string[]).includes(await note()))).toBe(true);
    expect(await playerIs("failed")).toBe(true);
    const { player } = await state();
    expect(player).toMatchObject({ current: 1, status: { reason: "ytmusic-changed" } });
    expect(player!.queue.map((item) => item.unplayable ?? null)).toEqual([null, null, null]);
    expect(await until(() => there("[data-action=retryPlayer]"))).toBe(true);
    await ctlOk("player", "play", "2");
    expect(await playerIs("playing", "lineaplay01")).toBe(true);
  }, TEST_LIMIT);

  test("the_buttons_drive_the_player_in_every_form", async () => {
    await reset();
    await openPlaying("lineaplay01", "lineaplay02");
    const button = async (action: string) => ctlOk("click", `[data-action=${action}]`);
    const shows = (playing: boolean) => until(async () => (await evaluate("document.querySelector('[data-action=playPause]')?.dataset.playing ?? ''")) === String(playing));
    for (const form of ["one", "two"] as const) {
      await inForm(form);
      await button("playPause");
      expect(await playerIs("paused", "lineaplay01")).toBe(true);
      expect(await shows(false)).toBe(true);
      await button("playPause");
      expect(await playerIs("playing", "lineaplay01")).toBe(true);
      expect(await shows(true)).toBe(true);
      await button("next");
      expect(await playerIs("playing", "lineaplay02")).toBe(true);
      // The one before it in the queue, not this one from its start.
      await button("previous");
      expect(await playerIs("playing", "lineaplay01")).toBe(true);
    }
  }, TEST_LIMIT);

  test("the_volume_is_the_players_in_every_form_and_holds_through_a_song_an_ad_and_a_mute", async () => {
    await reset();
    // Every song and every ad brings a volume of its own to the page, and one of them silence.
    await nextPage({ volumes: [{ volume: 90, muted: false }, { volume: 15, muted: true }, { volume: 70, muted: false }, { volume: 25, muted: true }] });
    try {
      await openPlaying("lineaplay01", "lineaadbef1", "lineaplay02");
      const played = "(() => { const p = document.querySelector('#movie_player'); return p.isMuted() ? 0 : p.getVolume(); })()";
      const drawn = () => evaluate("document.querySelector('[data-volume]')?.dataset.volume ?? ''");
      const is = async (percent: number) => {
        const seen = { state: null as unknown, page: null as unknown, window: "" };
        const all = await until(async () => {
          Object.assign(seen, { state: (await state()).volume, page: await page(played), window: await drawn() });
          return seen.state === percent && seen.page === percent && seen.window === String(percent);
        }, 10_000);
        expect([all, seen]).toEqual([true, { state: percent, page: percent, window: String(percent) }]);
      };
      await inForm("one");
      await ctlOk("volume", "40");
      await is(40);
      // As far as the pointer over the icon goes: the pill opens, and a button that it goes over leaves.
      const over = (name: string) => evaluate(`(() => { document.querySelector('[data-volume]').dispatchEvent(new PointerEvent('${name}')); return ''; })()`);
      const key = (at: string, name: string, more = "{}") => evaluate(`(() => { document.querySelector('${at}').dispatchEvent(new KeyboardEvent('keydown', { key: '${name}', bubbles: true, cancelable: true, ...${more} })); return ''; })()`);
      await over("pointerenter");
      expect(await until(() => there("[data-volume-open]"))).toBe(true);
      /** What leaves for the pill, and what it is over that did not. */
      const underPill = async () =>
        JSON.parse(
          await evaluate(`(() => {
            const pill = document.querySelector('[data-volume] .pill').getBoundingClientRect();
            const seen = (node) => { for (let at = node; at; at = at.parentElement) if (Number(getComputedStyle(at).opacity) < 0.01) return false; return true; };
            const icons = [...document.querySelectorAll('button svg')].filter((icon) => !icon.closest('[data-volume]') && seen(icon));
            const under = icons.filter((icon) => { const r = icon.getBoundingClientRect(); return r.width > 0 && r.right > pill.left + 1 && r.left < pill.right - 1 && r.bottom > pill.top + 1 && r.top < pill.bottom - 1; });
            return JSON.stringify({ leaves: document.querySelectorAll('.covered').length, wide: pill.width > 100, under: under.map((icon) => icon.closest('button').dataset.action ?? icon.closest('button').ariaLabel) });
          })()`),
        ) as { leaves: number; wide: boolean; under: string[] };
      const pillIs = async (leaves: number) => {
        await until(async () => Bun.deepEquals(await underPill(), { leaves, wide: true, under: [] }), 5_000);
        expect(await underPill()).toEqual({ leaves, wide: true, under: [] });
      };
      await pillIs(0); // there is room for all
      await sized(400, 560);
      await pillIs(1);
      await key("[data-volume] [role=slider]", "ArrowUp");
      await is(45);
      await ctlOk("click", "[data-action=mute]");
      await is(0);
      await ctlOk("click", "[data-action=mute]");
      await is(45);
      await over("pointerleave");
      expect(await until(async () => !(await there("[data-volume-open]")))).toBe(true);
      expect((await underPill()).leaves).toBe(0);
      await sized(FORMS.one.size.width, FORMS.one.size.height);
      // From anywhere in the window.
      await key("body", "ArrowDown", process.platform === "darwin" ? "{ metaKey: true }" : "{ ctrlKey: true }");
      await is(40);
      // Dragged from a quarter of it to three, and a notch of the wheel. The pointer is the test's: no system captures it.
      await over("pointerenter");
      expect(await until(async () => Number(await evaluate("String(document.querySelector('.track').getBoundingClientRect().width)")) > 40)).toBe(true);
      // On a whole pixel, as a pointer is: some WebKits cut the rest off, and a pixel of the track is about one percent. What it is of the track is what is asked for.
      const drag = async (name: string, share: number) => {
        const asked = Number(await evaluate(`(() => { const slider = document.querySelector('[data-volume] [role=slider]'); slider.setPointerCapture = () => {}; const r = slider.firstElementChild.getBoundingClientRect(); const x = Math.round(r.left + r.width * ${share}); slider.dispatchEvent(new PointerEvent('${name}', { bubbles: true, button: 0, clientX: x })); return String(Math.round(((x - r.left) / r.width) * 100)); })()`));
        expect(Math.abs(asked - share * 100)).toBeLessThanOrEqual(1);
        return asked;
      };
      await is(await drag("pointerdown", 0.25));
      const loud = await drag("pointermove", 0.75);
      await is(loud);
      await drag("pointerup", 0.75);
      await evaluate("(() => { document.querySelector('[data-volume]').dispatchEvent(new WheelEvent('wheel', { deltaY: -100, bubbles: true, cancelable: true })); return ''; })()");
      await is(loud + 5);
      await over("pointerleave");
      await ctlOk("volume", "40");
      await is(40);

      // The next song, the ad before it and the one after come at other volumes: it is the person's that sounds.
      await ctlOk("action", "next");
      expect(await until(async () => (await state()).player?.ad === true)).toBe(true);
      await is(40);
      expect(await until(async () => (await state()).player?.ad === false)).toBe(true);
      expect(await playerIs("playing", "lineaadbef1")).toBe(true);
      await is(40);
      await ctlOk("volume", "0");
      await is(0);
      await ctlOk("action", "next");
      expect(await playerIs("playing", "lineaplay02")).toBe(true);
      await is(0);
      await ctlOk("click", "[data-action=mute]");
      await is(40);
      // Changed in the page itself: Linea's is that one.
      await page("(document.querySelector('#movie_player').setVolume(65), true)");
      await is(65);

      // By the clip, the open pill is under the video and never over it; the bar has the speaker and no ≡.
      await inForm("two");
      for (const [width, height] of [[960, 530], [799, 423], [700, 700]]) {
        await sized(width, height);
        await over("pointerenter");
        const boxes = "JSON.stringify((() => { const box = (at) => { const r = document.querySelector(at).getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom].map(Math.round); }; return [box('[data-yt-place]'), box('[data-volume-open] .pill'), box('[data-action=playPause] svg')]; })())";
        expect(await until(() => there("[data-volume-open]"))).toBe(true);
        const [video, pill, pause] = JSON.parse(await still(boxes)) as number[][];
        const clear = (a: number[], b: number[]) => a[2] <= b[0] || a[0] >= b[2] || a[3] <= b[1] || a[1] >= b[3];
        expect([width, clear(pill, video), clear(pill, pause), pill[3] <= height && pill[2] <= width]).toEqual([width, true, true, true]);
        await over("pointerleave");
      }
      await ctlOk("click", "[data-action=dock]");
      expect(await showing("bar")).toBe(true);
      expect([await there("[data-volume]"), await there("[data-player-tab=queue]")]).toEqual([true, false]);
      await is(65);
    } finally {
      ytmusic!.options.volumes = [];
    }
  }, TEST_LIMIT);

  test("without_lyrics_the_clip_has_what_comes_next_beside_it", async () => {
    await reset();
    await openPlaying("lineaplong1");
    await inForm("two");
    await ctlOk("player", "clear");
    // A video no test plays with lyrics: the ones found are kept by video, whatever title it comes with.
    await add("lineasyncfx", "zzqx linea sem letra");
    await add("lineaplay02");
    await add("lineasong01");
    await ctlOk("player", "play", "0");
    await ctlOk("wait", "--state", "not-found", "--timeout", String(HANG));
    const probe = "JSON.stringify({ says: document.querySelector('[data-queue-intro]')?.textContent.trim() ?? null, header: document.querySelector('[data-queue-header]')?.textContent.trim() ?? null, rows: [...document.querySelectorAll('[data-queue-index]')].map((e) => Number(e.dataset.queueIndex)) })";
    const read = async () => JSON.parse(await evaluate(probe)) as { says: string | null; header: string | null; rows: number[] };
    expect(await until(async () => (await read()).says !== null)).toBe(true);
    const noLyrics: string[] = [STRINGS.en.noLyrics, STRINGS["pt-BR"].noLyrics];
    const now = await read();
    expect(noLyrics).toContain(now.says!);
    expect(now.header).toMatch(/· 2$/);
    expect(now.rows).toEqual([1, 2]);
    // With nothing left to come, the sentence is alone.
    await ctlOk("click", '[data-queue-index="1"] [data-action=queueRemove]');
    expect(await until(async () => (await read()).rows.length === 1)).toBe(true);
    await ctlOk("click", '[data-queue-index="1"] [data-action=queueRemove]');
    expect(await until(async () => noLyrics.includes(await evaluate("document.querySelector('.yt__panel')?.textContent.trim() ?? ''")))).toBe(true);
  }, TEST_LIMIT);

  test("the_next_line_beside_the_clip_comes_and_lights_in_one_movement", async () => {
    await reset();
    console.log(`MEASURE motion ${process.platform}: the machine asks for ${await preferMotion(evaluate, "full")}`);
    await openPlaying("lineaplong1");
    await inForm("two");
    // From the third line on the list moves (`leadBlank`): the page, not the app, is on the second one.
    expect(await until(async () => (await evaluate(lineOn("linea player long line"))) === "true" && Number(await evaluate("[...document.querySelectorAll('[data-line]')].findIndex((line) => line.dataset.active === 'true')")) >= 1)).toBe(true);
    const step = await nextStep(evaluate);
    console.log(`MEASURE line step ${process.platform} beside the clip: ${saidStep(step)}`);
    expect(twoMovements(step)).toEqual([]);
    // Asked for less motion, the same change goes straight there.
    await preferMotion(evaluate, "reduced");
    const direct = await nextStep(evaluate);
    expect(direct.went).toBe("reduced-motion");
    expect(along(direct).filter(({ slid, lit }) => (slid > 0.01 && slid < 0.99) || (lit > 0.01 && lit < 0.99))).toEqual([]);
    await preferMotion(evaluate, "full");
    await Bun.sleep(1_000);
    const top = await nextTop(evaluate);
    console.log(`MEASURE top ${process.platform} beside the clip: ${saidTop(top)}`);
    expect(cutAtTop(top)).toEqual([]);
    await preferMotion(evaluate, null);
  }, TEST_LIMIT);

  test("the_pill_never_covers_a_line", async () => {
    await reset();
    await openPlaying("lineaplay02");
    await inForm("two");
    // Timed lyrics: the page's audio is of no use, so their sync ends `unavailable`, and nothing is said of it. Watched from
    // the play on: until then the pill says "Syncing".
    await add("lineasings4");
    await ctlOk("player", "play", "1");
    const read = async () => JSON.parse(await evaluate(PILL_PROBE)) as Pill | null;
    const pills: Pill[] = [];
    expect(await until(async () => {
      const now = await read();
      if (now !== null && now.text !== null) pills.push(now);
      const { nowPlaying, lyrics } = await state();
      return nowPlaying?.videoId === "lineasings4" && lyrics.sync?.status === "unavailable";
    }, 15_000)).toBe(true);
    expect(pills.filter((pill) => !clear(pill))).toEqual([]);
    // It goes, and the lyrics are drawn up to the top, over the band it left.
    expect(await until(async () => ((now) => now !== null && now.text === null && now.scrollerTop === 0)(await read()), 15_000)).toBe(true);
    // Lyrics without timing: the pill stays, beside the clip and below it, and no line is ever under it.
    await add("lineasings5");
    await ctlOk("player", "play", "2");
    expect(await playerIs("playing", "lineasings5")).toBe(true);
    for (const [width, height, layout] of [[1100, 600, "beside"], [700, 700, "below"]] as const) {
      await sized(width, height);
      expect(await until(async () => ([STRINGS.en.unsynced, STRINGS["pt-BR"].unsynced] as string[]).includes((await read())?.text ?? ""), 15_000)).toBe(true);
      const pill = JSON.parse(await still(PILL_PROBE)) as Pill;
      console.log(`MEASURE pill ${process.platform} ${layout}: ${JSON.stringify(pill)}`);
      expect(await evaluate("document.querySelector('[data-player-layout]')?.dataset.playerLayout ?? ''")).toBe(layout);
      expect(clear(pill)).toBe(true);
      expect(pill.scrollerTop).toBe(SYNC_PILL_BAND);
    }
  }, TEST_LIMIT);

  test("a_queue_title_cut_in_a_narrow_list_shows_whole_in_a_wide_one", async () => {
    await reset();
    const whole = "Linea player one, the long one";
    await openPlaying("lineaplong1");
    await inForm("two");
    await add("lineaplay01", whole);
    await ctlOk("click", "[data-player-tab=queue]");
    const row = () => evaluate("(() => { const t = document.querySelector('[data-queue-index=\"1\"] .row__title'); return t ? JSON.stringify([t.textContent, t.querySelector('[aria-label]')?.getAttribute('aria-label') ?? null]) : ''; })()");
    // Cut, the shown text ends in "…" and the whole one is its name.
    await sized(760, 423);
    expect(await until(async () => (await row()).endsWith(`…",${JSON.stringify(whole)}]`))).toBe(true);
    // Below the clip the list has the window's width.
    await sized(700, 700);
    const grown = await until(async () => (await row()) === JSON.stringify([whole, null]), 10_000);
    console.log(`MEASURE queue title ${process.platform}: ${await row()}`);
    expect(grown).toBe(true);
    await ctlOk("click", "[data-player-tab=queue]");
  }, TEST_LIMIT);

  test("a_window_that_grows_at_the_screens_corner_stays_on_the_screen", async () => {
    await reset();
    const corner = async () => {
      const { window, area } = await placedOnScreen(evaluate);
      const { x, y } = cornerAt(window, area, process.platform);
      await ctlOk("window", "--at", `${x},${y}`);
      // Give or take a rounded point (two pixels at 200%).
      expect(await until(async () => ((at) => Math.abs(at.right) <= 2 && Math.abs(at.bottom) <= 2)(await onScreen()))).toBe(true);
    };
    const whole = () => until(async () => ((at) => Math.min(at.left, at.top, at.right, at.bottom) >= -1)(await onScreen()));
    // Nothing playing grows for its search.
    await corner();
    await ctlOk("click", "[data-player-tab=search]");
    expect(await windowIs(COMPACT_SIZES.open)).toBe(true);
    expect(await whole()).toBe(true);
    await ctlOk("click", "[data-player-tab=search]");
    expect(await windowIs(COMPACT_SIZES.idle)).toBe(true);
    // One column grows into two.
    await openPlaying("lineaplong1");
    await inForm("one");
    await corner();
    await ctlOk("click", "[data-action=twoColumns]");
    expect(await showing("youtube")).toBe(true);
    const landed = await whole();
    console.log(`MEASURE corner ${process.platform}: ${JSON.stringify([await windowInfo(), await onScreen()])}`);
    expect(landed).toBe(true);
  }, TEST_LIMIT);

  test("a_window_dragged_past_its_screen_hugs_the_clip_at_the_biggest_size_there", async () => {
    await reset();
    await openPlaying("lineaplong1");
    await inForm("two");
    const room = await screenRoom();
    await ctlOk("window", "--drag", `${room.width + 60}x480`);
    expect(await windowIs({ width: room.width, height: besideHeight(room.width) })).toBe(true);
    // As the other tests find it.
    await ctlOk("window", "--drag", "960x500");
    expect(await windowIs({ width: 960, height: besideHeight(960) })).toBe(true);
  }, TEST_LIMIT);

  test("closed_on_the_way_to_another_form_the_window_keeps_the_sizes_of_both", async () => {
    await reset();
    await openPlaying("lineaplong1");
    await inForm("two");
    await inForm("one");
    const sizes = [kept("lastColumnSize"), kept("lastPlayerSize")];
    await ctlOk("click", "[data-action=twoColumns]");
    await ctlOk("window", "--hide");
    await Bun.sleep(QUIET_MS);
    expect([kept("lastColumnSize"), kept("lastPlayerSize")]).toEqual(sizes);
    await ctlOk("window", "--show");
    await ctlOk("player", "play", "0");
    expect(await playerIs("playing", "lineaplong1")).toBe(true);
    expect(await showing("youtube")).toBe(true);
    expect(await windowIs({ width: 960, height: besideHeight(960) })).toBe(true);
    await inForm("one");
    expect([kept("lastColumnSize"), kept("lastPlayerSize")]).toEqual(sizes);
  }, TEST_LIMIT);

  test("closed_as_the_window_makes_room_for_another_form_it_opens_in_that_form", async () => {
    await reset();
    await openPlaying("lineaplong1");
    await inForm("two");
    await inForm("one");
    const held = async () => ((await ctlOk("hold")) as { resizeHeld: boolean }).resizeHeld;
    const hidden = async () => (await evaluate("String(document.hidden)")) === "true";
    // The window is asked for the room, and only answers once it is closed; and once it is open again too.
    for (const [button, form, reopened] of [["twoColumns", "youtube", false], ["oneColumn", "column", false], ["twoColumns", "youtube", true], ["oneColumn", "column", true]] as const) {
      await ctlOk("hold", "--after");
      await ctlOk("click", `[data-action=${button}]`);
      expect(await until(held)).toBe(true);
      await ctlOk("window", "--hide");
      expect(await until(hidden)).toBe(true);
      if (reopened) {
        await ctlOk("window", "--show");
        expect(await until(async () => !(await hidden()))).toBe(true);
      }
      await ctlOk("hold", "--end");
      if (!reopened) await ctlOk("window", "--show");
      await ctlOk("player", "play", "0");
      expect(await playerIs("playing", "lineaplong1")).toBe(true);
      expect([button, reopened, await until(async () => (await surface()) === form, 5_000), await showing(form)]).toEqual([button, reopened, true, true]);
      const [width, height] = (JSON.parse(kept("lastColumnSize")) as [number, number] | null) ?? [600, 600];
      expect(await windowIs(form === "youtube" ? { width: 960, height: besideHeight(960) } : { width, height })).toBe(true);
    }
  }, TEST_LIMIT);

  test("minimized_the_window_has_no_size_to_keep_and_hidden_on_its_way_back_it_stays_hidden", async () => {
    if (process.platform === "linux" || process.env.LINEA_BACKGROUND === "1") {
      console.log(`KNOWN GAP minimize ${process.platform}: Xvfb has no window manager to minimize a window, and a background run would put it in the Dock of the Mac's owner`);
      return;
    }
    await reset();
    await openPlaying("lineaplong1");
    await inForm("two");
    // Windows says 0 × 0 of a minimized window, or 160 × 28.
    const sizes = [kept("lastColumnSize"), kept("lastWideSize"), kept("lastPlayerSize")];
    const minimize = async () => {
      await ctlOk("window", "--minimize");
      expect(await until(async () => (await windowInfo()).minimized)).toBe(true);
      // The Mac takes a while to put a window in the Dock, and to bring it back.
      await Bun.sleep(QUIET_MS);
    };
    await minimize();
    await ctlOk("window", "--show");
    expect(await until(async () => !(await windowInfo()).minimized)).toBe(true);
    expect(await windowIs(FORMS.two.size)).toBe(true);
    expect([kept("lastColumnSize"), kept("lastWideSize"), kept("lastPlayerSize")]).toEqual(sizes);
    await minimize();
    await ctlOk("window", "--show");
    await ctlOk("window", "--hide");
    await Bun.sleep(2_500);
    expect((await windowInfo()).visible).toBe(false);
    await ctlOk("window", "--show");
    expect(await until(async () => (await windowInfo()).visible)).toBe(true);
  }, TEST_LIMIT);

  test("a_hidden_window_is_a_hidden_page", async () => {
    await reset();
    await openPlaying("lineaplong1");
    const hiddenIs = (hidden: boolean) => until(async () => (await evaluate("String(document.hidden)")) === String(hidden), 5_000);
    /** How many frames the page draws in a second. */
    const frames = async () => {
      await evaluate("(() => { window.__lineaFrames = 0; const frame = () => { window.__lineaFrames++; window.__lineaDraws = requestAnimationFrame(frame); }; frame(); return ''; })()");
      await Bun.sleep(1_000);
      return Number(await evaluate("(cancelAnimationFrame(window.__lineaDraws), String(window.__lineaFrames))"));
    };
    expect(await hiddenIs(false)).toBe(true);
    const seen = await frames();
    await ctlOk("window", "--hide");
    const knows = await hiddenIs(true);
    const unseen = await frames();
    console.log(`MEASURE hidden ${process.platform}: the page ${knows ? "knows" : "does not know"}; ${seen} frames in a second on screen, ${unseen} hidden`);
    expect(knows).toBe(true);
    await ctlOk("window", "--show");
    expect(await hiddenIs(false)).toBe(true);
    expect(await frames()).toBeGreaterThan(unseen);
  }, TEST_LIMIT);

  test("closed_only_a_song_asked_for_by_name_opens_the_window_which_stays_open_and_plays", async () => {
    await reset();
    await openPlaying("lineaplong1");
    await ctlOk("window", "--hide");
    expect(await until(async () => (await state()).player?.shown === false)).toBe(true);
    expect(await ctl("action", "play")).toEqual({ code: 1, output: { error: "not applied" } });
    // The hide comes from another thread than the show: the show must never pass in front of it, nor the hide's own end
    // be read as a minimize.
    for (let round = 0; round < 6; round += 1) {
      await ctlOk("player", "play", "0");
      await ctlOk("wait", "--player", "playing", "--timeout", String(HANG));
      // Two readings of the window later (4 Hz), it is still there.
      await Bun.sleep(600);
      const { player } = await state();
      expect([player?.shown, player?.visible, player?.status.status]).toEqual([true, true, "playing"]);
      expect(await evaluate("document.visibilityState")).toBe("visible");
      await ctlOk("window", "--hide");
    }
    await ctlOk("window", "--show");
  }, TEST_LIMIT);

  const LINK = "https://music.youtube.com/watch?v=lineaplay01";
  const opened = async () => (await state()).control.openedUrls.filter((url) => url === LINK).length;

  test("a_link_of_the_page_opens_the_browser_at_most_once_per_gap_and_never_a_window", async () => {
    // From a script, with no press of the person's: two at once, and only the first goes.
    await reset();
    await openPlaying("lineaplong1");
    await Bun.sleep(POPUP_GAP_MS); // past any link of a test before this one
    const before = await opened();
    await page(`(window.open(${JSON.stringify(LINK)}), window.open(${JSON.stringify(LINK)}), 1)`);
    expect(await until(async () => (await opened()) > before)).toBe(true);
    await Bun.sleep(QUIET_MS);
    expect(await opened()).toBe(before + 1);
    expect((await state()).control.windows).toBe(1);
  }, TEST_LIMIT);

  test("a_command_asked_while_the_page_opens_a_link_runs_once", async () => {
    // WebView2 may let a request under way as a window is asked for go on to the network: the app had already done the
    // command, its answer was lost and Tauri asked for it again (`tauri.windows.conf.json`).
    await reset();
    await openPlaying("lineaplong1");
    const result = { videoId: "lineaplay02", title: "Once", channel: "Linea", durationMs: 20_000, thumbnailUrl: null, kind: "video" };
    const asked = 200;
    // The page keeps the first 250 it loads, of every test before this one.
    await evaluate("(() => { performance.clearResourceTimings(); return 'cleared'; })()");
    await page(`(() => { let left = 60; const links = setInterval(() => { window.open(${JSON.stringify(LINK)}); if (--left === 0) clearInterval(links); }, 40); return 1; })()`);
    await evaluate(`(() => { window.__answered = 0; for (let i = 0; i < ${asked}; i += 1) setTimeout(() => window.__TAURI_INTERNALS__.invoke('player_add', { result: ${JSON.stringify(result)}, next: false, play: false }).then(() => { window.__answered += 1; }), Math.floor(i / 5) * 50 + (i % 5)); return 'asked'; })()`);
    expect(await until(async () => (await evaluate("String(window.__answered)")) === String(asked))).toBe(true);
    expect((await state()).player?.queue.length).toBe(1 + asked);
    // The load misses it at times: no command took that way at all.
    expect(await evaluate("String(performance.getEntriesByType('resource').filter((e) => e.name.startsWith('http://ipc.localhost')).length)")).toBe("0");
  }, TEST_LIMIT);

  // Another player of the system is MPRIS here: a tone in Chrome, in the runner's own D-Bus session, with no audio output
  // (tests/media/cdp.ts).
  describe.if(process.platform === "linux")("over another player", () => {
    /** `body` with Chrome playing a song whose lyrics Linea shows in one column. */
    async function overChrome(body: (paused: () => Promise<boolean | undefined>) => Promise<void>) {
      await reset();
      const tone = startToneServer({ seconds: 120 });
      const browser = await launchChrome(tone.url("Linea system song", "Linea E2E"));
      try {
        expect(await until(async () => {
          const reading = await browser.media();
          if (reading?.paused) await browser.evaluate("document.querySelector('audio').play().then(() => 'ok')");
          return reading !== null && !reading.paused;
        })).toBe(true);
        expect(await until(async () => ((now) => now?.source.startsWith("mpris:") === true && now.playing === true)((await state()).nowPlaying))).toBe(true);
        await ctlOk("wait", "--state", "found", "--timeout", String(HANG));
        expect(await until(async () => (await surface()) !== "idle")).toBe(true);
        await inForm("one");
        await body(async () => (await browser.media())?.paused);
      } finally {
        await browser.close();
        tone.stop();
      }
    }

    test("a_result_added_leaves_the_other_player_alone_and_one_played_pauses_it", async () => {
      await overChrome(async (paused) => {
        await searchInUi("linea player", 3);
        // The ＋ adds to Linea's queue and nothing else.
        await ctlOk("click", '[data-result-index="1"] [data-action=resultAdd]');
        expect(await until(async () => JSON.stringify((await state()).player?.queue.map((item) => item.videoId)) === JSON.stringify(["lineaplay02"]))).toBe(true);
        expect(await until(() => there('[data-result-index="1"] [data-action=resultAdd][data-added]'))).toBe(true);
        await Bun.sleep(500);
        const added = await state();
        expect(added.player).toMatchObject({ shown: false, current: null });
        expect(added.nowPlaying?.source.startsWith("mpris:")).toBe(true);
        expect(await paused()).toBe(false);
        await ctlOk("click", '[data-result-index="0"] [data-action=resultPlay]');
        expect(await until(async () => (await paused()) === true)).toBe(true);
        expect(await playerIs("playing", "lineaplay01")).toBe(true);
        const chosen = await state();
        expect(chosen.nowPlaying?.source).toBe("linea:youtube");
        // Next in the queue, before the one the ＋ added; and the window stays in its form.
        expect(chosen.player?.queue.map((item) => item.videoId)).toEqual(["lineaplay01", "lineaplay02"]);
        expect(await showing("column")).toBe(true);
      });
    }, TEST_LIMIT);

    test("a_song_chosen_by_command_pauses_the_other_player_and_plays", async () => {
      await overChrome(async (paused) => {
        await ctlOk("player", "choose", "--id", "lineaplay02", "--title", "Linea player two", "--channel", "Linea E2E", "--duration", "20000");
        expect(await until(async () => (await paused()) === true)).toBe(true);
        expect(await playerIs("playing", "lineaplay02")).toBe(true);
        const after = await state();
        expect(after.nowPlaying?.source).toBe("linea:youtube");
        expect(after.player?.queue.map((item) => item.videoId)).toEqual(["lineaplay02"]);
      });
    }, TEST_LIMIT);
  });
});
