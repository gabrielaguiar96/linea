// The YouTube mode's window hugs its content (spec 10.1): once the person lets go of the border, the other
// measure follows the one they changed. `fitPlayer` says the size, `createFitSession` when to ask for it: never
// with the button down, never for a size the program or the window manager gave, and once per drag.
import { BESIDE_MIN_WIDTH, PLAYER_MIN_SIZE, belowMinHeight, besideHeight, isBeside } from "./layout";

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

const within = (size: Size, room: Size) => size.width <= room.width && size.height <= room.height;

/**
 * The biggest window up to `width` wide that hugs its content on a screen with this much `room`: beside the
 * video where the screen is 760 wide, below it on a narrower one.
 */
function biggest(width: number, room: Size): Size {
  const most = Math.floor(room.width);
  const [least, heightOf] = most >= BESIDE_MIN_WIDTH ? [BESIDE_MIN_WIDTH, besideHeight] : [PLAYER_MIN_SIZE.width, belowMinHeight];
  let wide = Math.max(least, Math.min(width, most));
  while (wide > least && heightOf(wide) > room.height) wide -= 1;
  return { width: wide, height: heightOf(wide) };
}

/**
 * The size the window takes after a drag from `from` to `to`, on a screen with this much `room`:
 * - beside the video before and after, and only the height changed: the width follows it;
 * - beside, any other change: the height follows the width (`besideHeight`);
 * - below: the height is kept, never under the one that gives the video the whole width and the panel its 146
 *   px (`belowMinHeight`), nor over the screen's;
 * - where that does not fit the screen: the biggest one that hugs its content there (`biggest`). A window is
 *   never left with an empty band, or a panel of 33 px, for being too big for its screen.
 * A fixed point: fitting the result again changes nothing. Only a screen smaller than the mode's own minimum
 * does not hold the result.
 */
export function fitPlayer(from: Size, to: Size, room: Size): Size {
  const width = Math.max(PLAYER_MIN_SIZE.width, Math.round(to.width));
  const height = Math.max(PLAYER_MIN_SIZE.height, Math.round(to.height));
  let fitted: Size;
  if (!isBeside(width, height)) {
    const least = belowMinHeight(width);
    fitted = { width, height: Math.max(least, Math.min(height, Math.floor(room.height))) };
  } else {
    const onlyHeight = Math.abs(to.width - from.width) <= 1 && Math.abs(to.height - from.height) > 1;
    fitted = onlyHeight && isBeside(from.width, from.height) ? { width: besideWidth(height, width), height } : { width, height: besideHeight(width) };
  }
  return within(fitted, room) ? fitted : biggest(fitted.width, room);
}

/** How long with no resize event, the button up, before a drag is over. */
export const FIT_SETTLE_MS = 150;

/** What the session asks of the window, in the page's own sizes. */
export interface FitOps {
  /** The mouse button is down (`pointer_pressed`): the person is dragging the border. */
  pressed(): Promise<boolean>;
  /** The biggest window the screen holds. */
  room(): Promise<Size>;
  /** Full screen or maximized: the window cannot change. */
  locked(): Promise<boolean>;
  resize(size: Size): Promise<void>;
  wait(ms: number): Promise<void>;
}

/** The two are one size, give or take `by` pixels a side (a fractional scale rounds). */
export const near = (a: Size, b: Size, by: number) => Math.abs(a.width - b.width) <= by && Math.abs(a.height - b.height) <= by;

/**
 * One stay in the YouTube mode. `seed` starts it once the mode opened the window: with the size it `asked` for,
 * where a drag starts from, and the `real` one the window had then. Before it nothing is asked and nothing is
 * fitted: an event then may be the regular window's, or the opening's own size. The person may already be at the
 * border, though, so `seed` asks too: a drag since the size the mode asked for (`pointer_pressed` remembers it,
 * even released) is fitted as any other. `resized` takes every size the page sees, and `stop` ends the stay: a
 * fit still waiting never touches the window after it.
 */
export function createFitSession(ops: FitOps): { seed(asked: Size, real: Size): void; resized(size: Size): void; stop(): void } {
  let stopped = false;
  /** The last size seen, how many were, and the last one outside a drag: where the next drag starts from
   *  (`null` before `seed`: the mode is opening). */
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
      const room = await ops.room();
      const target = fitPlayer(from, to, room);
      const fits = !near(target, to, 1) && !(await ops.locked()) && within(target, room);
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

  /** The window is at `size`: is it a drag? Then it is followed; else the next one starts there. */
  function ask(size: Size): void {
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
        return follow(settled ?? size).catch(() => {
          dragging = false;
        });
      });
  }

  return {
    seed(asked, real) {
      if (stopped) return;
      settled = asked;
      // The page may have seen a later size than the one the program read.
      last ??= real;
      ask(real);
    },
    resized(size) {
      if (stopped) return;
      last = size;
      seen += 1;
      if (settled !== null && !dragging) ask(size);
    },
    stop() {
      stopped = true;
    },
  };
}
