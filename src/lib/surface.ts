// Which surface the window shows, from its size and the lyrics: one rule, in one place (the old UI
// spread it over three files, and that is what made it "totally different").
import { wantsCompact } from "./autoCompact";
import { dockLockAfterResize, isDockSurface } from "./dock";
import type { LyricsPhase, NoLyricsCause } from "./lyricsPhase";
import type { LyricsStatus } from "./state";
import { twoColumnProgress } from "./twoColumn";
import { PLAYER_DEFAULT_SIZE } from "../player/layout";

export type Surface = "idle" | "column" | "wide" | "bar" | "nolyrics" | "youtube";

export interface SurfaceInput {
  width: number;
  height: number;
  hasTrack: boolean;
  phase: LyricsPhase;
  dockLocked: boolean;
  /** Linea's YouTube player has its mode open (`state.player.shown`). */
  playerShown: boolean;
}

/**
 * - the YouTube mode open: `youtube`, before any other rule (the window grows to fit it);
 * - nothing playing: `idle`;
 * - short (≤ 220 px) or the bar locked: `bar` (with or without lyrics);
 * - no lyrics: `nolyrics`, the fixed mini-player;
 * - otherwise the 1↔2 column morph: `wide` past its midpoint, `column` before.
 */
export function surfaceFor(input: SurfaceInput): Surface {
  if (input.playerShown) return "youtube";
  if (!input.hasTrack) return "idle";
  if (isDockSurface(input.height, input.dockLocked)) return "bar";
  if (input.phase === "none") return "nolyrics";
  return twoColumnProgress(input.width) > 0.5 ? "wide" : "column";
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

/**
 * The bar lock after a resize: dragging the bar taller than a bar leaves it, but never in the
 * YouTube mode (growing from the bar to the player's size must not forget the bar it came from).
 */
export function dockLockOnResize(surface: Surface, locked: boolean, height: number): boolean {
  if (surface === "youtube") return locked;
  return dockLockAfterResize(locked, height);
}

/**
 * Whether the window should be the fixed mini-player; `null` in the YouTube mode, where the rule
 * does nothing at all (releasing it would put back the 320 × 54 minimum under the player).
 */
export function compactFor(surface: Surface, lyricsPhase: string): boolean | null {
  if (surface === "youtube") return null;
  return wantsCompact(lyricsPhase, false, surface === "bar");
}

/** `dock()`'s settings: the bar locked and the tall size to come back to; the rest is kept. */
export function dockedSettings<S extends WindowSettings>(settings: S, tall: Size): S {
  return { ...settings, dockLocked: true, lastTallSize: [Math.round(tall.width), Math.round(tall.height)] };
}

/**
 * Entering the YouTube mode: where to come back to (from the mini-player, the size before it, as
 * `dock()` does; otherwise the current size) and the size to open at.
 */
export function playerEntry(input: {
  size: Size;
  compact: Size | null;
  sizeBeforeCompact: Size | null;
  lastPlayerSize: [number, number] | null;
}): { back: Size; target: Size } {
  const back = input.compact !== null && input.sizeBeforeCompact !== null ? { ...input.sizeBeforeCompact } : { ...input.size };
  const [width, height] = input.lastPlayerSize ?? [PLAYER_DEFAULT_SIZE.width, PLAYER_DEFAULT_SIZE.height];
  return { back, target: { width, height } };
}
