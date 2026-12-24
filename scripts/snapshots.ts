// Render each surface fixture (`?fixture=&tone=`) in a headless Chrome in Brazilian Portuguese, at the size
// the window has in that mode, over a neutral desktop-grey, and save a PNG per fixture and tone. Each shot
// is also measured: the contrast of every marked text and icon against its worst background pixel, the
// optics (top bar, rounded corners, margins), the DOM facts no pixel says (`Shot.dom`) and the English that
// leaks into the interface. The shots with
// `check: true` are the gate. For reading the look, not for pixel diffs: the real window (transparency,
// shadow) is captured on the Mac CI machine.
//
//   bun run build && bun scripts/snapshots.ts [outDir] [--only group|shot,...]
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { MOCKUP_FRAMES, SHEETS, galleryPage } from "./gallery-page";
import { SWITCH_MS } from "../src/lib/look";
import { BESIDE_PILL_TOP } from "../src/player/layout";
import {
  type Box,
  type Clip,
  type DomFound,
  type LookSample,
  type LyricsRead,
  type PlayerBoxes,
  type RowText,
  aboveLineFailures,
  boxVerdict,
  domFailures,
  emptyBandFailures,
  englishLeaks,
  firstLineFailures,
  groupFailures,
  hardCuts,
  marginFailures,
  measuredPart,
  nextLineFailures,
  opticFailures,
  rowTextFailures,
  switchFailures,
  topGapFailures,
} from "./snapshots/check";
import { DOM_FACTS, HIDE_MARKED, LOOK_MIX, LOOK_SAMPLER, LOOK_SAMPLES, LYRICS_READ, MARKED_BOXES, OPTIC_GROUPS, PLAYER_BOXES, ROW_TEXTS, SHOW_MARKED, VISIBLE_TEXTS, WORST_PIXELS } from "./snapshots/measure";
import { SHOTS } from "./snapshots/shots";

const args = process.argv.slice(2);
const onlyAt = args.indexOf("--only");
const only = onlyAt >= 0 ? (args[onlyAt + 1] ?? "").split(",").filter(Boolean) : null;
const OUT = args.find((a, i) => !a.startsWith("--") && (onlyAt < 0 || i !== onlyAt + 1)) ?? "shots/gallery";
const DIST = join(import.meta.dir, "../dist");
const SHEETS_DIR = join(import.meta.dir, "../docs/specs/assets/2026-12-16-redesenho");
const COVERS_DIR = join(import.meta.dir, "../tests/fixtures/covers");
const DESKTOP = { r: 58, g: 61, b: 69, a: 1 };
const DPR = 2;
/** The window's corner radius, in CSS pixels. */
const WINDOW_RADIUS = 18;

const server = Bun.serve({
  port: 0,
  async fetch(req) {
    const path = new URL(req.url).pathname;
    const cover = path.startsWith("/fixture-covers/") ? Bun.file(join(COVERS_DIR, basename(path))) : null;
    const file = cover ?? Bun.file(join(DIST, path === "/" ? "index.html" : path));
    return (await file.exists()) ? new Response(file) : new Response("not found", { status: 404 });
  },
});

const profile = mkdtempSync(join(tmpdir(), "linea-shots-"));
const chrome = Bun.spawn(
  [
    process.env.CHROME ?? "google-chrome",
    "--headless=new",
    // A free port, which Chrome says in its profile: galleries side by side never meet.
    "--remote-debugging-port=0",
    `--user-data-dir=${profile}`,
    "--hide-scrollbars",
    "--password-store=basic",
    "--lang=pt-BR",
    "--accept-lang=pt-BR",
    "about:blank",
  ],
  { stdout: "ignore", stderr: "ignore" },
);
// However the run ends (done, a throw, a signal), its Chrome goes with it.
process.on("exit", () => chrome.kill());
for (const [signal, code] of [["SIGINT", 130], ["SIGTERM", 143]] as const) process.on(signal, () => process.exit(code));

type Send = (method: string, params?: Record<string, unknown>) => Promise<Record<string, unknown>>;

async function openTarget(): Promise<{ send: Send; close: () => void }> {
  let target: { webSocketDebuggerUrl: string } | null = null;
  for (let i = 0; i < 60 && !target; i += 1) {
    try {
      const [port] = readFileSync(join(profile, "DevToolsActivePort"), "utf8").split("\n");
      target = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json();
    } catch {
      await Bun.sleep(250);
    }
  }
  if (!target) throw new Error("chrome did not start");
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((resolve) => ws.addEventListener("open", resolve, { once: true }));
  let nextId = 1;
  const pending = new Map<number, (result: Record<string, unknown>) => void>();
  ws.addEventListener("message", (event) => {
    const msg = JSON.parse(String(event.data));
    pending.get(msg.id)?.(msg.result ?? {});
    pending.delete(msg.id);
  });
  const send: Send = (method, params = {}) =>
    new Promise((resolve) => {
      const id = nextId++;
      pending.set(id, resolve);
      ws.send(JSON.stringify({ id, method, params }));
    });
  return { send, close: () => ws.close() };
}

