// The YouTube mode's window hugs its content (spec 10.1): once the person lets go of the border, the other
// measure follows the one they changed. `fitPlayer` says the size; `modeWindow.ts` says when.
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

export const within = (size: Size, room: Size) => size.width <= room.width && size.height <= room.height;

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

/** The two are one size, give or take `by` pixels a side (a fractional scale rounds). */
export const near = (a: Size, b: Size, by: number) => Math.abs(a.width - b.width) <= by && Math.abs(a.height - b.height) <= by;
