import { describe, expect, test } from "bun:test";
import { FIT_SETTLE_MS, type Size, createFitSession, fitPlayer as fitOn } from "./fit";
import { BELOW_PANEL_MIN, belowMinHeight, besideHeight, isBeside, playerLayout } from "./layout";

const size = (width: number, height: number): Size => ({ width, height });
/** On a screen that holds any window, unless the test gives its room. */
const fitPlayer = (from: Size, to: Size, room = size(Infinity, Infinity)) => fitOn(from, to, room);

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

describe("on a small screen", () => {
  // The work areas of 1280 × 720 and 1366 × 768 screens with a taskbar, and a narrow one.
  const rooms = [size(1280, 672), size(1366, 720), size(700, 600)];

  test("the_height_below_that_does_not_fit_goes_beside", () => {
    // 759 × 450 would need 683: the panel stayed at 60 px, with bands at the video's sides.
    expect(belowMinHeight(759)).toBeGreaterThan(672);
    expect(fitPlayer(size(960, 480), size(759, 450), size(1280, 672))).toEqual(size(760, 423));
    // Already 760 or wider, almost square: beside at its own width.
    expect(fitPlayer(size(960, 480), size(820, 660), size(1280, 672))).toEqual(size(820, besideHeight(820)));
    // Where it fits, below as ever.
    expect(fitPlayer(size(960, 480), size(520, 450), size(1280, 672))).toEqual(size(520, belowMinHeight(520)));
  });

  test("a_screen_under_760_wide_gets_the_widest_window_below_that_fits", () => {
    const fitted = fitPlayer(size(500, 560), size(690, 450), size(700, 600));
    expect(fitted.height).toBe(belowMinHeight(fitted.width));
    expect(fitted.height).toBeLessThanOrEqual(600);
    expect(belowMinHeight(fitted.width + 1)).toBeGreaterThan(600);
    // Wider than the screen and too short for its panel: no wider than the screen.
    expect(fitPlayer(size(500, 560), size(740, 450), size(700, 900))).toEqual(size(700, belowMinHeight(700)));
  });

  test("no_fitted_window_has_a_panel_too_short_to_use", () => {
    for (const room of rooms) {
      for (let width = 480; width <= room.width + 200; width += 7) {
        for (let height = 423; height <= room.height + 200; height += 11) {
          const fitted = fitPlayer(size(960, 480), size(width, height), room);
          const layout = playerLayout(fitted.width, fitted.height);
          expect(fitted.width <= room.width && fitted.height <= room.height).toBe(true);
          expect(layout.panel.height, `${width}x${height} in ${room.width}x${room.height}`).toBeGreaterThanOrEqual(BELOW_PANEL_MIN);
          expect(fitPlayer(fitted, fitted, room)).toEqual(fitted);
        }
      }
    }
  });

  test("a_window_bigger_than_the_screen_hugs_its_content_at_the_biggest_size_there", () => {
    // The CI's screen on macOS and Windows: 1100 wide was left at 480 tall.
    expect(fitPlayer(size(960, 480), size(1100, 480), size(1024, 720))).toEqual(size(1024, besideHeight(1024)));
    // The height alone, asking for a width past the screen (1266 at 600 tall).
    expect(fitPlayer(size(960, 480), size(960, 600), size(1200, 700))).toEqual(size(1200, besideHeight(1200)));
    // A wide and short screen: the height is what bounds it.
    const ultrawide = fitPlayer(size(3000, 900), size(3000, 1400), size(3440, 1000));
    expect(ultrawide.height).toBe(1000);
    expect(besideHeight(ultrawide.width)).toBe(1000);
    // Below, taller than the screen: as tall as it.
    expect(fitPlayer(size(520, 700), size(520, 900), size(1280, 672))).toEqual(size(520, 672));
    // Remembered from a taller screen: it opens whole on this one.
    expect(fitPlayer(size(759, 683), size(759, 683), size(1280, 672))).toEqual(size(760, 423));
  });
});

