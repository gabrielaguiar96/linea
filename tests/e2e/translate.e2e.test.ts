// The real translators (Opus-MT inside the app, Qwen on its server) with made-up songs, and the audio sync beside them, on the
// same processor. Its own app instance, with the models in LINEA_E2E_RUNTIME_DIR before it starts, so that no download is in a
// time below (`.github/workflows/translate-app.yml` puts them there and runs this). LINEA_E2E_TRANSLATE=1 selects it:
// three songs translated, one by each model; one of them again, as it plays, left in the middle and taken to its end; then the
// sync of a spoken song with nothing translated, and while each engine translates it.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { readFileSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";
import { run } from "../../tools/linea-ctl";
import type { FakeLyrics } from "../media/lrclib-fake";
import { startLrclibFake } from "../media/lrclib-fake";
import { okWith } from "./ctl-ok";

const selected = process.env.LINEA_E2E_TRANSLATE === "1";
const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
const ctlOk = okWith(ctl);
type State = {
  activeLine: number | null;
  lyrics: {
    status: string;
    sync: { status: string; reason?: string } | null;
    document: { trackTitle?: string; lines: { id: string }[] } | null;
    translation: { status: { status: string; reason?: string }; lines: Record<string, string> } | null;
  };
};
const state = async () => (await ctl("state")).output as State;

/** The gate's made-up lyrics (`crates/linea-translate/examples/lyrics`), one line every `every` seconds, from the first on. */
function song(language: string, every = 4): FakeLyrics {
  const lines = readFileSync(resolve(import.meta.dir, `../../crates/linea-translate/examples/lyrics/${language}.txt`), "utf8").split("\n").filter((line) => line.trim() !== "");
  const at = (i: number) => every * (i + 1);
  const lrc = lines.map((line, i) => `[${String(Math.floor(at(i) / 60)).padStart(2, "0")}:${String(at(i) % 60).padStart(2, "0")}.00]${line}`).join("\n");
  return { title: `Linea translate ${language}${every === 4 ? "" : ` ${every}`}`, artist: "Linea E2E", durationMs: 1_000 * every * (lines.length + 2), lrc };
}
const SONGS = ["en", "es", "ko"].map((language) => ({ language, ...song(language) }));

/** Played as a person hears them: the pace of an ordinary song, and of a quick one. */
const LIVE = [4, 3].map((every) => ({ every, ...song("ko", every) }));

const FIXTURES = resolve(import.meta.dir, "../media/fixtures");
/** Sentence i is heard at 3 + 5 i s, and the LRC has it at 6 + 5 i s (`make-sync-fixture.sh es`). Once a round, by another name. */
const ROUNDS = 5;
const spoken = (round: string): FakeLyrics => ({ title: `Linea sync fixture es ${round}`, artist: "Linea E2E", durationMs: 44_000, lrc: readFileSync(join(FIXTURES, "sync-fixture-es.lrc"), "utf8") });
/** What the sync has beside it: nothing, Opus-MT (Spanish into Portuguese), Qwen (into English), or Qwen as its server starts. */
const BESIDE = [
  { what: "nothing", target: null, starts: false },
  { what: "Opus-MT", target: "pt", starts: false },
  { what: "Qwen", target: "en", starts: false },
  { what: "Qwen as it starts", target: "en", starts: true },
];
const SPOKEN = BESIDE.map((_, at) => Array.from({ length: ROUNDS + 1 }, (_, round) => spoken(`${at} ${round}`)));
const median = (all: number[]) => [...all].sort((a, b) => a - b)[Math.floor(all.length / 2)];
const CORRECTED_WITHIN_MS = 60_000;
/** What a translation may make the lyrics wait for their times. */
const DELAYED_BY_MS = 1_000;

