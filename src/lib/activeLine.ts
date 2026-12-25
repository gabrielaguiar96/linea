// The active line, on the client: the instrumental rows exist only here (`instrumentalDisplayLines`),
// so the core's index cannot point at them. Same rule as the core's `active_line_index`.
import { STATE_TICK_MS } from "./autoCompact";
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

/**
 * How far back the clock may go with the lit line left lit. The state comes every `STATE_TICK_MS` and the screen counts on
 * by itself in between, so a clock that stopped (a pause, a song going on in its other recording) is told a little late: near
 * a line's start the next one was lit, went out and came back.
 */
export const CLOCK_SLACK_MS = 2 * STATE_TICK_MS;

/** The active line, but `lit`, the one on the screen, while it starts no more than `CLOCK_SLACK_MS` from here, whatever starts in between. */
export function steadyLineId(lines: readonly LyricLine[], lit: string | null, positionMs: number, calibrationOffsetMs: number, synced: boolean): string | null {
  const active = activeLineId(lines, positionMs, calibrationOffsetMs, synced);
  if (!synced || lit === null || lit === active) return active;
  const start = lines.find((line) => line.id === lit)?.timestampMs;
  if (start === undefined || start === null) return active;
  const early = start + calibrationOffsetMs - positionMs;
  return early > 0 && early <= CLOCK_SLACK_MS ? lit : active;
}
