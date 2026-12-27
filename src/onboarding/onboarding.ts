// The first opening's rules. The mark draws itself, comes undone into a line, and the line opens onto Linea as it is from
// then on: the song that plays, or a song of Linea's own that sings what Linea does while the window itself takes each form
// (`App.svelte`, `demo`). Where the lyrics were, the places to listen come last.
import type { Account, SignIn } from "../home/home";
import type { Form, WindowSettings } from "../lib/forms";
import type { Locale } from "../lib/i18n";
import type { LyricLine } from "../lib/instrumental";
import { interpolatedPositionMs } from "../lib/playhead";
import { type Clock, clockInput, initialView, type ViewState } from "../lib/state";
import type { SurfaceAction } from "../lib/surfaceAction";
import type { Size } from "../player/fit";

// --- The song of the demonstration ---

/** Linea's own: no lyric of anybody else's is in the app. The verses of a form are at the same places in every language. */
const SONG: Record<Locale, { title: string; verses: readonly string[] }> = {
  "pt-BR": {
    title: "Primeira música",
    verses: ["Dê o play", "em qualquer player", "e a letra aparece aqui", "Numa coluna só", "numa barra", "do jeito que você quiser", "sempre no tempo da música"],
  },
  en: {
    title: "First song",
    verses: ["Press play", "in any player", "and the lyrics show up here", "In a single column", "in a bar", "any way you like it", "always right on time"],
  },
};
/** The form the window takes as a verse says it. */
const FORM_OF_VERSE: Readonly<Record<number, Form>> = { 3: "one", 4: "bar", 5: "two" };

const VERSE_MS = 2_150;
/** How much of a verse is sung. */
const SUNG = 0.86;
const VERSES_MS = VERSE_MS * SONG.en.verses.length;
/** The verses are sung once: then come the places to listen. */
export const SUNG_MS = VERSES_MS - VERSE_MS * (1 - SUNG);
/** They go on for as long as a song does. */
const TIMES = 12;
export const SONG_MS = VERSES_MS * TIMES;

/** The song's lyrics, as any player's come: a line for each verse, and its words. */
export function songLines(locale: Locale): LyricLine[] {
  return Array.from({ length: TIMES }, () => SONG[locale].verses)
    .flat()
    .map((text, at) => {
      const words = text.split(" ");
      const [from, each] = [at * VERSE_MS, (VERSE_MS * SUNG) / words.length];
      return { id: `demo${at}`, text, timestampMs: from, words: words.map((word, nth) => ({ text: word, startMs: Math.round(from + nth * each), endMs: Math.round(from + (nth + 1) * each) })) };
    });
}

/** What the window shows of it: as of any song of a player. */
export function demoView(locale: Locale, lines: LyricLine[], cover: string, clock: Clock): ViewState {
  return { ...initialView, status: "found", title: SONG[locale].title, artist: "Linea", lines, synced: true, clock, artwork: { status: "found", url: cover } };
}

/** It is about to play from the start, at `atMs`. */
export const songFrom = (atMs: number): Clock => ({ positionMs: 0, atMs, playing: true, durationMs: SONG_MS, rate: 1 });

/** The song's clock after a press of the window's own controls, which no other player hears of. Back and forward go by
 *  its verses. */
export function demoActs(clock: Clock, action: SurfaceAction, now: number): Clock {
  const positionMs = interpolatedPositionMs(clockInput(clock), now);
  const at = (ms: number, playing = clock.playing): Clock => ({ ...clock, positionMs: Math.min(SONG_MS - 1, Math.max(0, ms)), atMs: now, playing });
  const verse = Math.floor(positionMs / VERSE_MS);
  switch (action.kind) {
    case "playPause":
      return at(positionMs, !clock.playing);
    case "play":
      return at(positionMs, true);
    case "previous":
      return at((verse - 1) * VERSE_MS);
    case "next":
      return at((verse + 1) * VERSE_MS);
    case "seek":
      return at(action.positionMs);
  }
}

/** The form the song asks for at `ms`; `null`, the one there is. */
export const formAt = (ms: number): Form | null => FORM_OF_VERSE[Math.floor(ms / VERSE_MS)] ?? null;

/** The window's sizes in the demonstration, for who has none of their own: then they are theirs. */
export const DEMO_SIZES = { two: { width: 712, height: 470 }, one: { width: 332, height: 528 }, bar: 500 } as const;

