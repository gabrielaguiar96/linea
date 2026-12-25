import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Rect } from "./layout";

/**
 * Where a screen keeps the YouTube Music page (`player_place`): the song's clip, or only an ad, which nothing of Linea
 * hides. An ad begins and ends here with the page itself: the state tells of it up to a tick later, and the lyrics would
 * show under the page, or an empty box without it.
 */
export class PagePlace {
  #over = $state(false);
  #ended = $state(false);
  /** An ad was on as the screen itself put the page away, before the state told of it: it is on until the state tells more. */
  #held = $state(false);
  #kept: { rect: Rect; clip: boolean } | null = null;
  #stop: Promise<() => void> | null = null;
  /** Once the page is where it was last told to be. */
  sent: Promise<unknown> = Promise.resolve();

  constructor(
    private readonly told: () => boolean,
    private readonly offline: boolean,
  ) {
    if (offline) return;
    this.#stop = listen<boolean>("linea://video-seen", ({ payload }) => {
      const ad = this.#kept !== null && !this.#kept.clip;
      // Put away by the screen itself, it ends nothing.
      if (ad && this.#over && !payload) this.#ended = true;
      if (payload) this.#ended = false;
      this.#over = ad && payload;
    }).catch(() => () => {});
    // At every state, when `told` reads it.
    $effect(() => {
      if (!this.told()) this.#ended = false;
      this.#held = false;
    });
  }

  /** An ad is on now. */
  get ad(): boolean {
    return this.#over || this.#held || (this.told() && !this.#ended);
  }

  keep(rect: Rect | null, clip: boolean): void {
    const kept = rect && { rect: { ...rect }, clip };
    if (JSON.stringify(kept) === JSON.stringify(this.#kept)) return;
    this.#kept = kept;
    this.#held = this.#over && rect === null;
    if (rect === null || clip) this.#over = false;
    if (!this.offline) this.sent = invoke("player_place", { kept: this.#kept }).catch(() => {});
  }

  destroy(): void {
    this.keep(null, false);
    void this.#stop?.then((stop) => stop());
  }
}
