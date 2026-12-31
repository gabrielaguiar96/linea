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
  /** The pieces that would cross others: each leaves with the row it is in, and comes back with the row it goes to (`crossing.ts`). */
  leaps?: readonly Leap[];
}
/** A piece's own measures: of its place and size, and of how much of it is seen. */
export interface Leap {
  place: readonly string[];
  alpha: readonly string[];
  /** It keeps its place, and the row only takes of its width: what is beside it at its start is not to be gone over. */
  stays?: true;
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

/** How much of the way a piece that leaps takes to leave, and from where to where it comes back: with the others about to stop. */
const LEAVES = 0.18;
const RETURNS = { from: 0.9, to: 0.998 } as const;
const share = (value: number) => Math.min(1, Math.max(0, value));
/** How far the pieces that leap have gone from `here`, all together: as the transport, which they are around, so that each keeps
 *  its distance to it and to the others; but never past the window's right side. */
function along(now: Measures, here: Measures, leaps: readonly Leap[]): { X: number; Y: number } {
  // The speaker's and the rating's places are where they end, and the others' where they begin.
  const ends = leaps.flatMap(({ place, alpha }) => (alpha.some((name) => here[name] > 0) ? place.filter((name) => name.endsWith("X")).map((name) => here[name] + (here[name.replace("X", "W")] ?? 0)) : []));
  return { X: Math.min(now.transportX - here.transportX, now.w - Math.min(here.w, Math.max(...ends, 0))), Y: now.transportY - here.transportY };
}

/** The cover's own measures: its height is around a line that goes with the rest (`held`). */
const COVER: ReadonlySet<string> = new Set(["coverX", "coverW", "coverH", "coverR"]);
const inBar = (at: Measures) => Math.max(at.bar ?? 0, at.home ?? 0);
/**
 * The cover's share of the way. In the bar, and in the song's at Home, it is small and the text is beside it: there it is that
 * small before the text comes and until the text has gone, so that none is over its edge. The way back is the way there reversed.
 */
function coverWay(flight: Flight, to: Measures, r: ReturnType<typeof response>) {
  const ahead = inBar(to) - inBar(flight.from);
  const much = Math.abs(ahead);
  // Of what is left of the way there, or of what was gone of the way back: flat by the bar's side, and as the rest by the other.
  const part = ahead > 0 ? r.away : 1 - r.away;
  const small = part + much * (part ** 3 * (3 - 2 * part) - part);
  return { away: ahead > 0 ? small : 1 - small, awayRate: r.awayRate * (1 + much * (part ** 2 * (9 - 8 * part) - 1)) };
}
/** What of the cover goes with the rest whatever its size, from its top: its foot, at Home, whose bar is the window's; its middle, elsewhere. */
const held = (flight: Flight, to: Measures) => (Math.max(flight.from.home ?? 0, to.home ?? 0) > 0.5 ? 1 : 0.5);

/** Where the lines of the lyrics are, and their size. */
const LINES: ReadonlySet<string> = new Set(["textX", "textW", "textPx", "centre", "lineY"]);
/** From the lyrics on the clip to the ones beside it, or back, none is seen here (`captionSeen`, `listSeen` in `places.ts`): before it the
 *  lines are where one form has them, and after it where the other does, and in between they go nowhere. */
const TURN = 0.3;
const onClip = (at: Measures) => (at.caption ?? 0) >= TURN;
/** Not on a way that begins past half of that one: some of them is seen already. */
export const turns = ({ from }: Flight, to: Measures) => ["beside", "caption"].every((name) => Math.abs((from[name] ?? 0) - (to[name] ?? 0)) > 0.5) && onClip(from) !== onClip(to);

/** Every measure of `to`, on its way there. One the flight did not start with is already where it goes. */
export function during(flight: Flight, to: Measures, atMs: number): Measures {
  const r = response(Math.max(0, atMs - flight.startedAtMs) / 1000);
  const now: Measures = {};
  const cover = coverWay(flight, to, r);
  const at = (name: string, { away }: { away: number }) => (name in flight.from ? to[name] + (flight.from[name] - to[name]) * away + (flight.speed[name] ?? 0) * r.push : to[name]);
  for (const name in to) now[name] = at(name, COVER.has(name) ? cover : r);
  if ("coverY" in to) now.coverY += held(flight, to) * (at("coverH", r) - now.coverH);
  if (turns(flight, to)) for (const name of LINES) now[name] = (onClip(now) === onClip(to) ? to : flight.from)[name];
  const passed = 1 - r.away;
  const [here, seen] = passed < 0.5 ? [flight.from, share(1 - passed / LEAVES)] : [to, share((passed - RETURNS.from) / (RETURNS.to - RETURNS.from))];
  const leaps = flight.leaps ?? [];
  const gone = along(now, here, leaps);
  for (const { place, alpha, stays } of leaps) {
    const moved: Record<string, number> = stays ? { W: Math.min(0, gone.X), Y: gone.Y } : gone;
    for (const name of place) now[name] = here[name] + (moved[name.slice(-1)] ?? 0);
    for (const name of alpha) now[name] = here[name] * seen;
  }
  return now;
}

/** How fast each goes then, per second. */
export function speeds(flight: Flight, to: Measures, atMs: number): Measures {
  const r = response(Math.max(0, atMs - flight.startedAtMs) / 1000);
  const now: Measures = {};
  const cover = coverWay(flight, to, r);
  const at = (name: string, { awayRate }: { awayRate: number }) => (name in flight.from ? (flight.from[name] - to[name]) * awayRate + (flight.speed[name] ?? 0) * r.pushRate : 0);
  for (const name in to) now[name] = at(name, COVER.has(name) ? cover : r);
  if ("coverY" in to) now.coverY += held(flight, to) * (at("coverH", r) - now.coverH);
  if (turns(flight, to)) for (const name of LINES) now[name] = 0;
  for (const { place, alpha } of flight.leaps ?? []) for (const name of [...place, ...alpha]) now[name] = name.endsWith("X") ? now.transportX : name.endsWith("Y") ? now.transportY : 0;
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
