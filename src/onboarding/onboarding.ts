// The first opening's rules: its scenes, where the line that becomes the window is in each, and what each place to listen
// has to say. Drawn on a stage of the size Home opens at, scaled to the window (`stageIn`).
import type { Account, SignIn } from "../home/home";
import type { Form, WindowSettings } from "../lib/forms";
import type { Locale } from "../lib/i18n";
import type { Size } from "../player/fit";

/** The mark, a lyric, the window's forms, where the person listens, and the wait for a song. */
export type Scene = "mark" | "lyric" | "forms" | "places" | "play";
export const SCENES: readonly Scene[] = ["mark", "lyric", "forms", "places", "play"];
export const sceneAfter = (scene: Scene): Scene => SCENES[Math.min(SCENES.indexOf(scene) + 1, SCENES.length - 1)];

export const STAGE = { width: 712, height: 470 } as const;
export type Box = { x: number; y: number; width: number; height: number };

/** The stage in the middle of the window, as big as it fits. */
export function stageIn(window: Size): { scale: number; x: number; y: number } {
  const scale = Math.min(window.width / STAGE.width, window.height / STAGE.height);
  return { scale, x: (window.width - STAGE.width * scale) / 2, y: (window.height - STAGE.height * scale) / 2 };
}
/** The whole window, in the stage's own measures. */
export function windowBox(window: Size): Box {
  const { scale, x, y } = stageIn(window);
  return { x: -x / scale, y: -y / scale, width: window.width / scale, height: window.height / scale };
}

/** What the window is shown as: a form of its own, or the strip on the browser's video, which only the extension gives. */
export type Shown = Form | "strip";
export const shownForms = (offer: Offer): readonly Shown[] => (offer === "none" ? ["one", "two", "bar"] : ["one", "two", "bar", "strip"]);
export const after = (forms: readonly Shown[], shown: Shown): Shown => forms[(forms.indexOf(shown) + 1) % forms.length];
/** How long each one stays, until the person picks one. */
export const FORM_MS = 2_600;

/** The video the strip is on. */
export const VIDEO: Box = { x: 126, y: 52, width: 460, height: 259 };

/** The line of the mark, which every other shape comes out of. */
export const LINE: Box = { x: 266, y: 262, width: 180, height: 3 };
export type HeroShape = {
  box: Box;
  radius: string;
  /** The lyrics' place in it, their type, and the row the current line is on. */
  lyrics: Box & { px: number; row: number; at: number; melts: boolean };
  cover: { x: number; y: number; side: number; radius: number; shows: boolean };
  title: { x: number; y: number; shows: boolean };
};
export function heroShape(shown: Shown | "full", window: Size): HeroShape {
  switch (shown) {
    case "full":
      return {
        box: windowBox(window),
        radius: "0px",
        lyrics: { x: 64, y: 62, width: 620, height: 304, px: 46, row: 68, at: 1.5, melts: true },
        cover: { x: 64, y: 400, side: 48, radius: 10, shows: true },
        title: { x: 126, y: 405, shows: true },
      };
    case "one":
      return {
        box: { x: 256, y: 36, width: 200, height: 304 },
        radius: "16px",
        lyrics: { x: 18, y: 14, width: 180, height: 200, px: 16.5, row: 32, at: 2, melts: true },
        cover: { x: 18, y: 248, side: 38, radius: 8, shows: true },
        title: { x: 66, y: 249, shows: true },
      };
    case "two":
      return {
        box: { x: 126, y: 62, width: 460, height: 252 },
        radius: "16px",
        lyrics: { x: 216, y: 14, width: 236, height: 222, px: 20, row: 38, at: 2, melts: true },
        cover: { x: 26, y: 26, side: 156, radius: 10, shows: true },
        title: { x: 26, y: 194, shows: true },
      };
    case "bar":
      return {
        box: { x: 146, y: 270, width: 420, height: 56 },
        radius: "16px",
        lyrics: { x: 64, y: 0, width: 340, height: 56, px: 18, row: 56, at: 0, melts: false },
        cover: { x: 10, y: 10, side: 36, radius: 7, shows: true },
        title: { x: 64, y: 70, shows: false },
      };
    case "strip":
      return {
        box: { x: VIDEO.x, y: VIDEO.y + VIDEO.height - 54, width: 318, height: 54 },
        radius: "0 14px 0 14px",
        lyrics: { x: 20, y: 0, width: 290, height: 54, px: 19, row: 54, at: 0, melts: false },
        cover: { x: -50, y: 10, side: 34, radius: 7, shows: false },
        title: { x: 20, y: 70, shows: false },
      };
  }
}

