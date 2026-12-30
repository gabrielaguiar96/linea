import { describe, expect, test } from "bun:test";
import { formatTime } from "./design";
import { activeLineId } from "./activeLine";
import { CAPTION } from "../player/caption";
import { instrumentalFillProgress, instrumentalRowWidth, type LyricLine } from "./instrumental";
import { nextChange, type Playhead } from "./nextChange";
import { formatRemaining, positionFraction, wholePixels } from "./transport";
import { currentWordIndex } from "./wordHighlight";

/** What the screen shows at `positionMs` that follows the song. */
type Song = Pick<Playhead, "durationMs" | "pixels" | "lines" | "offsetMs" | "marks">;
const at = (song: Song, positionMs: number): Playhead => {
  const id = activeLineId(song.lines, positionMs, song.offsetMs, true);
  return { ...song, positionMs, scale: 1, current: song.lines.findIndex((line) => line.id === id) };
};
/** Every place the page wakes at from `from` to `to`, with a timer that is as late as the browser's, a whole millisecond. */
function wakes(song: Song, from: number, to: number): number[] {
  const all: number[] = [];
  for (let position: number | null = from; position !== null && position < to; ) {
    position = nextChange(at(song, position));
    if (position !== null) all.push((position = Math.ceil(position)));
  }
  return all;
}

const LINES: LyricLine[] = [
  { id: "a", text: "one two", timestampMs: 4_000, words: [{ text: "one", startMs: 4_000, endMs: 4_430 }, { text: "two", startMs: 4_610, endMs: 5_333 }] },
  { id: "b", text: "three", timestampMs: 7_250, words: [] },
  { id: "dots", text: "", timestampMs: 9_100, isInstrumental: true },
  { id: "c", text: "four", timestampMs: 21_000 },
];
const SONG: Song = { durationMs: 240_000, pixels: 820, lines: LINES, offsetMs: 130 };

describe("nextChange", () => {
  test("a bar alone is drawn a few times a second, not at every frame", () => {
    const song = { ...SONG, lines: [] };
    // 820 pixels in 240 s are 3.4 a second, and the two times turn once a second each, at one moment here.
    const seen = wakes(song, 60_000, 70_000).length;
    expect(seen).toBeGreaterThanOrEqual(34);
    expect(seen).toBeLessThanOrEqual(56);
  });

  test("nothing the screen shows changes between two wakings, and all of it changes on time", () => {
    const shows = (positionMs: number) => {
      const { current } = at(SONG, positionMs);
      const line = LINES[current];
      return JSON.stringify([
        line?.id,
        currentWordIndex(LINES, line?.id, positionMs - SONG.offsetMs),
        formatTime(positionMs),
        formatRemaining(positionMs, SONG.durationMs),
        line?.isInstrumental ? Math.floor(instrumentalFillProgress(positionMs - SONG.offsetMs, 9_100, 21_000) * 67 + 1e-9) : null,
        Math.floor(positionFraction(positionMs, SONG.durationMs) * 820 + 1e-9),
      ]);
    };
    const woken = new Set(wakes(SONG, 0, 24_000));
    let before = shows(0);
    let changes = 0;
    for (let ms = 1; ms < 24_000; ms += 1) {
      const now = shows(ms);
      if (now !== before) {
        changes += 1;
        expect({ ms, woken: woken.has(ms) }).toEqual({ ms, woken: true });
      }
      before = now;
    }
    expect(changes).toBeGreaterThan(100);
  });

  test("the dots of the lyrics on the clip, smaller than the list's, go by less than a pixel at a time", () => {
    const row = instrumentalRowWidth(CAPTION.dot, CAPTION.dotGap);
    const drawn = wakes(SONG, 9_300, 21_000).map((ms) => instrumentalFillProgress(ms - SONG.offsetMs, 9_100, 21_000) * row);
    for (let i = 1; i < drawn.length; i += 1) expect(drawn[i] - drawn[i - 1]).toBeLessThanOrEqual(1);
  });

  test("a word lights and goes out at its own time, whatever the bar does", () => {
    const woken = wakes({ ...SONG, durationMs: 0 }, 4_000, 6_000);
    for (const ms of [4_130, 4_560, 4_740, 5_463]) expect(woken).toContain(ms);
  });

  test("the bar of a very short song never asks for more than the screen draws", () => {
    const seen = wakes({ ...SONG, durationMs: 8_000, pixels: 3_840, lines: [] }, 0, 1_000);
    expect(seen.length).toBeLessThanOrEqual(62);
  });

  test("the end is a change, and after it there is none", () => {
    const song = { ...SONG, lines: [], pixels: 0, durationMs: 1_500 };
    expect(nextChange(at(song, 1_400))).toBe(1_500);
    expect(nextChange(at(song, 1_500))).toBeNull();
  });

  test("with no length only the seconds and the lyrics go on", () => {
    expect(wakes({ ...SONG, durationMs: 0, lines: [] }, 0, 5_000)).toEqual([1_000, 2_000, 3_000, 4_000, 5_000]);
  });

  test("a mark of the window's own is a change too", () => {
    expect(nextChange(at({ ...SONG, lines: [], pixels: 0, marks: [14_749] }, 14_100))).toBe(14_749);
  });

  test("the bar the page draws has no more places than the wakings", () => {
    // The page rounds to the pixel (`wholePixels`): from one waking to the next the bar goes a pixel at most.
    const places = wakes({ ...SONG, lines: [] }, 60_000, 90_000).map((ms) => wholePixels(ms / 240_000, 820) * 820);
    for (let i = 1; i < places.length; i += 1) expect(Math.round(places[i] - places[i - 1])).toBeLessThanOrEqual(1);
  });
});
