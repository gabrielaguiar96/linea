import { SEARCH } from "../lib/look";

/** The timers the ＋ uses: the page's, or a test's. */
export type AddTimers = {
  set: (run: () => void, ms: number) => unknown;
  clear: (handle: unknown) => void;
};

const PAGE_TIMERS: AddTimers = {
  set: (run, ms) => setTimeout(run, ms),
  clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
};

/** A search result's ＋, one per row (`SearchResultRow`). */
export type AddButton = {
  /** A press: adds through `add`, unless an add is still in flight or ✓ still shows. Whether it was taken. */
  press: (add: () => Promise<unknown>) => boolean;
  /** The row is gone: ✓ is never shown nor reverted again, and its timer is cleared. */
  dispose: () => void;
};

/**
 * The ＋'s one rule: a press adds the result once, ✓ shows (`onChange(true)`) only once the queue took it
 * (a refused add shows nothing and the ＋ takes the next press), and the ＋ comes back (`onChange(false)`)
 * `addedMs` later. A press while the add is in flight or while ✓ shows is ignored, so a double press never
 * queues the result twice. Once disposed (the row unmounted), an add that resolves later changes nothing
 * and starts no timer.
 */
export function addButton(onChange: (added: boolean) => void, addedMs: number = SEARCH.addedMs, timers: AddTimers = PAGE_TIMERS): AddButton {
  let inFlight = false;
  let added = false;
  let disposed = false;
  let timer: unknown = undefined;
  return {
    press(add) {
      if (disposed || inFlight || added) return false;
      inFlight = true;
      void add().then(
        () => {
          inFlight = false;
          if (disposed) return;
          added = true;
          onChange(true);
          timer = timers.set(() => {
            timer = undefined;
            added = false;
            if (!disposed) onChange(false);
          }, addedMs);
        },
        () => {
          inFlight = false;
        },
      );
      return true;
    },
    dispose() {
      disposed = true;
      if (timer !== undefined) timers.clear(timer);
      timer = undefined;
    },
  };
}