/** The song of the demonstration, Linea's own: no lyric of anybody else's is in the app. */
export const DEMO: Record<Locale, { title: string; lines: readonly string[] }> = {
  "pt-BR": {
    title: "Noite adentro",
    lines: ["Acende a luz da sala", "que a noite começou", "a música não para", "e a letra me encontrou", "fica mais um pouco", "que o refrão chegou"],
  },
  en: {
    title: "Into the night",
    lines: ["Leave a light on", "the night just began", "the music won't stop", "and the words found me", "stay a little longer", "here comes the chorus"],
  },
};
/** How long each of its lines lasts, and how much of that is sung. */
export const LINE_MS = 2_500;
const SUNG = 0.86;
/** The line at `ms`, and how far each of its words is sung, from 0 to 1. It goes around. */
export function sungAt(lines: readonly string[], ms: number): { line: number; words: number[] } {
  const at = Math.max(0, ms) / LINE_MS;
  const line = Math.floor(at) % lines.length;
  const words = lines[line].split(" ");
  const sung = ((at % 1) / SUNG) * words.length;
  return { line, words: words.map((_, word) => Math.min(1, Math.max(0, sung - word))) };
}

/** Rust `Offer` (`bridge/invite.rs`): the extension has no page yet, waits to be installed, or was here. */
export type Offer = "none" | "new" | "met";
export type Place = "ytmusic" | "browser" | "players";
/** The places to listen: the browser's needs the extension, and is said only where there is a way to have it. */
export const placesFor = (offer: Offer): readonly Place[] => (offer === "none" ? ["ytmusic", "players"] : ["ytmusic", "browser", "players"]);
/** What a place has: a button to press, one that is on its way, or nothing left to do. */
export function placeState(place: Place, now: { account: Account | null; signIn: SignIn; offer: Offer }): "ask" | "busy" | "done" {
  if (place === "players") return "done"; // any player is heard with nothing to set up
  if (place === "browser") return now.offer === "met" ? "done" : "ask";
  if (now.account === "in") return "done";
  return now.signIn === "opening" || now.signIn === "open" ? "busy" : "ask";
}

/** How long a song that plays may keep the last scene waiting for its lyrics. */
export const LYRICS_WITHIN_MS = 4_000;

/** Whether the person never had a window of their own: the first song is then seen in two columns, in the window there is. */
export const untouched = (settings: WindowSettings): boolean =>
  !settings.dockLocked && !settings.twoColumns && settings.lastColumnSize === null && settings.lastWideSize === null && settings.lastPlayerSize === null;

/** All of the window but `hole`, which opens from the line until nothing is left (`clip-path`). */
export function around(hole: Box, window: Size): string {
  const corners = ({ x, y, width, height }: Box) =>
    [[x, y], [x + width, y], [x + width, y + height], [x, y + height], [x, y]].map(([left, top]) => `${left.toFixed(1)}px ${top.toFixed(1)}px`).join(", ");
  return `polygon(evenodd, ${corners({ x: 0, y: 0, ...window })}, ${corners(hole)})`;
}
/** The wait's line, in the window's own measures: where that opening starts. */
export const WAVE = { x: 226, y: 278, width: 260 } as const;
export function waveIn(window: Size): Box {
  const { scale, x, y } = stageIn(window);
  return { x: x + WAVE.x * scale, y: y + WAVE.y * scale - 1, width: WAVE.width * scale, height: 2 };
}
/** The line as it waits, `lift` high. */
export function wavePath(ms: number, lift: number): string {
  let path = "M";
  for (let x = WAVE.x; x <= WAVE.x + WAVE.width; x += 4) {
    const along = (x - WAVE.x) / WAVE.width;
    const swell = Math.sin(along * Math.PI) ** 2 * lift;
    path += `${x} ${(WAVE.y + swell * (Math.sin(along * 17 + ms / 210) * 7 + Math.sin(along * 31 - ms / 150) * 4)).toFixed(1)} `;
  }
  return path.trim();
}
