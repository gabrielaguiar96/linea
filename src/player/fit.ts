// The YouTube mode's window hugs its content (spec 10.1): once the person lets go of the border, the other
// measure follows the one they changed. `fitPlayer` says the size, `createFitSession` when to ask for it: never
// with the button down, never for a size the program or the window manager gave, and once per drag.
import { PLAYER_MIN_SIZE, belowMinHeight, besideHeight, isBeside } from "./layout";

export type Size = { width: number; height: number };

/** The width beside the video whose fitted height is `height`, the nearest to `near`. */
function besideWidth(height: number, near: number): number {
  // `besideHeight` never goes down and never skips a height as the width grows, so some width has it, from the
  // shortest window (423) up; several can (760 to 832 all have 423), and the nearest one moves the least.
  let low = near;
  while (low > 760 && besideHeight(low) > height) low -= 1;
  let high = low;
  while (besideHeight(high) < height) high += 1;
  return high;
}

/**
 * The size the window takes after a drag from `from` to `to`:
 * - beside the video before and after, and only the height changed: the width follows it;
 * - beside, any other change: the height follows the width (`besideHeight`);
 * - below: the height is kept, never under the one that gives the video the whole width (`belowMinHeight`).
 * A fixed point: fitting the result again changes nothing.
 */
export function fitPlayer(from: Size, to: Size): Size {
  const width = Math.max(PLAYER_MIN_SIZE.width, Math.round(to.width));
  const height = Math.max(PLAYER_MIN_SIZE.height, Math.round(to.height));
  if (!isBeside(width, height)) return { width, height: Math.max(height, belowMinHeight(width)) };
  const onlyHeight = Math.abs(to.width - from.width) <= 1 && Math.abs(to.height - from.height) > 1;
  if (onlyHeight && isBeside(from.width, from.height)) return { width: besideWidth(height, width), height };
  return { width, height: besideHeight(width) };
}

/** How long with no resize event, the button up, before a drag is over. */
export const FIT_SETTLE_MS = 150;

/** What the session asks of the window, in the page's own sizes. */
export interface FitOps {
  /** The mouse button is down (`pointer_pressed`): the person is dragging the border. */
  pressed(): Promise<boolean>;
  /** The biggest window the screen holds. */
  bounds(): Promise<Size>;
  /** Full screen or maximized: the window cannot change. */
  locked(): Promise<boolean>;
  resize(size: Size): Promise<void>;
  wait(ms: number): Promise<void>;
}

const near = (a: Size, b: Size, by: number) => Math.abs(a.width - b.width) <= by && Math.abs(a.height - b.height) <= by;

/**
 * One stay in the YouTube mode. `resized` takes every size the page sees, `stop` ends the stay: a fit still
 * waiting never touches the window after it.
 */
export function createFitSession(ops: FitOps): { resized(size: Size): void; stop(): void } {
  let stopped = false;
  /** The last size seen, how many were, and the last one outside a drag: where the next drag starts from. */
  let last: Size | null = null;
  let seen = 0;
  let settled: Size | null = null;
  let dragging = false;

  async function follow(from: Size): Promise<void> {
    let to = from;
    for (;;) {
      const at = seen;
      await ops.wait(FIT_SETTLE_MS);
      if (stopped) return;
      // Held still with the button down is still a drag, however long.
      if ((await ops.pressed()) || seen !== at) continue;
      if (last === null) return;
      to = last;
      const target = fitPlayer(from, to);
      const fits = !near(target, to, 1) && !(await ops.locked()) && within(target, await ops.bounds());
      if (stopped) return;
      // The window moved on while asking: it is not over.
      if (seen !== at) continue;
      // From here on an event is the window's answer, whatever its size: no second request, no loop.
      settled = to;
      dragging = false;
      if (fits) await ops.resize(target);
      return;
    }
  }

  return {
    resized(size) {
      if (stopped) return;
      last = size;
      seen += 1;
      if (dragging) return;
      const at = seen;
      void ops
        .pressed()
        .catch(() => false)
        .then((pressed) => {
          if (stopped || dragging) return;
          if (!pressed) {
            if (at === seen) settled = size;
            return;
          }
          dragging = true;
          // No size from before the drag: its own first one (the width leads).
          return follow(settled ?? size).catch(() => {
            dragging = false;
          });
        });
    },
    stop() {
      stopped = true;
    },
  };
}

function within(size: Size, bounds: Size): boolean {
  return size.width <= bounds.width && size.height <= bounds.height;
}

/**
 * Where the window goes so that a fit that made it bigger keeps it on the screen: back by what the growth
 * put past the screen's right or bottom edge, never by more than the growth (a window the person left partly
 * out stays as far out).
 */
export function keepOnScreen(at: { x: number; y: number }, before: Size, after: Size, area: { x: number; y: number } & Size): { x: number; y: number } {
  const axis = (start: number, was: number, is: number, from: number, room: number) => {
    const past = start + is - (from + room);
    const back = Math.min(past, is - was);
    return back > 0 ? Math.max(Math.min(start, from), start - back) : start;
  };
  return {
    x: axis(at.x, before.width, after.width, area.x, area.width),
    y: axis(at.y, before.height, after.height, area.y, area.height),
  };
}
