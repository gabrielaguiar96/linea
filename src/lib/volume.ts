// How loud whoever plays is, as the window shows it (0 is a mute), and the way it is asked to change. What the person just
// asked for is shown at once, and stays until the state agrees (`hold.ts`), which says nothing while nothing changes: what
// was last heard is heard again, at the state's own pace, for as long as something else is shown.
// A player whose level the system only tells once the person lets Linea read it is "unasked": what the person first does
// with the volume brings the system's question, waits for the answer, and is then done over the level it was at.
import { STATE_TICK_MS } from "./autoCompact";
import { type Hold, armHold, consumeHold } from "./hold";
import type { WireVolume } from "./state";
import { clampVolumePercent, muteTapTargetPercent } from "./transport";

/** Steps this far apart are one gesture (the wheel, the arrows): the level a mute goes back to is where it ended. */
export const GESTURE_MS = 700;
/** One press of an arrow. */
export const VOLUME_STEP = 5;

/** How much a key of the window's changes the volume, wherever the focus is but where one types: ⌘↑ and ⌘↓ on a Mac, whose
 *  Ctrl with them is the system's, and Ctrl elsewhere. 0: it is no such key. */
export function volumeShortcut(event: KeyboardEvent, mac: boolean): number {
  if (!(mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) || event.altKey || event.shiftKey) return 0;
  if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return 0;
  if ((event.target as Partial<Element> | null)?.closest?.("input, textarea, [contenteditable]")) return 0;
  return event.key === "ArrowUp" ? VOLUME_STEP : -VOLUME_STEP;
}

export class VolumeControl {
  #shown: WireVolume | null = null;
  #heard: WireVolume | null = null;
  #again: ReturnType<typeof setTimeout> | undefined;
  /** The last level that was heard: what a mute goes back to. */
  #kept: number | null = null;
  #source: string | null = null;
  #hold: Hold<number> | null = null;
  /** The person has it in their hand. */
  #dragged = false;
  /** What is being sent, to the player there was then: `null`, nothing to this one. */
  #sending: symbol | null = null;
  #next: number | null = null;
  #gesture: ReturnType<typeof setTimeout> | undefined;
  /** What the person did since the question came, while it is open. */
  #waiting: { act: () => void; drag: boolean }[] | null = null;

  constructor(
    /** Resolves to whether the player took it. */
    private readonly send: (percent: number) => Promise<boolean>,
    /** Resolves to how loud the player is, once the person let Linea read it; `null`: they did not. */
    private readonly ask: () => Promise<number | null>,
    private readonly shows: (level: WireVolume | null) => void,
  ) {}

  /** What the state says, of the player it is about; `null`: it has no volume to change. */
  hears(percent: WireVolume | null, source: string | null) {
    this.#heard = percent;
    this.#hearsIt(percent, source);
    this.#listens();
  }
  #hearsIt(percent: WireVolume | null, source: string | null) {
    if (source !== this.#source || percent === null) {
      this.#source = source;
      clearTimeout(this.#gesture);
      [this.#hold, this.#next, this.#kept, this.#gesture, this.#dragged] = [null, null, null, undefined, false];
      this.#waiting = null;
      // The answer still to come is the other player's.
      this.#sending = null;
    }
    if (percent === null) return this.#show(null);
    if (this.#dragged || this.#sending || this.#waiting) return;
    if (percent === "unasked") return this.#show(percent);
    // A player with steps of its own answers with the nearest one.
    const { hold, apply } = consumeHold(this.#hold, percent, (heard, asked) => Math.abs(heard - asked) <= 1);
    this.#hold = hold;
    if (!apply) return;
    this.#show(percent);
    if (this.#gesture === undefined) this.#keep();
  }

  /** So much louder, or quieter: the wheel and the arrows. */
  step(by: number) {
    this.#once(() => {
      this.#goesOn();
      this.#asks((this.#shown as number) + by);
    });
  }
  /** To this level at once: the keys of the two ends. */
  to(percent: number) {
    this.#once(() => {
      this.#goesOn();
      this.#asks(percent);
    });
  }
  drag(percent: number) {
    this.#once(() => {
      this.#dragged = true;
      this.#asks(percent);
    }, true);
  }
  release() {
    const act = () => {
      if (!this.#dragged) return;
      this.#dragged = false;
      this.#keep();
    };
    if (this.#waiting) this.#waiting.push({ act, drag: false });
    else act();
  }
  /** The icon: silence, or back to what was heard before it. */
  mute() {
    this.#once(() => {
      clearTimeout(this.#gesture);
      this.#gesture = undefined;
      this.#keep();
      this.#asks(muteTapTargetPercent(this.#shown as number, this.#kept));
    });
  }

  /** Does `act` over a level that is known: now, or as soon as the person lets it be. */
  #once(act: () => void, drag = false) {
    if (this.#shown === null) return;
    if (this.#shown !== "unasked") return act();
    if (this.#waiting) {
      // Of a drag, only where it is now.
      if (drag && this.#waiting.at(-1)?.drag) this.#waiting.pop();
      this.#waiting.push({ act, drag });
      return;
    }
    const waiting = [{ act, drag }];
    this.#waiting = waiting;
    void this.ask().catch(() => null).then((level) => {
      // Another player since, or none.
      if (this.#waiting !== waiting) return;
      this.#waiting = null;
      if (level === null) return;
      this.#heard = level;
      this.#show(level);
      this.#keep();
      for (const { act } of waiting) act();
    });
  }
  /** One more step of a gesture, which ends `GESTURE_MS` after the last one. */
  #goesOn() {
    clearTimeout(this.#gesture);
    this.#gesture = setTimeout(() => {
      this.#gesture = undefined;
      this.#keep();
    }, GESTURE_MS);
  }
  #show(percent: WireVolume | null) {
    if (percent === this.#shown) return;
    this.#shown = percent;
    this.shows(percent);
  }
  #listens() {
    clearTimeout(this.#again);
    if (this.#hold === null && this.#shown === this.#heard) return;
    this.#again = setTimeout(() => this.hears(this.#heard, this.#source), STATE_TICK_MS);
  }
  #keep() {
    if (typeof this.#shown === "number" && this.#shown > 0) this.#kept = this.#shown;
  }
  #asks(asked: number) {
    const percent = clampVolumePercent(asked);
    this.#hold = armHold(percent);
    const same = percent === this.#shown;
    this.#show(percent);
    this.#listens();
    if (same) return;
    this.#next = percent;
    if (!this.#sending) void this.#sends();
  }
  /** One at a time, so that none overtakes another, and always the latest. */
  async #sends() {
    const sending = (this.#sending = Symbol());
    while (this.#next !== null) {
      const percent = this.#next;
      this.#next = null;
      const took = await this.send(percent).catch(() => false);
      if (this.#sending !== sending) return; // another player since
      // The player refused: the state says how loud it is.
      if (!took && this.#next === null) this.#hold = null;
    }
    this.#sending = null;
  }
}