async function evaluate<T>(send: Send, expression: string): Promise<T> {
  const answer = (await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })) as {
    result?: { value?: T };
    exceptionDetails?: { text: string; exception?: { description?: string } };
  };
  if (answer.exceptionDetails) {
    throw new Error(`evaluate failed: ${answer.exceptionDetails.exception?.description ?? answer.exceptionDetails.text}`);
  }
  return answer.result?.value as T;
}

type MarkedBox = Box & { inTopBar: boolean; overBar: boolean; inList: boolean; clips: Clip[]; rows: { x: number; y: number; width: number; height: number }[] };
type Extremes = { light: { r: number; g: number; b: number }; dark: { r: number; g: number; b: number } } | null;
type Group = { name: string; x: number; y: number; width: number; height: number };

const page = await openTarget();
const decoder = await openTarget();
mkdirSync(OUT, { recursive: true });
await page.send("Emulation.setDefaultBackgroundColorOverride", { color: DESKTOP });

const report: Record<string, unknown>[] = [];
const failures: string[] = [];
const written: { name: string; tone: string; file: string; width: number }[] = [];
const shots = only ? SHOTS.filter((shot) => only.includes(shot.group) || only.includes(shot.name ?? shot.fixture)) : SHOTS;
for (const shot of shots) {
  await page.send("Emulation.setDeviceMetricsOverride", { width: shot.width, height: shot.height, deviceScaleFactor: DPR, mobile: false });
  for (const tone of shot.tones) {
    const name = `${shot.name ?? shot.fixture}-${tone}`;
    await page.send("Page.navigate", { url: `http://127.0.0.1:${server.port}/?fixture=${shot.fixture}&tone=${tone}` });
    await Bun.sleep(1_500); // fonts, the cover image and its tint
    if (shot.group === "home") {
      // A screen of many covers may still have some to decode, which a capture draws as nothing; behind the decoder's
      // tab, a page may never finish.
      await page.send("Page.bringToFront");
      await evaluate(page.send, "Promise.all([...document.images].map((image) => image.decode().catch(() => {}))).then(() => true)");
    }
    const language = await evaluate<string>(page.send, "navigator.languages[0] ?? ''");
    if (!language.startsWith("pt")) throw new Error(`${name}: the gallery must run in Brazilian Portuguese, got "${language}"`);

    const shotPng = (await page.send("Page.captureScreenshot", { format: "png" })) as { data: string };
    writeFileSync(join(OUT, `${name}.png`), Buffer.from(shotPng.data, "base64"));
    written.push({ name: shot.name ?? shot.fixture, tone, file: `${name}.png`, width: shot.width });

    const size = { width: shot.width, height: shot.height };
    // Only what is drawn is measured: a box cut by its scroller counts by its visible part, and one a
    // scroller cuts whole (a line scrolled out) is not measured at all; the report lists it as clipped.
    // A box cut whole by anything else (off the window) stays whole and fails as unmeasured.
    const found = await evaluate<MarkedBox[]>(page.send, MARKED_BOXES);
    const parts = found.map((box) => ({ label: box.label, part: measuredPart(box, box.clips, size) }));
    const marked = parts.flatMap(({ part }) => (part === "scrolled" ? [] : [part]));
    const clipped = parts.filter(({ part }) => part === "scrolled").map(({ label }) => label);
    const texts = await evaluate<string[]>(page.send, VISIBLE_TEXTS);
    const groups = await evaluate<Group[]>(page.send, OPTIC_GROUPS);
    // The facts no pixel says (`Shot.dom`): read before the marked boxes are hidden. Every shot: the line
    // above the current one never vanishes, and no big band of the YouTube mode or of the side by side is empty.
    const lyrics = await evaluate<LyricsRead>(page.send, LYRICS_READ);
    const player = await evaluate<PlayerBoxes>(page.send, PLAYER_BOXES);
    const dom = [
      ...(shot.dom ? domFailures(shot.dom, await evaluate<DomFound[]>(page.send, DOM_FACTS(shot.dom))) : []),
      ...(shot.next ? nextLineFailures(found, shot.next) : []),
      ...aboveLineFailures(lyrics, shot.above),
      ...(player ? topGapFailures(lyrics) : []),
      ...rowTextFailures(await evaluate<RowText[]>(page.send, ROW_TEXTS)),
      ...(shot.first ? firstLineFailures(lyrics, shot.first) : []),
      ...emptyBandFailures(player, BESIDE_PILL_TOP),
    ];
    await evaluate(page.send, HIDE_MARKED);
    await Bun.sleep(300);
    const bare = (await page.send("Page.captureScreenshot", { format: "png" })) as { data: string };
    await evaluate(page.send, SHOW_MARKED);
    const pixels = await evaluate<Extremes[]>(decoder.send, WORST_PIXELS(bare.data, marked, DPR));

    const boxes = marked.map((box, i) => ({
      ...boxVerdict(box, pixels[i]),
      rect: { x: Math.round(box.x * 10) / 10, y: Math.round(box.y * 10) / 10, width: Math.round(box.width * 10) / 10, height: Math.round(box.height * 10) / 10 },
    }));
    const topBar = groups.find((g) => g.name === "top-bar")?.height ?? 0;
    const exempt = marked.filter((box) => box.inTopBar).map((box) => box.label);
    // A lyric row the scroller cuts hard is an optic failure: judged on the whole rows, before any cut.
    const optics = [...opticFailures(marked, size, { topBar, radius: WINDOW_RADIUS, exempt }), ...hardCuts(found), ...marked.filter((box) => box.overBar).map((box) => `${box.label}: over a button of the top bar`)];
    // The margins of the groups there, and the groups this shot must have (`Shot.optics`).
    const margins = [...groupFailures(groups, shot.optics), ...marginFailures(groups, size)];
    const english = englishLeaks(texts);
    report.push({ shot: shot.name ?? shot.fixture, tone, check: shot.check, boxes, clipped, optics, margins, english, dom });

    const problems = [
      ...boxes.filter((b) => !b.pass).map((b) => (b.measured ? `contrast ${b.label} ${b.ratio} < ${b.min}` : `unmeasured ${b.label}: could not be measured`)),
      ...optics,
      ...margins,
      ...dom,
      ...english.map((text) => `english "${text}"`),
    ];
    console.log(`${name} ${shot.width}x${shot.height}${problems.length ? ` (${problems.length} to fix)` : ""}`);
    if (shot.check) for (const problem of problems) failures.push(`${name}: ${problem}`);
  }
}
// The backdrop's cross-fade, read while it runs (spec 5.2(3)), on the window whose surface follows its
// width (`playing-auto`): from the side by side (blurred) to the column (sharp) across 640 px, then to the
// side by side and back to the column once the blurred layer shows in part (a change back mid-fade). No
// still shot sees the layers, the fade's wiring or a snap; the verdicts are `switchFailures`.
if (!only || only.includes("switch")) {
  const metrics = (width: number) => page.send("Emulation.setDeviceMetricsOverride", { width, height: 560, deviceScaleFactor: DPR, mobile: false });
  const [COLUMN, SIDE] = [600, 820];
  // The decoder's tab hides this one: hidden, a page gets no resize, no frame and timers at 1 Hz.
  await page.send("Page.bringToFront");
  await metrics(SIDE);
  await page.send("Page.navigate", { url: `http://127.0.0.1:${server.port}/?fixture=playing-auto&tone=dark` });
  await Bun.sleep(1_500);
  const visibility = await evaluate<string>(page.send, "document.visibilityState");
  if (visibility !== "visible") throw new Error(`playing-auto-switch: the page must be visible to read the switch, got "${visibility}"`);
  await evaluate(page.send, LOOK_SAMPLER);
  await Bun.sleep(100);
  await metrics(COLUMN);
  await Bun.sleep(4 * SWITCH_MS);
  const across = await evaluate<LookSample[]>(page.send, LOOK_SAMPLES);
  await evaluate(page.send, LOOK_SAMPLER);
  await Bun.sleep(100);
  await metrics(SIDE);
  // Back once the blurred layer shows at 40%: a snap or a drop from there is well past a frame's step.
  for (let i = 0; i < 200 && (await evaluate<number>(page.send, LOOK_MIX)) < 0.4; i++) await Bun.sleep(1);
  await metrics(COLUMN);
  await Bun.sleep(4 * SWITCH_MS);
  const back = await evaluate<LookSample[]>(page.send, LOOK_SAMPLES);
  const dom = [
    ...switchFailures(across, { from: "blurred", to: "sharp", ms: SWITCH_MS, back: false }),
    ...switchFailures(back, { from: "sharp", to: "blurred", ms: SWITCH_MS, back: true }),
  ];
  report.push({ shot: "playing-auto-switch", tone: "dark", check: true, reads: { across: across.length, back: back.length }, dom });
  console.log(`playing-auto-switch-dark ${COLUMN}<->${SIDE}x560${dom.length ? ` (${dom.length} to fix)` : ""}`);
  for (const problem of dom) failures.push(`playing-auto-switch-dark: ${problem}`);
}
// The page for the owner: each screen's captures beside its frame of the mockup sheets (copied here, so
// the folder is self-contained).
writeFileSync(join(OUT, "index.html"), galleryPage(written, MOCKUP_FRAMES));
for (const sheet of SHEETS) copyFileSync(join(SHEETS_DIR, `${sheet}.png`), join(OUT, `${sheet}.png`));
writeFileSync(join(OUT, "report.json"), `${JSON.stringify(report, null, 2)}\n`);
page.close();
decoder.close();
if (failures.length) console.error(failures.join("\n"));
process.exit(failures.length ? 1 : 0);
