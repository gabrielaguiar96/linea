// How a line in Japanese, Chinese or Korean reads, under it: with the lyrics, in every form but the bar, and as the
// person turns it off and on. Runs with LINEA_E2E=1 as base.e2e.test.ts does, with the lyric sources on a local fake.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { AUX } from "../../src/lib/look";
import { okWith } from "./ctl-ok";
import { CHINESE_SONG, JAPANESE_SONG, KOREAN_SONG, startLyricsFake, THE_CURE } from "./lyrics-fake";
import type { FakeLyrics } from "../media/lrclib-fake";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
const ctl = (...argv: string[]) => run(argv, { port });
const ctlOk = okWith(ctl);
type Lyrics = { status: string; document: { trackTitle?: string; lines: { id: string; text: string }[] } | null; romanization?: Record<string, string> | null };
const lyricsNow = async () => ((await ctl("state")).output as { lyrics: Lyrics }).lyrics;
const evaluate = async (expression: string) => ((await ctl("eval", expression)).output as { value?: string } | null)?.value ?? "";

/** Every wait below is for a state; this limit only stops a hang, but where a test says it is a budget. */
const HANG = 60_000;
async function until(condition: () => Promise<boolean>, timeoutMs = HANG): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(50);
  }
  return false;
}

const FORMS = [["column", 600, 600], ["column", 420, 640], ["wide", 820, 480]] as const;
async function windowAt(surface: string, width: number, height: number) {
  await until(async () => {
    const at = (await ctl("window")).output as { width: number; height: number };
    if ((await evaluate("String(!!document.querySelector('[data-form-moving]') || !!document.getElementById('linea').style.width)")) === "true") return false;
    if (at.width === width && at.height === height) return (await evaluate("document.getElementById('linea').dataset.surface")) === surface;
    await ctlOk("window", "--size", `${width}x${height}`);
    return false;
  });
  expect(await evaluate("document.getElementById('linea').dataset.surface")).toBe(surface);
}

/** The lit line and what is under it, as drawn: whether each ends inside the window, how big its letters are, and its font. */
type Lit = { text: string; aux: string[]; under: boolean; inside: boolean; ratio: number; auxShown: number };
const LIT = `JSON.stringify((() => {
  const line = document.querySelector('[data-lyrics-scroller] [data-line][data-active="true"]');
  if (!line) return null;
  const aux = [...line.querySelectorAll('[data-aux]')];
  const words = document.createRange();
  words.setStart(line, 0);
  if (aux[0]) words.setEndBefore(aux[0]); else words.setEnd(line, line.childNodes.length);
  const own = words.getBoundingClientRect();
  const boxes = aux.map((one) => one.getBoundingClientRect());
  const px = (one) => parseFloat(getComputedStyle(one).fontSize);
  return {
    text: words.toString().trim(),
    aux: aux.map((one) => one.textContent.trim()),
    under: boxes.every((box) => box.top >= own.bottom - 0.35 * px(line) && box.height > 0),
    inside: boxes.every((box) => box.left >= 0 && box.right <= innerWidth && box.bottom <= innerHeight),
    ratio: aux[0] ? px(aux[0]) / px(line) : 0,
    auxShown: document.querySelectorAll('[data-aux]').length,
  };
})())`;
const lit = async () => JSON.parse((await evaluate(LIT)) || "null") as Lit | null;

const play = (song: FakeLyrics, positionMs: number, ...more: string[]) =>
  ctlOk("fake", "--title", song.title, "--artist", song.artist, "--duration", String(song.durationMs), "--position", String(positionMs), ...more);

/** The song, stopped at 34 s, on its second line again; and how that line reads. */
const SONGS: [string, FakeLyrics, string, string][] = [
  ["japanese", JAPANESE_SONG, "君の声が聞こえるまで", "kimi no koe ga kikoeru made"],
  ["chinese", CHINESE_SONG, "我们都已经长大了", "wǒ men dōu yǐ jīng zhǎng dà le"],
  ["korean", KOREAN_SONG, "우리 같이 걸을까", "uri gachi georeulkka"],
];

