// The window's own keys, one table for every screen: Space plays and pauses, Ctrl+F (⌘F on a Mac) opens the search, and Esc
// closes the search or the queue. `App` does what they say, for the window and for the YouTube Music page alike (`KEY_EVENT`).

export type WindowKey = "play" | "search" | "close";

/** A key of the three pressed with the focus in the YouTube Music page, a webview of its own: Rust says which
 *  (`ytmusic/page.js`, "Linea's keys", which leaves them to an ad while there is one). */
export const KEY_EVENT = "linea://page-key";

/** Where Space is a letter, or the press of what has the focus. A slider and the lyrics' own scroller have no use for it. */
const TAKES_SPACE = "input, textarea, select, [contenteditable], button, a[href], summary, [role=button]";

export const onMac = (): boolean => /Mac/.test(globalThis.navigator?.platform ?? "");

/** Which of the three it is; `null`, none, or one that is somebody else's. */
export function windowKey(event: KeyboardEvent, mac: boolean): WindowKey | null {
  // Esc and Space may be the choice of a word being written (Japanese, Chinese, Korean).
  if (event.defaultPrevented || event.isComposing || event.altKey || event.shiftKey) return null;
  const letter = event.key.toLowerCase();
  // By the key's place too, where the layout has another alphabet.
  const isF = letter === "f" || (event.code === "KeyF" && !/^[a-z]$/.test(letter));
  if (event.ctrlKey || event.metaKey) return isF && event.ctrlKey !== event.metaKey && event.metaKey === mac ? "search" : null;
  if (event.key === "Escape") return "close";
  if (event.key !== " " || (event.target as Partial<Element> | null)?.closest?.(TAKES_SPACE)) return null;
  return "play";
}

/** A button's tip with its key: "Search (Ctrl+F)". */
export function withKey(tip: string, key: Exclude<WindowKey, "play">): string {
  return `${tip} (${key === "close" ? "Esc" : onMac() ? "⌘F" : "Ctrl+F"})`;
}
