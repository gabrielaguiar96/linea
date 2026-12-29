// The real YouTube, end to end: the YouTube Music page in the app's second webview (src-tauri/src/ytmusic),
// with nobody signed in, the real YouTube Music search, the real LRCLIB and NetEase and
// the real audio sync (yt-dlp downloads the video's own audio, the speech server hears it). Driven
// by the control CLI only.
//
// YouTube shows its anti-bot screen to GitHub's machines (2026-12-08), so this runs on machines with a
// residential IP (owner's decision 8): the Linux test PC under Xvfb with audio to `fakesink`, the
// owner's Mac and a Windows 11 VM through scripts/run-app.ts; in CI only by `workflow_dispatch`.
// LINEA_E2E_YOUTUBE=1 selects it; then a missing piece of the setup (the network, the codecs, the
// speech runtime) fails it:
//   cargo build -p linea --features control,tauri/custom-protocol
//   cargo build -p linea-sync --example transcribe && cargo build -p linea-media --example probe
//   LINEA_E2E=1 LINEA_E2E_YOUTUBE=1 LINEA_SYNC_OFFLINE=0 LINEA_E2E_RUNTIME_DIR=<dir> \
//     GST_DEBUG=autodetect:5,GST_ELEMENT_FACTORY:4 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/player-youtube.e2e.test.ts"
// (on Linux, GST_DEBUG shows which audio sink GStreamer picks: the test requires `fakesink` and no
// real sink tried.)
// On macOS and Windows: `bun scripts/run-app.ts bun test tests/e2e/player-youtube.e2e.test.ts` with the
// same variables and LINEA_ALLOW_WINDOWS=1 (scripts/youtube-real.ts runs it from the CI's binaries).
// LINEA_E2E_SHOTS=<dir> (Linux): the clip beside the lyrics and above them, with the search and the queue, captured from the virtual screen.
// Lines starting with `MEASURE` are the per-OS numbers the plan records (embed.md, heranca.md). The
// sync's own lines (each step's time, each chunk's, why a session ended) come from the control
// build's app.log (src-tauri/src/log.rs), in `$LINEA_CACHE_DIR/app.log` on every runner.
import { describe, expect, test } from "bun:test";
import { existsSync, mkdirSync, readFileSync, readlinkSync } from "node:fs";
import { join, resolve } from "node:path";
import { run } from "../../tools/linea-ctl";
import { playerLayout, type Rect } from "../../src/player/layout";
import { okWith } from "./ctl-ok";
import { type Kept, keptApart } from "./kept-apart";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
/** `ctl` that must work: a failure says the app's answer. */
const ctlOk = okWith(ctl);

/** The 🔍's top official video for the query: "Olivia Rodrigo - the cure (Official Music Video)" on
 *  OliviaRodrigoVEVO (oEmbed, 2026-12-15). It was "OA2YUsJyQI0", the performance video, which the
 *  search by YouTube Music does not return for this query. */
const QUERY = "Olivia Rodrigo the cure official video";
const VIDEO = "B402rKl4bUg";
/** Playing from the play command: the position at 10 s within 30 s, the ads apart (they play whole). */
const PLAYED_S = 10;
/** After the hide stopped the player, the app's clock is watched at least this long… */
const HIDDEN_WATCH_MS = 2_000;
/** …and read at least this many times (about every 100 ms between readings). */
const HIDDEN_SAMPLES = 10;
const PLAYED_WITHIN_MS = 30_000;
/** This much of ads and no song: nothing is left to measure. */
const ADS_MS = 4 * 60_000;
/** The position against the wall clock, over this window, within ±10 %. */
const RATE_WINDOW_MS = 10_000;
const RATE_SLACK = 0.1;
/** The core's rule (crates/linea-core/src/player/source.rs): two PLAYING reports at least this far
 *  apart at the same position say the content stands. */
const STALL_GAP_MS = 100;
/** Only stops a hang; not a budget. */
const HANG = 60_000;
const CORRECTED_HANG_MS = 360_000;
const TEST_LIMIT = 15 * 60_000;
/** What this test cannot measure, by platform, and why: printed with the checks, never a silent pass. */
const KNOWN_GAPS: Partial<Record<NodeJS.Platform, Record<string, string>>> = {
  // run-linux.sh is the only Linux runner: Xvfb, with no window manager to minimize a window.
  linux: { deminiaturize: "Xvfb has no window manager: no window ever reads minimized" },
};
type Sync = { status: string; reason?: string; percent?: number } | null;
type State = {
  nowPlaying: { source: string; title: string; artist: string; videoId?: string | null; playing?: boolean } | null;
  positionMs: number | null;
  activeLine: number | null;
  lyrics: { status: string; origin: string | null; sync: Sync };
  player: {
    queue: { videoId: string; unplayable?: string | null }[];
    current: number | null;
    status: { status: string; reason?: string };
    shown: boolean;
    visible: boolean;
    frameReady: boolean;
  } | null;
};
type Window = { width: number; height: number; visible: boolean; minimized: boolean };
type Result = { videoId: string; title: string; channel: string; durationMs: number; thumbnailUrl: string | null; kind: "song" | "video" };
/** `player add`'s thumbnail flag, when the result has one: the surface's tint and the queue's cards use it. */
const thumbnailFlag = (r: Result) => (r.thumbnailUrl ? ["--thumbnail", r.thumbnailUrl] : []);
/** One reading of the page's player: `[nowMs, state, currentTimeS, videoId, durationS, error, title, author, ad]`. */
type Snap = [number, number, number, string, number, string | null, string | null, string | null, boolean];

const state = async () => (await ctl("state")).output as State;
const windowInfo = async () => (await ctl("window")).output as Window;

async function until(condition: () => Promise<boolean>, timeoutMs = HANG): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(100);
  }
  return false;
}

