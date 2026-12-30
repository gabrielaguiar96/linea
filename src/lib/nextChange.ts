// When the screen next shows something else of a song that plays. The page is drawn again at those moments alone: a bar
// that did not go a pixel further, a time in the same second and a line still being sung have nothing to redraw.
import type { LyricLine } from "./instrumental";
import { INSTRUMENTAL_LYRIC_DOTS, instrumentalRowWidth } from "./instrumental";

/** No screen shows two moments closer than this: a very short song's bar goes more than a pixel at a time. */
const FRAME_MS = 1000 / 60;

export type Playhead = {
  positionMs: number;
  /** 0: unknown. */
  durationMs: number;
  /** How many screen pixels the window is across: the bar has no more than that to fill. */
  pixels: number;
  /** Screen pixels in one of the page's. */
  scale: number;
  /** With the instrumental rows (`instrumentalDisplayLines`); empty where there is no lyric with times. */
  lines: readonly LyricLine[];
  /** The line on the screen, in `lines`; -1 for none. */
  current: number;
  /** A line is sung at its own time plus this. */
  offsetMs: number;
  /** Any other place of the song where the window does something. */
  marks?: readonly number[];
};

/** The first multiple of `step` (of a frame, when it is less), counted from `from`, after `at`. */
function nextStep(at: number, step: number, from = 0): number {
  const each = Math.max(step, FRAME_MS);
  return from + (Math.floor((at - from) / each) + 1) * each;
}

/** The place of the song, after `positionMs`, where the screen next changes; `null` when nothing is to come. */
export function nextChange({ positionMs, durationMs, pixels, scale, lines, current, offsetMs, marks = [] }: Playhead): number | null {
  const to = [...marks];
  // The time played, and the time left, whose seconds turn at another moment (`formatTime` rounds both down).
  to.push(nextStep(positionMs, 1000));
  if (durationMs > 0) {
    to.push(durationMs, positionMs + ((durationMs - positionMs) % 1000) + 1);
    if (pixels > 0) to.push(nextStep(positionMs, durationMs / pixels));
  }
  for (const line of lines) if (line.timestampMs != null) to.push(line.timestampMs + offsetMs);
  const line = lines[current];
  for (const word of line?.words ?? []) to.push(word.startMs + offsetMs, word.endMs + offsetMs);
  const [starts, ends] = [line?.timestampMs, lines[current + 1]?.timestampMs];
  if (line?.isInstrumental && starts != null && ends != null && ends > starts) {
    const dots = instrumentalRowWidth(INSTRUMENTAL_LYRIC_DOTS.size, INSTRUMENTAL_LYRIC_DOTS.gap) * scale;
    to.push(nextStep(positionMs, (ends - starts) / dots, starts + offsetMs));
  }
  const next = Math.min(...to.filter((one) => one > positionMs && (durationMs <= 0 || one <= durationMs)));
  return Number.isFinite(next) ? next : null;
}
