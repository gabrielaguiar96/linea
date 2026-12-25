// A pill's text over the lyrics, where it is a cue: something said once, gone after `SYNC_CUE_MS`.
import { SYNC_CUE_MS, shownSyncPill } from "./syncPill";

export interface CueInput {
  text: string | null;
  cue: boolean;
  /** What the cue is about: another one, by identity, says it again even where the words are the same. */
  key: unknown;
}

/**
 * The text now (`null`: no pill), read in a component's script (it holds a timer). With `hold`, a cue never goes (the
 * gallery's fixtures: a shot of one must not depend on the clock).
 */
export function cued(read: () => CueInput, options: { hold?: boolean } = {}): { readonly text: string | null } {
  const key = $derived(read().key);
  const text = $derived(read().text);
  const cue = $derived(read().cue);
  let shownMs = $state(0);
  $effect(() => {
    void key;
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