async function evaluate(expression: string): Promise<string> {
  const out = await ctl("eval", expression);
  return (out.output as { value?: string } | null)?.value ?? "";
}

const log = (line: string) => console.log(`MEASURE ${line}`);
const os = process.platform;

/** The value of an expression in the YouTube Music page, and where the page is in the window; `null` with no page. */
const page = async <T>(expression: string) => {
  const { code, output } = await ctl("player", "page", expression);
  return code === 0 ? (output as { value: T; at: Rect; kept: Kept }) : null;
};
/** The page's own player, read in the page every 250 ms: raw, before `page.js` decides anything. */
const RECORDER = `(() => {
  if (window.__e2eSnaps) return true;
  const p = document.getElementById('movie_player');
  if (!p || typeof p.getVideoData !== 'function') return false;
  window.__e2eSnaps = [];
  setInterval(() => {
    const d = p.getVideoData() || {};
    window.__e2eSnaps.push([Date.now(), p.getPlayerState(), p.getCurrentTime() || 0, d.video_id || '', p.getDuration() || 0, d.errorCode || null, d.title || null, d.author || null, p.classList.contains('ad-showing')]);
  }, 250);
  return true;
})()`;
const snaps = async () => (await page<Snap[]>("window.__e2eSnaps ?? []"))?.value ?? [];
/** The ad on the page: its length and where it is, in seconds. */
const adNow = async () => (await page<[number, number] | null>("(() => { const v = document.querySelector('#movie_player video'); return v && window.__linea?.snapshot().song?.ad === true ? [Math.round(v.duration), Math.round(v.currentTime)] : null; })()"))?.value ?? null;
const inAd = async () => (await page<boolean>("window.__linea?.snapshot().song?.ad === true"))?.value === true;
/** `until` of the song: an ad plays whole whenever YouTube puts one, and its time is not the song's. */
async function untilApartFromAds(condition: () => Promise<boolean>, timeoutMs = HANG): Promise<boolean> {
  let [songMs, adsMs, last] = [0, 0, Date.now()];
  while (songMs < timeoutMs && adsMs < ADS_MS) {
    if (await condition()) return true;
    await Bun.sleep(100);
    const [ad, now] = [await inAd(), Date.now()];
    if (ad) adsMs += now - last;
    else songMs += now - last;
    last = now;
  }
  return false;
}
/** The song asked for is what sounds: no ad, and the app says it plays. */
const sounding = async () => (await state()).player?.status.status === "playing" && (await snaps()).at(-1)?.[1] === 1 && !(await inAd());

/** The app's state every 200 ms from `t0` on, in the background, so the moments `found` and
 *  `corrected` arrive are seen whatever step runs meanwhile: `[ms since t0, player status, lyrics status,
 *  sync status]`. */
function watchState(t0: number) {
  const samples: [number, string, string, string][] = [];
  let on = true;
  const done = (async () => {
    // Bounded by the test's own limit: a failing test never leaves it polling.
    while (on && Date.now() - t0 < TEST_LIMIT) {
      const s = await state();
      samples.push([Date.now() - t0, s.player?.status.status ?? "", s.lyrics.status, JSON.stringify(s.lyrics.sync)]);
      await Bun.sleep(200);
    }
  })();
  const first = (match: (sample: [number, string, string, string]) => boolean) => samples.find(match)?.[0] ?? null;
  return {
    samples,
    first,
    stop: async () => {
      on = false;
      await done;
    },
  };
}

function appLog(): string {
  const file = join(process.env.LINEA_CACHE_DIR ?? "", "app.log");
  return existsSync(file) ? readFileSync(file, "utf8") : "";
}

/** The sync's lines in app.log (target `linea_sync`), without the timestamp. */
function syncLog(): string[] {
  return appLog()
    .split("\n")
    .filter((line) => / linea_sync::/.test(line))
    .map((line) => line.replace(/^\S+\s+/, "").slice(0, 600));
}

/** A `key=value` number from a log line. */
const field = (line: string, key: string) => {
  const m = line.match(new RegExp(`\\b${key}=(\\d+)`));
  return m ? Number(m[1]) : null;
};

/** Where the sync's time went, from its own log: yt-dlp's provisioning, the download and the decode
 *  (the audio part), the speech server's start, and each chunk's request (the speech part). */
function syncSplit(lines: string[]) {
  const one = (message: string, key: string) => {
    const line = lines.find((l) => l.includes(message));
    return line ? field(line, key) : null;
  };
  const chunks = lines.filter((l) => l.includes("sync chunk transcribed")).map((l) => field(l, "ms"));
  const done = lines.find((l) => l.includes("sync chunks done"));
  return {
    ytdlpReadyMs: one("yt-dlp ready", "ms"),
    downloadMs: one("sync audio downloaded", "ms"),
    downloadBytes: one("sync audio downloaded", "bytes"),
    decodeMs: one("sync audio decoded", "ms"),
    audioMs: one("sync audio decoded", "audio_ms"),
    serverReadyMs: one("speech server ready", "ms"),
    chunkMs: chunks,
    chunksDone: done ? { sent: field(done, "sent"), silent: field(done, "silent") } : null,
  };
}

/** The own webview's session as the system source names it (embed.md, "Sessão de mídia do próprio
 *  webview"). On Linux, the SHA-256 of the app's own executable path: the process the control server
 *  runs in (`control.pid`), not the runner's child, which for an AppImage is its launcher. */
async function ownSource(): Promise<string> {
  if (os === "linux") {
    const pid = ((await ctl("state")).output as { control?: { pid?: number } }).control?.pid;
    if (!pid) throw new Error("the state has no control.pid");
    const exe = readlinkSync(`/proc/${pid}/exe`);
    log(`own executable linux: ${exe}`);
    return `mpris:org.webkit.app-${new Bun.CryptoHasher("sha256").update(exe).digest("hex")}`;
  }
  return os === "darwin" ? "mediaremote:com.apple.WebKit.GPU" : "gsmtc:msedgewebview2.exe";
}

