// What a line says in the person's language, under it and under how it reads: never before the lyrics, never of another
// song, in every form but the bar, with a pill while it is made. The translator is the control build's
// (`LINEA_TRANSLATE_FAKE=1`, `src-tauri/src/control/translate.rs`): it says "[pt] line", under the app's own session.
import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { AUX } from "../../src/lib/look";
import { FORMS, HANG, ctl, ctlOk, evaluate, kept, lit, lyricsNow, play, settled, stopOnce, until, windowAt } from "./aux-lines";
import { CHINESE_SONG, JAPANESE_SONG, KOREAN_SONG, startLyricsFake, THE_CURE } from "./lyrics-fake";

const JA = "君の声が聞こえるまで";
const JA_READ = "kimi no koe ga kikoeru made";
const ZH = "我们都已经长大了";
const ZH_READ = "wǒ men dōu yǐ jīng zhǎng dà le";
const KO = "우리 같이 걸을까";
const KO_READ = "uri gachi georeulkka";

/** The pills as drawn, with what each one says, and whether they cross each other, a line of the lyrics or the top bar. */
const PILLS = `JSON.stringify((() => {
  const pills = [...document.querySelectorAll('[data-sync-status], [data-translation-status]')];
  const boxes = pills.map((one) => one.getBoundingClientRect());
  const crosses = (a, b) => a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5;
  const scroller = document.querySelector('[data-lyrics-scroller]');
  const top = scroller.getBoundingClientRect().top + Number(scroller.dataset.edge ?? 0);
  const lines = [...scroller.querySelectorAll('[data-line]')].map((one) => one.getBoundingClientRect()).map((box) => ({ left: box.left, right: box.right, top: Math.max(box.top, top), bottom: box.bottom })).filter((box) => box.bottom > box.top);
  const chrome = [...document.querySelectorAll('[data-regular-chrome] button')].map((one) => one.getBoundingClientRect()).filter((box) => box.width > 0);
  const told = document.querySelector('[data-translation-status]');
  return {
    texts: pills.map((one) => one.textContent.trim()),
    label: told?.getAttribute('aria-label') ?? null,
    percent: told?.querySelector('[data-pill-percent]')?.dataset.pillPercent ?? null,
    crossing: boxes.some((box, at) => boxes.some((other, of) => of > at && crosses(box, other)) || lines.some((line) => crosses(box, line)) || chrome.some((button) => crosses(box, button))),
    inside: boxes.every((box) => box.left >= 0 && box.right <= innerWidth && box.top >= 0),
  };
})())`;
type Pills = { texts: string[]; label: string | null; percent: string | null; crossing: boolean; inside: boolean };
const pills = async () => JSON.parse(await evaluate(PILLS)) as Pills;
const aux = async () => (await lit())?.aux ?? null;
const hold = (on: boolean) => ctlOk("translate-fake", "--hold", on ? "on" : "off");

