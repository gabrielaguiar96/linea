// What comes out of the computer while the YouTube Music page plays (Linux), with a sound server of the run's own whose one
// output leads nowhere (scripts/headless/sound.sh): the page is the local fake, with a song that is a real tone in its own
// `<video>` (`sounds`). What is measured is the output itself, taken from PipeWire and not from the server that stops.
//
// Its own app instance. LINEA_E2E_SOUND=1 selects it, and then a missing piece of the setup fails it:
//   LINEA_E2E=1 LINEA_E2E_SOUND=1 LINEA_HEADLESS_SOUND=1 LINEA_YTMUSIC_URL=http://127.0.0.1:17915 \
//     LINEA_LRCLIB_URL=http://127.0.0.1:17913 LINEA_NETEASE_URL=http://127.0.0.1:17913 \
//     sh scripts/headless/run-linux.sh "bun test tests/e2e/sound.e2e.test.ts"
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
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
/** Who listens: pw-record, on the output itself. */
let ear: Bun.Subprocess<"ignore", "pipe", "inherit"> | null = null;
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
type Load = { name: string; videoId: string; startSeconds: number };
/** What the page was told to load, or to have waiting. */
const loads = () => page<Load[]>("window.ytmusicFake.calls.filter(({ name }) => name.endsWith('VideoById'))");

/** What a command of the run's own sound says, or why it says nothing. */
async function says(...argv: string[]) {
  const { PIPEWIRE_REMOTE: _, ...env } = process.env;
  const asked = Bun.spawn(argv, { env: { ...env, XDG_RUNTIME_DIR: process.env.LINEA_SOUND_DIR! }, stdin: "ignore", stdout: "pipe", stderr: "pipe", timeout: 5_000 });
  const [out, wrong] = await Promise.all([new Response(asked.stdout).text(), new Response(asked.stderr).text()]);
  return (await asked.exited) === 0 ? out.trim() : `${argv[0]} failed: ${wrong.trim() || asked.signalCode}`;
}

/** Why nothing was heard since then: what is wrong with who listens, with the page's media, or with the way between them. */
async function whyNothing(sinceMs: number) {
  const parts = heard.filter(({ atMs }) => atMs >= sinceMs);
  const [streams, links] = [await says("pactl", "list", "sink-inputs"), await says("pw-link", "-l")];
  const media = await page<{ paused: boolean; muted: boolean; timeS: number; ready: number; error: string | null }>(
    `(({ paused, muted, currentTime, readyState, error }) => ({ paused, muted, timeS: currentTime, ready: readyState, error: error && error.code + ": " + error.message }))(${VIDEO})`,
  ).catch((error) => String(error));
  const why =
    parts.length === 0
      ? `the test's own ear got not one sample: pw-record ${ear?.exitCode === null ? "runs, and is given nothing" : `ended with ${ear?.exitCode}`}`
      : streams.startsWith("pactl failed")
        ? "the sound server does not answer"
        : streams === ""
          ? `the page has no stream in the sound server${typeof media === "object" && media.ready === 0 && !media.error ? ": its media never loaded, with no error, as without GStreamer's opusparse (gstreamer1.0-plugins-bad)" : ""}`
          : /Corked: yes|Mute: yes/.test(streams)
            ? "the page's stream is there, paused or muted"
            : "the page's stream is there, to be heard, and gives silence alone";
  return `nothing was heard: ${why}\n${parts.length} parts of ${PART_MS} ms came in ${Date.now() - sinceMs} ms, all of them silent\nthe page's media: ${JSON.stringify(media)}\n--- sink inputs\n${streams || "none"}\n--- links\n${links || "none"}`;
}
/** Something was heard since then, or is within this long. */
async function hears(sinceMs: number, limitMs = HANG) {
  if (!isHeardSince(sinceMs) && !(await until(() => isHeardSince(sinceMs), limitMs))) throw new Error(await whyNothing(sinceMs));
}

async function until(condition: () => boolean | Promise<boolean>, limitMs = HANG): Promise<boolean> {
  const deadline = Date.now() + limitMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(50);
  }
  return false;
}

/** The sound server now: the run's own, or the one a test started in its place. */
let pulse: Bun.Subprocess | null = null;
const pulseId = () => pulse?.pid ?? Number(process.env.LINEA_SOUND_PULSE);
/** Whether the process runs: one that ended may wait there for who started it. */
const runs = (id: number) => existsSync(`/proc/${id}/stat`) && !/\) Z /.test(readFileSync(`/proc/${id}/stat`, "utf8"));
async function serverGoes() {
  const id = pulseId();
  process.kill(id, "SIGTERM");
  expect(await until(() => !runs(id))).toBe(true);
}
const serverComes = () => (pulse = Bun.spawn(["sh", process.env.LINEA_SOUND_PULSE_START!], { stdin: "ignore", stdout: "ignore", stderr: "inherit" }));