/** What the system source sees for `seconds`, through `linea-media`'s probe (another process: its own
 *  rule filters its own executable, never the app's webview): one `[wallMs, reading]` per probe line,
 *  the reading as `source|artist|playing`, `source|artist|paused` or `none` (the playing flag last, so
 *  a check on the start of the string, the session, still holds). stdin stays open: it ends on close. */
async function probeTimeline(seconds: number): Promise<[number, string][]> {
  const bin = process.env.LINEA_PROBE_BIN ? resolve(process.env.LINEA_PROBE_BIN) : resolve(import.meta.dir, `../../target/debug/examples/probe${os === "win32" ? ".exe" : ""}`);
  if (!existsSync(bin)) throw new Error(`missing ${bin} (cargo build -p linea-media --example probe)`);
  const probe = Bun.spawn([bin, "watch", String(seconds)], { stdin: "pipe", stdout: "pipe", stderr: "ignore" });
  const out = await new Response(probe.stdout).text();
  probe.stdin.end();
  await probe.exited;
  const readings: [number, string][] = [];
  for (const line of out.split("\n")) {
    if (!line.trim()) continue;
    try {
      const { wallMs, nowPlaying: np } = JSON.parse(line) as { wallMs: number; nowPlaying: { source: string; artist?: string; playing?: boolean } | null };
      readings.push([wallMs, np ? `${np.source}|${np.artist ?? ""}|${np.playing ? "playing" : "paused"}` : "none"]);
    } catch {
      readings.push([Date.now(), `not json: ${line.slice(0, 80)}`]);
    }
  }
  return readings;
}

/** The distinct readings of `probeTimeline`, in order of first sighting. */
async function probeSources(seconds: number): Promise<string[]> {
  return [...new Set((await probeTimeline(seconds)).map(([, reading]) => reading))];
}

/** The box Linea's screen keeps for the video, the panel's, the top bar's, the strip's and the window's
 *  background's (`Backdrop`), and a 5 × 5 hit grid over the video's, against the layout rule. */
const GRID = `(() => {
  const f = document.querySelector('[data-yt-place]');
  const p = document.querySelector('.yt__panel');
  const h = document.querySelector('.yt__top');
  const s = document.querySelector('.yt__strip');
  const b = document.querySelector('.yt [data-backdrop-veil]');
  const layout = document.querySelector('[data-player-layout]')?.dataset.playerLayout ?? '';
  if (!f || !p || !h || !s || !b) return JSON.stringify({ layout, hits: -1 });
  const box = (e) => { const r = e.getBoundingClientRect(); return { x: r.left, y: r.top, width: r.width, height: r.height }; };
  const r = f.getBoundingClientRect();
  let hits = 0;
  for (let i = 0; i < 5; i += 1) for (let j = 0; j < 5; j += 1) if (document.elementFromPoint(r.left + (r.width * (i + 0.5)) / 5, r.top + (r.height * (j + 0.5)) / 5)?.closest('[data-yt-place]') === f) hits += 1;
  return JSON.stringify({ layout, hits, video: box(f), panel: box(p), header: box(h), strip: box(s), backdrop: box(b), tinted: document.querySelector('[data-player-tinted]')?.dataset.playerTinted ?? '', filled: document.querySelector('[data-player-backdrop]')?.dataset.playerBackdrop ?? '', laidOut: document.querySelector('[data-player-size]')?.dataset.playerSize ?? '', innerWidth, innerHeight });
})()`;
type Grid = { layout: string; hits: number; video: Rect; panel: Rect; header: Rect; strip: Rect; backdrop: Rect; tinted: string; filled: string; laidOut: string; innerWidth: number; innerHeight: number };
const near = (a: Rect, b: Rect) => Math.abs(a.x - b.x) <= 1 && Math.abs(a.y - b.y) <= 1 && Math.abs(a.width - b.width) <= 1 && Math.abs(a.height - b.height) <= 1;

/** The settled grid at `size`: the requested layout, laid out at `size` (`data-player-size`: the window's
 *  size lands before the layout), the same twice in a row. */
async function gridAt(size: string, mode: string): Promise<Grid> {
  await ctlOk("window", "--size", size);
  const seen: { grid: Grid | null } = { grid: null };
  expect(await until(async () => {
    const a = await evaluate(GRID);
    await Bun.sleep(300);
    const b = await evaluate(GRID);
    seen.grid = JSON.parse(b) as Grid;
    return seen.grid.layout === mode && seen.grid.laidOut === size && a === b;
  })).toBe(true);
  return seen.grid!;
}

const there = async (selector: string) => (await evaluate(`String(!!document.querySelector(${JSON.stringify(selector)}))`)) === "true";

/** The 🔍, searched as a person does it (the input's own `input` event, then the button). */
async function searchInUi(query: string) {
  if (!(await there("[data-search-input]"))) await ctlOk("click", "[data-player-tab=search]");
  expect(await until(() => there("[data-search-input]"))).toBe(true);
  await evaluate(
    `(() => { const input = document.querySelector('[data-search-input]'); input.value = ${JSON.stringify(query)}; input.dispatchEvent(new Event('input', { bubbles: true })); return 'typed'; })()`,
  );
  await ctlOk("click", "[data-action=search]");
  expect(await until(async () => Number(await evaluate("String(document.querySelectorAll('[data-result-index]').length)")) > 0)).toBe(true);
  // The thumbnails (a video's frame from i.ytimg.com, a song's square art from yt3.googleusercontent.com)
  // come through the app's `data:` command: each of the first cards has its picture drawn (a card with
  // no picture is a blank plate, and fails).
  const drawn = `String((() => { const rows = [...document.querySelectorAll('[data-result-index]')].slice(0, 4); return rows.length > 0 && rows.every((r) => { const imgs = [...r.querySelectorAll('[data-thumb] img')]; return imgs.length > 0 && imgs.every((i) => i.complete && i.naturalWidth > 0); }); })())`;
  expect(await until(async () => (await evaluate(drawn)) === "true", 10_000)).toBe(true);
  // A song's blurred copy is drawn on a canvas: no CSS `filter` inside a glass card, which WebKitGTK's
  // software path paints as a transparent block over the ✕ (seen with this search's song card).
  const filters = `JSON.stringify([...document.querySelectorAll('[data-result-index] *')].filter((e) => getComputedStyle(e).filter !== 'none').map((e) => e.tagName + '.' + (e.getAttribute('class') ?? '')))`;
  expect(JSON.parse(await evaluate(filters))).toEqual([]);
}

