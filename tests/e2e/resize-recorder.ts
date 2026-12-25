// The window's resize events, as the page sees them, for the e2e that check how the window moves
// (player.e2e, ui.e2e): a recorder installed in the page once, and the events of one step cut out of it;
// and the wait for the window at a size, the same in both.

/** One DOM `resize`: `[performance.now(), innerWidth, innerHeight, data-surface]`. */
export type Resize = [number, number, number, string];

/** A resize recorder in the page, installed once and never cleared: every DOM `resize` (the event the
 *  bar lock reads), as a `Resize`. Steps are cut out of it by marks, so no event is dropped between two
 *  readings. */
export const RECORDER = `(() => { if (!window.__lineaResizeHooked) { window.__lineaResizeHooked = true; window.__lineaResizesFrom = [Math.round(performance.now()), innerWidth, innerHeight, '']; window.__lineaResizes = []; window.addEventListener('resize', () => window.__lineaResizes.push([Math.round(performance.now()), innerWidth, innerHeight, document.getElementById('linea')?.dataset.surface ?? ''])); } return 'recording'; })()`;

/** Every event recorded so far, read through `evaluate` (a JavaScript expression in the app's page, as a string). */
export const resizes = async (evaluate: (expression: string) => Promise<string>) =>
  JSON.parse((await evaluate("JSON.stringify(window.__lineaResizes ?? [])")) || "[]") as Resize[];

/** The events of one step: from its mark up to the next step's. */
export const between = (events: Resize[], from: number, to = Infinity) => events.filter(([t]) => t >= from && t < to);

/** What the page knows of its window: its clock, its size, and the last event it had or, with none yet, the size it had when
 *  the recorder started: another size since then has its event on the way. */
const HEARD = "JSON.stringify([performance.now(), innerWidth, innerHeight, window.__lineaResizes.at(-1) ?? window.__lineaResizesFrom])";

/** The window is still and the page knows it, as `quietWith(until, evaluate, read, ms)()`: the page is at the window's
 *  own size, so was its last event, and none came for `ms`. The start of any step cut out by a mark: a window seen at its
 *  size from outside may still have its `resize` on the way to the page, which then counted as the step's. */
export const quietWith =
  (until: (condition: () => Promise<boolean>) => Promise<boolean>, evaluate: (expression: string) => Promise<string>, read: () => Promise<WindowSize>, ms: number) =>
  async (): Promise<true> => {
    await evaluate(RECORDER);
    let said = "";
    const still = await until(async () => {
      const { width, height } = await read();
      const heard = await evaluate(HEARD);
      said = `the window is at ${width}x${height}, the page says ${heard}`;
      const [now, w, h, last] = JSON.parse(heard) as [number, number, number, Resize];
      return w === width && h === height && last[1] === width && last[2] === height && now - last[0] >= ms;
    });
    if (!still) throw new Error(`never quiet: ${said}`);
    return true;
  };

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
