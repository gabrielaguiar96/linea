import { describe, expect, test } from "bun:test";
import { FIT_SETTLE_MS, type Size, createFitSession, fitPlayer, keepOnScreen } from "./fit";
import { belowMinHeight, besideHeight, isBeside } from "./layout";

const size = (width: number, height: number): Size => ({ width, height });

describe("the fitted size", () => {
  test("the_width_changed_the_height_follows", () => {
    expect(fitPlayer(size(960, 480), size(1100, 480))).toEqual(size(1100, besideHeight(1100)));
    expect(fitPlayer(size(960, 480), size(1100, 700))).toEqual(size(1100, besideHeight(1100)));
    expect(fitPlayer(size(1100, 531), size(800, 531))).toEqual(size(800, 423));
  });

  test("only_the_height_changed_the_width_follows", () => {
    const taller = fitPlayer(size(960, 480), size(960, 560));
    expect(taller.height).toBe(560);
    expect(besideHeight(taller.width)).toBe(560);
    expect(taller.width).toBeGreaterThan(960);
    const shorter = fitPlayer(size(960, 480), size(960, 440));
    expect(shorter.height).toBe(440);
    expect(besideHeight(shorter.width)).toBe(440);
    expect(shorter.width).toBeLessThan(960);
    // The shortest window: the width that moves the least.
    expect(fitPlayer(size(960, 480), size(960, 423))).toEqual(size(832, 423));
    expect(fitPlayer(size(800, 423), size(800, 423))).toEqual(size(800, 423));
  });

  test("every_height_has_a_width", () => {
    // What `besideWidth` counts on: as the width grows a pixel, the fitted height grows none or one.
    for (let width = 760; width < 2600; width += 1) {
      const step = besideHeight(width + 1) - besideHeight(width);
      expect({ width, ok: step === 0 || step === 1 }).toEqual({ width, ok: true });
    }
  });

  test("below_the_height_never_leaves_bands_beside_the_video", () => {
    expect(fitPlayer(size(960, 480), size(960, 800))).toEqual(size(960, 800));
    expect(fitPlayer(size(960, 480), size(960, 745))).toEqual(size(960, belowMinHeight(960)));
    expect(fitPlayer(size(520, 700), size(520, 560))).toEqual(size(520, 560));
    expect(fitPlayer(size(520, 700), size(520, 540))).toEqual(size(520, 549));
    // From below to beside by the height alone: the width leads, the window does not jump wider.
    expect(fitPlayer(size(800, 700), size(800, 600))).toEqual(size(800, 423));
  });

  test("the_result_is_a_fixed_point", () => {
    const froms = [size(960, 480), size(520, 700), size(1440, 900), size(760, 423)];
    for (const from of froms) {
      for (let width = 480; width <= 1920; width += 40) {
        for (let height = 423; height <= 1200; height += 37) {
          const once = fitPlayer(from, size(width, height));
          expect(fitPlayer(once, once)).toEqual(once);
          expect(fitPlayer(from, once).height, `${JSON.stringify(from)} ${width}x${height}`).toBe(once.height);
          expect(isBeside(once.width, once.height) ? once.height === besideHeight(once.width) : once.height >= belowMinHeight(once.width)).toBe(true);
        }
      }
    }
  });
});

/** The session over a window and a button the test moves; time passes only through `tick`. */
function rig(options: { bounds?: Size; locked?: boolean; refuse?: boolean } = {}) {
  let down = false;
  const waits: (() => void)[] = [];
  const asked: Size[] = [];
  const session = createFitSession({
    pressed: async () => down,
    bounds: async () => options.bounds ?? size(3000, 2000),
    locked: async () => options.locked ?? false,
    resize: async (next) => {
      asked.push(next);
      // The window answers with an event: at the size asked, or at its own when it refuses.
      session.resized(options.refuse ? size(960, 700) : next);
    },
    wait: (ms) => {
      expect(ms).toBe(FIT_SETTLE_MS);
      return new Promise((resolve) => waits.push(resolve));
    },
  });
  const flush = async () => {
    for (let i = 0; i < 20; i += 1) await Promise.resolve();
  };
  return {
    asked,
    stop: () => session.stop(),
    press: () => (down = true),
    release: () => (down = false),
    async resized(width: number, height: number) {
      session.resized(size(width, height));
      await flush();
    },
    /** `n` settle times pass. */
    async tick(n = 1) {
      for (let i = 0; i < n; i += 1) {
        for (const wait of waits.splice(0)) wait();
        await flush();
      }
    },
  };
}

