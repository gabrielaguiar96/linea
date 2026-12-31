// Which surface the window shows, from its form (`formOf`) and the lyrics: one rule, in one place (the old UI
// spread it over three files, and that is what made it "totally different").
import { wantsCompact } from "./autoCompact";
import type { Form } from "./forms";
import type { LyricsPhase, NoLyricsCause } from "./lyricsPhase";
import type { LyricsStatus } from "./state";

export type Surface = "idle" | "home" | "column" | "wide" | "bar" | "nolyrics" | "immersive" | "clipColumn" | "youtube" | "attached";

/** The surfaces that show the clip: one column with the lyrics on it, with them under it, and two columns. */
export const isClip = (surface: Surface): surface is "immersive" | "clipColumn" | "youtube" => surface === "immersive" || surface === "clipColumn" || surface === "youtube";

export interface SurfaceInput {
  form: Form;
  hasTrack: boolean;
  phase: LyricsPhase;
  dockLocked: boolean;
  /** The tall forms show the clip of Linea's player (`recordingOf`). */
  clip: boolean;
  /** In one column the lyrics are on it (`WindowSettings`). */
  lyricsOnVideo: boolean;
  /** The window has the mini-player's fixed size, or has not left it yet: no form of its own, and no room for a clip. */
  mini: boolean;
  /** The person is at Linea's Home. */
  home: boolean;
}

/**
 * Never `attached`: the strip on the browser's video is no size of the window (`App.svelte`, `strip`).
 * - at Linea's Home: `home`, whatever plays;
 * - nothing playing: the locked bar stays a bar, otherwise `idle`;
 * - a bar: `bar` (with or without lyrics);
 * - with the clip, with or without lyrics: `youtube` in two columns; in one, `immersive` with the lyrics on it and
 *   `clipColumn` with them under it;
 * - no lyrics: `nolyrics`, the fixed mini-player;
 * - otherwise `wide` in two columns, `column` in one.
 */
export function surfaceFor(input: SurfaceInput): Surface {
  if (input.home) return "home";
  if (!input.hasTrack) return input.dockLocked ? "bar" : "idle";
  if (input.form === "bar") return "bar";
  const two = input.form === "two";
  if (input.clip && !input.mini) return two ? "youtube" : input.lyricsOnVideo ? "immersive" : "clipColumn";
  if (input.phase === "none") return "nolyrics";
  return two ? "wide" : "column";
}

/** The core's lyrics status in the ported phases: a source failure reads "stalled" (retry offered). */
export function lyricsPhaseFor(status: LyricsStatus): { phase: LyricsPhase; cause: NoLyricsCause } {
  switch (status) {
    case "idle":
      return { phase: "idle", cause: "track" };
    case "loading":
      return { phase: "resolving", cause: "track" };
    case "found":
      return { phase: "found", cause: "track" };
    case "not-found":
      return { phase: "none", cause: "track" };
    case "retrying":
      return { phase: "none", cause: "stalled" };
  }
}

type Size = { width: number; height: number };

/** The smallest window outside the mini-player (the bar and the mini-player must fit). */
export const WINDOW_MIN_SIZE: Size = { width: 320, height: 54 };

/** The window can have this size; the stub of a window minimized on Windows (160 × 28, or 0 × 0) is under the smallest,
 *  and drawn as a size it made the window a bar for a moment when it came back. A pixel less is rounding, in a scaled one. */
export const isWindowSize = (size: Size) => size.width >= WINDOW_MIN_SIZE.width - 1 && size.height >= WINDOW_MIN_SIZE.height - 1;

/** The size of two columns with the clip to remember: whole pixels, never below the mode's minimum (`playerMinSize`), the height as it is. */
export function playerSizeToKeep(size: Size, min: Size): [number, number] {
  return [Math.max(min.width, Math.round(size.width)), Math.max(min.height, Math.round(size.height))];
}

/**
 * Whether the window should be the fixed mini-player; `null` when the rule decides nothing and the
 * window keeps the size it has:
 * - with the clip, which has a screen without lyrics too;
 * - on the browser's video;
 * - at Home it never is;
 * - before the saved settings arrive (`settingsLoaded`): until then a locked bar reads as unlocked, and
 *   a decision could pin the bar inside the mini-player's size;
 * - while the lyrics resolve: the window changes once, when the outcome is known (found: the size from
 *   before the mini-player; none: the mini-player), never there and back while a slow lookup runs.
 * Nothing playing is the mini-player too (spec 5.2, item 5), by the same rule and its debounce; the
 * locked bar with nothing playing is the `bar` surface, which stays a bar.
 */
export function compactFor(surface: Surface, lyricsPhase: string, settingsLoaded: boolean): boolean | null {
  if (isClip(surface) || surface === "attached" || !settingsLoaded) return null;
  if (surface === "home") return false;
  if (surface === "idle") return true;
  if (lyricsPhase === "resolving") return null;
  return wantsCompact(lyricsPhase, false, surface === "bar");
}

/** The window calls that move the mini-player from one of its sizes to another. */
export interface FixedWindowOps {
  setMinSize(size: Size): Promise<void>;
  setMaxSize(size: Size): Promise<void>;
  setSize(size: Size): Promise<unknown>;
}

/**
 * The window fixed at `to`, by equal least and most sizes (not `setResizable(false)`: on GTK that pins the
 * window to whatever size it has at that instant, swallowing the resize still in flight, measured). From the
 * mini-player at another size (`from`), the limits first open to hold both, since the window is still held at
 * the old one; a free window (`null`) takes the size, then the limits.
 */
export async function fixWindowAt(ops: FixedWindowOps, from: Size | null, to: Size): Promise<void> {
  if (from !== null) {
    await ops.setMinSize({ width: Math.min(from.width, to.width), height: Math.min(from.height, to.height) });
    await ops.setMaxSize({ width: Math.max(from.width, to.width), height: Math.max(from.height, to.height) });
  }
  await ops.setSize(to);
  await ops.setMinSize(to);
  await ops.setMaxSize(to);
}
