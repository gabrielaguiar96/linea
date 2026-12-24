// The window's resize events, as the page sees them, for the e2e that check how the window moves
// (player.e2e, ui.e2e): a recorder installed in the page once, and the events of one step cut out of it;
// and the wait for the window at a size, the same in both.

/** One DOM `resize`: `[performance.now(), innerWidth, innerHeight, data-surface]`. */
export type Resize = [number, number, number, string];

/** A resize recorder in the page, installed once and never cleared: every DOM `resize` (the event the
 *  bar lock reads), as a `Resize`. Steps are cut out of it by marks, so no event is dropped between two
 *  readings. */
export const RECORDER = `(() => { if (!window.__lineaResizeHooked) { window.__lineaResizeHooked = true; window.__lineaResizes = []; window.addEventListener('resize', () => window.__lineaResizes.push([Math.round(performance.now()), innerWidth, innerHeight, document.getElementById('linea')?.dataset.surface ?? ''])); } return 'recording'; })()`;

/** Every event recorded so far, read through `evaluate` (a JavaScript expression in the app's page, as a string). */
export const resizes = async (evaluate: (expression: string) => Promise<string>) =>
  JSON.parse((await evaluate("JSON.stringify(window.__lineaResizes ?? [])")) || "[]") as Resize[];

/** The events of one step: from its mark up to the next step's. */
export const between = (events: Resize[], from: number, to = Infinity) => events.filter(([t]) => t >= from && t < to);

export type WindowSize = { width: number; height: number };

/** The window at `size`, without asking for it (the mini-player's is fixed: asking moves nothing), as
 *  `windowIsWith(until, read)(size)`: `until` is the file's wait, `read` its reading of the window. One that never
 *  gets there fails with the size it is at. */
export const windowIsWith =
  (until: (condition: () => Promise<boolean>) => Promise<boolean>, read: () => Promise<WindowSize>) =>
  async (size: WindowSize): Promise<true> => {
    let now: WindowSize = size;
    const there = await until(async () => {
      now = await read();
      return now.width === size.width && now.height === size.height;
    });
    if (!there) throw new Error(`the window is at ${now.width}x${now.height}, not at ${size.width}x${size.height}`);
    return true;
  };
