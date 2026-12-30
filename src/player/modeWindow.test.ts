import { describe, expect, test } from "bun:test";
import { FIRST_SETTINGS, fitClip, sizeOf } from "../lib/forms";
import { playerSizeToKeep } from "../lib/surface";
import { type Size, fitPlayer, near } from "./fit";
import { besideHeight, playerMinSize } from "./layout";
import { type WindowNow, looked, placeOf } from "./modeWindow";

const size = (width: number, height: number): Size => ({ width, height });
const said = ({ width, height }: Size) => `${width}x${height}`;

const COLUMN = size(600, 600);
const BAR = size(600, 70);
const OPEN = size(960, 530);
const ROOM = size(3000, 2000);

/** The window read at `at`, with no drag, on a screen that holds any window, unless said. */
const read = (at: Size, more: Partial<WindowNow> = {}): WindowNow => ({ size: at, coming: null, room: ROOM, follows: true, drag: null, framed: false, ...more });

/** Every reading there is, of a window that was at `from`. */
const READINGS = {
  "no drag": (from) => read(from),
  "a size nobody dragged": () => read(size(960, 600)),
  "a size the program asked for, still to come": (from) => read(from, { coming: COLUMN }),
  "a drag that goes on": (from) => read(size(1100, 480), { drag: { from, over: false } }),
  "a click on the border": (from) => read(from, { drag: { from, over: true } }),
  "dragged wider and taller": (from) => read(size(1100, 480), { drag: { from, over: true } }),
  "dragged within a bar": (from) => read(size(700, 80), { drag: { from, over: true } }),
  "dragged to a size that hugs": (from) => read(size(1100, besideHeight(1100)), { drag: { from, over: true } }),
  "dragged past the screen": (from) => read(size(1100, 480), { room: size(1024, 720), drag: { from, over: true } }),
  "dragged on a screen under the minimum": (from) => read(size(960, 600), { room: size(1200, 400), drag: { from, over: true } }),
  "dragged on Wayland": (from) => read(size(1100, 480), { follows: false, drag: { from, over: true } }),
} satisfies Record<string, (from: Size) => WindowNow>;
type Reading = keyof typeof READINGS;

const NOTHING = Object.fromEntries(Object.keys(READINGS).map((reading) => [reading, "nothing"])) as Record<Reading, string>;
const TABLE: Record<"free" | "bar" | "mode", { at: Size; asks: Record<Reading, string> }> = {
  free: {
    at: COLUMN,
    asks: {
      ...NOTHING,
      "a drag that goes on": "again",
      "dragged wider and taller": "remember",
      "dragged within a bar": "remember",
      "dragged to a size that hugs": "remember",
      "dragged past the screen": "remember",
      "dragged on a screen under the minimum": "remember",
      "dragged on Wayland": "remember",
    },
  },
  bar: {
    at: BAR,
    asks: {
      ...NOTHING,
      "a drag that goes on": "again",
      "dragged wider and taller": "unlock",
      "dragged to a size that hugs": "unlock",
      "dragged past the screen": "unlock",
      "dragged on a screen under the minimum": "unlock",
      "dragged on Wayland": "unlock",
    },
  },
  mode: {
    at: OPEN,
    asks: {
      ...NOTHING,
      "a drag that goes on": "again",
      "dragged wider and taller": `fit ${said(size(1100, besideHeight(1100)))}, remember`,
      "dragged within a bar": `fit ${said(fitPlayer(OPEN, size(700, 80), ROOM))}, remember`,
      "dragged to a size that hugs": "remember",
      "dragged past the screen": `fit ${said(size(1024, besideHeight(1024)))}, remember`,
      "dragged on a screen under the minimum": "remember",
      "dragged on Wayland": "remember",
    },
  },
};

describe("each window with each thing that can be read of it", () => {
  for (const [window, { at, asks }] of Object.entries(TABLE)) {
    test(window, () => {
      const seen = Object.entries(READINGS).map(([reading, of]) => {
        const asked = looked(window === "mode" ? fitPlayer : (window as "free" | "bar"), of(at));
        return [reading, asked === null ? "nothing" : typeof asked === "string" ? asked : asked.fit ? `fit ${said(asked.fit)}, remember` : "remember"];
      });
      expect(Object.fromEntries(seen)).toEqual(asks);
    });
  }
});

