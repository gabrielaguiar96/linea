// The gate's Step 5 (docs/plans/2026-12-14-fase1-extensao.md, Task 1): on the real YouTube, is the title and artist the
// system shows the page's own `mediaSession`, how long the old ones last after a navigation, and what an ad shows.
// Both sides are recorded side by side, every 100 ms: the page by the probe extension, the system by `probe watch`.
//
//   LINEA_HEADLESS_WM=1 sh scripts/headless/run-media-linux.sh "CHROME=<path> bun scripts/extension/measure-youtube.ts <outDir>"
//
// Needs the probe (cargo build -p linea-media --example probe) and a machine YouTube does not take for a robot: it stops at
// the first such answer. Out of the Linux runner's own display it opens a browser and plays sound, so there it asks for
// LINEA_ALLOW_WINDOWS=1. No account, no click. LINEA_GATE_CLIPS=<n> measures the first n videos only, and LINEA_GATE_MUTED=1
// keeps the browser silent.
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { PROBE_DIR, startGateServer, type ProbeReport } from "../../tests/extension/gate-server";
import { launchWithExtension, mayOpen, type ExtBrowser } from "../../tests/extension/harness";

const root = join(import.meta.dir, "../..");
const PROBE = process.env.LINEA_PROBE ?? join(root, "target/debug/examples", process.platform === "win32" ? "probe.exe" : "probe");
/** An ad, or two, before the content. */
const PLAYS_MS = 75_000;
/** Content seen once it plays. */
const SEEN_MS = 5_000;

export type System = { title: string; artist: string; positionMs: number; positionAtMs: number; playing: boolean; durationMs: number | null } | null;
export interface SystemLine {
  wallMs: number;
  nowPlaying: System;
}
export interface Clip {
  id: string;
  label: string;
  /** How the page got to it: with a load of the page, or with YouTube's own navigation. */
  how: "load" | "spa";
  startedAtMs: number;
}

const same = (a: { title: string; artist: string } | null | undefined, b: { title: string; artist: string } | null | undefined) =>
  !!a && !!b && a.title.trim() === b.title.trim() && a.artist.trim() === b.artist.trim();
/** What the system said at `ms`. The lines come in their order. */
function at(lines: SystemLine[], ms: number): System {
  let [low, high] = [0, lines.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if (lines[middle].wallMs <= ms) low = middle + 1;
    else high = middle;
  }
  return lines[low - 1]?.nowPlaying ?? null;
}
const names = (of: { title: string; artist: string } | null | undefined) => (of ? { title: of.title, artist: of.artist } : null);

/** What the two records say of one clip. */
export function clipFacts(clip: Clip, untilMs: number, reports: ProbeReport[], system: SystemLine[]) {
  const mine = reports.filter((r) => r.atMs >= clip.startedAtMs && r.atMs < untilMs && r.page?.videoData?.id !== undefined);
  const onIt = mine.filter((r) => r.path.includes(clip.id));
  const content = onIt.filter((r) => r.ad === false && r.video?.playing && r.page?.videoData?.id === clip.id && (r.video.positionMs ?? 0) > 1_000);
  const ads = onIt.filter((r) => r.ad === true);
  const last = content.at(-1);
  const settled = last ? at(system, last.atMs) : null;
  // From the first report with the new address, how long each side still says the previous video's names.
  const first = onIt[0]?.atMs;
  const right = last?.session;
  const lag = (says: (ms: number, r: ProbeReport) => { title: string; artist: string } | null) => {
    const when = onIt.find((r) => same(says(r.atMs, r), right));
    return first !== undefined && when ? when.atMs - first : null;
  };
  return {
    ...clip,
    played: !!last,
    page: names(last?.session),
    system: names(settled),
    match: same(last?.session, settled),
    bothWorlds: same(last?.session, last?.page?.session),
    videoDetails: last?.page?.details ? { title: last.page.details.title, artist: last.page.details.author } : null,
    durationMs: last?.video?.durationMs ?? null,
    skewMs: last?.video && settled ? Math.round(settled.positionMs + (settled.playing ? last.atMs - settled.positionAtMs : 0) - last.video.positionMs) : null,
    sessionLagMs: lag((_, r) => r.session),
    systemLagMs: lag((ms) => at(system, ms)),
    ad: ads.length
      ? {
          ms: ads.at(-1)!.atMs - ads[0].atMs,
          page: [...new Set(ads.map((r) => JSON.stringify(names(r.session))))].map((x) => JSON.parse(x)),
          system: [...new Set(ads.map((r) => JSON.stringify(names(at(system, r.atMs)))))].map((x) => JSON.parse(x)),
          systemPlaying: [...new Set(ads.map((r) => at(system, r.atMs)?.playing ?? null))],
          videoDataIds: [...new Set(ads.map((r) => r.page?.videoData?.id ?? null))],
          adStates: [...new Set(ads.map((r) => r.page?.adState ?? null))],
          videoDurations: [...new Set(ads.map((r) => Math.round((r.video?.durationMs ?? 0) / 1_000)))],
        }
      : null,
  };
}

/** The last clip's page, loaded again at `atMs`: how long from its last word to the new one's first with a video, and how long
 *  the system had nothing playing. The app gives a page that goes 1 s to come back (`LEFT_MS`, crates/linea-core/src/browser/enrich.rs). */