const start = (track: FakeLyrics, ...more: string[]) => ctlOk("fake", "--title", track.title, "--artist", track.artist, "--duration", String(track.durationMs), "--position", "0", ...more);
const play = (track: FakeLyrics, ...more: string[]) => start(track, "--paused", ...more);
/** Processor time that the servers of this name took so far, in hundredths of a second. */
const spent = (name: string) => Bun.spawnSync(["ps", "-C", name, "-o", "pid="]).stdout.toString().split("\n").filter((pid) => pid.trim() !== "").reduce((sum, pid) => {
  const ticks = readFileSync(`/proc/${pid.trim()}/stat`, "utf8").split(") ")[1].split(" ");
  return sum + Number(ticks[11]) + Number(ticks[12]);
}, 0);
/** Waits until that server does nothing more, and says when it stopped. */
async function idle(name: string, limitMs = 90_000): Promise<number> {
  const from = Date.now();
  let [last, moved] = [spent(name), from];
  while (Date.now() - moved < 1_500) {
    if (Date.now() - from > limitMs) throw new Error(`${name} never rests`);
    await Bun.sleep(50);
    const now = spent(name);
    if (now > last + 1) moved = Date.now();
    last = now;
  }
  return moved;
}
const forget = (...kept: string[]) => kept.forEach((name) => rmSync(join(process.env.LINEA_CACHE_DIR!, name), { recursive: true, force: true }));

