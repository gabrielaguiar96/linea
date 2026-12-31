import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { STATE_TICK_MS } from "../lib/autoCompact";
import { type Rect, VIDEO_RADIUS } from "./layout";

/** The place a screen keeps for the page (Rust `place.rs`, `Kept`). */
export interface Kept {
  rect: Rect;
  /** The song's clip goes there; `false`, only an ad does. */
  clip: boolean;
  /** Linea has controls over it there: its own page goes over the one that plays, but in an ad. */
  over: boolean;
  /** Its corners' radii, from the top left one and clockwise. */
  corners: [number, number, number, number];
}

/** The place of an ad alone, where the screen shows no clip. */
export const onlyAd = (rect: Rect): Kept => ({ rect, clip: false, over: false, corners: [VIDEO_RADIUS, VIDEO_RADIUS, VIDEO_RADIUS, VIDEO_RADIUS] });

/**
 * Where a screen keeps the YouTube Music page (`player_place`): the song's clip, or only an ad, which nothing of Linea
 * hides. An ad begins and ends here with the page itself: the state tells of it up to a tick later, and the lyrics would
 * show under the page, or an empty box without it.
 */
export class PagePlace {
  #over = $state(false);
  #ended = $state(false);
  /** An ad was on as the screen itself put the page away, before the state told of it: it is on until the state tells more,
   *  or had the time to and did not. */
  #held = $state(false);
  #heldFor: ReturnType<typeof setTimeout> | undefined;
  #kept: Kept | null = null;
  #stops: Promise<() => void>[] = [];
  #sent: Promise<unknown> = Promise.resolve();

  constructor(
    private readonly told: () => boolean,
    private readonly offline: boolean,
  ) {
    if (offline) return;
    const seen = listen<boolean>("linea://video-seen", ({ payload }) => {
      const ad = this.#kept !== null && !this.#kept.clip;
      // Put away by the screen itself, it ends nothing.
      if (ad && this.#over && !payload) this.#ended = true;
      if (payload) this.#ended = false;
      this.#over = ad && payload;
    });
    // At any state, whether it changes what `told` reads or not: an ad may come and go between two of them.
    const state = listen("linea://state", () => (this.#held = false));
    this.#stops = [seen, state].map((stop) => stop.catch(() => () => {}));
    $effect(() => {
      if (!this.told()) this.#ended = false;
    });
  }

  /** An ad is on now. */
  get ad(): boolean {
    return this.#over || this.#held || (this.told() && !this.#ended);
  }

  keep(kept: Kept | null): void {
    if (JSON.stringify(kept) === JSON.stringify(this.#kept)) return;
    this.#kept = kept;
    this.#held = this.#over && kept === null;
    clearTimeout(this.#heldFor);
    if (this.#held) this.#heldFor = setTimeout(() => (this.#held = false), 2 * STATE_TICK_MS);
    if (kept === null || kept.clip) this.#over = false;
    if (!this.offline) this.#sent = invoke("player_place", { kept: this.#kept }).catch(() => {});
  }

  /** Once the page is where it was last told to be. */
  async settled(): Promise<void> {
    if (this.offline) return;
    await this.#sent;
    await invoke("player_placed").catch(() => {});
  }

  destroy(): void {
    this.keep(null);
    clearTimeout(this.#heldFor);
    for (const stop of this.#stops) void stop.then((stops) => stops());
  }
}
