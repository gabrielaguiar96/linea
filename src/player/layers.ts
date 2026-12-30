// Who is over whom where the clip and Linea's own pieces have the same place, in one rule: nothing is ever over an ad
// (YouTube's Required Minimum Functionality), from its very first frame, and in one column the rest of the time the
// controls and the lyrics are over the clip. The clip is a webview of its own: which of the two is over the other is
// `is_under`'s to say (src-tauri/src/ytmusic/place.rs), by what the screen keeps for it (`Kept.over`).
import type { Surface } from "../lib/surface";
import type { Rect } from "./layout";

/** The window's own rounded corners (`--panel-radius`). */
export const PANEL_RADIUS = 18;
/** Over everything of the window: the clip while an ad plays. */
export const FRONT = 90;

/** Something of Linea's has a place over the clip there. */
export const isOver = (surface: Surface): boolean => surface === "immersive" || surface === "clipColumn";

/** The clip's layer: over all the rest from the moment an ad is there, whether the window has made room for it or not. */
export const clipLayer = (surface: Surface, ad: boolean): number | undefined => (ad && isOver(surface) ? FRONT : undefined);

/** The corners of what is at `rect`, from the top left one and clockwise: the window's where it reaches them, and else `radius`. */
export function cornersAt(rect: Rect, window: { width: number; height: number }, radius: number, panel: number): [number, number, number, number] {
  const [left, top] = [rect.x < 0.5, rect.y < 0.5];
  const [right, bottom] = [rect.x + rect.width > window.width - 0.5, rect.y + rect.height > window.height - 0.5];
  const at = (reaches: boolean) => (reaches ? panel : radius);
  return [at(left && top), at(right && top), at(right && bottom), at(left && bottom)];
}

/** The `clip-path` of what fills `size` and is open at `rect`: twice covered is not painted. */
export function holeAt(rect: Rect, size: { width: number; height: number }): string {
  const corners = (x: number, y: number, width: number, height: number) => [[x, y], [x + width, y], [x + width, y + height], [x, y + height], [x, y]].map(([left, top]) => `${left}px ${top}px`).join(",");
  return `polygon(evenodd,${corners(0, 0, size.width, size.height)},${corners(rect.x, rect.y, rect.width, rect.height)})`;
}
