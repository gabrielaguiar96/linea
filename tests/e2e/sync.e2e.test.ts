// End-to-end of the audio sync, in the background: LRCLIB (a local fake) gives lyrics that are 3 s
// late, the audio (a spoken fixture, given with `fake --audio`) says where each line really is, and
// the app corrects the shown lyrics with the real speech server and model.
//
// Runs in its own app instance, because the app reads LRCLIB and NetEase from LINEA_LRCLIB_URL and
// LINEA_NETEASE_URL for its whole life (the other e2e suites use the real ones). LINEA_E2E_SYNC=1
// selects it, and then it fails, rather than skips, when the rest of its setup is missing:
//   cargo build -p linea-sync --example anchors --example transcribe
//   LINEA_E2E=1 LINEA_E2E_SYNC=1 LINEA_YT_FAKE=1 LINEA_LRCLIB_URL=http://127.0.0.1:17910 LINEA_NETEASE_URL=http://127.0.0.1:17910 \
//     LINEA_E2E_RUNTIME_DIR=<dir> sh scripts/headless/run-linux.sh "bun test tests/e2e/sync.e2e.test.ts"
// The model and CrispASR are downloaded into LINEA_E2E_RUNTIME_DIR before the app starts, and timed
// apart (scripts/headless/provision-sync-runtime.sh): the 60 s below cover only found -> corrected.
// Fixture: scripts/fixtures/make-sync-fixture.sh (sentence i heard at 3 + 5 i s, in the LRC at 6 + 5 i s).
// The player's test plays the fixture's video on the fake player, so the app runs with LINEA_YT_FAKE=1.
import { describe, expect, test } from "bun:test";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { run } from "../../tools/linea-ctl";
import { STRINGS } from "../../src/lib/i18n";
import { startLrclibFake } from "../media/lrclib-fake";
import { PILL_READ, PILL_TEXT, type PillRead } from "./pill-probe";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
type Sync = { status: string; reason?: string; percent?: number } | null;
type State = {
  activeLine: number | null;
  positionMs: number | null;
  nowPlaying: { videoId?: string | null; playing?: boolean } | null;
  lyrics: { status: string; origin: string | null; sync: Sync; document: { synced: boolean } | null };
  player: { queue: unknown[]; status: { status: string } } | null;
};
const state = async () => (await ctl("state")).output as State;
const evaluate = async (expression: string) => ((await ctl("eval", expression)).output as { value?: string } | null)?.value ?? "";
/** The pill over the lyrics (`syncPill`), as the page shows it: its text, read from the element. */
const pill = async () => JSON.parse((await evaluate(PILL_TEXT)) || "null") as string | null;
/** The pill's text and label in one read (`PILL_READ`). */
const pillRead = async () => JSON.parse((await evaluate(PILL_READ)) || "null") as PillRead;

/** The player's frame as the page has it, for a failure's message. */
const FRAME_READ = "JSON.stringify([...document.querySelectorAll('iframe')].map((f) => ({ src: f.src, box: [f.clientWidth, f.clientHeight] })).concat([{ surface: document.querySelector('[data-surface]')?.dataset.surface, visibility: document.visibilityState, size: [innerWidth, innerHeight] }]))";

const FIXTURES = resolve(import.meta.dir, "../media/fixtures");
const AUDIO = join(FIXTURES, "sync-fixture.m4a");
const LRC = readFileSync(join(FIXTURES, "sync-fixture.lrc"), "utf8");
const TRACK = { title: "Linea sync fixture", artist: "Linea E2E", durationMs: 44_000 };
const ANCHORS = resolve(import.meta.dir, "../../target/debug/examples/anchors");
const MIN_ANCHORS = 5;
// The first correction, from `found` on, with the speech runtime already on disk.
const CORRECTED_WITHIN_MS = 60_000;
const PLAYHEAD_MS = 10_000;
// Sentence 1 is heard from 8 s on (the LRC says 11 s): at 10 s the audio is on line 1, the LRC on line 0.
const AUDIO_LINE_AT_PLAYHEAD = 1;

type Words = { duration_ms: number; covered: [number, number][]; words: unknown[] };

// The words file of the session (`<cache>/sync/words/<id>.json`) whose id starts with `prefix`
// (`local-` for audio given with `fake --audio`, the video id for a player's video), so one test
// never reads the other's file in the same cache; the cache is fresh for each run.
function wordsFile(prefix: string): string | null {
  const dir = join(process.env.LINEA_CACHE_DIR ?? "", "sync", "words");
  if (!existsSync(dir)) return null;
  const name = readdirSync(dir).find((f) => f.startsWith(prefix) && f.endsWith(".json"));
  return name ? join(dir, name) : null;
}

