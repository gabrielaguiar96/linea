// The pill as both surfaces show it: `syncPill`'s text, a cue gone after `SYNC_CUE_MS`. App.svelte is
// its one owner and hands the text to the regular window (`PlayingTwoCol`) and to the YouTube
// mode (`PlayerLyrics`).
import { SYNC_CUE_MS, shownSyncPill, syncPill, syncPillIsCue } from "./syncPill";
import type { SyncStatus } from "./state";

export interface SyncPillInput {
  /** The shown lines: a new array per track and per change of their times (`applyState` keeps it
   *  otherwise), so a cue starts again for each track even when its text is the same. */
  lines: readonly unknown[];
  synced: boolean;
  sync: SyncStatus | null;
}

/**
 * The pill's text now (`null`: no pill), read in a component's script (it holds a timer). With `hold`, a
 * cue never goes (the gallery's fixtures: a shot of an ended sync must not depend on the clock).
 */
export function cuedSyncPill(read: () => SyncPillInput, options: { hold?: boolean } = {}): { readonly text: string | null } {
  const lines = $derived(read().lines);
  const text = $derived(syncPill(lines.length > 0, read().synced, read().sync));
  const cue = $derived(syncPillIsCue(read().synced, read().sync));
  let shownMs = $state(0);
  $effect(() => {
    void text;
    void lines;
    shownMs = 0;
    if (!cue || text === null || options.hold) return;
    const timer = setTimeout(() => (shownMs = SYNC_CUE_MS), SYNC_CUE_MS);
    return () => clearTimeout(timer);
  });
  return {
    get text() {
      return shownSyncPill(text, cue, shownMs);
    },
  };
}
