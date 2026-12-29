// What the window's panel shows (the lyrics, Linea's queue or the YouTube Music search), and that search: one for the
// window's life, so a change of form or of panel keeps the open one, what was typed and what was found.
import { tick } from "svelte";
import type { SearchSession } from "./search";

/** The top bar's tabs. */
export type PlayerPanel = "lyrics" | "queue" | "search";

export class Panels {
  #panel = $state<PlayerPanel>("lyrics");
  /** Where the person left the open queue; `null`, it goes with the music (`queueFollow`). A song with no lyrics has another
   *  screen, with a list of its own: it goes on from there. */
  queueAt: number | null = null;
  /** The search of Home's own field, while Home is there. */
  home: SearchSession | null = null;
  /** Who opened the panel, to have the focus back: a tab (there may be another one of it by then), or what had the focus. */
  #opener: PlayerPanel | Element | null = null;
  /** The result chosen, until the window is on it: another press waits, and the search stays open meanwhile (closing it
   *  at once gave the mini-player its small size back for an instant, on the way to the song's screen). */
  chosen = $state<string | null>(null);

  constructor(
    readonly search: SearchSession,
    first: PlayerPanel = "lyrics",
  ) {
    this.panel = first;
  }

  get panel(): PlayerPanel {
    return this.#panel;
  }
  set panel(panel: PlayerPanel) {
    if (panel !== "queue") this.queueAt = null;
    if (panel === "lyrics") this.#opener = null;
    this.#panel = panel;
  }

  /** A tab pressed: the open one closes, back to the lyrics. */
  press(tab: PlayerPanel) {
    this.panel = this.panel === tab ? "lyrics" : tab;
    if (this.panel !== "lyrics") this.#opener = tab;
  }

  /** To the search, to type in it at once: Home's own field, or the panel's. Over an open queue, the opener is still the queue's. */
  async goSearch(home: boolean) {
    const field = home ? "[data-home-search]" : "[data-search-input]";
    const from = document.activeElement;
    const opener = this.panel === "lyrics" && !from?.matches(field) ? from : this.#opener;
    this.panel = home ? "lyrics" : "search";
    this.#opener = opener;
    await tick();
    const input = document.querySelector<HTMLInputElement>(field);
    input?.focus();
    input?.select();
  }

  /** What is open closes, back to the lyrics or to Home's shelves, and who opened it has the focus. */
  async close(home: boolean) {
    const open = this.panel !== "lyrics";
    if (!open && !home) return;
    if (!open) this.home?.clear();
    const [opener, had] = [this.#opener, document.activeElement];
    this.panel = "lyrics";
    await tick();
    // As it was with nobody at the keyboard: Home's field, which stays, lets it go.
    const back = typeof opener === "string" ? document.querySelector(`[data-player-tab="${opener}"]`) : opener;
    if (back instanceof HTMLElement && back.isConnected && back !== document.body) back.focus();
    else if (had instanceof HTMLElement && had.matches("input")) had.blur();
  }
}