describe("when the window is fitted", () => {
  test("a_size_the_program_gave_is_never_fitted", async () => {
    const window = rig();
    await window.resized(960, 600);
    await window.resized(1280, 800);
    await window.tick(20);
    expect(window.asked).toEqual([]);
  });

  test("it_waits_for_the_release_even_with_the_mouse_still", async () => {
    const window = rig();
    await window.resized(960, 480);
    window.press();
    await window.resized(1000, 480);
    await window.resized(1100, 480);
    // Stopped mid-drag for two seconds, the button down: nothing jumps.
    await window.tick(Math.ceil(2_000 / FIT_SETTLE_MS));
    expect(window.asked).toEqual([]);
    window.release();
    await window.tick();
    expect(window.asked).toEqual([size(1100, besideHeight(1100))]);
    await window.tick(10);
    expect(window.asked.length).toBe(1);
  });

  test("the_drag_starts_at_the_size_before_it", async () => {
    // Only the height moved, in several steps: the width follows it, whatever the last step was.
    const window = rig();
    await window.resized(960, 480);
    window.press();
    for (const height of [490, 520, 559, 560]) await window.resized(960, height);
    window.release();
    await window.tick(2);
    expect(window.asked).toEqual([fitPlayer(size(960, 480), size(960, 560))]);
    // The next drag starts at the fitted size: again only the height, so the width follows again.
    const { width } = window.asked[0];
    window.press();
    await window.resized(width, 600);
    window.release();
    await window.tick(2);
    expect(window.asked[1]).toEqual(fitPlayer(size(width, 560), size(width, 600)));
    expect(window.asked[1].height).toBe(600);
  });

  test("a_refused_size_is_asked_once", async () => {
    const window = rig({ refuse: true });
    await window.resized(960, 480);
    window.press();
    await window.resized(1100, 480);
    window.release();
    await window.tick(20);
    expect(window.asked.length).toBe(1);
  });

  test("leaving_with_a_fit_waiting_changes_nothing", async () => {
    const window = rig();
    await window.resized(960, 480);
    window.press();
    await window.resized(1100, 480);
    window.release();
    window.stop();
    await window.tick(20);
    await window.resized(600, 600);
    expect(window.asked).toEqual([]);
  });

  test("a_locked_window_or_a_size_off_the_screen_is_left_alone", async () => {
    for (const options of [{ locked: true }, { bounds: size(1200, 700) }]) {
      const window = rig(options);
      await window.resized(960, 480);
      window.press();
      // 600 tall asks for 1266 wide.
      await window.resized(960, 600);
      window.release();
      await window.tick(20);
      expect(window.asked).toEqual([]);
    }
  });

  test("an_already_fitted_window_is_not_asked_again", async () => {
    const window = rig();
    await window.resized(960, 480);
    window.press();
    await window.resized(1100, besideHeight(1100));
    window.release();
    await window.tick(5);
    expect(window.asked).toEqual([]);
  });
});

test("a_fit_that_grows_the_window_keeps_it_on_the_screen", () => {
  const screen = { x: 0, y: 25, width: 1512, height: 900 };
  // Room to grow: it stays where it is.
  expect(keepOnScreen({ x: 100, y: 100 }, size(960, 560), size(1172, 560), screen)).toEqual({ x: 100, y: 100 });
  // 160 px past the right edge: back by them.
  expect(keepOnScreen({ x: 500, y: 100 }, size(960, 560), size(1172, 560), screen)).toEqual({ x: 340, y: 100 });
  // Already partly out: back by the growth only.
  expect(keepOnScreen({ x: 700, y: 100 }, size(960, 560), size(1172, 560), screen)).toEqual({ x: 488, y: 100 });
  // Never past the screen's own start, and a window that shrinks never moves.
  expect(keepOnScreen({ x: 10, y: 30 }, size(1400, 560), size(1512, 560), screen)).toEqual({ x: 0, y: 30 });
  expect(keepOnScreen({ x: 700, y: 100 }, size(1172, 560), size(960, 560), screen)).toEqual({ x: 700, y: 100 });
});
