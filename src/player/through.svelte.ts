import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** Its two frames, and no longer than this: a window that nobody sees draws none. */
const FRAMES_MS = 100;

/** What was last changed on the screen is painted. */
export function painted(): Promise<void> {
  if (document.hidden) return Promise.resolve();
  return new Promise((resolve) => {
    setTimeout(resolve, FRAMES_MS);
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  });
}

/**
 * Linea's page is over the clip, in the forms with controls there, and its background is open in the clip's place, by Rust's word
 * alone (`linea://video-through`; `Driver::goes_to`): the page that plays never leaves or moves from under it before the
 * background is painted back, nor goes under it, as an ad ends, before it is painted open. Rust is told so here. One for the whole window: a screen that comes or goes misses nothing of it.
 */
class Through {
  open = $state(false);

  follow(): Promise<() => void> {
    return listen<{ open: boolean; turn: number }>("linea://video-through", ({ payload: { open, turn } }) => {
      this.open = open;
      void painted().then(() => invoke("player_covered", { turn }));
    });
  }
}
export const through = new Through();
