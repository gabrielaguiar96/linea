// The lyrics' step from one line to the next: the list slides and the light passes in one movement, over the same
// time and along the same curve (`LyricLines.svelte`). Before, the list jumped a line up at once and the light, which
// takes its time, came down to the new line after it: two movements for one change (the owner, 2026-12-24).
import type { FadeShape } from "./look";
import { SPRING, springToCubicBezier } from "./motion";

/** The step's time and curve: `smooth` leaves at once and lands softly, and a line is lit well before it is sung out. */
export const LINE_STEP = springToCubicBezier(SPRING.smooth);

/** Why a change of line went straight there; `null`, the list slid. The scroller says it (`data-step`), for the e2e. */
export type Straight = "first" | "seek" | "lines" | "hidden" | "reduced-motion" | "layout" | "still" | "far";

/** A change of the current line, as the page knows it before it draws it. */
export interface Change {
  /** The two lines' places in the lyrics; -1, before the first one. `null`: nothing was drawn before. */
  from: number | null;
  to: number;
  /** The person asked for the place, in this window. */
  sought: boolean;
  /** Nobody could see the window before this change, or can now. */
  unseen: boolean;
  /** `prefers-reduced-motion`. */
  reduced: boolean;
}

/**
 * Whether the change is a step to the line beside, which the list slides for, or goes straight there. It is told by
 * the lines alone, never by the clock's readings: the music brings the next line, and so does the player's report
 * that puts the clock right by however much and however late it comes (a slow machine, a window in the background).
 * Only the person's own jump, or one over several lines, goes straight.
 */
export function straight({ from, to, sought, unseen, reduced }: Change): Straight | null {
  if (from === null) return "first";
  if (unseen) return "hidden";
  if (reduced) return "reduced-motion";
  if (sought) return "seek";
  return Math.abs(to - from) === 1 ? null : "lines";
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

/** The fade with a ramp of at least `ramp` px, from where it starts to rise. */
export function atLeast(fade: Fade, ramp: number): Fade {
  const clear = fade.length * fade.shape.clear;
  if (fade.length - clear >= ramp) return fade;
  const length = clear + ramp;
  return { length, shape: { clear: clear / length, power: fade.shape.power } };
}
