// Render each surface fixture (`?fixture=`) in a headless Chrome at the size the window has in that
// mode, over a neutral desktop-grey, and save a PNG per fixture. For reading the look, not for
// pixel diffs: the real window (transparency, shadow) is captured on the Mac CI machine.
//
//   bun run build && bun scripts/snapshots.ts [outDir]
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const OUT = process.argv[2] ?? "snapshots";
const DIST = join(import.meta.dir, "../dist");
/** `name`: the PNG's name when one fixture is shot at a second size. */
const SHOTS: { fixture: string; width: number; height: number; name?: string }[] = [
  { fixture: "playing1col-dark", width: 380, height: 600 },
  { fixture: "playing1col-bright", width: 380, height: 600 },
  { fixture: "playing2col-dark", width: 820, height: 560 },
  { fixture: "playing2col-bright", width: 820, height: 560 },
  { fixture: "playing2col-tinted", width: 820, height: 560 },
  { fixture: "playing-dock", width: 420, height: 70 },
  { fixture: "playing1col-tall-resolving", width: 380, height: 600 },
  { fixture: "playing1col-tall-none-stalled", width: 320, height: 590 },
  { fixture: "playing1col-tall-instrumental", width: 380, height: 600 },
  { fixture: "playing1col-tall-words", width: 380, height: 600 },
  { fixture: "youtube-beside-lyrics", width: 1100, height: 600 },
  { fixture: "youtube-beside-search", width: 810, height: 520 },
  { fixture: "youtube-beside-queue", width: 810, height: 520 },
  { fixture: "youtube-below-lyrics", width: 520, height: 700 },
  { fixture: "youtube-below-search", width: 520, height: 700 },
  { fixture: "youtube-below-queue", width: 520, height: 700 },
  // The mode's minimum: the search's compact field and one whole result card in the 146 px panel.
  { fixture: "youtube-below-search", width: 480, height: 520, name: "youtube-below-search-min" },
  { fixture: "youtube-lyrics-unsynced", width: 960, height: 600 },
  { fixture: "youtube-lyrics-syncing", width: 960, height: 600 },
  { fixture: "playing1col-tall-syncing", width: 380, height: 600 },
  { fixture: "playing2col-syncing", width: 820, height: 560 },
  { fixture: "playing1col-tall-search", width: 380, height: 600 },
  { fixture: "playing2col-search", width: 820, height: 560 },
  { fixture: "idle-search", width: 380, height: 600 },
];
const DESKTOP = { r: 58, g: 61, b: 69, a: 1 };

const server = Bun.serve({
  port: 0,
  async fetch(req) {
    const path = new URL(req.url).pathname;
    const file = Bun.file(join(DIST, path === "/" ? "index.html" : path));
    return (await file.exists()) ? new Response(file) : new Response("not found", { status: 404 });
  },
});

const port = 9400 + Math.floor(Math.random() * 400);
const chrome = Bun.spawn(
  [
    process.env.CHROME ?? "google-chrome",
    "--headless=new",
    `--remote-debugging-port=${port}`,
    `--user-data-dir=${mkdtempSync(join(tmpdir(), "linea-shots-"))}`,
    "--hide-scrollbars",
    "--password-store=basic",
    "about:blank",
  ],
  { stdout: "ignore", stderr: "ignore" },
);

let target: { webSocketDebuggerUrl: string } | null = null;
for (let i = 0; i < 60 && !target; i += 1) {
  try {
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
const send = (method: string, params: Record<string, unknown> = {}) =>
  new Promise<Record<string, unknown>>((resolve) => {
    const id = nextId++;
    pending.set(id, resolve);
    ws.send(JSON.stringify({ id, method, params }));
  });

mkdirSync(OUT, { recursive: true });
await send("Emulation.setDefaultBackgroundColorOverride", { color: DESKTOP });
for (const shot of SHOTS) {
  await send("Emulation.setDeviceMetricsOverride", { width: shot.width, height: shot.height, deviceScaleFactor: 2, mobile: false });
  await send("Page.navigate", { url: `http://127.0.0.1:${server.port}/?fixture=${shot.fixture}` });
  await Bun.sleep(1_500); // fonts, the cover image and its tint
  const { data } = (await send("Page.captureScreenshot", { format: "png" })) as { data: string };
  writeFileSync(join(OUT, `${shot.name ?? shot.fixture}.png`), Buffer.from(data, "base64"));
  console.log(`${shot.name ?? shot.fixture} ${shot.width}x${shot.height}`);
}
ws.close();
chrome.kill();
server.stop(true);