const pair = ({ width, height }: Size): [number, number] => [width, height];
/** The window's settings while it plays: its own sizes, in two columns. None of them is kept. */
export const demoSettings = (own: WindowSettings): WindowSettings => ({ ...own, dockLocked: false, twoColumns: true, lastColumnSize: pair(DEMO_SIZES.one), lastWideSize: pair(DEMO_SIZES.two) });

/** Whether the person never had a window of their own. */
const untouched = (own: WindowSettings): boolean =>
  !own.dockLocked && !own.twoColumns && own.lastColumnSize === null && own.lastWideSize === null && own.lastPlayerSize === null;

/**
 * The settings from the first opening on: the person's own, but for what they did there, a form picked or a size given to
 * the window (`shown`, the demonstration's settings by its end). Who never had a window has the ones they saw, and starts
 * in two columns.
 */
export function seen(own: WindowSettings, picked: Form | null, shown: WindowSettings = demoSettings(own)): WindowSettings {
  const given = demoSettings(own);
  const size = (of: "lastColumnSize" | "lastWideSize") => (own[of] !== null && String(shown[of]) === String(given[of]) ? own[of] : shown[of]);
  const form: Form = picked ?? (own.dockLocked ? "bar" : own.twoColumns || untouched(own) ? "two" : "one");
  return {
    ...own,
    onboarded: true,
    dockLocked: form === "bar",
    twoColumns: form === "bar" ? own.twoColumns || untouched(own) : form === "two",
    lastColumnSize: size("lastColumnSize"),
    lastWideSize: size("lastWideSize"),
  };
}

// --- The places to listen ---

/** Rust `Offer` (`bridge/invite.rs`): the extension has no page yet, waits to be installed, or was here. */
export type Offer = "none" | "new" | "met";
export type Place = "spotify" | "appleMusic" | "ytmusic" | "youtube";
/** YouTube in the browser needs the extension, and is said only where there is a way to have it. */
export const placesFor = (offer: Offer): readonly Place[] => ["spotify", "appleMusic", "ytmusic", ...(offer === "none" ? [] : (["youtube"] as const))];
/** What a place has: a button to press, one that is on its way, or nothing left to do. */
export function placeState(place: Place, now: { account: Account | null; signIn: SignIn; offer: Offer }): "ask" | "busy" | "done" {
  if (place === "youtube") return now.offer === "met" ? "done" : "ask";
  if (place !== "ytmusic") return "done"; // heard with nothing to set up
  if (now.account === "in") return "done";
  return now.signIn === "opening" || now.signIn === "open" ? "busy" : "ask";
}

// --- The mark, and the line it comes undone into ---

type Point = readonly [number, number];

/** The mark's one stroke (`src-tauri/icons/app-icon.svg`): a start and six curves, in a box of 100 around `CENTRE`. */
const MARK: readonly Point[] = [[14, 73], [24, 73], [33, 71], [44, 57], [56, 42], [67, 30], [67, 18], [67, 9], [62, 4], [55, 4], [44, 4], [38, 22], [38, 45], [38, 64], [46, 73], [61, 73], [73, 73], [84, 73], [95, 73]];
const CENTRE: Point = [54.5, 38.5];

/** The drawing's own room, in the middle of any window and as big as it fits. */
const STAGE = { width: 712, height: 470 } as const;
const DRAWN = { x: 356, y: 196, scale: 1.75, stroke: 19.2 } as const;
/** Where the line ends up, and what it is there. */
const LINE = { from: 120, to: 592, y: 235, stroke: 2.4 } as const;

const stroke = (() => {
  const at = MARK.map(([x, y]): Point => [DRAWN.x + (x - CENTRE[0]) * DRAWN.scale, DRAWN.y + (y - CENTRE[1]) * DRAWN.scale]);
  const points: Point[] = [at[0]];
  for (let from = 0; from + 3 < at.length; from += 3) {
    for (let step = 1; step <= 60; step++) {
      const [t, u] = [step / 60, 1 - step / 60];
      const on = (axis: 0 | 1) => u ** 3 * at[from][axis] + 3 * u * u * t * at[from + 1][axis] + 3 * u * t * t * at[from + 2][axis] + t ** 3 * at[from + 3][axis];
      points.push([on(0), on(1)]);
    }
  }
  const far = [0];
  for (let i = 1; i < points.length; i++) far.push(far[i - 1] + Math.hypot(points[i][0] - points[i - 1][0], points[i][1] - points[i - 1][1]));
  return { points, far, length: far[far.length - 1], end: points[points.length - 1] };
})();

