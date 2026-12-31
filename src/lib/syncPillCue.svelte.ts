// The window's pill: `pillFace`, a cue gone after `SYNC_CUE_MS`. App.svelte is its one owner and hands it to `Playing`.
import { type PillFace, type PillInput, SYNC_CUE_MS, pillFace, shownSyncPill } from "./syncPill";

/**
 * The pill now (`null`: none), read in a component's script (it holds a timer). With `hold`, a
 * cue never goes (the gallery's fixtures: a shot of an ended sync must not depend on the clock).
 */
export function cuedSyncPill(read: () => PillInput, options: { hold?: boolean } = {}): { readonly face: PillFace | null } {
  const lines = $derived(read().lines);
  const face = $derived(pillFace(read()));
  // Strings and booleans, which only tell of a change: the face is a new object at every state (4 Hz).
  const text = $derived(face?.text ?? null);
  const cue = $derived(face?.cue ?? false);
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
    get face() {
      return shownSyncPill(text, cue, shownMs) === null ? null : face;
    },
  };
}
