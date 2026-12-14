// Which surface the window shows, from its size and the lyrics: one rule, in one place (the old UI
// spread it over three files, and that is what made it "totally different").
import { restoreStillValid, wantsCompact } from "./autoCompact";
import { dockLockAfterResize, isDockSurface } from "./dock";
import type { LyricsPhase, NoLyricsCause } from "./lyricsPhase";
import type { LyricsStatus } from "./state";
import { twoColumnProgress } from "./twoColumn";
import { PLAYER_DEFAULT_SIZE, PLAYER_MIN_SIZE } from "../player/layout";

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
 * YouTube mode (growing from the bar to the player's size must not forget the bar it came from),
 * nor while `leaving` it: the surface is the bar again before the window is, and a resize event
 * still at the player's size (whenever it comes) is not the owner dragging the bar taller.
 */
export function dockLockOnResize(surface: Surface, locked: boolean, height: number, leaving = false): boolean {
  if (surface === "youtube" || leaving) return locked;
  return dockLockAfterResize(locked, height);
}

/**
 * Whether leaving the YouTube mode is over at `size`: there was no size to go back to, or the
 * window already is at the one it goes back to.
 */
export function leaveLanded(size: Size, back: Size | null): boolean {
  return back === null || restoreStillValid(size, back);
}

/**
 * The bar lock's guard while leaving the YouTube mode (the surface is the bar again before the
 * window is): `leaving` from the leave until the resize back is asked, then `requested` through
 * the first resize event after that request, whatever its size. That event is the window landing
 * back or, when the window manager refuses the resize, its answer or the owner's first drag: it
 * never unlocks, and it ends the guard. The guard never waits for the window to reach a size.
 */
export type LeaveGuard = "off" | "leaving" | "requested";

/** The guard once the resize back is asked at `size`: none when no resize happens (nowhere to go
 *  back to, or already there), since no event would end it. */
export function leaveGuardAfterRequest(size: Size, back: Size | null): LeaveGuard {
  return leaveLanded(size, back) ? "off" : "requested";
}

/** One resize event under the guard: whether it is `guarded` (it cannot unlock the bar), and the guard after it. */
export function resizeUnderLeaveGuard(guard: LeaveGuard): { guarded: boolean; next: LeaveGuard } {
  if (guard === "off") return { guarded: false, next: "off" };
  return { guarded: true, next: guard === "requested" ? "off" : "leaving" };
}

/** The YouTube mode's size to remember: whole pixels, never below the mode's minimum. */
export function playerSizeToKeep(size: Size): [number, number] {
  return [Math.max(PLAYER_MIN_SIZE.width, Math.round(size.width)), Math.max(PLAYER_MIN_SIZE.height, Math.round(size.height))];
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
 * `dock()` does; otherwise the current size) and the size to open at, never below the mode's
 * minimum (a saved size from an older build, or a hand-edited settings file).
 */
export function playerEntry(input: {
  size: Size;
  compact: Size | null;
  sizeBeforeCompact: Size | null;
  lastPlayerSize: [number, number] | null;
}): { back: Size; target: Size } {
  const back = input.compact !== null && input.sizeBeforeCompact !== null ? { ...input.sizeBeforeCompact } : { ...input.size };
  const [width, height] = playerSizeToKeep(
    input.lastPlayerSize ? { width: input.lastPlayerSize[0], height: input.lastPlayerSize[1] } : PLAYER_DEFAULT_SIZE,
  );
  return { back, target: { width, height } };
}
