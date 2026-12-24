// Which surface the window shows, from its size and the lyrics: one rule, in one place (the old UI
// spread it over three files, and that is what made it "totally different").
import { wantsCompact } from "./autoCompact";
import { WIDTH_TWO_COLUMN_MIN } from "./design";
import { isDockSurface } from "./dock";
import type { LyricsPhase, NoLyricsCause } from "./lyricsPhase";
import type { LyricsStatus } from "./state";
import { fitPlayer } from "../player/fit";
import { PLAYER_DEFAULT_SIZE } from "../player/layout";

export type Surface = "idle" | "home" | "column" | "wide" | "bar" | "nolyrics" | "youtube";

export interface SurfaceInput {
  width: number;
  height: number;
  hasTrack: boolean;
  phase: LyricsPhase;
  dockLocked: boolean;
  /** Linea's YouTube player has its mode open (`state.player.shown`). */
  playerShown: boolean;
  /** The person is at Linea's Home. */
  home: boolean;
}

/**
 * - at Linea's Home: `home`, whatever plays;
 * - the YouTube mode open: `youtube`, before any other rule (the window grows to fit it);
 * - nothing playing: the locked bar stays a bar, otherwise `idle`;
 * - short (≤ 220 px) or the bar locked: `bar` (with or without lyrics);
 * - no lyrics: `nolyrics`, the fixed mini-player;
 * - otherwise by the width: `wide` from 640 px (`WIDTH_TWO_COLUMN_MIN`), `column` before.
 */
export function surfaceFor(input: SurfaceInput): Surface {
  if (input.home) return "home";
  if (input.playerShown) return "youtube";
  if (!input.hasTrack) return input.dockLocked ? "bar" : "idle";
  if (isDockSurface(input.height, input.dockLocked)) return "bar";
  if (input.phase === "none") return "nolyrics";
  return input.width >= WIDTH_TWO_COLUMN_MIN ? "wide" : "column";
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

/** What the window keeps across launches (Rust `Settings`). */
export interface WindowSettings {
  dockLocked: boolean;
  lastTallSize: [number, number] | null;
  /** The YouTube mode's window size, remembered. */
  lastPlayerSize: [number, number] | null;
}

/** The smallest window outside the YouTube mode and the mini-player (the bar and the mini-player must fit). */
export const WINDOW_MIN_SIZE: Size = { width: 320, height: 54 };

/** The window calls the page makes, in its own sizes. */
export interface PlayerWindowOps {
  setMaxSize(size: Size | null): Promise<void>;
  setSize(size: Size): Promise<unknown>;
  setMinSize(size: Size): Promise<void>;
}

/**
 * Entering the mode's window: no fixed size (the mini-player's, its least one too: 320 × 488 with no lyrics
 * held the 960 × 480 window at 488 tall, one time in twelve on GTK), the target, then the mode's minimum.
 * The size first: the target is never below the minimum (`playerSizeToKeep`), so the window lands in
 * one step, where a minimum raised first grows it on its own on macOS (measured: 600 × 70 → 600 × 520
 * → 600 × 600). The minimum (`playerMinSize`) is applied even when the resize fails, so the player never goes
 * without it.
 */
export async function enterPlayerWindow(ops: PlayerWindowOps, target: Size, min: Size): Promise<void> {
  try {
    await ops.setMaxSize(null);
    await ops.setMinSize(WINDOW_MIN_SIZE);
    await ops.setSize(target);
  } finally {
    await ops.setMinSize(min);
  }
}

/** The YouTube mode's size to remember: whole pixels, never below the mode's minimum (`playerMinSize`), the height as it is. */
export function playerSizeToKeep(size: Size, min: Size): [number, number] {
  return [Math.max(min.width, Math.round(size.width)), Math.max(min.height, Math.round(size.height))];
}

/**
 * Whether the window should be the fixed mini-player; `null` when the rule decides nothing and the
 * window keeps the size it has:
 * - in the YouTube mode, where the rule does nothing at all (releasing it would put back the 320 × 54
 *   minimum under the player);
 * - at Home it never is;
 * - before the saved settings arrive (`settingsLoaded`): until then a locked bar reads as unlocked, and
 *   a decision could pin the bar inside the mini-player's size;
 * - while the lyrics resolve: the window changes once, when the outcome is known (found: the size from
 *   before the mini-player; none: the mini-player), never there and back while a slow lookup runs.
 * Nothing playing is the mini-player too (spec 5.2, item 5), by the same rule and its debounce; the
 * locked bar with nothing playing is the `bar` surface, which stays a bar.
 */
export function compactFor(surface: Surface, lyricsPhase: string, settingsLoaded: boolean): boolean | null {
  if (surface === "youtube" || !settingsLoaded) return null;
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

/** `dock()`'s settings: the bar locked and the tall size to come back to; the rest is kept. */
export function dockedSettings<S extends WindowSettings>(settings: S, tall: Size): S {
  return { ...settings, dockLocked: true, lastTallSize: [Math.round(tall.width), Math.round(tall.height)] };
}

/**
 * Entering the YouTube mode: where to come back to (from the mini-player, the size before it, as
 * `dock()` does; otherwise the current size) and the size to open at: the saved one, never below the
 * mode's minimum (an older build's, or a hand-edited settings file), hugging the content with the width
 * leading (960 × 600 opens at 960 × 480) and whole on the screen it opens on (`fitPlayer`).
 */
export function playerEntry(input: {
  size: Size;
  compact: Size | null;
  sizeBeforeCompact: Size | null;
  lastPlayerSize: [number, number] | null;
  /** The mode's minimum here (`playerMinSize`) and the biggest window the screen holds. */
  min: Size;
  room: Size;
}): { back: Size; target: Size } {
  const back = input.compact !== null && input.sizeBeforeCompact !== null ? { ...input.sizeBeforeCompact } : { ...input.size };
  const kept = input.lastPlayerSize ? { width: input.lastPlayerSize[0], height: input.lastPlayerSize[1] } : PLAYER_DEFAULT_SIZE;
  const [width, height] = playerSizeToKeep(kept, input.min);
  const open = fitPlayer({ width, height }, { width, height }, input.room);
  return { back, target: { width: Math.max(input.min.width, open.width), height: Math.max(input.min.height, open.height) } };
}
