// On the way between two forms no control goes over another, nor over the title and the artist, and the progress strikes no
// text. The transport goes all the way; of two others whose ways would meet, or of one and the transport, one leaps: it leaves
// with the row it is in and comes back with the one it goes to (`during`). Those that meet nothing go on together with the window.
// Who leaps is decided once, as the flight begins, from its two ends.
import { DOCK } from "./dock";
import { BOTTOM_BLOCK, ENDS, META_LINE, TRANSPORT, rateInk } from "./look";
import { FLIGHT_S, type Flight, type Leap, type Measures, during } from "./morph";
import { expandAlpha } from "./places";

/** The pieces that may leap, each whole; the first ones first. */
const PIECES = {
  speaker: { place: ["speakerX", "speakerY", "speakerSize"], alpha: ["speaker"] },
  /** With the clip's own button, which is beside it. */
  queue: { place: ["queueX", "queueY", "queueSize", "captionX"], alpha: ["queue", "captionButton"] },
  text: { place: ["titleX", "titleY", "titleW", "titlePx", "titleWeight", "artistX", "artistY", "artistW", "artistPx"], alpha: ["title", "artist"], stays: true },
  progress: { place: ["progressX", "progressY", "progressW", "progressH", "timesPx", "times"], alpha: ["progress"] },
  rate: { place: ["rateX", "rateY", "rateSize", "rateApart"], alpha: ["rate"] },
} as const satisfies Record<string, Leap>;
export type Piece = keyof typeof PIECES;
const ORDER = Object.keys(PIECES) as Piece[];

/** What is drawn of a piece, or of what never leaps: the transport and the bar's own button. */
export interface Ink {
  piece: Piece | "transport" | "expand";
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

/** From this opacity a piece is seen. */
export const SEEN = 0.05;

/** What is seen with these measures, each where its ink is, and the texts as long as their room. */
export function inksOf(at: Measures, seen = SEEN): Ink[] {
  const inks: Ink[] = [];
  const add = (piece: Ink["piece"], name: string, alpha: number, x: number, y: number, width: number, height: number) => {
    if (alpha > seen && width > 0 && height > 0) inks.push({ piece, name, x, y, width, height });
  };
  /** In the middle of a row at `y`. */
  const inRow = (piece: Ink["piece"], name: string, alpha: number, x: number, y: number, width: number, height = width) => add(piece, name, alpha, x, y - height / 2, width, height);
  const { transportX: x, transportY: y, play, skip, gap } = at;
  inRow("transport", "previous", at.transport, x - play / 2 - gap - skip, y, skip);
  inRow("transport", "playPause", at.transport, x - play / 2, y, play);
  inRow("transport", "next", at.transport, x + play / 2 + gap, y, skip);
  inRow("queue", "queue", at.queue, at.queueX + ENDS.queueInk * at.queueSize, at.queueY, (1 - 2 * ENDS.queueInk) * at.queueSize);
  inRow("queue", "lyricsOnVideo", at.captionButton, at.captionX + ENDS.queueInk * at.queueSize, at.queueY, (1 - 2 * ENDS.queueInk) * at.queueSize);
  const speaker = (ENDS.ink - ENDS.body) * at.speakerSize;
  inRow("speaker", "speaker", at.speaker, at.speakerX - speaker, at.speakerY, speaker);
  const rates = rateInk(at.rateSize, at.rateApart);
  inRow("rate", "rate", at.rate, at.rateX - rates, at.rateY, rates, at.rateSize);
  add("text", "title", at.title, at.titleX, at.titleY, at.titleW, at.titlePx * META_LINE);
  add("text", "artist", at.artist, at.artistX, at.artistY, at.artistW, at.artistPx * META_LINE);
  add("progress", "progress", at.progress, at.progressX, at.progressY, at.progressW, at.progressH);
  // The two times, at the ends of the row under it.
  const timesY = at.progressY + at.progressH + BOTTOM_BLOCK.timeGap;
  const timeW = 3 * at.timesPx;
  add("progress", "played", at.progress * at.times, at.progressX, timesY, timeW, at.timesPx);
  add("progress", "left", at.progress * at.times, at.progressX + at.progressW - timeW, timesY, timeW, at.timesPx);
  inRow("expand", "expand", expandAlpha(at.bar), at.w - DOCK.padX - TRANSPORT.bar.skip - 6, y, TRANSPORT.bar.skip);
  return inks;
}

/** Less than this in common is two pieces side by side. */
const TOUCH = 0.5;
export const meet = (a: Ink, b: Ink): boolean =>
  Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x) > TOUCH && Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y) > TOUCH;

/** The pieces one over another in these measures, by pairs. Those of one piece are never: they go together. */
export function met(at: Measures, seen = SEEN): [Ink, Ink][] {
  const inks = inksOf(at, seen);
  return inks.flatMap((a, i) => inks.slice(i + 1).flatMap((b): [Ink, Ink][] => (a.piece !== b.piece && meet(a, b) ? [[a, b]] : [])));
}

/** The moments of the way that are looked at, one for each frame of a 120 Hz screen, and from what opacity: less than is seen. */
const STEP_MS = 1000 / 120;
const BARELY = SEEN / 2;

/** Who leaps on this flight to `to`. */
export function leapersOf(flight: Flight, to: Measures): Piece[] {
  const leapers: Piece[] = [];
  let way: Flight = flight;
  for (let ms = 0; ms <= FLIGHT_S * 1000; ms += STEP_MS) {
    const pairs = met(during(way, to, flight.startedAtMs + ms), BARELY);
    const next = ORDER.find((piece) => !leapers.includes(piece) && pairs.some((pair) => pair.some((ink) => ink.piece === piece)));
    if (next === undefined) continue;
    leapers.push(next);
    way = { ...flight, leaps: leapers.map((piece) => PIECES[piece]) };
    // Where it leaves and comes back it may meet another.
    ms = -STEP_MS;
  }
  return leapers;
}
export const leapsOf = (flight: Flight, to: Measures): Leap[] => leapersOf(flight, to).map((piece) => PIECES[piece]);
