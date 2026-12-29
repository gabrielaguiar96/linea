// The window's size as the person chooses it, in one rule: only a drag of the border that they did and let go of
// gives a form its size to remember, or leaves the locked bar. The window itself tells of the drag (Rust
// `window_now`, `pointer.rs`): nothing here is worked out from the size it is at.
import { dockLockAfterResize } from "../lib/dock";
import { type Size, near, within } from "./fit";

/** The window as it is now (Rust `window_now`), all of one moment. */
export interface WindowNow {
  size: Size;
  /** The size the program asked for that the window does not have yet: hidden, GTK takes it when it is shown. */
  coming: Size | null;
  /** The biggest window its screen holds. */
  room: Size;
  /** The window can follow its content once the border is let go: not on Wayland, which never tells of that. */
  follows: boolean;
  /** The person's drag of the border, from the window's size before it: going on, or `over`, let go and settled. */
  drag: { from: Size; over: boolean } | null;
  /** The desktop rounds the window's corners and draws around it. */
  framed: boolean;
}

/** The size the window has, or takes as soon as it can: where a later size goes back to. */
export const placeOf = (now: WindowNow): Size => now.coming ?? now.size;

/**
 * What a reading of the window asks for:
 * - `again`: a drag goes on; read once more after `LOOK_AGAIN_MS`;
 * - `unlock`: the locked bar was dragged taller than a bar, so the person left it;
 * - `fit`: it was dragged to another size, one to remember: with the clip, once the window took the size that hugs its
 *   content (`null` when it does already, or cannot, and in the forms that take any size).
 */
export type Asked = "again" | "unlock" | { fit: Size | null } | null;

/** How long until a drag that goes on is looked at again. */
export const LOOK_AGAIN_MS = 150;

/** `window`: how a tall form with the clip fits a drag (`fitClip`), the locked bar, or any other form. */
export function looked(window: ((from: Size, to: Size, room: Size) => Size) | "bar" | "free", now: WindowNow): Asked {
  const { size, room, drag } = now;
  if (drag === null) return null;
  if (!drag.over) return "again";
  if (window === "bar") return dockLockAfterResize(true, size.height) ? null : "unlock";
  // Back where it started: a click on the border.
  if (near(drag.from, size, 1)) return null;
  if (window === "free") return { fit: null };
  const fit = now.follows ? window(drag.from, size, room) : size;
  return { fit: near(fit, size, 1) || !within(fit, room) ? null : fit };
}
