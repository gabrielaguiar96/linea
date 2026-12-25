// The real translators (Opus-MT inside the app, Qwen on its server) with made-up songs, and the audio sync beside them, on the
// same processor. Its own app instance, with the models in LINEA_E2E_RUNTIME_DIR before it starts, so that no download is in a
// time below (`.github/workflows/translate-app.yml` puts them there and runs this). LINEA_E2E_TRANSLATE selects it:
//   alone    the sync of the Spanish song with nothing translated: the time to compare with
//   beside   three songs translated, one by each model, then the same sync while Qwen translates that song
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { run } from "../../tools/linea-ctl";
import type { FakeLyrics } from "../media/lrclib-fake";
import { startLrclibFake } from "../media/lrclib-fake";
import { okWith } from "./ctl-ok";

const mode = process.env.LINEA_E2E_TRANSLATE;
const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
const ctlOk = okWith(ctl);
type State = {
  activeLine: number | null;
  lyrics: {
    status: string;
    sync: { status: string; reason?: string } | null;
    document: { trackTitle?: string; lines: unknown[] } | null;
    translation: { status: { status: string; reason?: string }; lines: Record<string, string> } | null;
  };
};
const state = async () => (await ctl("state")).output as State;

/** The gate's made-up lyrics (`crates/linea-translate/examples/lyrics`), one line every 4 s. */
function song(language: string): FakeLyrics {
  const lines = readFileSync(resolve(import.meta.dir, `../../crates/linea-translate/examples/lyrics/${language}.txt`), "utf8").split("\n").filter((line) => line.trim() !== "");
  const lrc = lines.map((line, i) => `[${String(Math.floor((4 * i + 4) / 60)).padStart(2, "0")}:${String((4 * i + 4) % 60).padStart(2, "0")}.00]${line}`).join("\n");
  return { title: `Linea translate ${language}`, artist: "Linea E2E", durationMs: 4_000 * (lines.length + 2), lrc };
}
const SONGS = ["en", "es", "ko"].map((language) => ({ language, ...song(language) }));

const FIXTURES = resolve(import.meta.dir, "../media/fixtures");
/** Sentence i is heard at 3 + 5 i s, and the LRC has it at 6 + 5 i s (`make-sync-fixture.sh es`). */
const SPOKEN: FakeLyrics = { title: "Linea sync fixture es", artist: "Linea E2E", durationMs: 44_000, lrc: readFileSync(join(FIXTURES, "sync-fixture-es.lrc"), "utf8") };
const CORRECTED_WITHIN_MS = 60_000;

const play = (track: FakeLyrics, ...more: string[]) => ctlOk("fake", "--title", track.title, "--artist", track.artist, "--duration", String(track.durationMs), "--position", "0", "--paused", ...more);

describe.if(mode !== undefined && mode !== "")("the real translators, in the background", () => {
  let lyrics: { stop: () => void } | null = null;
  beforeAll(() => {
    expect(["alone", "beside"]).toContain(mode!);
    expect(process.env.LINEA_TRANSLATE_FAKE ?? "").toBe("");
    lyrics = startLrclibFake(Number(new URL(process.env.LINEA_LRCLIB_URL!).port), [...SONGS, SPOKEN]);
  });
  afterAll(async () => {
    await ctl("aux", "--translate", "off", "--target", "system");
    lyrics?.stop();
  });

  for (const track of SONGS) {
    test.if(mode === "beside")(`${track.language}_is_translated_whole_and_its_lyrics_never_wait`, async () => {
      await ctlOk("aux", "--translate", "on", "--target", "pt");
      const asked = Date.now();
      await play(track);
      await ctlOk("wait", "--state", "found", "--timeout", "3000");
      const found = Date.now();
      let first: number | null = null;
      let last = await state();
      while (Date.now() < found + 400_000) {
        last = await state();
        const said = Object.keys(last.lyrics.translation?.lines ?? {}).length;
        if (last.lyrics.document?.trackTitle === track.title && said > 0) first ??= Date.now();
        if (["done", "unavailable"].includes(last.lyrics.translation?.status.status ?? "")) break;
        await Bun.sleep(100);
      }
      expect(last.lyrics.translation?.status).toEqual({ status: "done" });
      const lines = last.lyrics.document!.lines.length;
      const said = Object.keys(last.lyrics.translation!.lines).length;
      console.log(`MEASURE ${track.language} to pt: lyrics in ${found - asked} ms, first lines ${first! - found} ms later, all ${said} of ${lines} after ${Date.now() - found} ms`);
      // A line whose translation says the same as it does has none.
      expect(said).toBeGreaterThanOrEqual(lines - 2);
    }, 420_000);
  }

  test("the_sync_comes_in_its_time", async () => {
    const translated = mode === "beside";
    // Into English, Spanish goes to Qwen: the two servers are on the same processor.
    await ctlOk("aux", "--translate", translated ? "on" : "off", "--target", "en");
    await play(SPOKEN, "--audio", join(FIXTURES, "sync-fixture-es.m4a"));
    await ctlOk("wait", "--state", "found", "--timeout", "3000");
    const found = Date.now();
    let corrected: number | null = null;
    let done: number | null = null;
    /** What the translation was doing from the lyrics to their correction. */
    const meanwhile = new Set<string>();
    let last = await state();
    while (Date.now() < found + 200_000 && (corrected === null || (translated && done === null))) {
      last = await state();
      const { sync, translation } = last.lyrics;
      if (corrected === null && translation) meanwhile.add(translation.status.status);
      if (sync?.status === "corrected") corrected ??= Date.now();
      if (translation?.status.status === "done") done ??= Date.now();
      if (sync?.status === "unavailable" || translation?.status.status === "unavailable") break;
      await Bun.sleep(100);
    }
    console.log(`MEASURE sync ${mode}: corrected ${corrected === null ? "never" : `${corrected - found} ms`} after the lyrics, translated ${done === null ? "never" : `after ${done - found} ms`}; meanwhile ${JSON.stringify([...meanwhile])}`);
    expect(last.lyrics.sync).toEqual({ status: "corrected" });
    expect(corrected! - found).toBeLessThanOrEqual(CORRECTED_WITHIN_MS);
    if (translated) {
      const resident = (name: string) => Math.round(Number(Bun.spawnSync(["ps", "-C", name, "-o", "rss="]).stdout.toString().trim().split("\n")[0]) / 1024);
      console.log(`MEASURE resident: llama-server ${resident("llama-server")} MiB, crispasr ${resident("crispasr")} MiB`);
      expect(meanwhile.has("translating")).toBe(true);
      expect(last.lyrics.translation?.status).toEqual({ status: "done" });
      // The lines are the same ones after their times changed, and kept what they say.
      expect(Object.keys(last.lyrics.translation!.lines).length).toBe(last.lyrics.document!.lines.length);
    }
    // The times are the audio's: at 10 s it is on line 1, where the LRC alone would be on line 0.
    await ctlOk("action", "seek", "10000");
    expect((await state()).activeLine).toBe(1);
  }, 220_000);
});
