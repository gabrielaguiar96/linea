// Where a list that scrolls comes to rest: on whole shelves, and on whole covers. One rule for every way of scrolling
// (the wheel, a trackpad, the keys, the arrows of a shelf): it goes as it goes, and once it stops, it slides to the place
// it was going to. The styles' own snap takes a notch of the wheel, shorter than half a shelf, back to where it was.

/** Less than this is no move. */
const NOTHING = 4;
/** With no scroll for this long, it stopped: over a frame or two of a slow computer. */
const STOPPED_MS = 120;
/** After the small steps of a trackpad: fingers that rest on it a moment are not done. */
const FINGERS_MS = 400;
/** A step under this, in px, is a trackpad's; a notch of a wheel is 53 px or more. */
const SMALL_STEP = 40;

/**
 * The place to rest at, of the ones `step` apart and up to `end`: after a move shorter than a step, the next one that way;
 * after a longer one, the nearest.
 */
export function restAt(from: number, now: number, step: number, end: number): number {
  const by = now - from;
  const short = Math.abs(by) < step;
  const place = Math.abs(by) < NOTHING ? Math.round(from / step) : short ? (by > 0 ? Math.floor(from / step + 0.01) + 1 : Math.ceil(from / step - 0.01) - 1) : Math.round(now / step);
  return Math.max(0, Math.min(place * step, end));
}

/** The first place shown for the one at `at` to be whole, of `shown` at a time from `first` on: none moves if it is there. */
export const firstFor = (at: number, first: number, shown: number): number => (at < first ? at : at >= first + shown ? at - shown + 1 : first);

export interface Rests {
  axis: "x" | "y";
  /** From a place to the next, in px. */
  step: number;
  /** What is at each place: where the places change size, the first of what was there is followed to its new one. */
  rows?: readonly (readonly number[])[];
  /** With no slide. */
  calm: () => boolean;
}

/** A Svelte action: `node` comes to rest at whole steps, and stays at the same one when they change size. */
export function rests(node: HTMLElement, given: Rests): { update(next: Rests): void; destroy(): void } {
  let { axis, step, rows, calm } = given;
  let from = 0;
  let fingers = false;
  /** On its own way to `from`, and not the person's to somewhere. */
  let slides = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const at = () => (axis === "x" ? node.scrollLeft : node.scrollTop);
  const end = () => (axis === "x" ? node.scrollWidth - node.clientWidth : node.scrollHeight - node.clientHeight);
  const go = (to: number, behavior: ScrollBehavior) => node.scrollTo({ [axis === "x" ? "left" : "top"]: to, behavior });
  const settle = () => {
    [fingers, slides, timer] = [false, false, undefined];
    // Not laid out: there is nowhere to be.
    if (node.clientHeight === 0) return;
    const to = restAt(from, at(), step, end());
    from = to;
    if (Math.abs(at() - to) <= 0.5) return;
    slides = true;
    go(to, calm() ? "instant" : "smooth");
  };
  const moved = () => {
    clearTimeout(timer);
    timer = setTimeout(settle, fingers ? FINGERS_MS : STOPPED_MS);
  };
  const turned = (event: WheelEvent) => {
    slides = false; // the person took it over
    fingers = event.deltaMode === 0 && Math.max(Math.abs(event.deltaX), Math.abs(event.deltaY)) < SMALL_STEP;
  };
  node.addEventListener("scroll", moved, { passive: true });
  node.addEventListener("wheel", turned, { passive: true });
  return {
    update(next) {
      const changed = next.step !== step;
      // On the way somewhere, it is where it would have come to rest.
      const was = Math.round((changed && timer !== undefined && !slides ? restAt(from, at(), step, Infinity) : from) / step);
      const first = rows?.[was]?.[0];
      ({ axis, step, rows, calm } = next);
      if (!changed) return;
      const followed = was === 0 || first === undefined ? -1 : (rows?.findIndex((row) => row.includes(first)) ?? -1);
      clearTimeout(timer);
      [timer, slides] = [undefined, false];
      from = Math.max(0, Math.min((followed < 0 ? was : followed) * step, end()));
      go(from, "instant");
    },
    destroy() {
      clearTimeout(timer);
      node.removeEventListener("scroll", moved);
      node.removeEventListener("wheel", turned);
    },
  };
}