function readWords(file: string): Words | null {
  try {
    return JSON.parse(readFileSync(file, "utf8")) as Words;
  } catch {
    return null; // replaced between the listing and the read
  }
}

// Every part of the audio was heard.
function heardWhole(words: Words | null): boolean {
  if (!words || words.duration_ms === 0) return false;
  let reached = 0;
  for (const [start, end] of [...words.covered].sort((a, b) => a[0] - b[0])) {
    if (start > reached) return false;
    reached = Math.max(reached, end);
  }
  return reached >= words.duration_ms;
}

function countAnchors(file: string): { count: number; output: string } {
  const out = Bun.spawnSync([ANCHORS, join(FIXTURES, "sync-fixture.lrc"), file]);
  const output = out.stdout.toString() + out.stderr.toString();
  const count = Number(/^anchors: (\d+)$/m.exec(output)?.[1] ?? -1);
  return { count, output };
}

function appLogTail(): string {
  const log = join(process.env.LINEA_CACHE_DIR ?? "", "app.log");
  return existsSync(log) ? readFileSync(log, "utf8").split("\n").slice(-40).join("\n") : "(no app.log)";
}

const lrclibUrl = process.env.LINEA_LRCLIB_URL;
const neteaseUrl = process.env.LINEA_NETEASE_URL;
describe.if(process.env.LINEA_E2E_SYNC === "1")("audio sync, in the background", () => {
  test("app_corrects_a_shifted_lrc_from_audio", async () => {
    // Selected: a missing piece of the setup is a failure, not a skip.
    expect(process.platform).toBe("linux");
    expect(process.env.LINEA_E2E).toBe("1");
    expect(lrclibUrl).toBeTruthy();
    expect(neteaseUrl).toBe(lrclibUrl!); // one fake answers both
    expect(existsSync(ANCHORS)).toBe(true); // cargo build -p linea-sync --example anchors
    // The check is only meaningful if the LRC alone would show another line at the playhead.
    const lrcTimes = [...LRC.matchAll(/^\[(\d+):(\d+(?:\.\d+)?)\]/gm)].map((m) => (Number(m[1]) * 60 + Number(m[2])) * 1000);
    expect(lrcTimes[AUDIO_LINE_AT_PLAYHEAD]).toBeGreaterThan(PLAYHEAD_MS);

    const lrclib = startLrclibFake(Number(new URL(lrclibUrl!).port), { ...TRACK, lrc: LRC });
    try {
      // Paused at 0: the session's first chunk is [0, 15 s), whatever the machine's speed.
      const set = await ctl("fake", "--title", TRACK.title, "--artist", TRACK.artist, "--duration", String(TRACK.durationMs), "--position", "0", "--paused", "--audio", AUDIO);
      expect(set.code).toBe(0);
      const started = Date.now();
      const found = await ctl("wait", "--state", "found", "--timeout", "3000");
      expect(found.code).toBe(0);
      const foundAt = Date.now();
      expect(foundAt - started).toBeLessThan(3_000);
      expect(lrclib.hits()).toBeGreaterThan(0);
      expect(lrclib.neteaseHits()).toBeGreaterThan(0);

      // The session runs in the background: follow it until it corrected the lyrics and heard the
      // whole fixture, or gave up.
      let correctedAt: number | null = null;
      let last = await state();
      const deadline = foundAt + 150_000;
      while (Date.now() < deadline) {
        last = await state();
        if (last.lyrics.sync?.status === "corrected" && correctedAt === null) correctedAt = Date.now();
        if (last.lyrics.sync?.status === "unavailable") break;
        const file = wordsFile("local-");
        if (correctedAt !== null && file && heardWhole(readWords(file))) break;
        await Bun.sleep(250);
      }
      if (correctedAt === null) console.log(`sync: ${JSON.stringify(last.lyrics.sync)}\napp.log:\n${appLogTail()}`);

      // First: the fixture is heard well enough by the model to be trusted at all.
      const file = wordsFile("local-");
      expect(file).not.toBeNull();
      const anchors = countAnchors(file!);
      console.log(anchors.output.trim());
      expect(anchors.count).toBeGreaterThanOrEqual(MIN_ANCHORS);

      // Then: corrected in time.
      expect(last.lyrics.sync).toEqual({ status: "corrected" });
      expect(correctedAt).not.toBeNull();
      console.log(`corrected ${correctedAt! - foundAt} ms after found`);
      expect(correctedAt! - foundAt).toBeLessThanOrEqual(CORRECTED_WITHIN_MS);

      // And the shown lyrics follow the audio, not the LRC.
      expect((await ctl("action", "seek", String(PLAYHEAD_MS))).code).toBe(0);
      expect((await state()).activeLine).toBe(AUDIO_LINE_AT_PLAYHEAD);
    } finally {
      lrclib.stop();
      await ctl("fake", "--clear");
    }
  }, 180_000);

  test("player_video_is_corrected_from_its_own_audio", async () => {
    // Selected: a missing piece of the setup is a failure, not a skip.
    expect(process.platform).toBe("linux");
    expect(process.env.LINEA_YT_FAKE).toBe("1");
    expect(lrclibUrl).toBeTruthy();
    expect(neteaseUrl).toBe(lrclibUrl!);
    expect(existsSync(ANCHORS)).toBe(true);
    const VIDEO = "lineasyncfx";

    const lrclib = startLrclibFake(Number(new URL(lrclibUrl!).port), { ...TRACK, lrc: LRC });
    try {
      expect((await ctl("fake", "--clear")).code).toBe(0);
      // The video's own audio: the sync asks for that video's, and never searches an equivalent.
      expect((await ctl("player", "audio", VIDEO, AUDIO)).code).toBe(0);
      const add = ["player", "add", "--id", VIDEO, "--title", TRACK.title, "--channel", TRACK.artist, "--duration", String(TRACK.durationMs)];
      expect((await ctl(...add)).code).toBe(0);
      const queued = (await state()).player?.queue.length ?? 0;
      expect((await ctl("player", "play", String(queued - 1))).code).toBe(0);
      let seen = false;
      for (let i = 0; i < 600 && !seen; i += 1) {
        const now = await state();
        seen = now.nowPlaying?.videoId === VIDEO && now.player?.status.status === "playing";
        if (!seen) await Bun.sleep(100);
      }
      expect(seen).toBe(true);
      // Paused near the start, as above: the session's first chunk is [0, 15 s).
      expect((await ctl("action", "pause")).code).toBe(0);
      const found = await ctl("wait", "--state", "found", "--timeout", "3000");
      expect(found.code).toBe(0);
      const foundAt = Date.now();

      let correctedAt: number | null = null;
      let last = await state();
      const deadline = foundAt + 150_000;
      while (Date.now() < deadline) {
        last = await state();
        if (last.lyrics.sync?.status === "corrected" && correctedAt === null) correctedAt = Date.now();
        if (last.lyrics.sync?.status === "unavailable") break;
        const file = wordsFile(VIDEO);
        if (correctedAt !== null && file && heardWhole(readWords(file))) break;
        await Bun.sleep(250);
      }
      if (correctedAt === null) console.log(`sync: ${JSON.stringify(last.lyrics.sync)}\napp.log:\n${appLogTail()}`);

      // The words are the video's own (`<video id>.json`), never a searched equivalent's.
      const file = wordsFile(VIDEO);
      expect(file).not.toBeNull();
      expect(file!.endsWith(`${VIDEO}.json`)).toBe(true);
      const anchors = countAnchors(file!);
      console.log(anchors.output.trim());
      expect(anchors.count).toBeGreaterThanOrEqual(MIN_ANCHORS);

      expect(last.lyrics.sync).toEqual({ status: "corrected" });
      expect(correctedAt).not.toBeNull();
      console.log(`player video corrected ${correctedAt! - foundAt} ms after found`);
      expect(correctedAt! - foundAt).toBeLessThanOrEqual(CORRECTED_WITHIN_MS);

      // The shown lyrics follow the audio: the player seeks, and its report brings the clock there.
      expect((await ctl("action", "seek", String(PLAYHEAD_MS))).code).toBe(0);
      let at: State = await state();
      for (let i = 0; i < 100 && Math.abs((at.positionMs ?? 0) - PLAYHEAD_MS) > 300; i += 1) {
        await Bun.sleep(100);
        at = await state();
      }
      expect(Math.abs((at.positionMs ?? 0) - PLAYHEAD_MS)).toBeLessThanOrEqual(300);
      expect(at.activeLine).toBe(AUDIO_LINE_AT_PLAYHEAD);
    } finally {
      lrclib.stop();
      await ctl("player", "clear");
      await ctl("window", "--hide");
    }
  }, 180_000);

  test("plain_lyrics_show_syncing_with_its_steps_in_the_label_until_the_audio_times_them", async () => {
    expect(process.platform).toBe("linux");
    expect(process.env.LINEA_YT_FAKE).toBe("1");
    expect(lrclibUrl).toBeTruthy();
    // A video (and a title) of its own: neither its words nor its lyrics are in the cache yet, so the
    // lyrics come without timing and the whole sync runs cold.
    const VIDEO = "lineasyncpl";
    const PLAIN = { ...TRACK, title: "Linea sync plain" };
    const lrclib = startLrclibFake(Number(new URL(lrclibUrl!).port), { ...PLAIN, lrc: LRC, plain: true });
    const syncing = [STRINGS.en.syncing, STRINGS["pt-BR"].syncing];
    // The label of a running sync: the whole sentence, then its step (`syncPillLabel`).
    const isStepLabel = (label: string) =>
      (["en", "pt-BR"] as const).some((loc) => {
        const s = STRINGS[loc];
        const prefix = `${s.syncingFull} · `;
        if (!label.startsWith(prefix)) return false;
        const step = label.slice(prefix.length);
        return [s.syncStepFinding, s.syncStepDownloading, s.syncStepListening].includes(step) || new RegExp(`^${s.syncStepPreparing} \\d+%$`).test(step);
      });
    const seen = new Set<string>();
    const labels = new Set<string>();
    try {
      expect((await ctl("fake", "--clear")).code).toBe(0);
      expect((await ctl("player", "audio", VIDEO, AUDIO)).code).toBe(0);
      const add = ["player", "add", "--id", VIDEO, "--title", PLAIN.title, "--channel", PLAIN.artist, "--duration", String(PLAIN.durationMs)];
      expect((await ctl(...add)).code).toBe(0);
      const queued = (await state()).player?.queue.length ?? 0;
      // The previous test hid the window: open the mode and wait for it to be shown (its frame comes with
      // the first video asked for), so the play is not taken for one in a hidden window (which the player pauses).
      expect((await ctl("player", "open")).code).toBe(0);
      let open = false;
      for (let i = 0; i < 300 && !open; i += 1) {
        const player = (await ctl("state")).output as { player: { shown: boolean; visible: boolean } | null };
        open = player.player?.shown === true && player.player.visible;
        if (!open) await Bun.sleep(100);
      }
      expect(open).toBe(true);
      expect((await ctl("player", "play", String(queued - 1))).code).toBe(0);
      const playing = await ctl("wait", "--player", "playing", "--timeout", "15000");
      if (playing.code !== 0) console.log(`not playing: ${JSON.stringify((await state()).player)}\npage: ${await evaluate(FRAME_READ)}`);
      expect(playing.code).toBe(0);
      expect((await ctl("wait", "--state", "found", "--timeout", "15000")).code).toBe(0);
      expect((await ctl("action", "pause")).code).toBe(0);
      expect((await state()).lyrics.document?.synced).toBe(false);

      // While the sync runs over lyrics without timing, the pill says "Syncing", and its label (`aria-label`,
      // also its `title`) says the step.
      let last = await state();
      const deadline = Date.now() + 150_000;
      while (Date.now() < deadline) {
        last = await state();
        const read = await pillRead();
        if (read !== null && syncing.some((s) => read.text.startsWith(s))) {
          seen.add(read.text);
          if (read.label !== null) labels.add(read.label);
        }
        if (last.lyrics.sync?.status === "corrected" || last.lyrics.sync?.status === "unavailable") break;
        await Bun.sleep(100);
      }
      console.log(`pill texts seen: ${JSON.stringify([...seen])}; labels: ${JSON.stringify([...labels])}`);
      if (last.lyrics.sync?.status !== "corrected") console.log(`sync: ${JSON.stringify(last.lyrics.sync)}\napp.log:\n${appLogTail()}`);
      // The text is the one word, never the step; every label seen is the sentence and a step.
      expect([...seen].every((text) => syncing.includes(text))).toBe(true);
      expect(labels.size).toBeGreaterThan(0);
      expect([...labels].filter((label) => !isStepLabel(label))).toEqual([]);

      // Timed by the audio: the lyrics are synced now, and the pill says where the timing came from.
      expect(last.lyrics.sync).toEqual({ status: "corrected" });
      expect((await state()).lyrics.document?.synced).toBe(true);
      // The page draws the state it is sent a moment after the state reads it: wait for the pill.
      const corrected = [STRINGS.en.syncCorrected, STRINGS["pt-BR"].syncCorrected];
      let after = await pill();
      for (let i = 0; i < 50 && !corrected.includes(after ?? ""); i += 1) {
        await Bun.sleep(100);
        after = await pill();
      }
      expect(corrected).toContain(after ?? "");
    } finally {
      lrclib.stop();
      await ctl("player", "clear");
      await ctl("window", "--hide");
    }
  }, 180_000);
});