/** The window and the page over it: the window tells of itself as `pointer.rs` does, and the page takes the steps of
 *  `App.svelte`. A size the program asks for is taken, unless `refuses` it, or gives another in its place. */
function linea({ at = COLUMN, locked = false, remembered = null as [number, number] | null, follows = true } = {}) {
  let size = at;
  let coming: Size | null = null;
  let drag: WindowNow["drag"] = null;
  let back: Size | null = null;
  let gives: ((asked: Size) => Size) | null = null;
  const now = (): WindowNow => ({ size, coming, room: ROOM, follows, framed: false, drag });
  /** A size with nobody at the border: the window manager's, or the program's as it lands. */
  const comes = (to: Size) => {
    if (near(to, size, 0)) return;
    [size, coming, drag] = [to, null, null];
  };
  const resize = (to: Size): Size => {
    [coming, drag] = [near(to, size, 1) ? null : to, null];
    comes(gives ? gives(to) : to);
    return size;
  };
  const rig = {
    get size() { return size; },
    settings: { dockLocked: locked, lastPlayerSize: remembered },
    comes,
    /** What the window does with the sizes it is asked for: takes them (`null`), or this. */
    takes(answer: typeof gives) { gives = answer; },
    refuses() { gives = () => size; },
    drags(...sizes: Size[]) {
      for (const to of sizes) {
        [drag, coming] = [{ from: drag?.over === false ? drag.from : size, over: false }, null];
        size = to;
      }
    },
    releases() { if (drag) drag = { ...drag, over: true }; },
    open() {
      back = placeOf(now());
      resize(sizeOf("two", "clip", { ...FIRST_SETTINGS, lastPlayerSize: rig.settings.lastPlayerSize }, ROOM));
    },
    leave() {
      const to = back ?? placeOf(now());
      back = null;
      resize(to);
    },
    look() {
      const asked = looked(back !== null ? fitPlayer : rig.settings.dockLocked ? "bar" : "free", now());
      if (asked === "unlock") rig.settings.dockLocked = false;
      else if (asked !== null && asked !== "again") {
        rig.settings.lastPlayerSize = playerSizeToKeep(asked.fit ? resize(asked.fit) : size, playerMinSize(follows));
      }
      return asked;
    },
  };
  return rig;
}

test("a_drag_of_the_clip_from_one_form_to_the_other_is_fitted_in_the_one_it_ends_in", () => {
  const dragged = (from: Size, to: Size, lyricsOnVideo = false, twoColumns = false) =>
    looked((from, to, room) => fitClip(from, to, room, { ...FIRST_SETTINGS, lyricsOnVideo, twoColumns }, null), read(to, { drag: { from, over: true } }));
  expect(dragged(OPEN, size(560, 530), false, true)).toEqual({ fit: size(560, 693) });
  expect(dragged(size(600, 716), size(1000, 716))).toEqual({ fit: size(1000, besideHeight(1000)) });
  expect(dragged(size(600, 716), size(400, 716))).toEqual({ fit: size(480, 716) });
  expect(dragged(size(600, 716), size(600, 800))).toEqual({ fit: null });
  expect(dragged(size(800, 450), size(1000, 450), true)).toEqual({ fit: size(1000, 563) });
  expect(dragged(OPEN, size(560, 530), true, true)).toEqual({ fit: size(640, 360) });
});

