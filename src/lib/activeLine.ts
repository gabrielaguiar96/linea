// The active line, on the client: the instrumental rows exist only here (`instrumentalDisplayLines`),
// so the core's index cannot point at them. Same rule as the core's `active_line_index`.
import type { LyricLine } from "./instrumental";

/** The line with the latest start (track time `timestampMs + calibrationOffsetMs`) at or before `positionMs`. */
export function activeLineId(lines: readonly LyricLine[], positionMs: number, calibrationOffsetMs: number, synced: boolean): string | null {
  if (!synced) return null;
  let best: { id: string; start: number } | null = null;
  for (const line of lines) {
    if (line.timestampMs === undefined || line.timestampMs === null) continue;
    const start = line.timestampMs + calibrationOffsetMs;
    if (start <= positionMs && (best === null || start >= best.start)) best = { id: line.id, start };
  }
  return best?.id ?? null;
}