/** The session over a window and a button the test moves; time passes only through `tick`. */
function rig(options: { bounds?: Size; locked?: boolean; refuse?: boolean; seed?: Size | null } = {}) {
  let down = false;
  let questions = 0;
  const waits: (() => void)[] = [];
  const asked: Size[] = [];
  const session = createFitSession({
    pressed: async () => {
      questions += 1;
      return down;
    },
    room: async () => options.bounds ?? size(3000, 2000),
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
  const { seed = size(960, 480) } = options;
  if (seed) session.seed(seed, seed);
  const flush = async () => {
    for (let i = 0; i < 20; i += 1) await Promise.resolve();
  };
  return {
    asked,
    questions: () => questions,
    seed: (asked: Size, real = asked) => session.seed(asked, real),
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
  test("nothing_is_followed_before_the_windows_real_size_is_known", async () => {
    // The mode is still opening: an event of the regular window, or a drag of it nobody asked about.
    const window = rig({ seed: null });
    window.press();
    await window.resized(600, 600);
    window.release();
    await window.tick(20);
    expect(window.questions()).toBe(0);
    expect(window.asked).toEqual([]);
  });

  test("the_first_drag_starts_at_the_windows_real_size", async () => {
    // Only the height moved, and the drag's first event already has it: the width follows.
    const window = rig({ seed: null });
    await window.resized(600, 600);
    window.seed(size(960, 480));
    await window.tick();
    window.press();
    await window.resized(960, 560);
    window.release();
    await window.tick(2);
    expect(window.asked).toEqual([fitPlayer(size(960, 480), size(960, 560))]);
    expect(window.asked[0].height).toBe(560);
  });

  test("a_border_dragged_and_released_while_the_mode_opens_is_fitted_too", async () => {
    // The CI's 1340 × 480 on a 1280 × 800 screen: every event of the drag came before the opening was done.
    const window = rig({ seed: null, bounds: size(1280, 800) });
    await window.resized(960, 480);
    window.press();
    await window.resized(1340, 480);
    expect(window.questions()).toBe(0);
    window.seed(size(960, 480), size(1340, 480));
    await window.tick();
    window.release();
    await window.tick(2);
    expect(window.asked).toEqual([fitPlayer(size(960, 480), size(1340, 480), size(1280, 800))]);
  });

  test("a_drag_while_the_mode_opens_starts_at_the_size_the_mode_asked_for", async () => {
    // Only the height moved, from the size asked for: the width follows, as in any other drag.
    const window = rig({ seed: null });
    window.press();
    await window.resized(960, 560);
    window.seed(size(960, 480), size(960, 560));
    await window.tick();
    window.release();
    await window.tick(2);
    expect(window.asked).toEqual([fitPlayer(size(960, 480), size(960, 560))]);
    expect(window.asked[0].height).toBe(560);
  });

  test("an_opening_size_the_system_refused_is_no_drag", async () => {
    // The button is up: the window stays as the window manager left it, and the next drag starts there.
    const window = rig({ seed: null });
    await window.resized(960, 700);
    window.seed(size(960, 480), size(960, 700));
    await window.tick(20);
    expect(window.asked).toEqual([]);
    window.press();
    await window.resized(960, 760);
    window.release();
    await window.tick(2);
    expect(window.asked).toEqual([fitPlayer(size(960, 700), size(960, 760))]);
  });

  test("a_mode_left_while_it_opened_never_starts", async () => {
    const window = rig({ seed: null });
    window.stop();
    window.seed(size(960, 480));
    window.press();
    await window.resized(1100, 480);
    window.release();
    await window.tick(20);
    expect(window.asked).toEqual([]);
  });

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

  test("a_window_past_its_screen_is_fitted_to_it", async () => {
    const window = rig({ bounds: size(1024, 720) });
    window.press();
    await window.resized(1100, 480);
    window.release();
    await window.tick(20);
    expect(window.asked).toEqual([size(1024, besideHeight(1024))]);
  });

  test("a_locked_window_or_a_screen_under_the_minimum_is_left_alone", async () => {
    for (const options of [{ locked: true }, { bounds: size(1200, 400) }]) {
      const window = rig(options);
      await window.resized(960, 480);
      window.press();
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
