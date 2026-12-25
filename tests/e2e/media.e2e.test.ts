// End-to-end with a real player on Linux: a browser in the same private D-Bus session plays a tone
// named after a song; the app reads it over MPRIS, finds the lyrics and follows the clock.
//
// The lyrics come from a local LRCLIB fake, so the "lyrics in under 3 s" limit measures the app
// (MPRIS read to found), not the network. The app reads LRCLIB and NetEase from LINEA_LRCLIB_URL and
// LINEA_NETEASE_URL for its whole life, so this runs in its own app instance (the base suites use the
// real ones). LINEA_E2E_MEDIA=1 selects it, and then a missing piece of the setup fails it:
//   LINEA_E2E=1 LINEA_E2E_MEDIA=1 LINEA_LRCLIB_URL=http://127.0.0.1:17911 LINEA_NETEASE_URL=http://127.0.0.1:17911 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/media.e2e.test.ts"
import { describe, expect, test } from "bun:test";
import { run } from "../../tools/linea-ctl";
import { launchChrome } from "../media/cdp";
import { startLrclibFake } from "../media/lrclib-fake";
import { startToneServer } from "../media/tone-server";
import { okWith } from "./ctl-ok";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
/** `ctl` that must work: a failure says the app's answer. */
const ctlOk = okWith(ctl);
type State = { activeLine: number | null; nowPlaying: { source: string; title: string } | null; lyrics: { status: string } };
const state = async () => (await ctl("state")).output as State;

const lrclibUrl = process.env.LINEA_LRCLIB_URL;
const neteaseUrl = process.env.LINEA_NETEASE_URL;
// The tone lasts 240 s; one line every 10 s, so 60 s is on a line.
const TRACK = {
  title: "drivers license",
  artist: "Olivia Rodrigo",
  durationMs: 240_000,
  lrc: Array.from({ length: 23 }, (_, i) => `[${String(Math.floor((5 + 10 * i) / 60)).padStart(2, "0")}:${String((5 + 10 * i) % 60).padStart(2, "0")}.00] line ${i + 1}`).join("\n"),
};

describe.if(process.env.LINEA_E2E_MEDIA === "1")("system player, in the background", () => {
  test("app_shows_lyrics_from_mpris", async () => {
    // Selected: a missing piece of the setup is a failure, not a skip.
    expect(process.platform).toBe("linux");
    expect(process.env.LINEA_E2E).toBe("1");
    expect(lrclibUrl).toBeTruthy();
    expect(neteaseUrl).toBe(lrclibUrl!); // one fake answers both
    await ctlOk("fake", "--clear");
    const lrclib = startLrclibFake(Number(new URL(lrclibUrl!).port), TRACK);
    const tone = startToneServer();
    const browser = await launchChrome(tone.url(TRACK.title, TRACK.artist));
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
      expect(lrclib.hits()).toBeGreaterThan(0);
      await browser.evaluate("(a => { a.currentTime = 60; return 'ok'; })(document.querySelector('audio'))");
      await Bun.sleep(1_000);
      expect((await state()).activeLine).not.toBeNull();
    } finally {
      await browser.close();
      tone.stop();
      lrclib.stop();
    }
  }, 60_000);
});
