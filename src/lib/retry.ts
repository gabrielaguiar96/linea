// "Try again" on lyrics that did not load: the core resolves them once, now (`retry_lyrics`).
import { invoke } from "@tauri-apps/api/core";

/**
 * Asks the core to resolve the current track's lyrics again, now. `true` when they were found; a call
 * that rejects (the core gone) is `false`, never a throw: the screen only waits for the answer.
 */
export async function retryLyrics(call: (command: string) => Promise<boolean> = (command) => invoke<boolean>(command)): Promise<boolean> {
  try {
    return await call("retry_lyrics");
  } catch {
    return false;
  }
}

/**
 * The pill's retry is still running for `track`: it was pressed on that track and the state still says
 * its lyrics are none. A "found" answer clears it only when the state shows the lyrics (the next tick),
 * so the enabled pill and the "did not load" line never come back in between; a "not found" answer
 * clears it at once (the App's `retryNow`).
 */
export function retryShown(retryingTrack: string | null, track: string, lyricsPhase: string): boolean {
  return retryingTrack !== null && retryingTrack === track && lyricsPhase === "none";
}
