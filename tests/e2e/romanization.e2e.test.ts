// How a line in Japanese, Chinese or Korean reads, under it: with the lyrics, in every form but the bar, and as the
// person turns it off and on. Runs with LINEA_E2E=1 as base.e2e.test.ts does, with the lyric sources on a local fake.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { AUX } from "../../src/lib/look";
import { type Lyrics, FORMS, HANG, ctl, ctlOk, evaluate, kept, lit, lyricsNow, play, settled, stopOnce, until, windowAt } from "./aux-lines";
import { CHINESE_SONG, JAPANESE_SONG, KOREAN_SONG, startLyricsFake, THE_CURE } from "./lyrics-fake";
import type { FakeLyrics } from "../media/lrclib-fake";

/** Each song, its line there, and how that line reads. */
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
      await play(song);
      // The first state that has the lyrics has how they read, and both are on the screen in under 3 s.
      let first: Lyrics | null = null;
      expect(await until(async () => (first = await lyricsNow()).status === "found", 3_000)).toBe(true);
      const { document, romanization } = first!;
      expect(document?.trackTitle).toBe(song.title);
      expect(document?.lines.filter((line) => !romanization?.[line.id])).toEqual([]);
      await stopOnce(async () => (await lit())?.aux.length === 1);
      const ms = Date.now() - asked;
      console.log(`MEASURE ${language}: lyrics and reading on the screen in ${ms} ms`);
      expect(ms).toBeLessThan(3_000);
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
    await play(KOREAN_SONG);
    await stopOnce(async () => (await lit())?.text === SONGS[2][2]);
    await windowAt("column", 600, 600);
    await ctlOk("click", "[data-action=dock]");
    expect(await until(async () => (await evaluate("String(document.getElementById('linea').dataset.surface === 'bar' && !document.querySelector('[data-form-moving]'))")) === "true")).toBe(true);
    expect(await until(async () => (await evaluate("String([...document.querySelectorAll('[data-aux]')].filter((one) => one.checkVisibility({ visibilityProperty: true, opacityProperty: true })).length)")) === "0")).toBe(true);
    expect(await evaluate("document.body.innerText")).not.toContain("gachi");
    await ctlOk("click", "[data-action=expand]");
    expect(await until(async () => (await evaluate("String(document.getElementById('linea').dataset.surface === 'column' && !document.querySelector('[data-form-moving]'))")) === "true")).toBe(true);
    expect((await lit())?.aux).toEqual(["uri gachi georeulkka"]);
  }, 4 * HANG);

  test("turned_off_and_on_it_goes_and_comes_and_is_kept", async () => {
    await play(JAPANESE_SONG);
    await stopOnce(async () => (await lit())?.aux[0] === SONGS[0][3]);
    expect(await settled()).toBe(true);
    await ctlOk("aux", "--romanize", "off");
    expect((await lyricsNow()).romanization ?? null).toBeNull();
    expect(await until(async () => (await lit())?.auxShown === 0)).toBe(true);
    // The lines above lost a row each: the lit one is where it rests all the same.
    expect(await settled()).toBe(true);
    expect(kept()).toMatchObject({ romanize: false });
    // Another song meanwhile, never read: it is once it is asked for.
    await play(CHINESE_SONG);
    await stopOnce(async () => (await lit())?.text === SONGS[1][2]);
    expect((await lit())?.auxShown).toBe(0);
    await ctlOk("aux", "--romanize", "on");
    expect(await until(async () => (await lit())?.aux[0] === SONGS[1][3])).toBe(true);
    expect(await settled()).toBe(true);
    expect(kept()).toMatchObject({ romanize: true });
  }, 4 * HANG);

  test("a_song_in_latin_letters_has_none_right_after_one_that_does", async () => {
    await play(JAPANESE_SONG);
    await stopOnce(async () => (await lit())?.aux[0] === SONGS[0][3]);
    await play(THE_CURE);
    expect(await until(async () => ((await lit())?.text ?? "").startsWith("the cure line"))).toBe(true);
    expect((await lit())?.auxShown).toBe(0);
    expect((await lyricsNow()).romanization ?? null).toBeNull();
  }, 4 * HANG);
});
