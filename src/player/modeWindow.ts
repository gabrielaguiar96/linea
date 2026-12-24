// The YouTube mode's window: everything the page keeps about it, and each thing that can happen to it, as one
// state and pure steps. `App.svelte` reads the window (`window_now`), takes a step and does what it says, one at
// a time. A DOM `resize` is only a reason to read: its own size may be from before the last step.
import { dockLockAfterResize } from "../lib/dock";
import { playerEntry, playerSizeToKeep } from "../lib/surface";
import { type Size, fitPlayer, near, within } from "./fit";

/** The window as it is now (Rust `window_now`), all of one moment. */
export interface WindowNow {
  size: Size;
  /** The biggest window its screen holds. */
  room: Size;
  /** The system tells when the person lets go of the border. */
  follows: boolean;
  /** The person dragged the border since the last reading, still holding it or not: the only thing that starts a drag. */
  dragged: boolean;
  /** The button is down now: a drag is not over. Alone it is only a click. */
  down: boolean;
}

export interface ModeWindow {
  /** The last size the program asked for, when the window stayed at the one it `had`: hidden, GTK takes it only when
   *  it is shown; a window manager may refuse it. While the window is still there, the size is the program's to come
   *  and nobody chose the one it has. A window that went to some third size has that one. */
  owed: { asked: Size; had: Size } | null;
  /** The window is the mode's. */
  mode: {
    /** Where leaving goes. */
    back: Size;
    min: Size;
    /** Where a drag starts: the window's size before it. */
    from: Size;
    /** A drag that is not over: the size at its last reading. */
    drag: Size | null;
  } | null;
}

export const REGULAR: ModeWindow = { owed: null, mode: null };

/** One size: a fractional scale rounds each reading. */
const same = (a: Size, b: Size) => near(a, b, 2);

/** What is still owed when the window is at `size`. */
const owedAt = (window: ModeWindow, size: Size) => (window.owed !== null && same(window.owed.had, size) ? window.owed : null);

/** The size the window has, or takes as soon as it can: where a later size goes back to. */
export const placeOf = (window: ModeWindow, now: WindowNow): Size => owedAt(window, now.size)?.asked ?? now.size;

/** The program asked for a size, and the window's went from `before` to `after` (Rust `resize_window`). */
export function answered(window: ModeWindow, asked: Size, { before, after }: { before: Size; after: Size }): ModeWindow {
  return { ...window, owed: same(asked, after) || !same(before, after) ? null : { asked, had: after } };
}

/** The mode opens: the window is the mode's from here, and goes to `target`. A drag while it opens starts there. */
export function entered(
  window: ModeWindow,
  now: WindowNow,
  input: { compact: Size | null; sizeBeforeCompact: Size | null; lastPlayerSize: [number, number] | null; min: Size },
): { next: ModeWindow; target: Size } {
  const { back, target } = playerEntry({ ...input, size: placeOf(window, now), room: now.room });
  return { next: { ...window, mode: { back, min: input.min, from: target, drag: null } }, target };
}

/** The mode closes: where the window goes (straight to the mini-player, `compact`, on a screen that is one), and the
 *  size to remember, the window's own unless it never took one of the mode's. */
export function left(window: ModeWindow, now: WindowNow, compact: Size | null): { next: ModeWindow; target: Size; remember: [number, number] | null } {
  if (window.mode === null) return { next: window, target: now.size, remember: null };
  const { back, min } = window.mode;
  const owed = owedAt(window, now.size);
  return { next: { owed, mode: null }, target: compact ?? back, remember: owed === null ? playerSizeToKeep(now.size, min) : null };
}

/**
 * The window was read, because the page saw a resize, the mode has just opened or a drag goes on (`again`: read once
 * more after `FIT_SETTLE_MS`). A drag is over at the first reading with the button up and no other size since the
 * last one; then the window takes the size that hugs its content (`fit`), once. Any other size is the program's or
 * the window manager's: never fitted, and where the next drag starts.
 */
export function looked(window: ModeWindow, now: WindowNow): { next: ModeWindow; again: boolean; fit: Size | null } {
  const { mode } = window;
  // The person chose the size they dragged to.
  const owed = now.dragged ? null : owedAt(window, now.size);
  if (mode === null) return { next: { owed, mode }, again: false, fit: null };
  if (now.dragged || (mode.drag !== null && (now.down || !same(mode.drag, now.size)))) {
    return { next: { owed, mode: { ...mode, drag: now.size } }, again: true, fit: null };
  }
  const fit = mode.drag === null ? now.size : fitPlayer(mode.from, now.size, now.room);
  return { next: { owed, mode: { ...mode, from: now.size, drag: null } }, again: false, fit: near(fit, now.size, 1) || !within(fit, now.room) ? null : fit };
}

/** The locked bar was made taller than a bar by the person: they left it. Not the mode's window growing from it, nor
 *  one that has yet to come back to it. */
export const leavesTheBar = (window: ModeWindow, now: WindowNow) =>
  window.mode === null && owedAt(window, now.size) === null && !dockLockAfterResize(true, now.size.height);
