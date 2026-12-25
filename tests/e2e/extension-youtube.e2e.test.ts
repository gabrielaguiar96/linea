// The browser's extension on the real YouTube, end to end: a Chrome with it loaded opens a real clip, and the app knows the
// video, has its place, is on it with its lyrics (the real LRCLIB and NetEase) and has them corrected by the video's own audio.
// Nobody is signed in, nothing of the page is pressed, an ad plays whole, and the browser is muted.
//
// YouTube shows its anti-bot screen to GitHub's machines: this is for ones with a residential IP, and stops at the first such
// answer. LINEA_E2E_YOUTUBE=1 selects it; then a missing piece of the setup fails it. The model and CrispASR are there before
// the app starts, and timed apart:
//   cargo build -p linea --features control,tauri/custom-protocol && cargo build -p linea-sync --example transcribe
//   LINEA_E2E=1 LINEA_E2E_YOUTUBE=1 LINEA_SYNC_OFFLINE=0 LINEA_E2E_RUNTIME_DIR=<dir> LINEA_HEADLESS_WM=1 CHROME=<path> \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/extension-youtube.e2e.test.ts"
// On macOS and Windows, from the CI's binaries: scripts/LINEA_ALLOW_WINDOWS=1 bun scripts/youtube-real.ts <run id> --extension. LINEA_E2E_SHOTS=<dir> keeps what the
// screen showed. Lines that start with `MEASURE` are the numbers the plan records.
import { afterEach, describe, expect, test } from "bun:test";
import { mkdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { run } from "../../tools/linea-ctl";
import { launchWithExtension, type ExtBrowser } from "../extension/harness";
import { shoot } from "../extension/screen";
import { okWith } from "./ctl-ok";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctlOk = okWith((...argv: string[]) => run(argv, { port }));

/** The first of scripts/fixtures/embed-gate-videos.json. */
const VIDEO = "OA2YUsJyQI0";
/** A first page, with its consent and its ads: only stops a hang. */
const PLAYS_MS = 4 * 60_000;
const CORRECTED_MS = 6 * 60_000;

interface State {
  nowPlaying: { source: string; title: string; artist: string; videoId?: string | null; playing: boolean } | null;
  positionMs: number | null;
  lyrics: { status: string; origin: string | null; document: { synced: boolean } | null; sync: { status: string; reason?: string } | null };
  browser: { tabs: number; attached: boolean; attachBlocked: string | null } | null;
}
const state = async () => (await ctlOk("state")) as State;
/** Of the page: what its player may play, whether an ad has it, and where the video is. */
interface Page {
  at: string;
  status: string | null;
  ad: boolean;
  positionMs: number | null;
  playing: boolean;
}
const PAGE = `(() => {
  const player = document.getElementById("movie_player");
  const video = document.querySelector("video");
  return JSON.stringify({
    at: location.host + location.pathname,
    status: player?.getPlayerResponse?.()?.playabilityStatus?.status ?? null,
    ad: player?.classList.contains("ad-showing") === true,
    positionMs: video ? video.currentTime * 1000 : null,
    playing: !!video && !video.paused && !video.ended,
  });
})()`;

const measure = (line: string) => console.log(`MEASURE ${process.platform} ${line}`);

let browser: ExtBrowser | undefined;
const page = async () => JSON.parse((await browser!.page.evaluate<string>(PAGE))!) as Page;

/** Once it is `wanted`, the ads apart: the milliseconds of the video's own time it took. */
async function until(what: string, wanted: (s: State, p: Page) => boolean, limitMs: number): Promise<{ s: State; ms: number }> {
  let [ms, last] = [0, Date.now()];
  for (;;) {
    const [s, p] = [await state(), await page()];
    if (p.status === "LOGIN_REQUIRED") throw new Error("YouTube took this machine for a robot: nothing to measure here");
    if (wanted(s, p)) return { s, ms };
    const now = Date.now();
    if (!p.ad) ms += now - last;
    last = now;
    if (ms > limitMs) throw new Error(`not in ${limitMs} ms: ${what}; the app: ${JSON.stringify({ track: s.nowPlaying, lyrics: { ...s.lyrics, document: s.lyrics.document?.synced }, browser: s.browser })}; the page: ${JSON.stringify(p)}`);
    await Bun.sleep(50);
  }
}

function shot(name: string): void {
  if (!process.env.LINEA_E2E_SHOTS) return;
  const dir = resolve(process.env.LINEA_E2E_SHOTS);
  mkdirSync(dir, { recursive: true });
  shoot(join(dir, name));
}

describe.if(process.env.LINEA_E2E_YOUTUBE === "1")("the browser's extension on the real YouTube", () => {
  afterEach(async () => {
    await browser?.close();
    browser = undefined;
  });

  test("real_youtube_is_enriched_attached_and_synced", async () => {
    expect([process.env.LINEA_E2E, process.env.LINEA_SYNC_OFFLINE]).toEqual(["1", "0"]);
    for (const needed of ["CHROME", "LINEA_E2E_RUNTIME_DIR"]) expect([needed, !!process.env[needed]]).toEqual([needed, true]);
    // No fake may answer for what this measures.
    for (const fake of ["LINEA_LRCLIB_URL", "LINEA_NETEASE_URL", "LINEA_INNERTUBE_URL"]) expect([fake, process.env[fake] ?? null]).toEqual([fake, null]);

    browser = await launchWithExtension(join(import.meta.dir, "../../extension"), `https://www.youtube.com/watch?v=${VIDEO}`, { size: [1100, 720], args: ["--mute-audio"] });
    await until("the clip plays", (_, p) => p.playing && !p.ad && (p.positionMs ?? 0) > 0, PLAYS_MS);

    const known = await until("the track has its video's id", (s, p) => !p.ad && s.nowPlaying?.videoId === VIDEO, 20_000);
    measure(`the id: ${known.ms} ms after the clip plays, by ${known.s.nowPlaying!.source}`);
    const found = await until("its lyrics are found", (s) => s.lyrics.status === "found", 30_000);
    measure(`the lyrics: ${found.ms} ms after the id, from ${found.s.lyrics.origin}, ${found.s.lyrics.document!.synced ? "with times" : "with no times"}`);
    const [since, on] = [Date.now(), await until("the lyrics are on the video", (s) => s.browser?.attached === true, 20_000)];
    measure(`on the video: ${on.ms} ms after the lyrics`);
    await Bun.sleep(1_200);
    shot("strip.png");

    // Each read of the app's between two of the page's, as in extension.e2e.test.ts.
    const off: number[] = [];
    for (const from = Date.now(); off.length < 20 && Date.now() - from < 60_000; await Bun.sleep(100)) {
      const [before, said, after] = [await page(), await state(), await page()];
      if (!before.ad && !after.ad && before.playing && after.playing) off.push(Math.max(before.positionMs! - said.positionMs!, said.positionMs! - after.positionMs!, 0));
    }
    off.sort((a, b) => a - b);
    measure(`the position: ${Math.round(off[10])} ms off in the middle of ${off.length}, ${Math.round(off.at(-1)!)} ms at most`);
    expect(off.length).toBe(20);
    expect(off[10]).toBeLessThanOrEqual(150);

    const synced = await until("the audio corrected the lyrics", (s) => ["corrected", "unavailable"].includes(s.lyrics.sync?.status ?? ""), CORRECTED_MS);
    measure(`the sync: ${JSON.stringify(synced.s.lyrics.sync)}, ${Date.now() - since} ms after the lyrics were found`);
    expect(synced.s.lyrics.sync!.status).toBe("corrected");
    shot("corrected.png");
  }, 15 * 60_000);
});
