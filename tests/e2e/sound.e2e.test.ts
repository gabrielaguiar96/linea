// What comes out of the computer while the YouTube Music page plays (Linux), with a sound server of the run's own whose one
// output leads nowhere (scripts/headless/sound.sh): the page is the local fake, with a song that is a real tone in its own
// `<video>` (`sounds`). What is measured is the output itself, taken from PipeWire and not from the server that stops.
//
// Its own app instance. LINEA_E2E_SOUND=1 selects it, and then a missing piece of the setup fails it:
//   LINEA_E2E=1 LINEA_E2E_SOUND=1 LINEA_HEADLESS_SOUND=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
//     LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/sound.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { writeFileSync } from "node:fs";
import { run } from "../../tools/linea-ctl";
import { startLrclibFake } from "../media/lrclib-fake";
import { startYtmusicFake } from "../media/ytmusic-fake";
import { okWith } from "./ctl-ok";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
const ctlOk = okWith(ctl);
const enabled = process.env.LINEA_E2E_SOUND === "1";
const SONG = "lineasounds";
const SECONDS = 60;
const HANG = 20_000;
/** pipewire-pulse gets over some 1.1 s of a stop with sound.sh's quantum: the song is lost well before this one is over. */
const STOP_MS = 4_000;
/** From the server's first answer to the song heard again: a second of listening, what the sink's clock ran on in the stop
 *  (as long as the stop, at most), and what a busy machine adds. */
const BACK_MS = STOP_MS + 4_000;

/** The loudest sample of each 50 ms of the output, with when it came. A busy machine gives some late, and loses some. */
const PART_MS = 50;
const heard: { atMs: number; peak: number }[] = [];
const isHeardSince = (sinceMs: number) => heard.some(({ atMs, peak }) => atMs >= sinceMs && peak > 0);
/** The loudest of that time, which is over, and of which half at least came. */
function loudest(fromMs: number, toMs: number) {
  const parts = heard.filter(({ atMs }) => atMs >= fromMs && atMs < toMs);
  if (parts.length < (toMs - fromMs) / PART_MS / 2) throw new Error(`only ${parts.length} parts of 50 ms came in ${toMs - fromMs} ms`);
  return Math.max(...parts.map(({ peak }) => peak));
}

const page = async <T>(expression: string) => {
  const { code, output } = await ctl("player", "page", expression);
  if (code !== 0) throw new Error(`the page did not answer ${expression}: ${JSON.stringify(output)}`);
  return (output as { value: T }).value;
};
const VIDEO = "document.querySelector('#movie_player video')";
const seeks = () => page<number>("window.seeks");
const position = () => page<number>(`${VIDEO}.currentTime`);

async function until(condition: () => boolean | Promise<boolean>, limitMs = HANG): Promise<boolean> {
  const deadline = Date.now() + limitMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(50);
  }
  return false;
}

/** The server's main loop stops for this long, from now on; its audio goes on. When it is back, by this clock. */
function stops(ms: number): number {
  writeFileSync(process.env.LINEA_SOUND_STOP!, String(ms));
  process.kill(Number(process.env.LINEA_SOUND_PULSE), "SIGUSR2");
  return Date.now() + ms;
}

/** The song from its start, heard, with its seeks counted. */
async function plays() {
  const since = Date.now();
  await ctlOk("player", "clear");
  await ctlOk("player", "add", "--id", SONG, "--title", "Linea sounds", "--channel", "Linea Sounds", "--duration", String(SECONDS * 1000));
  await ctlOk("player", "play", "0");
  expect(await until(() => isHeardSince(since + 500))).toBe(true);
  await page(`(() => { if (window.seeks === undefined) ${VIDEO}.addEventListener("seeking", () => (window.seeks += 1)); window.seeks = 0; return 0; })()`);
  await Bun.sleep(1_000);
}

