// How loud whoever plays is, as the window shows it (0 is a mute), and the way it is asked to change. The state says it
// 4 times a second; what the person just asked for is shown at once, and stays until the state agrees (`hold.ts`).
import { type Hold, armHold, consumeHold } from "./hold";
import { clampVolumePercent, muteTapTargetPercent } from "./transport";

/** Steps this far apart are one gesture (the wheel, the arrows): the level a mute goes back to is where it ended. */
export const GESTURE_MS = 700;

export class VolumeControl {
  #shown: number | null = null;
  /** The last level that was heard: what a mute goes back to. */
  #kept: number | null = null;
  #source: string | null = null;
  #hold: Hold<number> | null = null;
  /** The person has it in their hand. */
  #dragged = false;
  #sending = false;
  #next: number | null = null;
  #gesture: ReturnType<typeof setTimeout> | undefined;

  constructor(
    /** Resolves to whether the player took it. */
    private readonly send: (percent: number) => Promise<boolean>,
    private readonly shows: (percent: number | null) => void,
  ) {}

  /** What the state says, of the player it is about; `null`: it has no volume to change. */
  hears(percent: number | null, source: string | null) {
    if (source !== this.#source || percent === null) {
      this.#source = source;
      clearTimeout(this.#gesture);
      [this.#hold, this.#next, this.#kept, this.#gesture, this.#dragged] = [null, null, null, undefined, false];
    }
    if (percent === null) return this.#show(null);
    if (this.#dragged || this.#sending) return;
    // A player with steps of its own answers with the nearest one.
    const { hold, apply } = consumeHold(this.#hold, percent, (heard, asked) => Math.abs(heard - asked) <= 1);
    this.#hold = hold;
    if (!apply) return;
    this.#show(percent);
    if (this.#gesture === undefined) this.#keep();
  }

  /** One step of the wheel or of the arrows. */
  step(percent: number) {
    clearTimeout(this.#gesture);
    this.#gesture = setTimeout(() => {
      this.#gesture = undefined;
      this.#keep();
    }, GESTURE_MS);
    this.#ask(percent);
  }
  drag(percent: number) {
    this.#dragged = true;
    this.#ask(percent);
  }
  release() {
    if (!this.#dragged) return;
    this.#dragged = false;
    this.#keep();
  }
  /** The icon: silence, or back to what was heard before it. */
  mute() {
    if (this.#shown === null) return;
    clearTimeout(this.#gesture);
    this.#gesture = undefined;
    this.#keep();
    this.#ask(muteTapTargetPercent(this.#shown, this.#kept));
  }

  #show(percent: number | null) {
    if (percent === this.#shown) return;
    this.#shown = percent;
    this.shows(percent);
  }
  #keep() {
    if (this.#shown !== null && this.#shown > 0) this.#kept = this.#shown;
  }
  #ask(asked: number) {
    if (this.#shown === null) return;
    const percent = clampVolumePercent(asked);
    this.#hold = armHold(percent);
    if (percent === this.#shown) return;
    this.#show(percent);
    this.#next = percent;
    if (!this.#sending) void this.#sends();
  }
  /** One at a time, so that none overtakes another, and always the latest. */
  async #sends() {
    this.#sending = true;
    while (this.#next !== null) {
      const percent = this.#next;
      this.#next = null;
      // The player refused: the state says how loud it is.
      if (!(await this.send(percent).catch(() => false)) && this.#next === null) this.#hold = null;
    }
    this.#sending = false;
  }
}