describe.if(process.env.LINEA_E2E === "1" && process.env.LINEA_TRANSLATE_FAKE === "1")("what the lines say, in the background", () => {
  let lyrics: { stop: () => void } | null = null;
  beforeAll(async () => {
    lyrics = startLyricsFake();
    // The person has never asked for it: nothing is translated, so nothing is downloaded.
    await play(JAPANESE_SONG);
    await stopOnce(async () => (await lit())?.text === JA);
    expect((await lyricsNow()).translation ?? null).toBeNull();
    await ctlOk("aux", "--romanize", "on", "--translate", "on", "--target", "pt");
  });
  afterAll(async () => {
    await ctl("translate-fake", "--hold", "off");
    await ctl("aux", "--romanize", "on", "--translate", "off", "--target", "system");
    lyrics?.stop();
  });

  test("asked_for_it_goes_under_the_reading_of_the_song_that_plays_in_every_form", async () => {
    expect(await until(async () => (await lyricsNow()).translation?.status.status === "done")).toBe(true);
    const { document, translation } = await lyricsNow();
    expect(translation!.target).toBe("pt");
    expect(document!.lines.map((line) => translation!.lines[line.id])).toEqual(document!.lines.map((line) => `[pt] ${line.text}`));
    for (const [surface, width, height] of FORMS) {
      await windowAt(surface, width, height);
      expect(await until(async () => (await aux())?.length === 2)).toBe(true);
      const shown = await lit();
      expect({ ...shown, ratio: 0, auxShown: 0 }).toEqual({ text: JA, aux: [JA_READ, `[pt] ${JA}`], under: true, inside: true, ratio: 0, auxShown: 0 });
      expect(shown!.ratio).toBeCloseTo(AUX.sizeRatio, 2);
      expect(await settled()).toBe(true);
    }
    // Done, it leaves no word over the lyrics.
    expect((await pills()).label).toBeNull();
  }, 4 * HANG);

  test("the_lyrics_come_at_once_while_the_translator_is_prepared_and_the_pill_says_it", async () => {
    try {
      await hold(true);
      await windowAt("column", 420, 640);
      const asked = Date.now();
      await play(KOREAN_SONG);
      expect(await until(async () => (await aux())?.[0] === KO_READ, 3_000)).toBe(true);
      const ms = Date.now() - asked;
      await ctlOk("action", "pause");
      console.log(`MEASURE lyrics and reading on the screen in ${ms} ms, with the translator held`);
      expect(ms).toBeLessThan(3_000);
      expect(await until(async () => (await pills()).percent === "50")).toBe(true);
      expect((await pills()).label).toMatch(/50%$/);
      expect((await lyricsNow()).translation).toMatchObject({ status: { status: "preparing", percent: 50 }, lines: {} });
      // Beside the sync's, at the least width of the column too.
      for (const [surface, width, height] of [["column", 420, 640], ["column", 320, 528], ["wide", 820, 480]] as const) {
        await windowAt(surface, width, height);
        expect(await pills()).toMatchObject({ crossing: false, inside: true, percent: "50" });
        expect(await aux()).toEqual([KO_READ]);
      }
    } finally {
      await hold(false);
    }
    expect(await until(async () => (await aux())?.[1] === `[pt] ${KO}`)).toBe(true);
    expect(await until(async () => (await pills()).label === null)).toBe(true);
    expect(await settled()).toBe(true);
  }, 4 * HANG);

  test("a_song_never_has_the_translation_of_the_one_before", async () => {
    await windowAt("column", 600, 600);
    await play(KOREAN_SONG);
    await stopOnce(async () => (await aux())?.[1] === `[pt] ${KO}`);
    try {
      await hold(true);
      await play(CHINESE_SONG);
      expect(await until(async () => (await lit())?.text === ZH)).toBe(true);
      await ctlOk("action", "pause");
      expect(await until(async () => (await lyricsNow()).translation?.status.status === "preparing")).toBe(true);
      expect((await lyricsNow()).translation!.lines).toEqual({});
      expect(await aux()).toEqual([ZH_READ]);
      expect(await evaluate("document.body.innerText")).not.toContain("[pt]");
      // And the one that was waiting for its translator is let go of: the song before it, translated already, has its own.
      await play(KOREAN_SONG);
      await stopOnce(async () => (await aux())?.[1] === `[pt] ${KO}`);
    } finally {
      await hold(false);
    }
    expect((await lyricsNow()).translation).toMatchObject({ status: { status: "done" } });
    expect(await evaluate("document.body.innerText")).not.toContain(`[pt] ${ZH}`);
  }, 4 * HANG);

  test("each_kind_of_line_goes_and_comes_by_itself_and_the_choice_is_kept", async () => {
    await play(JAPANESE_SONG);
    await stopOnce(async () => (await aux())?.length === 2);
    await ctlOk("aux", "--romanize", "off");
    expect(await until(async () => (await aux())?.length === 1)).toBe(true);
    expect(await aux()).toEqual([`[pt] ${JA}`]);
    expect(await settled()).toBe(true);
    expect(kept()).toEqual({ romanize: false, translate: true, translationTarget: "pt" });
    await ctlOk("aux", "--target", "en");
    expect(await until(async () => (await aux())?.[0] === `[en] ${JA}`)).toBe(true);
    await ctlOk("aux", "--translate", "off");
    expect((await lyricsNow()).translation ?? null).toBeNull();
    expect(await until(async () => (await lit())?.auxShown === 0)).toBe(true);
    expect(kept()).toEqual({ romanize: false, translate: false, translationTarget: "en" });
    await ctlOk("aux", "--romanize", "on", "--translate", "on", "--target", "pt");
    expect(await until(async () => (await aux())?.[1] === `[pt] ${JA}`)).toBe(true);
  }, 4 * HANG);

  test("the_bar_has_none", async () => {
    await play(JAPANESE_SONG);
    await stopOnce(async () => (await aux())?.length === 2);
    await windowAt("column", 600, 600);
    const surface = (name: string) => until(async () => (await evaluate(`String(document.getElementById('linea').dataset.surface === '${name}' && !document.querySelector('[data-form-moving]'))`)) === "true");
    await ctlOk("click", "[data-action=dock]");
    expect(await surface("bar")).toBe(true);
    expect(await until(async () => (await evaluate("String([...document.querySelectorAll('[data-aux]')].filter((one) => one.checkVisibility({ visibilityProperty: true, opacityProperty: true })).length)")) === "0")).toBe(true);
    await ctlOk("click", "[data-action=expand]");
    expect(await surface("column")).toBe(true);
    expect(await aux()).toEqual([JA_READ, `[pt] ${JA}`]);
  }, 4 * HANG);

  test("lyrics_in_the_persons_language_have_none_and_no_word_of_it", async () => {
    await play(JAPANESE_SONG);
    await stopOnce(async () => (await aux())?.length === 2);
    await ctlOk("aux", "--target", "en");
    await play(THE_CURE);
    expect(await until(async () => ((await lit())?.text ?? "").startsWith("the cure line"))).toBe(true);
    expect(await until(async () => (await lyricsNow()).translation?.status.status === "unavailable")).toBe(true);
    expect((await lit())?.auxShown).toBe(0);
    expect((await pills()).label).toBeNull();
    await ctlOk("aux", "--target", "pt");
  }, 4 * HANG);
});