describe.if(process.env.LINEA_E2E === "1")("how the lines read, in the background", () => {
  let lyrics: { stop: () => void } | null = null;
  beforeAll(() => {
    lyrics = startLyricsFake();
  });
  afterAll(async () => {
    await ctl("aux", "--romanize", "on");
    lyrics?.stop();
  });

  for (const [language, song, text, read] of SONGS) {
    test(`${language}_reads_under_each_line_from_the_lyrics_first_moment`, async () => {
      await ctlOk("fake", "--clear");
      expect(await until(async () => (await lyricsNow()).status === "idle")).toBe(true);
      const asked = Date.now();
      await play(song, 34_000, "--paused");
      // The first state that has the lyrics has how they read, and both are on the screen in under 3 s.
      let first: Lyrics | null = null;
      expect(await until(async () => (first = await lyricsNow()).status === "found", 3_000)).toBe(true);
      const { document, romanization } = first!;
      expect(document?.trackTitle).toBe(song.title);
      expect(document?.lines.filter((line) => !romanization?.[line.id])).toEqual([]);
      expect(await until(async () => (await lit())?.aux.length === 1, 3_000 - (Date.now() - asked))).toBe(true);
      console.log(`MEASURE ${language}: lyrics and reading on the screen in ${Date.now() - asked} ms`);
      for (const [surface, width, height] of FORMS) {
        await windowAt(surface, width, height);
        const shown = await lit();
        expect({ ...shown, ratio: 0, auxShown: 0 }).toEqual({ text, aux: [read], under: true, inside: true, ratio: 0, auxShown: 0 });
        expect(shown!.ratio).toBeCloseTo(AUX.sizeRatio, 2);
        expect(shown!.auxShown).toBe(document!.lines.length);
      }
    }, 4 * HANG);
  }

  test("the_bar_has_none_and_the_way_back_brings_it", async () => {
    await play(KOREAN_SONG, 34_000, "--paused");
    expect(await until(async () => (await lyricsNow()).status === "found")).toBe(true);
    await windowAt("column", 600, 600);
    await ctlOk("click", "[data-action=dock]");
    expect(await until(async () => (await evaluate("String(document.getElementById('linea').dataset.surface === 'bar' && !document.querySelector('[data-form-moving]'))")) === "true")).toBe(true);
    expect(await until(async () => (await evaluate("String([...document.querySelectorAll('[data-aux]')].filter((one) => one.checkVisibility({ visibilityProperty: true, opacityProperty: true })).length)")) === "0")).toBe(true);
    expect(await evaluate("document.body.innerText")).not.toContain("gachi");
    await ctlOk("click", "[data-action=oneColumn]");
    expect(await until(async () => (await evaluate("String(document.getElementById('linea').dataset.surface === 'column' && !document.querySelector('[data-form-moving]'))")) === "true")).toBe(true);
    expect((await lit())?.aux).toEqual(["uri gachi georeulkka"]);
  }, 4 * HANG);

  test("turned_off_and_on_it_goes_and_comes_and_is_kept", async () => {
    await play(JAPANESE_SONG, 34_000, "--paused");
    expect(await until(async () => (await lit())?.aux.length === 1)).toBe(true);
    /** How far the middle of the lit line is from where the window rests it. */
    const settled = () => until(async () => (await evaluate("(() => { const s = document.querySelector('[data-lyrics-scroller]'); const l = s.querySelector('[data-active=\"true\"]'); return String(Math.abs(l.offsetTop + l.offsetHeight / 2 - s.scrollTop - Number(s.dataset.anchorAt)) < 2); })()")) === "true", 5_000);
    expect(await settled()).toBe(true);
    const kept = () => JSON.parse(readFileSync(join(process.env.LINEA_CONFIG_DIR ?? "", "aux-lines.json"), "utf8")) as unknown;
    await ctlOk("aux", "--romanize", "off");
    expect((await lyricsNow()).romanization ?? null).toBeNull();
    expect(await until(async () => (await lit())?.auxShown === 0)).toBe(true);
    // The lines above lost a row each: the lit one is where it rests all the same.
    expect(await settled()).toBe(true);
    expect(kept()).toEqual({ romanize: false });
    // Another song meanwhile, never read: it is once it is asked for.
    await play(CHINESE_SONG, 34_000, "--paused");
    expect(await until(async () => (await lit())?.text === SONGS[1][2])).toBe(true);
    expect((await lit())?.auxShown).toBe(0);
    await ctlOk("aux", "--romanize", "on");
    expect(await until(async () => (await lit())?.aux[0] === SONGS[1][3])).toBe(true);
    expect(await settled()).toBe(true);
    expect(kept()).toEqual({ romanize: true });
  }, 4 * HANG);

  test("a_song_in_latin_letters_has_none_right_after_one_that_does", async () => {
    await play(JAPANESE_SONG, 34_000, "--paused");
    expect(await until(async () => (await lit())?.aux.length === 1)).toBe(true);
    await play(THE_CURE, 34_000, "--paused");
    expect(await until(async () => ((await lit())?.text ?? "").startsWith("the cure line"))).toBe(true);
    expect((await lit())?.auxShown).toBe(0);
    expect((await lyricsNow()).romanization ?? null).toBeNull();
  }, 4 * HANG);
});