function shoot(name: string) {
  const dir = process.env.LINEA_E2E_SHOTS;
  if (!dir || os !== "linux") return;
  mkdirSync(dir, { recursive: true });
  const file = join(dir, `${name}.png`);
  const out = Bun.spawnSync(["ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-draw_mouse", "0", "-video_size", "1280x800", "-i", process.env.DISPLAY ?? ":95", "-frames:v", "1", file]);
  expect(out.exitCode).toBe(0);
  log(`shot ${os}: ${file}`);
}

/** Consecutive PLAYING snapshots of one video, at least STALL_GAP_MS apart, with the same position
 *  (as the page rounds it, to the ms): what the core reads as content that stands. `isolated` ones
 *  sit between readings that move with the clock (a false stall, not a real one). */
function stalls(all: Snap[]) {
  const ms = (s: number) => (Number.isFinite(s) && s > 0 ? Math.round(s * 1000) : 0);
  let pairs = 0;
  let equal = 0;
  const isolated: [number, number, number][] = [];
  for (let i = 1; i < all.length; i += 1) {
    const [a, b] = [all[i - 1], all[i]];
    if (a[1] !== 1 || b[1] !== 1 || a[3] !== b[3] || b[0] < a[0] + STALL_GAP_MS) continue;
    pairs += 1;
    if (ms(a[2]) !== ms(b[2])) continue;
    equal += 1;
    const next = all[i + 1];
    const before = all[i - 2];
    const moves = (x?: Snap, y?: Snap) => x !== undefined && y !== undefined && x[1] === 1 && y[1] === 1 && ms(y[2]) > ms(x[2]);
    if (moves(before, a) && moves(b, next)) isolated.push([b[0], ms(b[2]), b[0] - a[0]]);
  }
  return { pairs, equal, isolated };
}

/** Each change of the page's video, duration or state, in order: an ad shows as another id, another
 *  duration or the content's time standing while PLAYING. */
function timeline(all: Snap[], t0: number) {
  const out: string[] = [];
  let last = "";
  for (const [now, st, time, id, duration, error, , , ad] of all) {
    const key = `${id}${ad ? " ad" : ""} st=${st} dur=${duration.toFixed(1)}${error === null ? "" : ` err=${error}`}`;
    if (key !== last) out.push(`+${now - t0}ms ${key} t=${time.toFixed(2)}`);
    last = key;
  }
  return out;
}

function timeResets(all: Snap[]) {
  const resets: [number, number, number][] = [];
  for (let i = 1; i < all.length; i += 1) {
    const [a, b] = [all[i - 1], all[i]];
    if (a[3] === b[3] && b[2] < a[2] - 1) resets.push([b[0], a[2], b[2]]);
  }
  return resets;
}

