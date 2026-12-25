// The gate of plan 7, Steps 3 and 4 (docs/plans/2026-12-14-fase1-extensao.md, Task 1): from the browser's raw numbers to
// where the video is on the screen, and a window of Linea's kind put over it. The screen itself is the truth: the fake's
// video is flat magenta (watch-fake.ts) and the window flat green (src-tauri/examples/attach_gate.rs). Runs only with
// LINEA_EXTENSION_GATE=1:
//   LINEA_HEADLESS_WM=1 LINEA_XVFB_SCREEN=3840x2160 sh scripts/headless/run-media-linux.sh \
//     "LINEA_EXTENSION_GATE=1 CHROME=<path> bun test tests/extension/attach.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { startAttachGate, type AttachGate, type Foreground } from "./attach-gate";
import { PROBE_DIR, record, startGateServer, type GateServer, type Geometry, type Rect } from "./gate-server";
import { inFront, launchWithExtension, type ExtBrowser } from "./harness";
import { boxOf, capture, green, magenta, painted } from "./screen";
import { startWatchFake, type WatchFake } from "./watch-fake";

/** Where the page's content starts in the browser's window, by each way to guess it, in CSS pixels. */
const FORMULAS: Record<string, (g: Geometry) => { x: number; y: number }> = {
  // The old extension's: the borders are equal, and everything above the page is the top's.
  sides: (g) => ({ x: (g.outerWidth - g.innerWidth) / 2, y: g.outerHeight - g.innerHeight }),
  // The bottom has a border too, as wide as a side's.
  "sides-and-bottom": (g) => ({ x: (g.outerWidth - g.innerWidth) / 2, y: g.outerHeight - g.innerHeight - (g.outerWidth - g.innerWidth) / 2 }),
};
/** The one that is exact wherever it was measured (docs/spikes/extension-gate.md): the app's own. */
const EXACT = "sides-and-bottom";
const MAX_ERROR_PX = 8;
const STRIP = { width: 320, height: 72 };

function onScreen(g: Geometry, formula: string): Rect {
  const [start, video, scale] = [FORMULAS[formula](g), g.video!, g.devicePixelRatio];
  return { x: (g.screenX + start.x + video.x) * scale, y: (g.screenY + start.y + video.y) * scale, width: video.width * scale, height: video.height * scale };
}
/** The browser's whole window. */
const windowOf = ({ screenX, screenY, outerWidth, outerHeight, devicePixelRatio: scale }: Geometry): Rect => ({ x: screenX * scale, y: screenY * scale, width: outerWidth * scale, height: outerHeight * scale });
/** How far apart the left, top, and bottom edges are, at most. */
const apart = (a: Rect, b: Rect) => Math.round(Math.max(Math.abs(a.x - b.x), Math.abs(a.y - b.y), Math.abs(a.y + a.height - b.y - b.height)) * 10) / 10;

// `null` is the system's own scale. A browser takes another by a flag, on Linux and Windows.
const SCALES = { linux: [1, 1.5, 2], win32: [null, 1.5] }[process.platform as string] ?? [null];
const PLACES = [[0, 40], [120, 90], [331, 57]] as const;
const SIZES = [[640, 360], [1280, 720]] as const;
// Of the browser's window beyond its video: its own bars at the tallest (tabs, address, bookmarks, Chrome for Testing's
// notice), the page above the video, and some of it below.
const AROUND = { width: 80, height: 270 };
// Smaller than any screen here, or the system itself resizes the window after us.
const OPENS = [900, 640] as const;

