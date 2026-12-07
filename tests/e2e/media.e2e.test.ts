// End-to-end with a real player on Linux: a browser in the same private D-Bus session plays a tone
// named after a song; the app reads it over MPRIS, finds the lyrics and follows the clock. Another song
// than base.e2e uses, so neither test reads the other one's cache.
// Runs with LINEA_E2E=1 through scripts/headless/run-linux.sh, like base.e2e.test.ts.
import { describe, expect, test } from "bun:test";
import { run } from "../../tools/linea-ctl";
import { launchChrome } from "../media/cdp";
import { startToneServer } from "../media/tone-server";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 47900);
const ctl = (...argv: string[]) => run(argv, { port });
type State = { activeLine: number | null; nowPlaying: { source: string; title: string } | null; lyrics: { status: string } };
const state = async () => (await ctl("state")).output as State;

describe.if(process.env.LINEA_E2E === "1" && process.platform === "linux")("system player, in the background", () => {
  test("app_shows_lyrics_from_mpris", async () => {
    expect((await ctl("fake", "--clear")).code).toBe(0);
    const tone = startToneServer();
    const browser = await launchChrome(tone.url("drivers license", "Olivia Rodrigo"));
    try {
      // A cold Chrome can take a while to load the page: wait for the tone to actually play.
      let playing = false;
      for (let i = 0; i < 150 && !playing; i += 1) {
        const reading = await browser.media();
        if (reading?.paused) await browser.evaluate("document.querySelector('audio').play().then(() => 'ok')");
        playing = reading !== null && !reading.paused;
        if (!playing) await Bun.sleep(200);
      }
      expect(playing).toBe(true);
      // The clock for "lyrics in under 3 s" starts when the app sees the track over MPRIS.
      let seen = false;
      for (let i = 0; i < 50 && !seen; i += 1) {
        seen = (await state()).nowPlaying?.source.startsWith("mpris:") === true;
        if (!seen) await Bun.sleep(100);
      }
      expect(seen).toBe(true);
      const started = Date.now();
      const waited = await ctl("wait", "--state", "found", "--timeout", "3000");
      expect(waited.code).toBe(0);
      expect(Date.now() - started).toBeLessThanOrEqual(3_000);
      await browser.evaluate("(a => { a.currentTime = 60; return 'ok'; })(document.querySelector('audio'))");
      await Bun.sleep(1_000);
      expect((await state()).activeLine).not.toBeNull();
    } finally {
      await browser.close();
      tone.stop();
    }
  }, 60_000);
});