/** The server's main loop stops for this long, from now on; its audio goes on. When it is back, by this clock. */
function stops(ms: number): number {
  writeFileSync(process.env.LINEA_SOUND_STOP!, String(ms));
  process.kill(pulseId(), "SIGUSR2");
  return Date.now() + ms;
}

/** How many times the app's thread that asks the server (output.rs) went to sleep and woke. */
function turns(): number {
  const tasks = `/proc/${process.env.LINEA_APP_PID}/task`;
  const [task] = readdirSync(tasks).filter((id) => readFileSync(`${tasks}/${id}/comm`, "utf8").trim() === "linea-output");
  return Number(/^voluntary_ctxt_switches:\s*(\d+)$/m.exec(readFileSync(`${tasks}/${task}/status`, "utf8"))![1]);
}

/** The song from its start, heard, with its seeks counted. */
async function plays() {
  const since = Date.now();
  await ctlOk("player", "clear");
  await ctlOk("player", "add", "--id", SONG, "--title", "Linea sounds", "--channel", "Linea Sounds", "--duration", String(SECONDS * 1000));
  await ctlOk("player", "play", "0");
  await ctlOk("volume", "100"); // a test that failed may have left it at 0
  await hears(since + 500);
  await page(`(() => { if (window.seeks === undefined) ${VIDEO}.addEventListener("seeking", () => (window.seeks += 1)); window.seeks = 0; return 0; })()`);
  await Bun.sleep(1_000);
}

