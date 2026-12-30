// The one spring that takes the window from a form to another: every measure of every piece goes with it, so they all
// move together. In closed form, so where a piece is depends on the time alone, not on how many frames there were; interrupted, a
// new one starts from where each measure is, at the speed it has.

/** The owner's, from the approved preview (`docs/specs/assets/modos-da-janela.html`). */
export const FORM_SPRING = { response: 0.8, damping: 0.92 } as const;

/** One number per measure, by name. */
export type Measures = Record<string, number>;

export interface Flight {
  from: Measures;
  /** Each measure's speed at the start, per second. */
  speed: Measures;
  startedAtMs: number;
}

const W = (2 * Math.PI) / FORM_SPRING.response;
const Z = FORM_SPRING.damping;
const WD = W * Math.sqrt(1 - Z * Z);

/** What is left of the way (`away`, 1 to 0) and what the first speed still adds (`push`), `t` seconds in; and how fast each changes. */
function response(t: number) {
  const fall = Math.exp(-Z * W * t);
  const [cos, sin] = [Math.cos(WD * t), Math.sin(WD * t)];
  return {
    away: fall * (cos + ((Z * W) / WD) * sin),
    push: (fall * sin) / WD,
    awayRate: 0 - (fall * W * W * sin) / WD,
    pushRate: fall * (cos - ((Z * W) / WD) * sin),
  };
}

/** Under this much of the way left, nothing moves by a pixel any more: the flight is over. */
const LANDED = 0.0008;
/** When that is, in seconds, for a flight from rest. */
export const FLIGHT_S = -Math.log(LANDED) / (Z * W);

export const landed = (flight: Flight, atMs: number): boolean => (atMs - flight.startedAtMs) / 1000 >= FLIGHT_S;

/** How much of the way is left, 1 to 0: the window's own place goes by it. */
export const away = (flight: Flight, atMs: number): number => response(Math.max(0, atMs - flight.startedAtMs) / 1000).away;

/** Every measure of `to`, on its way there. One the flight did not start with is already where it goes. */
export function during(flight: Flight, to: Measures, atMs: number): Measures {
  const r = response(Math.max(0, atMs - flight.startedAtMs) / 1000);
  const now: Measures = {};
  for (const name in to) now[name] = name in flight.from ? to[name] + (flight.from[name] - to[name]) * r.away + (flight.speed[name] ?? 0) * r.push : to[name];
  return now;
}

/** How fast each goes then, per second. */
export function speeds(flight: Flight, to: Measures, atMs: number): Measures {
  const r = response(Math.max(0, atMs - flight.startedAtMs) / 1000);
  const now: Measures = {};
  for (const name in to) now[name] = name in flight.from ? (flight.from[name] - to[name]) * r.awayRate + (flight.speed[name] ?? 0) * r.pushRate : 0;
  return now;
}

/**
 * A text's weight, or its size in px, on the way: in steps too small to be seen. The engine makes a font for each it is asked
 * for and keeps them all, so one for every frame is memory that never stops growing (`WEIGHT_STEP`: a fifth of the way from
 * the title's 650 to its 700; `SIZE_STEP`: under a pixel of any screen).
 */
export const WEIGHT_STEP = 10;
export const SIZE_STEP = 0.25;
export const inSteps = (value: number, step: number): number => Math.round(value / step) * step;
