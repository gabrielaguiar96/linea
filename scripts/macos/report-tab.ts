#!/usr/bin/env bun
// A YouTube tab, as the browser's extension reports it, for whoever has no browser (capture-modes.sh): one video, playing from
// `positionMs` on, twice a second until it is ended.
//   bun scripts/macos/report-tab.ts <title> <artist> <positionMs>
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";

const [title, artist, from] = process.argv.slice(2);
const [since, port] = [Date.now(), Number(process.env.LINEA_CONTROL_PORT ?? 17900)];
const dir = mkdtempSync(join(tmpdir(), "linea-tab-"));
const file = join(dir, "report.json");
process.on("exit", () => rmSync(dir, { recursive: true, force: true }));
process.on("SIGTERM", () => process.exit(0));
for (;;) {
  const now = Date.now();
  const report = {
    v: 1, tabId: 1, provider: "youtube", videoId: "lineaext001",
    sessionTitle: title, sessionArtist: artist, videoTitle: title, videoArtist: artist,
    positionMs: Number(from) + now - since, positionAtMs: now, playing: true, ad: false, pageVisible: true, windowFocused: true, hideCaptionsPref: true,
    geometry: { screenX: 20, screenY: 60, outerWidth: 960, outerHeight: 640, screen: { x: 0, y: 0, width: 1024, height: 768 }, innerWidth: 960, innerHeight: 540, devicePixelRatio: 1, zoom: 1, video: { x: 24, y: 56, width: 640, height: 360 }, controlsVisible: false, fullscreen: false },
  };
  writeFileSync(file, JSON.stringify(report));
  const { code, output } = await run(["extension", "report", file], { port });
  if (code !== 0) throw new Error(`the report was not taken: ${JSON.stringify(output)}`);
  await Bun.sleep(500);
}
