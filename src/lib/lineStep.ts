// The lyrics' step from one line to the next: the list slides and the light passes in one movement, over the same
// time and along the same curve (`LyricLines.svelte`). Before, the list jumped a line up at once and the light, which
// takes its time, came down to the new line after it: two movements for one change (the owner, 2026-12-24).
import { type FadeShape, LYRICS, NEXT_SLACK } from "./look";
import { SPRING, springToCubicBezier } from "./motion";

/** The step's time and curve: `smooth` leaves at once and lands softly, and a line is lit well before it is sung out. */
export const LINE_STEP = springToCubicBezier(SPRING.smooth);

/** Why a change of line went straight there; `null`, the list slid. The scroller says it (`data-step`), for the e2e. */
export type Straight = "first" | "seek" | "lines" | "hand" | "hidden" | "reduced-motion" | "layout" | "far";

/** What a change of line depends on that only the App knows. */
export interface Stage {
  /** The track the lyrics are of: another one's lines never slide in from this one's. */
  track: string;
  /** Goes up at each jump the person asks for in this window. */
  seeks: number;
  /** Nobody can see the window. */
  hidden: boolean;
}

/** The gallery's: nothing changes. */
export const NO_STAGE: Stage = { track: "", seeks: 0, hidden: false };

/** A change of the current line, as the page knows it before it draws it. */
export interface Change {
  /** The two lines' places in the lyrics; -1, before the first one. `null`: no line of these lyrics was drawn before. */
  from: number | null;
  to: number;
  /** The person asked for the place, in this window. */
  sought: boolean;
  /** The person scrolled the lyrics a moment ago: the list stays where they put it. */
  byHand: boolean;
  hidden: boolean;
  /** `prefers-reduced-motion`. */
  reduced: boolean;
}

/**
 * Whether the change is a step to the line beside, which the list slides and the light passes for, or both go straight
 * there. It is told by the lines alone, never by the clock's readings: the music brings the next line, and so does the
 * player's report that puts the clock right by however much and however late it comes (a slow machine, a window in the
 * background). What only the new layout says (`layout`, `far`) takes a step back before any frame (`LyricLines`).
 */
export function straight({ from, to, sought, byHand, hidden, reduced }: Change): Straight | null {
  if (from === null) return "first";
  if (hidden) return "hidden";
  if (reduced) return "reduced-motion";
  if (sought) return "seek";
  if (byHand) return "hand";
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

/** How far under its box's top a line's ink starts, in em: where nothing melts at rest, the list goes at least this far
 *  before any ink crosses the end. */
const INK_IN_EM = 0.2;

/** How much of its ramp a fade shows inside the end: 0, none of it; 1, all. A ramp under `air` that starts at the end is of
 *  a rest with no ink there (`openHead`): it is the last of a ramp of `air`, whose start is past the end. */
const shown = ({ length, shape }: Fade, air: number) => {
  if (length <= 0) return 0;
  return shape.clear < 0 ? 1 / (1 - shape.clear) : shape.clear === 0 ? Math.min(1, length / air) : 1;
};

/**
 * The fade `at` (0 to 1) of the way through a step whose list goes `away` px, for lines of `linePx`. Whatever the two
 * rests ask for, what goes past the end meanwhile melts there: over as much as it has moved, and no less than the air
 * between two lines. Where a rest has no fade, the ramp comes in from past the end with the list (and goes back out with
 * it), all of it in by the time ink may cross: were it there before the list moved, the first row would lose its light at
 * once; were it short, a letter would be cut hard.
 */
export function fadeAlong(from: Fade, to: Fade, at: number, away: number, linePx: number): Fade {
  if (at >= 1) return to;
  const ink = linePx * INK_IN_EM;
  // Too short a way for any ink to cross an end, or none at all.
  if (away < ink) return fadeBetween(from, to, at);
  const [gone, left] = [away * at, away * (1 - at)];
  const air = linePx * LYRICS.gapEm;
  const [first, last] = [shown(from, air), shown(to, air)];
  const rest = (fade: Fade, share: number): Fade => (share < 1 ? { length: 0, shape: { ...fade.shape, clear: Math.max(0, fade.shape.clear) } } : fade);
  const base = fadeBetween(rest(from, first), rest(to, last), at);
  const clear = base.length * base.shape.clear;
  const moved = Math.min(linePx * LYRICS.lineHeight, gone, left);
  // Of a ramp that is not all in at rest, `way` px from there: it all is by the time any ink comes to the end, the first row's
  // under it, which `openHead` has the ramp reach, or, `air` over that, the last of the row before.
  const reach = (fade: Fade) => (fade.length > 0 && fade.shape.clear === 0 ? ink + Math.min(fade.length - NEXT_SLACK, air - fade.length + NEXT_SLACK) : 0);
  const comes = (fade: Fade, rest: number, way: number) => (rest < 1 ? rest + (reach(fade) > 0 ? (way * (1 - rest)) / reach(fade) : way / ink) : 1);
  const share = Math.min(comes(from, first, gone), comes(to, last, left));
  if (share < 1) {
    const ramp = Math.max(air, moved, base.length - clear);
    const length = share * (clear + ramp);
    return length > 0 ? { length, shape: { clear: (length - ramp) / length, power: base.shape.power } } : { length: 0, shape: base.shape };
  }
  // From or to a fade that is all there at rest, the least ramp too grows with the list, before any ink comes into it.
  const near = Math.min(1, first < 1 ? 1 : gone / (ink - NEXT_SLACK), last < 1 ? 1 : left / (ink - NEXT_SLACK));
  return atLeast(base, Math.max(air * near, moved));
}