describe.skipIf(!enabled)("what comes out of the computer", () => {
  let fakes: { stop: () => void }[] = [];
  let ytmusic: ReturnType<typeof startYtmusicFake>;

  beforeAll(async () => {
    for (const name of ["LINEA_SOUND_DIR", "LINEA_SOUND_OUTPUT", "LINEA_SOUND_PULSE", "LINEA_SOUND_PULSE_START", "LINEA_SOUND_STOP", "LINEA_YTMUSIC_URL", "LINEA_LRCLIB_URL"]) {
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
    pulse?.kill();
    for (const fake of fakes) fake.stop();
  });

  test("a_song_that_the_server_lost_is_heard_again_by_itself_from_where_it_was", async () => {
    await plays();
    const [before, asked] = [await position(), (await loads()).length];
    const back = stops(STOP_MS);
    await Bun.sleep(back - Date.now());
    expect(loudest(back - 1_500, back)).toBe(0);
    await hears(back, BACK_MS);
    console.log(`heard again ${heard.find(({ atMs, peak }) => atMs >= back && peak > 0)!.atMs - back} ms after the server is back`);
    expect(await seeks()).toBeGreaterThan(0);
    // The same load of the same song, from about there: never from its start, nor further than the time that went by.
    expect(await loads()).toHaveLength(asked);
    expect(await position()).toBeGreaterThan(before);
    expect(await position()).toBeLessThan(before + (Date.now() - back + STOP_MS) / 1000 + 2);
    // And it stays.
    const since = Date.now();
    await Bun.sleep(2_500);
    await hears(since + 2_000, 0);
  }, 3 * HANG);

  test("a_stop_that_the_song_gets_over_is_let_be", async () => {
    await plays();
    const back = stops(250);
    await Bun.sleep(3_000);
    await hears(back + 2_000, 0);
    expect(await seeks()).toBe(0);
  }, 3 * HANG);

  test("what_the_person_paused_or_silenced_is_let_be_until_it_is_to_be_heard", async () => {
    await plays();
    await ctlOk("action", "pause");
    expect(await until(() => page<boolean>(`${VIDEO}.paused`))).toBe(true);
    await Bun.sleep(stops(1_000) - Date.now() + 2_500);
    expect(await seeks()).toBe(0);

    await ctlOk("action", "play");
    await hears(Date.now());
    await Bun.sleep(1_500);
    await page(`(${VIDEO}.muted = true, 0)`);
    await Bun.sleep(500);
    const back = stops(STOP_MS);
    await Bun.sleep(back - Date.now() + 3_000);
    expect(loudest(back, back + 3_000)).toBe(0);
    expect(await seeks()).toBe(0);
    await page(`(${VIDEO}.muted = false, 0)`);
    const since = Date.now();
    await hears(since + 500, BACK_MS);
  }, 4 * HANG);

  test("at_the_volume_0_the_server_is_let_be_and_a_song_it_lost_is_heard_once_turned_up", async () => {
    await plays();
    await ctlOk("volume", "0");
    await Bun.sleep(1_500);
    const asked = turns();
    await Bun.sleep(3_000);
    // Once a second: two or three rests each, for the wait and for the answer.
    expect(turns() - asked).toBeLessThan(15);
    const back = stops(STOP_MS);
    await Bun.sleep(back - Date.now() + 2_500);
    expect([loudest(back, back + 2_000), await seeks()]).toEqual([0, 0]);
    const up = Date.now();
    await ctlOk("volume", "100");
    await hears(up, BACK_MS);
    console.log(`heard ${heard.find(({ atMs, peak }) => atMs >= up && peak > 0)!.atMs - up} ms after it is turned up`);
  }, 3 * HANG);

  test("a_song_at_the_volume_0_goes_on_with_another_server_and_is_heard_once_turned_up", async () => {
    await plays();
    await ctlOk("volume", "0");
    await Bun.sleep(1_500);
    const [before, asked] = [await position(), (await loads()).length];
    await serverGoes();
    await Bun.sleep(1_000);
    const back = Date.now();
    serverComes();
    // Silent, it goes on from there by itself.
    expect(await until(async () => (await loads()).length > asked && (await position()) > before + 1, BACK_MS)).toBe(true);
    console.log(`it goes on ${Date.now() - back} ms after another server is started`);
    expect(Math.abs((await loads()).at(-1)!.startSeconds - before)).toBeLessThan(2);
    expect(loudest(back, Date.now())).toBe(0);
    const up = Date.now();
    await ctlOk("volume", "100");
    await hears(up, BACK_MS);
    console.log(`heard ${heard.find(({ atMs, peak }) => atMs >= up && peak > 0)!.atMs - up} ms after it is turned up`);
    expect(await loads()).toHaveLength(asked + 1);
  }, 3 * HANG);

  test("a_song_whose_server_was_started_again_goes_on_by_itself_from_where_it_was", async () => {
    await plays();
    const [before, asked] = [await position(), (await loads()).length];
    await serverGoes();
    await Bun.sleep(1_000);
    const back = Date.now();
    serverComes();
    await hears(back, BACK_MS);
    console.log(`heard again ${heard.find(({ atMs, peak }) => atMs >= back && peak > 0)!.atMs - back} ms after another server is started`);
    // Once, and from there.
    await Bun.sleep(3_000);
    const [again, ...more] = (await loads()).slice(asked);
    expect([again, more]).toEqual([expect.objectContaining({ name: "loadVideoById", videoId: SONG }), []]);
    // Of the page's last reading, of which there are four a second.
    expect(again.startSeconds).toBeGreaterThan(before - 0.5);
    expect(again.startSeconds).toBeLessThan(before + 2);
    await hears(Date.now() - 500, 0);
  }, 3 * HANG);

  test("paused_as_the_server_is_started_again_it_stays_so_and_is_heard_from_there_once_played", async () => {
    await plays();
    await ctlOk("action", "pause");
    expect(await until(() => page<boolean>(`${VIDEO}.paused`))).toBe(true);
    const [at, asked] = [await position(), (await loads()).length];
    await serverGoes();
    serverComes();
    await Bun.sleep(3_000);
    expect([await loads(), await page<boolean>(`${VIDEO}.paused`)]).toEqual([expect.objectContaining({ length: asked }), true]);
    const played = Date.now();
    await ctlOk("action", "play");
    await hears(played, BACK_MS);
    expect(Math.abs((await loads()).at(-1)!.startSeconds - at)).toBeLessThan(1);
  }, 3 * HANG);

  test("with_no_server_it_is_said_and_a_song_tried_again_is_heard_once_there_is_one", async () => {
    await plays();
    const status = async () => ((await ctlOk("state")) as { player: { status: unknown } }).player.status;
    await serverGoes();
    expect(await until(async () => JSON.stringify(await status()).includes("sound-gone"), 30_000)).toBe(true);
    await ctlOk("player", "play", "0");
    // With no server WebKit plays it to nobody.
    expect(await until(async () => (await position()) > 1)).toBe(true);
    const back = Date.now();
    serverComes();
    await hears(back, BACK_MS);
    expect(await position()).toBeGreaterThan(1);
  }, 5 * HANG);
});