/** The place `far` along the stroke, which goes on straight past its end. */
function along(far: number): Point {
  if (far >= stroke.length) return [stroke.end[0] + far - stroke.length, stroke.end[1]];
  let i = 1;
  while (stroke.far[i] < far) i++;
  const share = (far - stroke.far[i - 1]) / (stroke.far[i] - stroke.far[i - 1] || 1);
  const [a, b] = [stroke.points[i - 1], stroke.points[i]];
  return [a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share];
}

const eased = (t: number) => (t <= 0 ? 0 : t >= 1 ? 1 : t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2);
const between = (ms: number, [from, to]: readonly [number, number]) => eased((ms - from) / (to - from));

/** When each part of it goes, in ms: the stroke is drawn, its name comes and goes, it runs off its own way into a line, and
 *  that opens. */
export const INK = { drawn: [250, 1_500], named: [1_150, 1_650], unnamed: [2_350, 2_650], runs: [2_500, 3_400], opens: [3_350, 4_450], sings: 4_200 } as const;
/** With music on already, nobody waits for it as long. */
export const SOONER_MS = 500;
/** How long it may hold for the lyrics of the song it opens onto. */
export const LYRICS_WITHIN_MS = 4_000;

const PIECES = 240;
/** The stroke at `ms`: how much of it is drawn, and its way. On its way to the line it slides along itself, and what is past
 *  its end is straight: nothing of it is ever a corner. */
export function inkAt(ms: number): { drawn: number; name: number; path: string; stroke: number } {
  const out = between(ms, INK.runs);
  const length = stroke.length + (LINE.to - LINE.from - stroke.length) * out;
  const [x, y] = [(LINE.from - stroke.end[0]) * out, (LINE.y - stroke.end[1]) * out];
  let path = "";
  for (let i = 0; i <= PIECES; i++) {
    const at = along(stroke.length * out + (length * i) / PIECES);
    path += `${i === 0 ? "M" : "L"}${(at[0] + x).toFixed(1)} ${(at[1] + y).toFixed(1)}`;
  }
  return { drawn: between(ms, INK.drawn), name: between(ms, INK.named) * (1 - between(ms, INK.unnamed)), path, stroke: DRAWN.stroke + (LINE.stroke - DRAWN.stroke) * out };
}

/** The stage in the middle of the window. */
export function stageIn(window: Size): { scale: number; x: number; y: number } {
  const scale = Math.min(window.width / STAGE.width, window.height / STAGE.height);
  return { scale, x: (window.width - STAGE.width * scale) / 2, y: (window.height - STAGE.height * scale) / 2 };
}

/** The opening at `ms`, in the window's own measures: the line goes from side to side, then its two edges leave each other
 *  until nothing is between them and the window's. `null`, not yet. */
export function openAt(ms: number, window: Size): { left: number; right: number; top: number; bottom: number; edges: number; over: boolean } | null {
  const open = between(ms, INK.opens);
  if (open === 0) return null;
  const { scale, x, y } = stageIn(window);
  const wide = Math.min(1, open / 0.3);
  const apart = open <= 0.12 ? 0 : eased((open - 0.12) / 0.88);
  const middle = y + LINE.y * scale;
  const past = LINE.stroke * 2;
  return {
    left: (x + LINE.from * scale) * (1 - wide),
    right: x + LINE.to * scale + (window.width - x - LINE.to * scale) * wide,
    top: middle - apart * (middle + past),
    bottom: middle + apart * (window.height - middle + past),
    edges: 1 - apart * 0.7,
    over: open === 1,
  };
}

/** All of the window but what is open (`clip-path`). */
export function around({ left, right, top, bottom }: { left: number; right: number; top: number; bottom: number }, { width, height }: Size): string {
  const corners = (x0: number, y0: number, x1: number, y1: number) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]].map(([x, y]) => `${x.toFixed(1)}px ${y.toFixed(1)}px`).join(", ");
  return `polygon(evenodd, ${corners(0, 0, width, height)}, ${corners(left, top, right, bottom)})`;
}
