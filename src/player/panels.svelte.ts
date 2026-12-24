// What the window's panel shows (the lyrics, Linea's queue or the YouTube Music search), and that search: one for the
// window's life, so a change of form or of panel keeps the open one, what was typed and what was found.
import type { SearchSession } from "./search";

/** The top bar's tabs. */
export type PlayerPanel = "lyrics" | "queue" | "search";

export class Panels {
  panel = $state<PlayerPanel>("lyrics");
  /** The result chosen, until the window is on it: another press waits, and the search stays open meanwhile (closing it
   *  at once gave the mini-player its small size back for an instant, on the way to the song's screen). */
  chosen = $state<string | null>(null);

  constructor(
    readonly search: SearchSession,
    first: PlayerPanel = "lyrics",
  ) {
    this.panel = first;
  }

  /** A tab pressed: the open one closes, back to the lyrics. */
  press(tab: PlayerPanel) {
    this.panel = this.panel === tab ? "lyrics" : tab;
  }
}