describe.if(selected)("the real translators, in the background", () => {
  let lyrics: { stop: () => void } | null = null;
  beforeAll(() => {
    expect(process.env.LINEA_TRANSLATE_FAKE ?? "").toBe("");
    lyrics = startLrclibFake(Number(new URL(process.env.LINEA_LRCLIB_URL!).port), [...SONGS, LIVE[1], ...SPOKEN.flat()]);
  });
  afterAll(async () => {
    await ctl("aux", "--translate", "off", "--target", "system");
    lyrics?.stop();
  });

  for (const track of SONGS) {
    test(`${track.language}_is_translated_whole_and_its_lyrics_never_wait`, async () => {
      await ctlOk("aux", "--translate", "on", "--target", "pt");
      const asked = Date.now();
      await play(track);
      await ctlOk("wait", "--state", "found", "--timeout", "3000");
      const found = Date.now();
      let first: number | null = null;
      /** When each line had its translation, by its place. */
      const saidAt: number[] = [];
      let last = await state();
      while (Date.now() < found + 400_000) {
        last = await state();
        const said = Object.keys(last.lyrics.translation?.lines ?? {}).length;
        if (last.lyrics.document?.trackTitle === track.title && said > 0) first ??= Date.now();
        (last.lyrics.document?.lines ?? []).forEach((line, i) => {
          if (last.lyrics.translation?.lines[line.id] !== undefined) saidAt[i] ??= Date.now() - found;
        });
        if (["done", "unavailable"].includes(last.lyrics.translation?.status.status ?? "")) break;
        await Bun.sleep(100);
      }
      expect(last.lyrics.translation?.status).toEqual({ status: "done" });
      const lines = last.lyrics.document!.lines.length;
      const said = Object.keys(last.lyrics.translation!.lines).length;
      console.log(`MEASURE ${track.language} to pt: lyrics in ${found - asked} ms, first lines ${first! - found} ms later, all ${said} of ${lines} after ${Date.now() - found} ms`);
      // Heard from its start as the lyrics come: how late the first line may be for every one to have its translation as it is
      // sung, with a line every so many seconds.
      const intro = (every: number) => Math.max(0, ...saidAt.map((at, i) => (at === undefined ? 0 : at / 1000 - every * i))).toFixed(1);
      console.log(`MEASURE ${track.language} in time: the first line at ${[2, 3, 4].map((every) => `${intro(every)} s with one every ${every} s`).join(", ")}`);
      // A line whose translation says the same as it does has none.
      expect(said).toBeGreaterThanOrEqual(lines - 2);
    }, 420_000);
  }

  test("a_song_heard_again_is_translated_at_once", async () => {
    const [ko, en] = ["ko", "en"].map((language) => SONGS.find((one) => one.language === language)!);
    await play(en);
    await ctlOk("wait", "--state", "found", "--timeout", "3000");
    await play(ko);
    const from = Date.now();
    let now = await state();
    while ((now.lyrics.document?.trackTitle !== ko.title || !now.lyrics.translation) && Date.now() - from < 10_000) {
      await Bun.sleep(20);
      now = await state();
    }
    console.log(`MEASURE ko again: translated ${Date.now() - from} ms after the song`);
    expect(now.lyrics.translation?.status).toEqual({ status: "done" });
    expect(Object.keys(now.lyrics.translation!.lines).length).toBeGreaterThanOrEqual(now.lyrics.document!.lines.length - 2);
  }, 30_000);

  /** On another song, with nothing kept: the next one is a new one, whichever it is. */
  async function elsewhere() {
    await play(SONGS.find(({ language }) => language === "en")!);
    await ctlOk("wait", "--state", "found", "--timeout", "3000");
    await idle("llama-server");
    forget("translations", "sync/words");
  }

  // The song goes on as it is translated, and the sync hears all of it on the same processor meanwhile: what a person sees as
  // each line comes to be sung. The audio is a Spanish voice, over and over, which never gives these lyrics their times: no song
  // takes more of the translation's turns.
  for (const { every, ...track } of LIVE) {
    test(`as_it_plays_with_a_line_every_${every}_s`, async () => {
      await ctlOk("aux", "--translate", "on", "--target", "pt");
      await elsewhere();
      const audio = join(process.env.LINEA_CACHE_DIR!, `plays-${every}.m4a`);
      const made = Bun.spawnSync(["ffmpeg", "-nostdin", "-v", "error", "-y", "-stream_loop", "-1", "-i", join(FIXTURES, "sync-fixture-es.m4a"), "-t", String(track.durationMs / 1000), "-c", "copy", audio]);
      expect(made.stderr.toString()).toBe("");
      await start(track, "--audio", audio);
      const sungAt: number[] = [];
      const saidAt: number[] = [];
      const from = Date.now();
      let heard = "";
      while (Date.now() - from < track.durationMs) {
        const { activeLine, lyrics: { document, translation, sync } } = await state();
        const step = `${sync?.status ?? "none"} ${sync?.reason ?? ""}`;
        if (heard !== step) console.log(`the sync, ${Date.now() - from} ms after the song: ${step}`);
        heard = step;
        if (document?.trackTitle === track.title) {
          if (activeLine !== null) sungAt[activeLine] ??= Date.now();
          document.lines.forEach(({ id }, i) => {
            if (translation?.lines[id] !== undefined) saidAt[i] ??= Date.now();
          });
        }
        await Bun.sleep(50);
      }
      const late = sungAt.map((at, i) => (saidAt[i] ?? Infinity) - at);
      const seconds = late.map((ms, i) => (ms > 0 ? `line ${i + 1}: ${(ms / 1000).toFixed(1)}` : "")).filter((text) => text !== "");
      console.log(`MEASURE ko played with a line every ${every} s: ${late.filter((ms) => ms <= 0).length} of ${late.length} lines translated before they were sung; late, in seconds: ${seconds.join(", ") || "none"}`);
      expect(late.length).toBeGreaterThan(25);
      // However slow the machine: a translation that chases the line being sung has all of them late.
      expect(late.filter((ms) => ms <= 0).length).toBeGreaterThanOrEqual(8);
    }, 200_000);
  }

  // The turn goes back as the song is left, and the server only sees it a moment later.
  test("the_server_stops_soon_after_a_song_is_left", async () => {
    const [ko, en] = ["ko", "en"].map((language) => SONGS.find((one) => one.language === language)!);
    await ctlOk("aux", "--translate", "on", "--target", "pt");
    await elsewhere();
    const goesOn: number[] = [];
    for (let round = 0; round < 5; round += 1) {
      await play(ko);
      await Bun.sleep(4_000 + 700 * round);
      await play(en);
      const left = Date.now();
      goesOn.push((await idle("llama-server")) - left);
    }
    console.log(`MEASURE the server goes on for ${JSON.stringify(goesOn)} ms after its song is left, median ${median(goesOn)} ms`);
  }, 200_000);

  // Where the person takes the song, the lyrics and how they read are there at once; what they say comes after the lines
  // under way, however many are left before it.
  test("after_a_skip_to_the_end_the_line_there_comes_next", async () => {
    const track = SONGS.find(({ language }) => language === "ko")!;
    await ctlOk("aux", "--translate", "on", "--target", "pt");
    await elsewhere();
    await play(track);
    const until = async (passes: (now: State) => boolean) => {
      const from = Date.now();
      for (;;) {
        const now = await state();
        if (passes(now)) return { now, tookMs: Date.now() - from };
        if (now.lyrics.translation?.status.status === "unavailable" || Date.now() - from > 60_000) throw new Error(JSON.stringify(now.lyrics.translation));
        await Bun.sleep(50);
      }
    };
    await until(({ lyrics: { document, translation } }) => document?.trackTitle === track.title && Object.keys(translation?.lines ?? {}).length > 0);
    const line = (await state()).lyrics.document!.lines.length - 3;
    await ctlOk("action", "seek", String(4_000 * line + 5_000));
    const { now, tookMs } = await until(({ activeLine, lyrics: { document, translation } }) => activeLine === line && translation?.lines[document!.lines[line].id] !== undefined);
    const said = Object.keys(now.lyrics.translation!.lines).length;
    console.log(`MEASURE ko after a skip to line ${line + 1} of ${line + 3}: said ${tookMs} ms later, with ${said} lines said in all`);
    expect(said).toBeLessThan(line);
  }, 150_000);

  let alone = 0;
  for (const [at, { what, target, starts }] of BESIDE.entries()) {
    test(`the_sync_comes_in_its_time beside ${what}`, async () => {
      const waits: number[] = [];
      for (const [round, track] of SPOKEN[at].entries()) {
        // What the last round left on the servers is not this one's.
        for (const server of ["crispasr", "llama-server"]) await idle(server);
        if (starts) await ctlOk("aux", "--translate", "off");
        // Heard and translated again each time: the words of a track's audio are kept too.
        forget("translations", "sync/words");
        await ctlOk("aux", "--translate", target === null ? "off" : "on", "--target", target ?? "system");
        await play(track, "--audio", join(FIXTURES, "sync-fixture-es.m4a"));
        await ctlOk("wait", "--state", "found", "--timeout", "3000");
        const found = Date.now();
        let corrected: number | null = null;
        let done: number | null = null;
        /** What the translation was doing from the lyrics to their correction. */
        const meanwhile = new Set<string>();
        let last = await state();
        while (Date.now() < found + 200_000 && (corrected === null || (target !== null && done === null))) {
          last = await state();
          const { sync, translation } = last.lyrics;
          if (corrected === null && translation) meanwhile.add(translation.status.status);
          if (sync?.status === "corrected") corrected ??= Date.now();
          if (translation?.status.status === "done") done ??= Date.now();
          if (sync?.status === "unavailable" || translation?.status.status === "unavailable") break;
          await Bun.sleep(50);
        }
        console.log(`MEASURE sync beside ${what}: corrected ${corrected === null ? "never" : `${corrected - found} ms`} after the lyrics, translated ${done === null ? "never" : `after ${done - found} ms`}; meanwhile ${JSON.stringify([...meanwhile])}`);
        expect(last.lyrics.sync).toEqual({ status: "corrected" });
        expect(corrected! - found).toBeLessThanOrEqual(CORRECTED_WITHIN_MS);
        // The first one starts the servers, or loads the model, that the others find there.
        if (round > 0) waits.push(corrected! - found);
        if (target !== null) {
          expect(["preparing", "translating"].some((one) => meanwhile.has(one))).toBe(true);
          expect(last.lyrics.translation?.status).toEqual({ status: "done" });
          // The lines are the same ones after their times changed, and kept what they say.
          expect(Object.keys(last.lyrics.translation!.lines).length).toBe(last.lyrics.document!.lines.length);
        }
        // The times are the audio's: at 10 s it is on line 1, where the LRC alone would be on line 0.
        await ctlOk("action", "seek", "10000");
        expect((await state()).activeLine).toBe(1);
      }
      console.log(`MEASURE sync beside ${what}: median of ${ROUNDS}: ${median(waits)} ms, ${JSON.stringify(waits)}`);
      if (target === null) alone = median(waits);
      else expect(median(waits) - alone).toBeLessThanOrEqual(DELAYED_BY_MS);
      if (starts) {
        const resident = (name: string) => Math.round(Number(Bun.spawnSync(["ps", "-C", name, "-o", "rss="]).stdout.toString().trim().split("\n")[0]) / 1024);
        console.log(`MEASURE resident: llama-server ${resident("llama-server")} MiB, crispasr ${resident("crispasr")} MiB`);
      }
    }, 420_000);
  }
});