describe("one step after another", () => {
  test("a_drag_is_fitted_once_after_the_release_and_that_size_is_remembered", () => {
    const window = linea();
    window.open();
    for (const height of [490, 520, 560]) {
      window.drags(size(960, height));
      expect(window.look()).toBe("again");
    }
    expect(window.settings.lastPlayerSize).toBeNull();
    window.releases();
    window.look();
    const fitted = fitPlayer(OPEN, size(960, 560), ROOM);
    expect([window.size, window.settings.lastPlayerSize]).toEqual([fitted, [fitted.width, fitted.height]]);
    expect(window.look()).toBeNull();
  });

  test("I1_a_refused_fit_remembers_the_size_the_window_has", () => {
    const window = linea();
    window.open();
    window.drags(size(1100, 480));
    window.releases();
    window.refuses();
    window.look();
    expect(window.settings.lastPlayerSize).toEqual([1100, 480]);
    // Asked once: nothing asks again, nor does leaving change what is remembered.
    expect(window.look()).toBeNull();
    window.takes(null);
    window.leave();
    expect([window.size, window.settings.lastPlayerSize]).toEqual([COLUMN, [1100, 480]]);
  });

  test("I1_a_mode_that_never_had_its_size_remembers_nothing", () => {
    const window = linea({ remembered: [1100, 531] });
    window.refuses();
    window.open();
    expect(window.size).toEqual(COLUMN);
    window.look();
    window.leave();
    expect(window.settings.lastPlayerSize).toEqual([1100, 531]);
  });

  test("I2_leaving_with_no_drag_remembers_nothing_whatever_the_window_says", () => {
    // Minimized, tiled, resized by the program or hidden as it opens: none is the person's.
    for (const other of [size(480, 423), size(1920, 1080), size(960, 600)]) {
      const window = linea({ remembered: [1100, 531] });
      window.open();
      window.comes(other);
      expect(window.look()).toBeNull();
      window.leave();
      expect([window.size, window.settings.lastPlayerSize]).toEqual([COLUMN, [1100, 531]]);
    }
  });

  test("I3_the_next_drag_starts_at_the_fitted_size_even_when_nobody_looked_since", () => {
    const window = linea();
    window.open();
    window.drags(size(960, 560));
    window.releases();
    window.look();
    // Only the height again: the width follows, never the height back.
    window.drags(size(window.size.width, 600));
    window.releases();
    window.look();
    expect([window.size.height, besideHeight(window.size.width)]).toEqual([600, 600]);
  });

  test("I3_a_drag_after_an_opening_that_landed_late_starts_at_the_mode_s_size", () => {
    const window = linea();
    window.refuses();
    window.open();
    window.look();
    window.takes(null);
    window.comes(OPEN);
    window.drags(size(960, 560));
    window.releases();
    window.look();
    expect([window.size.height, besideHeight(window.size.width)]).toEqual([560, 560]);
  });

  test("I8_the_locked_bar_stays_locked_whatever_size_the_mode_leaves_it_at", () => {
    const window = linea({ at: BAR, locked: true });
    window.open();
    window.takes(() => size(640, 480));
    window.leave();
    for (let event = 0; event < 3; event += 1) expect(window.look()).toBeNull();
    // Maximized, or tiled.
    window.comes(size(1920, 1080));
    expect(window.look()).toBeNull();
    expect(window.settings.dockLocked).toBe(true);
    // The person drags it: within a bar it stays, taller it is left, and only once let go.
    window.drags(size(1920, 90));
    window.releases();
    window.look();
    expect(window.settings.dockLocked).toBe(true);
    window.drags(size(1920, 400));
    window.look();
    expect(window.settings.dockLocked).toBe(true);
    window.releases();
    window.look();
    expect(window.settings.dockLocked).toBe(false);
  });

  test("on_wayland_a_drag_is_remembered_and_leaves_the_bar_and_nothing_is_fitted", () => {
    const window = linea({ follows: false });
    window.open();
    window.drags(size(1100, 700));
    window.releases();
    window.look();
    expect([window.size, window.settings.lastPlayerSize]).toEqual([size(1100, 700), [1100, 700]]);
    // Under the compositor's own size, nothing.
    window.comes(size(1920, 1080));
    window.look();
    expect(window.settings.lastPlayerSize).toEqual([1100, 700]);
    const bar = linea({ at: BAR, locked: true, follows: false });
    bar.drags(size(600, 400));
    bar.releases();
    bar.look();
    expect(bar.settings.dockLocked).toBe(false);
  });

  test("opened_again_before_the_window_is_back_it_still_goes_back_there", () => {
    const window = linea();
    window.open();
    // Hidden, GTK keeps the mode's size until it is shown; that is not the size to go back to.
    window.refuses();
    window.leave();
    expect(window.size).toEqual(OPEN);
    window.open();
    window.takes(null);
    window.leave();
    expect(window.size).toEqual(COLUMN);
  });
});