describe.if(process.env.LINEA_EXTENSION_GATE === "1")("the attached window's gate", () => {
  let fake: WatchFake;
  let gate: GateServer;
  let strip: AttachGate;
  beforeAll(async () => {
    fake = startWatchFake();
    gate = startGateServer();
    strip = startAttachGate();
    if (process.platform === "darwin") await strip.overFullscreen();
  }, 60_000);
  afterAll(async () => {
    await strip?.close();
    gate?.stop();
    fake?.stop();
  });

  const opened = (scale: number | null, bookmarks: boolean, size: [number, number]) =>
    launchWithExtension(PROBE_DIR, fake.url("lineaext001"), {
      fake,
      size,
      args: ["--mute-audio", ...(scale ? [`--force-device-scale-factor=${scale}`] : [])],
      preferences: { bookmark_bar: { show_on_all_tabs: bookmarks } },
    });
  const bounds = async (browser: ExtBrowser, wanted: object) => {
    const { windowId } = await browser.page.send<{ windowId: number }>("Browser.getWindowForTarget");
    await browser.page.send("Browser.setWindowBounds", { windowId, bounds: wanted });
  };
  /** The report once the window has stopped: two in a row with the same numbers. */
  const settled = async (what: string, wanted: (g: Geometry, fullscreen: boolean) => boolean) => {
    let before = "";
    return gate.until(what, (r) => {
      const now = JSON.stringify([r.geometry, r.atMs]);
      const same = before !== "" && JSON.stringify(JSON.parse(before)[0]) === JSON.stringify(r.geometry) && before !== now;
      before = now;
      return same && wanted(r.geometry, r.fullscreen);
    });
  };
  const stripOver = (video: Rect, scale: number): Rect => {
    const [width, height] = [Math.round(STRIP.width * scale), Math.round(STRIP.height * scale)];
    return { x: Math.round(video.x), y: Math.round(video.y + video.height) - height, width, height };
  };

  for (const scale of SCALES) {
    for (const bookmarks of [false, true]) {
      test(`the_strip_lies_on_the_video_at_${scale ?? "the_systems"}x${bookmarks ? "_with_the_bookmarks_bar" : ""}`, async () => {
        const browser = await opened(scale, bookmarks, [...OPENS]);
        const errors: Record<string, number[]> = { strip: [], ...Object.fromEntries(Object.keys(FORMULAS).map((name) => [name, []])) };
        try {
          await settled("the page is there", (g) => g.video !== null);
          const screen = (await browser.page.evaluate<{ width: number; height: number }>("({ width: screen.availWidth, height: screen.availHeight })"))!;
          for (const [width, height] of SIZES) {
            const window = { width: width + AROUND.width, height: height + AROUND.height };
            for (const [left, top] of PLACES) {
              // A video that is not whole on this screen is measured where there is room.
              if (left + window.width > screen.width || top + window.height > screen.height) {
                record("coordinates", { scale, bookmarks, video: [width, height], at: [left, top], skipped: "no room", screen });
                continue;
              }
              await browser.page.evaluate(`(fake.resize(${width}, ${height}), true)`);
              await bounds(browser, { left, top, ...window });
              // At a broken scale (1.5) the window asked for comes rounded, by a pixel or two.
              const taken = (g: Geometry) => Math.abs(g.outerWidth - window.width) <= 2;
              const { geometry: g } = await settled(`the video is ${width} wide in its window`, (g) => g.video?.width === width && taken(g));
              const placed = await strip.place(stripOver(onScreen(g, EXACT), g.devicePixelRatio));
              const around = windowOf(g);
              const { boxes: { video, over }, captures } = await painted((seen) => ({ video: boxOf(seen, magenta, height * g.devicePixelRatio * 0.4, around), over: boxOf(seen, green, 40, around) }));
              const found = video !== null && over !== null;
              const off = found ? Object.fromEntries(Object.keys(FORMULAS).map((name) => [name, apart(onScreen(g, name), video)])) : null;
              const stripOff = found ? Math.max(Math.abs(over.x - video.x), Math.abs(over.y + over.height - video.y - video.height)) : null;
              record("coordinates", { scale: g.devicePixelRatio, bookmarks, video: [width, height], at: [left, top], geometry: g, captures, seen: video, off, placed, over, stripOff });
              expect(found).toBe(true);
              for (const name of Object.keys(FORMULAS)) errors[name].push(off![name]);
              errors.strip.push(stripOff!);
              expect(placed.clickThrough).toBe(true);
            }
          }
        } finally {
          await browser.close();
        }
        const worst = Object.fromEntries(Object.entries(errors).map(([name, all]) => [name, Math.max(...all)]));
        record("coordinates-worst", { scale, bookmarks, cases: errors.strip.length, worst });
        expect(errors.strip.length).toBeGreaterThan(0);
        expect(worst[EXACT]).toBeLessThanOrEqual(MAX_ERROR_PX);
        expect(worst.strip).toBeLessThanOrEqual(MAX_ERROR_PX);
      }, 120_000);
    }
  }

  test("the_browser_keeps_the_focus_and_full_screen_is_told", async () => {
    const browser = await opened(null, false, [...OPENS]);
    try {
      const { geometry } = await inFront(browser.page, (ms) => gate.until("the page is in front", (r) => r.focused && r.geometry.video !== null, ms));
      const home = stripOver(onScreen(geometry, EXACT), geometry.devicePixelRatio);
      /** Each moment of the next `ms` without the focus, and who had it, as `each` goes on. */
      const watched = async (ms: number, each: (n: number) => Promise<unknown>) => {
        const [lost, since] = [[] as { atMs: number; to: Foreground | null }[], Date.now()];
        for (let n = 0; Date.now() - since < ms; n += 1) {
          await each(n);
          if (gate.latest()?.focused !== true) lost.push({ atMs: Date.now() - since, to: await strip.foreground() });
        }
        return lost;
      };
      // First on its own, with the strip still: what a browser does by itself as it opens is not the strip's.
      await strip.place(home);
      const alone = await watched(8_000, () => Bun.sleep(200));
      // Edge says, 3 s after it opens, that it has an extension of a folder, in a balloon that takes the focus.
      if (alone.length > 0) {
        await browser.page.send("Page.bringToFront");
        await gate.until("the page is in front again", (r) => r.focused);
      }
      // Then with the strip moved all along, as one that follows its video.
      const lost = await watched(3_000, (n) => strip.place({ ...home, x: home.x + (n % 2) }));
      record("focus-kept", { alone, lost, browser: await strip.foreground() });
      // And as the app's own window comes and goes: any window beside the browser, then the strip, and back.
      const away = { x: 0, y: 0, width: 380, height: 600 };
      const switched = await watched(6_000, async (n) => {
        await strip.passive(n % 2 === 0);
        await strip.place(n % 2 === 0 ? home : away);
      });
      await strip.passive(true);
      await strip.place(home);
      record("focus-switched", { lost: switched, browser: await strip.foreground() });
      // As YouTube's own button does it: the player's element, by a press. (Chrome for Testing keeps its notice above it.)
      expect(await browser.page.evaluate<true | string>("document.getElementById('movie_player').requestFullscreen().then(() => true, String)", true)).toBe(true);
      const full = await settled("it is full screen", (g, fullscreen) => fullscreen && g.outerWidth > OPENS[0]);
      await strip.place(stripOver(onScreen(full.geometry, EXACT), full.geometry.devicePixelRatio));
      // The system's own animation into full screen.
      await Bun.sleep(1_500);
      const seen = capture();
      record("fullscreen", { geometry: full.geometry, video: boxOf(seen, magenta, 200, windowOf(full.geometry)), strip: boxOf(seen, green, 40, windowOf(full.geometry)), focused: gate.latest()?.focused });
      expect(lost).toEqual([]);
      expect(switched).toEqual([]);
    } finally {
      await browser.close();
    }
  }, 90_000);
});
