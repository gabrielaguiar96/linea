// One of what store-shots.sh captures, once the compositor and the app are there: <dir> <which>.
import { mkdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { launchWithExtension } from "../../tests/extension/harness";
import { startWatchFake } from "../../tests/extension/watch-fake";
import { startLrclibFake } from "../../tests/media/lrclib-fake";
import { startYouTubeFake } from "../../tests/media/youtube-fake";
import { run } from "../../tools/linea-ctl";

const root = join(import.meta.dir, "../..");
const [out, which] = [resolve(process.argv[2]), process.argv[3] as keyof typeof PLACES];
/** The screen's density. */
const SCALE = 2;
const [WIDTH, HEIGHT] = [1280, 800];
/** Of the video on its page, and of Linea's window over it, when it is not the strip; and the line that is lit. */
const PLACES = {
  "on-the-video": { video: { x: 24, y: 16, width: 592, height: 333 }, own: null, line: 7 },
  "in-its-own-window": { video: { x: 0, y: 0, width: 640, height: 360 }, own: { x: 304, y: 16, width: 320, height: 368 }, line: 5 },
};
const { video: VIDEO, own, line: LINE } = PLACES[which];
/** The browser's own line above the page. */
const EDGE = 4;
/** Josh Woodward's, words and picture: CC BY 4.0 (tests/fixtures/covers/ATTRIBUTION.md). */
const SONG = { title: "Gravity", artist: "Josh Woodward" };
const LINES = ["Gravity pulls it to earth", "Everyone to a season", "Everything falls into place", "Witness the fall of Grace", "Grace, none of us blamed you"];
const COVER = "tests/fixtures/covers/dirty-wings.jpg";
const LINE_S = 4;

interface State {
  lyrics: { status: string };
  browser: { attached: boolean } | null;
}
const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = async (...argv: string[]) => (await run(argv, { port })).output;
async function until(what: string, wanted: (s: State) => boolean): Promise<void> {
  let last: unknown;
  for (const deadline = Date.now() + 30_000; Date.now() < deadline; await Bun.sleep(100)) {
    last = await ctl("state").catch(String);
    if (typeof last === "object" && last !== null && "lyrics" in last && wanted(last as State)) return;
  }
  throw new Error(`never: ${what}; the last: ${JSON.stringify(last)}`);
}

mkdirSync(out, { recursive: true });
const stamp = (s: number) => `[${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}.00]`;
const lrc = Array.from({ length: 50 }, (_, i) => `${stamp(i * LINE_S)}${LINES[i % LINES.length]}`).join("\n");
const watch = startWatchFake();
const lyrics = startLrclibFake(Number(new URL(process.env.LINEA_LRCLIB_URL!).port), [{ ...SONG, durationMs: 240_000, lrc, coverFile: COVER }]);
const music = startYouTubeFake(Number(new URL(process.env.LINEA_INNERTUBE_URL!).port), {});
// Its window is there before the browser's, which has to be the one in front.
for (const deadline = Date.now() + 30_000; ; await Bun.sleep(100)) {
  const window = (await ctl("window").catch(() => null)) as { visible?: boolean } | null;
  if (window?.visible) break;
  if (Date.now() > deadline) throw new Error("the app never showed its window");
}
const browser = await launchWithExtension(join(root, "extension"), watch.url("lineashot01", { ...SONG, width: VIDEO.width, height: VIDEO.height }), { fake: watch, size: [Math.floor(1580 / SCALE), Math.floor(1280 / SCALE)], args: [`--force-device-scale-factor=${SCALE}`] });
try {
  const { page, worker } = browser;
  const cover = `data:image/jpeg;base64,${readFileSync(join(root, COVER)).toString("base64")}`;
  /** A page of nobody's: the picture of the song, its name and its credit, and room for the window over it. */
  await page.evaluate(`(() => {
    const [player, video, about, style] = [document.getElementById("movie_player"), document.querySelector("video"), document.createElement("div"), document.createElement("style")];
    style.textContent = \`
      body { background: #14151b; color: #f4f4f6; font-family: system-ui, sans-serif; }
      #movie_player { left: ${VIDEO.x}px; top: ${VIDEO.y + EDGE}px; overflow: hidden; border-radius: ${own ? 0 : 12}px; background: #000; }
      #movie_player::before { content: ""; position: absolute; inset: -80px; background: url(${cover}) 0 60%/240%; filter: blur(50px) brightness(0.55); }
      #movie_player::after { content: ""; position: absolute; top: ${own ? "15%" : "9%"}; ${own ? "left: 4.1%" : "right: 6%"}; height: ${own ? 70 : 74}%; aspect-ratio: 1; border-radius: 8px; background: url(${cover}) center/cover; box-shadow: 0 12px 40px rgba(0, 0, 0, 0.5); }
      video { opacity: 0; }
      #about { position: absolute; left: 24px; top: ${VIDEO.y + VIDEO.height + EDGE + (own ? 9 : 12)}px; display: flex; align-items: baseline; gap: 10px; }
      #about b { font-size: 17px; } #about p { margin: 0; color: #a5a6b0; font-size: 13px; }
    \`;
    about.id = "about";
    about.innerHTML = "<b>${SONG.title}</b><p>${SONG.artist} · CC BY 4.0</p>";
    document.head.append(style);
    document.body.append(about);
    return true;
  })()`);
  const start = (await page.evaluate<{ x: number; y: number; width: number; height: number }>(
    `(() => { const border = (outerWidth - innerWidth) / 2; return { x: screenX + border, y: screenY + outerHeight - innerHeight - border + ${EDGE}, width: innerWidth, height: innerHeight - ${EDGE} }; })()`,
  ))!;
  if (start.width * SCALE < WIDTH || start.height * SCALE < HEIGHT) throw new Error(`the page has no ${WIDTH} x ${HEIGHT}: ${JSON.stringify(start)}`);
  /** The page alone, a moment into the line. */
  const shoot = async () => {
    await page.evaluate(`(document.querySelector("video").currentTime = ${LINE * LINE_S + 1}, true)`);
    await Bun.sleep(1_600);
    const taken = Bun.spawnSync(["ffmpeg", "-y", "-loglevel", "error", "-f", "x11grab", "-draw_mouse", "0", "-video_size", `${WIDTH}x${HEIGHT}`, "-i", `${process.env.DISPLAY}+${start.x * SCALE},${start.y * SCALE}`, "-frames:v", "1", join(out, `${which}.png`)]);
    if (taken.exitCode !== 0) throw new Error(taken.stderr.toString());
  };
  await until("the lyrics are on the video", (s) => s.lyrics.status === "found" && s.browser?.attached === true);
  if (own) {
    await worker.evaluate("ask('preferences', { attachToVideo: false })");
    await until("the window is back", (s) => s.browser?.attached === false);
    await Bun.sleep(1_000);
    await ctl("window", "--size", `${own.width}x${own.height}`);
    // What it says of the lyrics' times, for a moment, is not of this picture.
    await Bun.sleep(8_000);
    await ctl("window", "--at", `${start.x + own.x},${start.y + own.y}`);
  }
  await shoot();
} finally {
  await browser.close();
  watch.stop();
  lyrics.stop();
  music.stop();
}
console.log(join(out, `${which}.png`));
process.exit(0);
