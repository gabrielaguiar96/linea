// The lyrics' step from one line to the next: the list slides and the light passes in one movement, over the same
// time and along the same curve (`LyricLines.svelte`). Before, the list jumped a line up at once and the light, which
// takes its time, came down to the new line after it: two movements for one change (the owner, 2026-12-24).
import type { FadeShape } from "./look";
import { SPRING, springToCubicBezier } from "./motion";

/** The step's time and curve: `smooth` leaves at once and lands softly, and a line is lit well before it is sung out. */
export const LINE_STEP = springToCubicBezier(SPRING.smooth);

/** The track's position when it was read. */
export interface Heard {
  positionMs: number;
  at: number;
}

/** Between two readings the position may also be put right by the player's report, by this much. */
const CORRECTED_MS = 400;
/** The fastest a player plays. */
const FASTEST = 2;
/** Two readings further apart than this are not the same listening: the window was hidden, or the track paused. */
const APART_MS = 1_000;

/** Whether the position came to `now` by playing. Otherwise the person put it there (a seek), or nobody was looking. */
export function playedOn(before: Heard | null, now: Heard): boolean {
  if (before === null) return false;
  const time = now.at - before.at;
  const played = now.positionMs - before.positionMs;
  return time >= 0 && time <= APART_MS && played >= -CORRECTED_MS && played <= FASTEST * time + CORRECTED_MS;
}

/** One end's fade as drawn; `length` 0, none. */
export interface Fade {
  length: number;
  shape: FadeShape;
}

/** The fade on its way from one line's to the next one's: one that starts or ends at none keeps the other's shape. */
export function fadeBetween(from: Fade, to: Fade, progress: number): Fade {
  if (progress >= 1 || (from.length === to.length && from.shape.clear === to.shape.clear && from.shape.power === to.shape.power)) return to;
  const mix = (a: number, b: number) => a + (b - a) * progress;
  const a = from.length > 0 ? from.shape : to.shape;
  const b = to.length > 0 ? to.shape : from.shape;
  return { length: mix(from.length, to.length), shape: { clear: mix(a.clear, b.clear), power: mix(a.power, b.power) } };
}