describe.if(process.env.LINEA_E2E_YOUTUBE === "1")("the real YouTube", () => {
  test("real_youtube_plays_with_lyrics_and_sync", async () => {
    // Selected: a missing piece of the setup is a failure, not a skip.
    expect(process.env.LINEA_E2E).toBe("1");
    for (const fake of ["LINEA_LRCLIB_URL", "LINEA_NETEASE_URL", "LINEA_INNERTUBE_URL", "LINEA_YTMUSIC_URL"]) {
      expect([fake, process.env[fake] ?? null]).toEqual([fake, null]); // the real sources, the real player
    }
    expect(process.env.LINEA_SYNC_OFFLINE).toBe("0"); // the sync downloads the video's own audio
    expect(process.env.LINEA_E2E_RUNTIME_DIR).toBeTruthy();
    expect(process.env.LINEA_CACHE_DIR).toBeTruthy();
    if (os === "linux") {
      expect(process.env.GST_DEBUG ?? "").toContain("autodetect:5"); // the audio sink check below
      log(`load linux: ${readFileSync("/proc/loadavg", "utf8").trim()}`);
    }
    // The speech server's backend, as the provisioning chose it (Linux, Windows); the Mac is Metal.
    const backendFile = join(process.env.LINEA_E2E_RUNTIME_DIR!, "models", "backend.json");
    log(`speech backend ${os}: ${existsSync(backendFile) ? readFileSync(backendFile, "utf8").trim() : os === "darwin" ? "Metal (the Mac build)" : "no backend.json"}`);

    const failures: string[] = [];
    const check = (name: string, ok: boolean, detail: unknown = "") => {
      if (!ok) failures.push(`${name}${detail === "" ? "" : `: ${typeof detail === "string" ? detail : JSON.stringify(detail)}`}`);
    };
    // A step that throws is a failure of that step only: the later ones still run and print.
    const attempt = async (name: string, step: () => Promise<void>) => {
      try {
        await step();
      } catch (error) {
        failures.push(`${name}: ${error instanceof Error ? error.message.split("\n")[0] : error}`);
      }
    };
    const gaps = KNOWN_GAPS[os] ?? {};
    /** Whether the after-hide filter met the webview's session; printed with the checks. */
    let afterHideFilter = "not reached";
    let watch: ReturnType<typeof watchState> | null = null;
    try {
      await ctlOk("fake", "--clear");
      await ctlOk("player", "clear");

      // The owner's search (YouTube Music, the 🔍's one searcher): Rebecca Black's song comes first.
      await attempt("exhibitionism", async () => {
        const asked = Date.now();
        const answer = await ctl("player", "search", "exhibitionism");
        const first = (answer.output as { results?: Result[] }).results?.[0];
        log(`search exhibitionism ${os}: ${Date.now() - asked} ms, first ${JSON.stringify(first ? [first.videoId, first.title, first.channel, first.durationMs, first.kind] : null)}`);
        check("exhibitionism finds Rebecca Black's song first", first?.videoId === "FbuYgl5iMrA" && first.kind === "song", first ?? answer.output);
      });

      // The real search (YouTube Music) has the video.
      const searched = Date.now();
      const found = await ctl("player", "search", QUERY);
      log(`search ${os}: ${Date.now() - searched} ms, code ${found.code}`);
      expect(found.code).toBe(0);
      const results = (found.output as { results: Result[] }).results;
      log(`search results ${os}: ${JSON.stringify(results.slice(0, 5).map((r) => [r.videoId, r.title, r.channel, r.durationMs]))}`);
      const hit = results.find((r) => r.videoId === VIDEO);
      expect(hit).toBeDefined();

      // Add and play: the position at 10 s within 30 s, with no error (153 included).
      const add = ["player", "add", "--id", hit!.videoId, "--title", hit!.title, "--channel", hit!.channel, "--duration", String(hit!.durationMs), ...thumbnailFlag(hit!)];
      await ctlOk(...add);
      const played = Date.now();
      await ctlOk("player", "play", "0");
      watch = watchState(played);
      const early: [number, string, number | null, number | null, string, string | null | undefined][] = [];
      let firstPlaying: number | null = null;
      let at10: number | null = null;
      let failed: string | null = null;
      let recording = false;
      let adsMs = 0;
      /** Each ad's length and how far it went, in seconds: a long one, or one that stands still. */
      const ads: [number, number][] = [];
      let last = played;
      while (Date.now() - played - adsMs < PLAYED_WITHIN_MS && adsMs < ADS_MS && at10 === null && failed === null) {
        recording ||= (await page<boolean>(RECORDER))?.value === true;
        const ad = await adNow();
        const now = Date.now();
        if (ad) {
          adsMs += now - last;
          const before = ads.at(-1);
          if (before && before[0] === ad[0] && before[1] <= ad[1]) before[1] = ad[1];
          else ads.push(ad);
        }
        last = now;
        const s = await state();
        const status = s.player?.status.status ?? "";
        early.push([Date.now() - played, status, s.positionMs, s.activeLine, s.lyrics.status, s.nowPlaying?.videoId]);
        if (status === "playing" && firstPlaying === null) firstPlaying = Date.now() - played;
        if (status === "failed" || s.player?.queue[0]?.unplayable) failed = JSON.stringify({ status: s.player?.status, unplayable: s.player?.queue[0]?.unplayable });
        if (status === "playing" && s.nowPlaying?.videoId === VIDEO && (s.positionMs ?? 0) >= PLAYED_S * 1000) at10 = Date.now() - played;
        await Bun.sleep(100);
      }
      const startSnaps = await snaps();
      const firstState1 = startSnaps.find((s) => s[1] === 1 && s[3] === VIDEO);
      log(`play ${os}: status playing ${firstPlaying} ms after the play command, the page's first state 1 ${firstState1 ? firstState1[0] - played : null} ms, position ${PLAYED_S} s at ${at10} ms, ${adsMs} ms of ads ${JSON.stringify(ads)}`);
      log(`play timeline ${os}: ${JSON.stringify(timeline(startSnaps, played))}`);
      const errors = startSnaps.filter((s) => s[5] !== null).map((s) => s[5]);
      // Only the search and the playing stop the test here (the `finally` still clears the player):
      // nothing else can be measured without them.
      expect(failed).toBeNull();
      expect(errors).toEqual([]);
      expect(at10).not.toBeNull();

      // From here on, every check is collected and asserted at the very end, after every MEASURE line:
      // the Mac runs once, with its owner present, and one failed check must not lose the rest.

      // YouTube's own page, and never with what the person's keeps: in their account, a test would play in their history.
      await attempt("kept apart", async () => {
        const kept = (await page("1"))?.kept ?? null;
        check("the page keeps its things apart from the person's", keptApart(kept, process.env.LINEA_CONFIG_DIR), kept);
      });

      // The position moves at the wall clock's pace (a sink that ignores the clock would run fast).
      await attempt("rate", async () => {
        const playingSnap = async () => {
          const last = (await snaps()).filter((s) => s[1] === 1 && s[3] === VIDEO).at(-1);
          if (!last) throw new Error("no PLAYING snapshot of the video");
          return last;
        };
        const rateFrom = await playingSnap();
        await Bun.sleep(RATE_WINDOW_MS);
        const rateTo = await playingSnap();
        const rate = (rateTo[2] - rateFrom[2]) / ((rateTo[0] - rateFrom[0]) / 1000);
        log(`rate ${os}: ${rate.toFixed(4)} (${(rateTo[2] - rateFrom[2]).toFixed(3)} s of video in ${rateTo[0] - rateFrom[0]} ms)`);
        check("rate within ±10 %", Math.abs(rate - 1) <= RATE_SLACK, rate);
      });

      // The lyrics, from the real LRCLIB and NetEase.
      const watching = watch;
      await until(async () => watching.first(([, , lyrics]) => lyrics === "found") !== null);
      const foundMs = watching.first(([, , lyrics]) => lyrics === "found");
      const shown = await state();
      log(`lyrics ${os}: ${foundMs === null ? `not found (${shown.lyrics.status})` : `found ${foundMs} ms after the play command`} (origin ${shown.lyrics.origin}); now playing ${JSON.stringify(shown.nowPlaying && { source: shown.nowPlaying.source, title: shown.nowPlaying.title, artist: shown.nowPlaying.artist })}`);
      log(`lyrics early ${os}: ${JSON.stringify(early.filter((_, i) => i % 5 === 0))}`);
      check("lyrics found", foundMs !== null, shown.lyrics.status);

      // The webview's own session: the system sees it, and the app's clock is never it.
      let own = "";
      await attempt("own session", async () => {
        own = await ownSource();
        const whilePlaying = await probeSources(3);
        const app = await state();
        log(`own session ${os}: expected ${own}; the system source sees ${JSON.stringify(whilePlaying)}; the app's clock ${app.nowPlaying?.source}`);
        check("the system source sees the webview's own session", whilePlaying.some((s) => s.startsWith(own)), whilePlaying);
        check("the app's clock is the player while it plays", app.nowPlaying?.source === "linea:youtube", app.nowPlaying?.source);
      });

      // The video is never covered, in both layouts, with the search and the queue showing; on Linux,
      // the captures for the owner.
      await attempt("layouts", async () => {
        const second = results.find((r) => r.videoId !== VIDEO);
        if (second) await ctlOk("player", "add", "--id", second.videoId, "--title", second.title, "--channel", second.channel, "--duration", String(second.durationMs), ...thumbnailFlag(second));
        // The clip: the song's other recording, when what plays is not one itself. Two columns come with the sizes below.
        expect(await until(() => there("[data-action=twoColumns]"))).toBe(true);
        await ctlOk("click", (await there("[data-view=video]")) ? "[data-view=video]" : "[data-action=twoColumns]");
        expect(await until(async () => (await there("[data-yt-place]")) && !(await there("[data-form-moving]")))).toBe(true);
        for (const [size, mode] of [["1100x600", "beside"], ["700x700", "below"]] as const) {
          await searchInUi(QUERY);
          const grid = await gridAt(size, mode);
          const rule = playerLayout(grid.innerWidth, grid.innerHeight);
          log(`grid ${os} ${size}: ${JSON.stringify(grid)} rule ${JSON.stringify({ header: rule.header, video: rule.video, strip: rule.strip, panel: rule.panel })}`);
          check(`${mode}: 25 of 25 points on the video's place`, grid.hits === 25, grid.hits);
          const over = await until(async () => near((await page("1"))!.at, grid.video), 5_000);
          check(`${mode}: the page is over it`, over, { page: (await page("1"))?.at, video: grid.video });
          check(`${mode}: the video at least 480 × 270`, grid.video.width >= 480 && grid.video.height >= 270, grid.video);
          check(
            `${mode}: the video, the strip, the top bar and the panel where the layout rule puts them`,
            near(grid.video, rule.video) && near(grid.panel, rule.panel) && near(grid.header, rule.header) && near(grid.strip, rule.strip),
            { grid, rule },
          );
          // The window's one background covers it whole, behind the video (the 25 hits above say it is behind).
          const whole = { x: 0, y: 0, width: grid.innerWidth, height: grid.innerHeight };
          check(`${mode}: the background covers the whole window`, near(grid.backdrop, whole), { backdrop: grid.backdrop, whole });
          check(`${mode}: the background read the thumbnail`, grid.tinted === "true" && grid.filled === "true", { tinted: grid.tinted, filled: grid.filled });
          shoot(`youtube-${mode}-search`);
          await ctlOk("click", "[data-player-tab=queue]");
          // The queue's thumbnails come through the app's `data:` command too: wait for them to be drawn.
          expect(await until(async () => (await evaluate("String((() => { const all = [...document.querySelectorAll('[data-queue-index] [data-thumb]')]; return all.length > 0 && all.every((t) => { const i = t.querySelector('img'); return i !== null && i.complete && i.naturalWidth > 0; }); })())")) === "true", 10_000)).toBe(true);
          await Bun.sleep(500);
          shoot(`youtube-${mode}-queue`);
          await ctlOk("click", "[data-player-tab=queue]"); // the same button closes it
          expect(await until(async () => !(await there("[data-queue-index]")))).toBe(true);
          await Bun.sleep(500);
          shoot(`youtube-${mode}-lyrics`);
        }
        if (second) await ctlOk("player", "remove", "1");
        await ctlOk("window", "--size", "960x600");
      });

      // Minimized, the video goes on; opening the mode brings the window back, and the player keeps
      // playing all along.
      await attempt("deminiaturize", async () => {
        if (gaps.deminiaturize) {
          log(`deminiaturize ${os}: not measured (known gap: ${gaps.deminiaturize})`);
          return;
        }
        await ctlOk("window", "--minimize");
        const minimized = await until(async () => (await windowInfo()).minimized, 5_000);
        check("the window minimizes", minimized, await windowInfo());
        if (!minimized) return;
        const from = (await state()).positionMs ?? 0;
        const moved = await until(async () => ((await state()).positionMs ?? 0) >= from + 5_000, 15_000);
        check("it goes on playing minimized", moved, (await state()).player?.status);
        const sent = Date.now();
        await ctlOk("player", "open");
        const samples: [number, boolean, boolean, string][] = [];
        let back: number | null = null;
        while (Date.now() - sent < 20_000) {
          const [w, s] = await Promise.all([windowInfo(), state()]);
          const t = Date.now() - sent;
          const status = s.player?.status.status ?? "";
          samples.push([t, w.visible, w.minimized, status]);
          if (back === null && w.visible && !w.minimized) back = t;
          if (back !== null && t > back + 3_000) break;
        }
        const changes = samples.filter((s, i) => i === 0 || s.slice(1).join() !== samples[i - 1].slice(1).join());
        log(`deminiaturize ${os}: visible and not minimized ${back} ms after \`player open\`; changes ${JSON.stringify(changes)}`);
        check("the window comes back from minimized", back !== null);
        check("never paused on the way back", samples.every(([, , , status]) => status === "playing" || status === "buffering"), changes);
      });

      // The audio sync, from the video's own audio: `corrected`, timed from `found` (the watch saw both).
      const settled = ([, , , sync]: [number, string, string, string]) => sync.includes('"corrected"') || sync.includes('"unavailable"');
      await until(async () => watching.first(settled) !== null, CORRECTED_HANG_MS);
      await watching.stop();
      const atSettled = syncLog();
      const correctedMs = watching.first(([, , , sync]) => sync.includes('"corrected"'));
      const steps = watching.samples.filter((sample, i) => i === 0 || sample[3] !== watching.samples[i - 1][3]).map(([t, , , sync]) => `+${t}ms ${sync}`);
      // Why it ended, in the sync's own words (yt-dlp's last stderr lines for a download).
      const warnings = atSettled.filter((line) => line.startsWith("WARN"));
      log(`sync ${os}: ${correctedMs === null ? "not corrected" : `corrected ${foundMs === null ? "?" : correctedMs - foundMs} ms after found (${correctedMs} ms after the play command)`}; steps ${JSON.stringify(steps)}; app.log warnings ${JSON.stringify(warnings)}`);
      log(`sync split ${os} (until it settled): ${JSON.stringify(syncSplit(atSettled))}`);
      check("the sync corrected the lyrics", correctedMs !== null, `${steps.at(-1)} ${JSON.stringify(warnings)}`);

      // The clock's readings while genuinely playing: how often the stall rule would fire falsely.
      const all = await snaps();
      const counted = stalls(all);
      log(`stalls ${os}: ${all.length} snapshots, ${counted.pairs} PLAYING pairs ≥ ${STALL_GAP_MS} ms apart, ${counted.equal} at the same position, ${counted.isolated.length} isolated (false stalls) ${JSON.stringify(counted.isolated.slice(0, 10))}`);
      const steps250 = all.slice(1).map((s, i) => s[0] - all[i][0]).sort((a, b) => a - b);
      log(`snapshot gaps ${os}: median ${steps250[Math.floor(steps250.length / 2)]} ms, max ${steps250.at(-1)} ms`);

      // Ads: what the page itself marks as one, or another id, another duration, the time going back.
      log(`ads ${os}: timeline ${JSON.stringify(timeline(all, played))}; readings in an ad ${all.filter((s) => s[8]).length}; time resets ${JSON.stringify(timeResets(all))}; titles ${JSON.stringify([...new Set(all.map((s) => `${s[3]}|${s[6]}|${s[7]}`))])}`);
      const laterErrors = [...new Set(all.filter((s) => s[5] !== null).map((s) => s[5]))];
      log(`errors ${os}: ${JSON.stringify(laterErrors)}`);
      check("no player error", laterErrors.length === 0, laterErrors);

      // The page's own moves: the document it is made to open again, a pause, and the end of a song.
      await attempt("a reload of the page", async () => {
        const from = (await state()).positionMs ?? 0;
        const reloaded = Date.now();
        await page("(window.__e2eOld = true, setTimeout(() => location.reload(), 0), 1)");
        // The next document's, never the one that is leaving.
        const recorded = await untilApartFromAds(async () => (await page<boolean>(`!window.__e2eOld && ${RECORDER}`))?.value === true && (await snaps()).some((s) => s[1] === 1 && s[3] === VIDEO && !s[8]));
        const first = (await snaps()).find((s) => s[1] === 1 && s[3] === VIDEO && !s[8]);
        log(`reload ${os}: at ${from} ms; playing again ${first ? first[0] - reloaded : null} ms later, at ${first ? Math.round(first[2] * 1000) : null} ms; ${JSON.stringify(timeline(await snaps(), reloaded))}`);
        check("after a reload the song goes on from where it was", recorded && first !== undefined && first[2] * 1000 > from - 2_000 && first[2] * 1000 < from + 5_000, first ?? null);
      });
      await attempt("pause", async () => {
        expect(await untilApartFromAds(sounding)).toBe(true); // a pause waits for an ad's end
        const asked = Date.now();
        await ctlOk("action", "pause");
        check("it pauses", await until(async () => (await state()).player?.status.status === "paused", 5_000));
        await Bun.sleep(1_500);
        const last = (await snaps()).filter((s) => s[1] === 1).at(-1);
        log(`pause ${os}: the page's last reading playing ${last ? last[0] - asked : null} ms after the command`);
        check("nothing plays after a pause", last === undefined || last[0] - asked < 1_000, last ?? null);
        await ctlOk("action", "play");
        check("it plays again", await until(async () => (await state()).player?.status.status === "playing", 5_000));
      });
      await attempt("the end of the queue", async () => {
        // Linea's queue ends here (no similar songs), and the page has a queue of its own to go on with.
        await ctlOk("player", "autoplay", "off");
        expect(await untilApartFromAds(sounding)).toBe(true);
        const end = Math.max(...(await snaps()).filter((s) => s[3] === VIDEO).map((s) => s[4])) * 1000;
        await ctlOk("action", "seek", String(Math.round(end - 6_000)));
        // The app's word: the page leaves its end at once, not to go on by itself.
        check("the song ends", await untilApartFromAds(async () => (await state()).player?.status.status === "ended", 30_000));
        const from = (await snaps()).length;
        await Bun.sleep(8_000);
        const after = (await snaps()).slice(from);
        log(`queue end ${os}: ${JSON.stringify(timeline(after, after[0]?.[0] ?? 0))}`);
        check("the page's own next song never sounds", !after.some((s) => s[1] === 1 && s[3] !== VIDEO), after.filter((s) => s[1] === 1).slice(0, 3));
        await ctlOk("player", "play", "0");
        check("it plays again from the start", await until(async () => (await state()).player?.status.status === "playing", 15_000));
      });

      // Hiding stops the player and gives the clock back: the webview's lingering session never takes it.
      await attempt("hide", async () => {
        // Every time below counts from the hide command itself: the probe and the watch start with it,
        // so the wait for the player to stop is inside them, never before them.
        const hidAt = Date.now();
        const probing = probeTimeline(3);
        await ctlOk("window", "--hide");
        check("hiding stops the player", await until(async () => (await state()).player?.status.status === "idle"), (await state()).player?.status);
        // The app's clock from the player's stop on (before it, the clock may still name the player):
        // watched to 3 s after the hide and at least HIDDEN_WATCH_MS after the stop, so the check
        // rests on at least HIDDEN_SAMPLES readings however late the stop came.
        const hidden: (string | null)[] = [];
        const idleAt = Date.now();
        const watchEnd = Math.max(hidAt + 3_000, idleAt + HIDDEN_WATCH_MS);
        log(`idle after hide ${os}: ${idleAt - hidAt} ms after the hide command (first look that saw it)`);
        // The page stays, and its media stops: that is the proof; the system's session (below) may lag behind it.
        let silentMs: number | null = null;
        while (Date.now() < watchEnd) {
          hidden.push((await state()).nowPlaying?.source ?? null);
          if (silentMs === null && (await page<boolean>("[...document.querySelectorAll('video, audio')].every((m) => m.paused)"))?.value === true) silentMs = Date.now() - hidAt;
          await Bun.sleep(100);
        }
        log(`page after hide ${os}: ${silentMs === null ? "still sounding 3 s after the hide command" : `silent ${silentMs} ms after the hide command (first look that saw it)`}`);
        check("after hide, the page's media is stopped", silentMs !== null);
        const afterHideTimeline = await probing;
        const afterHide = [...new Set(afterHideTimeline.map(([, reading]) => reading))];
        log(`own session after hide ${os}: the system source sees ${JSON.stringify(afterHide)}; the app's clock ${JSON.stringify([...new Set(hidden)])}`);
        // What matters is the app's clock: null after hide (no session at all, the webview's own least of
        // all; the coordinator's ruling, 2026-12-15). The own-session filter is exercised only
        // while the system still sees that session; WebView2 sometimes drops it as soon as the player stops
        // (Windows runs B, D1, D2; seen in run C), and then nothing can take the clock. Either way it is
        // said, never a silent pass.
        afterHideFilter = own === "" ? "not exercised (own session unknown)" : afterHide.some((s) => s.startsWith(own)) ? "exercised" : "not exercised (session gone)";
        log(`own session after hide ${os}: ${afterHideFilter}`);
        check(`after hide, the app's clock is read at least ${HIDDEN_SAMPLES} times`, hidden.length >= HIDDEN_SAMPLES, hidden.length);
        check("after hide, the app's clock is null", hidden.every((source) => source === null), [...new Set(hidden)]);
        // The system's last reading (the probe watched 3 s from the hide) is not the webview's own
        // session playing. Until when it still read playing is measured: on Linux the MPRIS session's properties
        // lag the page, so "never seen playing after the hide" would measure that lag, not the sound.
        const ownPlaying = afterHideTimeline.filter(([, reading]) => own !== "" && reading.startsWith(own) && reading.endsWith("|playing"));
        const last = afterHideTimeline.at(-1)?.[1] ?? "none";
        log(`own session after hide ${os}: last seen playing ${ownPlaying.length === 0 ? "never" : `${ownPlaying.at(-1)![0] - hidAt} ms after the hide command`}; last reading ${JSON.stringify(last)} ${afterHideTimeline.length === 0 ? "" : `${afterHideTimeline.at(-1)![0] - hidAt} ms after it`}`);
        check("after hide, the webview's own session ends not playing", !(own !== "" && last.startsWith(own) && last.endsWith("|playing")), afterHideTimeline.map(([t, reading]) => [t - hidAt, reading]));
      });

      // The whole sync, once the session is over (the hide ended it): every chunk it sent.
      log(`sync split ${os} (end): ${JSON.stringify(syncSplit(syncLog()))}`);

      if (os === "linux") {
        // autoaudiosink's choice: every real sink ranked out (run-linux.sh), so it tries none and
        // plugs `fakesink`, named `fake-audio-sink`.
        const sinks = appLog().split("\n").filter((line) => /fake-audio-sink|creating element "fakesink"|autoaudiosink.*(Testing|done trying|kid)/.test(line)).map((l) => l.replace(/\x1b\[[0-9;]*m/g, "").replace(/^.*?(\w+\.c:\d+)/, "$1").slice(0, 160));
        log(`audio sink linux (GST_DEBUG=${process.env.GST_DEBUG ?? ""}): ${JSON.stringify(sinks.slice(0, 12))}`);
        check("no real audio sink is tried", !sinks.some((line) => /Testing/.test(line)), sinks.filter((line) => /Testing/.test(line)));
        check("the audio goes to fakesink", sinks.some((line) => /fakesink|fake-audio-sink/.test(line)), sinks.slice(0, 4));
        log(`load linux end: ${readFileSync("/proc/loadavg", "utf8").trim()}`);
      }
    } finally {
      await watch?.stop();
      await ctl("player", "clear");
    }
    log(`checks ${os}: ${failures.length === 0 ? "all passed" : JSON.stringify(failures)}; known gaps ${JSON.stringify(gaps)}; after-hide filter ${afterHideFilter}`);
    expect(failures).toEqual([]);
  }, TEST_LIMIT);
});
