// Which surface the window shows, from its size and the lyrics: one rule, in one place (the old UI
// spread it over three files, and that is what made it "totally different").
import { isDockSurface } from "./dock";
import type { LyricsPhase, NoLyricsCause } from "./lyricsPhase";
import type { LyricsStatus } from "./state";
import { twoColumnProgress } from "./twoColumn";

export type Surface = "idle" | "column" | "wide" | "bar" | "nolyrics";

export interface SurfaceInput {
  width: number;
  height: number;
  hasTrack: boolean;
  phase: LyricsPhase;
  dockLocked: boolean;
}

/**
 * - nothing playing: `idle`;
 * - short (≤ 220 px) or the bar locked: `bar` (with or without lyrics);
 * - no lyrics: `nolyrics`, the fixed mini-player;
 * - otherwise the 1↔2 column morph: `wide` past its midpoint, `column` before.
 */
export function surfaceFor(input: SurfaceInput): Surface {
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