export function reloadFacts(atMs: number, reports: ProbeReport[], system: SystemLine[]) {
  const [before, back] = [reports.filter((r) => r.loadedAtMs <= atMs).at(-1), reports.find((r) => r.loadedAtMs > atMs && r.video !== null)];
  const after = system.filter((line) => line.wallMs > atMs);
  const stopped = after.findIndex((line) => line.nowPlaying?.playing !== true);
  const again = stopped < 0 ? undefined : after.slice(stopped).find((line) => line.nowPlaying?.playing);
  return { awayMs: before && back ? back.atMs - before.atMs : null, silentMs: again ? again.wallMs - after[stopped].wallMs : null };
}

async function main(out: string): Promise<number> {
  if (!mayOpen()) {
    console.error("measure-youtube: it opens a browser and plays YouTube: under run-media-linux.sh, or with LINEA_ALLOW_WINDOWS=1");
    return 2;
  }
  mkdirSync(out, { recursive: true });
  const raw = join(out, "raw.jsonl");
  writeFileSync(raw, "");
  const keep = (kind: string, value: object) => appendFileSync(raw, `${JSON.stringify({ kind, ...value })}\n`);
  const videos = JSON.parse(readFileSync(join(root, "scripts/fixtures/embed-gate-videos.json"), "utf8")).slice(0, Number(process.env.LINEA_GATE_CLIPS ?? Infinity)) as { id: string; label: string }[];
  const reports: ProbeReport[] = [];
  const system: SystemLine[] = [];
  const clips: Clip[] = [];
  const gate = startGateServer((report) => {
    reports.push(report);
    keep("report", report);
  });
  const watcher = Bun.spawn([PROBE, "watch", "3600"], { stdin: "pipe", stdout: "pipe", stderr: "inherit" });
  void (async () => {
    const decoder = new TextDecoder();
    let buffer = "";
    for await (const chunk of watcher.stdout) {
      buffer += decoder.decode(chunk, { stream: true });
      const rows = buffer.split("\n");
      buffer = rows.pop()!;
      for (const row of rows.filter(Boolean)) {
        const line = JSON.parse(row) as SystemLine;
        system.push(line);
        keep("system", line);
      }
    }
  })();
  const watch = (id: string) => `https://www.youtube.com/watch?v=${id}`;
  let browser: ExtBrowser | undefined;
  let robot = false;
  let reloadedAt = Infinity;
  try {
    for (const [index, { id, label }] of videos.entries()) {
      const how = index % 2 === 1 ? "spa" : "load";
      const clip: Clip = { id, label, how, startedAtMs: Date.now() };
      if (!browser) browser = await launchWithExtension(PROBE_DIR, watch(id), { args: process.env.LINEA_GATE_MUTED === "1" ? ["--mute-audio"] : [] });
      else if (how === "load") await browser.page.send("Page.navigate", { url: watch(id) });
      else {
        // The event YouTube's own links end in: the page stays, and goes to the next video by itself.
        const detail = { endpoint: { commandMetadata: { webCommandMetadata: { url: `/watch?v=${id}`, webPageType: "WEB_PAGE_TYPE_WATCH", rootVe: 3832 } }, watchEndpoint: { videoId: id } } };
        await browser.page.evaluate(`(window.lineaSame = true, document.querySelector("ytd-app").dispatchEvent(new CustomEvent("yt-navigate", { bubbles: true, composed: true, detail: ${JSON.stringify(detail)} })), true)`);
      }
      clips.push(clip);
      const plays = (r: ProbeReport) => r.path.includes(id) && r.ad === false && r.video?.playing === true && r.video.positionMs > 1_000 && r.page?.videoData?.id === id;
      const asked = await gate.until(`${id} plays`, (r) => plays(r) || r.page?.status === "LOGIN_REQUIRED", PLAYS_MS).catch((error) => (console.error(String(error).slice(0, 600)), null));
      if (asked?.page?.status === "LOGIN_REQUIRED") {
        robot = true;
        break;
      }
      if (asked) await Bun.sleep(SEEN_MS);
      if (how === "spa" && !(await browser.page.evaluate("window.lineaSame === true"))) clip.how = "load";
      console.log(`${index + 1}/${videos.length} ${id} ${clip.how} ${asked ? "plays" : "does not play"}`);
    }
    if (browser && !robot) {
      reloadedAt = Date.now();
      await browser.page.send("Page.reload");
      // An ad is a player that plays too.
      await gate.until("the last clip's page is loaded again", (r) => r.loadedAtMs > reloadedAt && r.video?.playing === true, PLAYS_MS).catch((error) => console.error(String(error).slice(0, 600)));
      await Bun.sleep(1_000);
    }
  } finally {
    await browser?.close();
    void watcher.stdin.end();
    await watcher.exited;
    gate.stop();
  }
  const facts = clips.map((clip, i) => clipFacts(clip, clips[i + 1]?.startedAtMs ?? reloadedAt, reports, system));
  writeFileSync(join(out, "clips.json"), `${JSON.stringify(facts, null, 1)}\n`);
  for (const fact of facts) if (!fact.match || fact.ad) console.log(JSON.stringify(fact));
  const lags = (key: "sessionLagMs" | "systemLagMs") => facts.filter((f) => f.how === "spa").map((f) => f[key]);
  console.log(JSON.stringify({ robot, clips: facts.length, played: facts.filter((f) => f.played).length, match: facts.filter((f) => f.match).length, ads: facts.filter((f) => f.ad).length, spaSessionLagMs: lags("sessionLagMs"), spaSystemLagMs: lags("systemLagMs"), skewMs: facts.map((f) => f.skewMs), reload: reloadFacts(reloadedAt, reports, system) }));
  return robot ? 3 : 0;
}

if (import.meta.main) process.exit(await main(process.argv[2] ?? "shots/extension-gate"));