describe.skipIf(!enabled)("what comes out of the computer", () => {
  let fakes: { stop: () => void }[] = [];
  let ytmusic: ReturnType<typeof startYtmusicFake>;
  let ear: Bun.Subprocess<"ignore", "pipe", "inherit">;

  beforeAll(async () => {
    for (const name of ["LINEA_SOUND_DIR", "LINEA_SOUND_OUTPUT", "LINEA_SOUND_PULSE", "LINEA_SOUND_STOP", "LINEA_YTMUSIC_URL", "LINEA_LRCLIB_URL"]) {
      if (!process.env[name]) throw new Error(`${name} is missing: run it as said at the top`);
    }
    ytmusic = startYtmusicFake(Number(new URL(process.env.LINEA_YTMUSIC_URL!).port));
    fakes = [ytmusic, startLrclibFake(Number(new URL(process.env.LINEA_LRCLIB_URL!).port), [])];
    const { PIPEWIRE_REMOTE: _, ...env } = process.env;
    ear = Bun.spawn(["pw-record", "--target", process.env.LINEA_SOUND_OUTPUT!, "-P", "{ stream.capture.sink=true }", "--rate", "8000", "--channels", "1", "--format", "s16", "-"], {
      env: { ...env, XDG_RUNTIME_DIR: process.env.LINEA_SOUND_DIR! },
      stdin: "ignore",
      stdout: "pipe",
      stderr: "inherit",
    });
    void (async () => {
      const partBytes = (8_000 * 2 * PART_MS) / 1000;
      let kept = Buffer.alloc(0);
      for await (const bytes of ear.stdout) {
        kept = Buffer.concat([kept, bytes]);
        while (kept.length >= partBytes) {
          let peak = 0;
          for (let at = 0; at < partBytes; at += 2) peak = Math.max(peak, Math.abs(kept.readInt16LE(at)));
          heard.push({ atMs: Date.now(), peak });
          kept = kept.subarray(partBytes);
        }
      }
    })();
  }, HANG);

  afterAll(() => {
    ear?.kill();
    for (const fake of fakes) fake.stop();
  });

  test("a_song_that_the_server_lost_is_heard_again_by_itself_from_where_it_was", async () => {
    await plays();
    const loads = () => page<number>("window.ytmusicFake.calls.filter(({ name }) => name === 'loadVideoById').length");
    const [before, asked] = [await position(), await loads()];
    const back = stops(STOP_MS);
    await Bun.sleep(back - Date.now());
    expect(loudest(back - 1_500, back)).toBe(0);
    expect(await until(() => isHeardSince(back), BACK_MS)).toBe(true);
    console.log(`heard again ${heard.find(({ atMs, peak }) => atMs >= back && peak > 0)!.atMs - back} ms after the server is back`);
    expect(await seeks()).toBeGreaterThan(0);
    // The same load of the same song, from about there: never from its start, nor further than the time that went by.
    expect(await loads()).toBe(asked);
    expect(await position()).toBeGreaterThan(before);
    expect(await position()).toBeLessThan(before + (Date.now() - back + STOP_MS) / 1000 + 2);
    // And it stays.
    const since = Date.now();
    await Bun.sleep(2_500);
    expect(isHeardSince(since + 2_000)).toBe(true);
  }, 3 * HANG);

  test("a_stop_that_the_song_gets_over_is_let_be", async () => {
    await plays();
    const back = stops(250);
    await Bun.sleep(3_000);
    expect(isHeardSince(back + 2_000)).toBe(true);
    expect(await seeks()).toBe(0);
  }, 3 * HANG);

  test("what_the_person_paused_or_silenced_is_let_be_until_it_is_to_be_heard", async () => {
    await plays();
    await ctlOk("action", "pause");
    expect(await until(() => page<boolean>(`${VIDEO}.paused`))).toBe(true);
    await Bun.sleep(stops(1_000) - Date.now() + 2_500);
    expect(await seeks()).toBe(0);

    await ctlOk("action", "play");
    expect(await until(() => isHeardSince(Date.now() - 100))).toBe(true);
    await Bun.sleep(1_500);
    await page(`(${VIDEO}.muted = true, 0)`);
    await Bun.sleep(500);
    const back = stops(STOP_MS);
    await Bun.sleep(back - Date.now() + 3_000);
    expect(loudest(back, back + 3_000)).toBe(0);
    expect(await seeks()).toBe(0);
    await page(`(${VIDEO}.muted = false, 0)`);
    const since = Date.now();
    expect(await until(() => isHeardSince(since + 500), BACK_MS)).toBe(true);
  }, 4 * HANG);
});
