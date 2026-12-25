// The extension that ships with Linea closed: the page it is on goes on as if it were not there. Runs only with
// LINEA_EXTENSION_GATE=1, where no Linea runs, on a Chrome for Testing in `CHROME`:
//   LINEA_HEADLESS_WM=1 sh scripts/headless/run-media-linux.sh \
//     "LINEA_EXTENSION_GATE=1 CHROME=<path> bun test tests/extension/quiet.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { join } from "node:path";
import { connect } from "../media/cdp";
import { launchWithExtension, targetsOf, type ExtBrowser } from "./harness";
import { startWatchFake, type WatchFake } from "./watch-fake";

const BRIDGE = "http://127.0.0.1:17931/v1/preferences";

describe.if(process.env.LINEA_EXTENSION_GATE === "1")("the extension with Linea closed", () => {
  let fake: WatchFake;
  let browser: ExtBrowser;
  beforeAll(async () => {
    // Nobody answers there, or this tests something else.
    expect(await fetch(BRIDGE, { method: "POST" }).then((r) => `answered ${r.status}`, () => "nobody")).toBe("nobody");
    fake = startWatchFake();
    browser = await launchWithExtension(join(import.meta.dir, "../../extension"), fake.url("lineaext001"), { fake, args: ["--mute-audio"] });
  }, 90_000);
  afterAll(async () => {
    await browser?.close();
    fake?.stop();
  });

  test("without_the_app_the_extension_stays_quiet", async () => {
    const target = (await targetsOf(browser.page.address)).find(({ url }) => url.startsWith("https://www.youtube.com/watch"))!;
    const page = await connect(target.webSocketDebuggerUrl);
    try {
      // Whatever was said before is told again to who asks.
      for (const domain of ["Runtime", "Log"]) await page.send(`${domain}.enable`);
      // Several of its reports, each with no answer.
      await Bun.sleep(5_000);
      await page.evaluate(`(fake.navigate(${JSON.stringify(fake.url("lineaext002", { title: "another", artist: "Linea E2E" }))}, 300), true)`);
      await Bun.sleep(3_000);
      expect(page.said("Runtime.exceptionThrown")).toEqual([]);
      expect(page.said<{ type: string }>("Runtime.consoleAPICalled").filter(({ type }) => type === "error" || type === "warning")).toEqual([]);
      expect(page.said<{ entry: { level: string; source: string } }>("Log.entryAdded").filter(({ entry }) => entry.level === "error")).toEqual([]);
      // YouTube's own captions stay, and the video plays.
      const [hidden, paused, at] = (await page.evaluate<[boolean, boolean, number]>("[document.getElementById('linea-hide-captions') !== null, document.querySelector('video').paused, document.querySelector('video').currentTime]"))!;
      expect([hidden, paused]).toEqual([false, false]);
      expect(at).toBeGreaterThan(1);
      // It did ask, and lives.
      expect(await browser.worker.evaluate("ask('preferences', {})")).toBeNull();
      expect(await browser.worker.evaluate("chrome.runtime.id.length")).toBe(32);
    } finally {
      page.close();
    }
  }, 60_000);
});
