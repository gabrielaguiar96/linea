// What the e2es of the lines under the lyrics share (romanization.e2e.test.ts, translation.e2e.test.ts): the song on the line
// that lasts to 37 s, that line as drawn, and the window in each form.
import { expect } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { run } from "../../tools/linea-ctl";
import { okWith } from "./ctl-ok";
import type { FakeLyrics } from "../media/lrclib-fake";

const port = Number(process.env.LINEA_CONTROL_PORT ?? 17900);
export const ctl = (...argv: string[]) => run(argv, { port });
export const ctlOk = okWith(ctl);
export type Lyrics = {
  status: string;
  document: { trackTitle?: string; lines: { id: string; text: string }[] } | null;
  romanization?: Record<string, string> | null;
  translation?: { status: { status: string; percent?: number; done?: number }; target: string; lines: Record<string, string> } | null;
};
export const lyricsNow = async () => ((await ctl("state")).output as { lyrics: Lyrics }).lyrics;
export const evaluate = async (expression: string) => ((await ctl("eval", expression)).output as { value?: string } | null)?.value ?? "";

/** Every wait below is for a state; this limit only stops a hang, but where a test says it is a budget. */
export const HANG = 60_000;
export async function until(condition: () => Promise<boolean>, timeoutMs = HANG): Promise<boolean> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return true;
    await Bun.sleep(50);
  }
  return false;
}

export const FORMS = [["column", 600, 600], ["column", 420, 640], ["wide", 820, 480]] as const;
export async function windowAt(surface: string, width: number, height: number) {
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
export type Lit = { text: string; aux: string[]; under: boolean; inside: boolean; ratio: number; auxShown: number };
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
export const lit = async () => JSON.parse((await evaluate(LIT)) || "null") as Lit | null;

const FROM_MS = 33_100;
/** The song plays from 33.1 s, on the line that lasts to 37 s: only one that plays takes the window from Home. */
export const play = (song: FakeLyrics) => ctlOk("fake", "--title", song.title, "--artist", song.artist, "--duration", String(song.durationMs), "--position", String(FROM_MS));
/** And stops there once `ready`. */
export async function stopOnce(ready: () => Promise<boolean>) {
  expect(await until(ready, 3_500)).toBe(true);
  await ctlOk("action", "pause");
}

/** Whether the lit line rests where the window rests it, once it has had the time to get there. */
export const settled = () =>
  until(async () => (await evaluate("(() => { const s = document.querySelector('[data-lyrics-scroller]'); const l = s.querySelector('[data-active=\"true\"]'); return String(Math.abs(l.offsetTop + l.offsetHeight / 2 - s.scrollTop - Number(s.dataset.anchorAt)) < 2); })()")) === "true", 5_000);

/** What the app keeps of the person's choice. */
export const kept = () => JSON.parse(readFileSync(join(process.env.LINEA_CONFIG_DIR ?? "", "aux-lines.json"), "utf8")) as unknown;
