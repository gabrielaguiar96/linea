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
