import { describe, expect, test } from "bun:test";
import { type Size, fitPlayer } from "./fit";
import { PLAYER_MIN_SIZE, besideHeight } from "./layout";
import { type ModeWindow, REGULAR, type WindowNow, answered, entered, left, leavesTheBar, looked, placeOf } from "./modeWindow";

const size = (width: number, height: number): Size => ({ width, height });
const said = ({ width, height }: Size) => `${width}x${height}`;

const COLUMN = size(600, 600);
const BAR = size(600, 70);
const OPEN = size(960, 480);
const WIDER = size(1100, 480);
const MINI = size(320, 488);

/** The window read at `at`: the button up and no drag, on a screen that holds any window, unless said. */
const read = (at: Size, more: Partial<WindowNow> = {}): WindowNow => ({ size: at, room: size(3000, 2000), follows: true, dragged: false, down: false, ...more });
const entry = { compact: null, sizeBeforeCompact: null, lastPlayerSize: null, min: PLAYER_MIN_SIZE };

/** Every state the window can be in, and the size it has there. */
const STATES = {
  regular: { window: REGULAR, at: COLUMN },
  /** The way back to the bar was refused, or is still to come. */
  "regular, owed": { window: { owed: { asked: BAR, had: OPEN }, mode: null }, at: OPEN },
  open: { window: { owed: null, mode: { back: COLUMN, min: PLAYER_MIN_SIZE, from: OPEN, drag: null } }, at: OPEN },
  /** Hidden as it opened, or refused. */
  "open, owed": { window: { owed: { asked: OPEN, had: COLUMN }, mode: { back: COLUMN, min: PLAYER_MIN_SIZE, from: OPEN, drag: null } }, at: COLUMN },
  dragging: { window: { owed: null, mode: { back: COLUMN, min: PLAYER_MIN_SIZE, from: OPEN, drag: WIDER } }, at: WIDER },
} satisfies Record<string, { window: ModeWindow; at: Size }>;
type State = keyof typeof STATES;

/** Everything that can happen to it, and what it says to do. A late event of the page is `the same size again`: the
 *  window is read then, wherever the event's own size came from. */
const EVENTS = {
  "the same size again": (w, at) => look(w, read(at)),
  "a click": (w, at) => look(w, read(at, { down: true })),
  "a size nobody dragged": (w) => look(w, read(size(960, 600))),
  "a size nobody dragged, clicking": (w) => look(w, read(size(960, 600), { down: true })),
  "the border held": (w) => look(w, read(WIDER, { dragged: true, down: true })),
  "the border already released": (w) => look(w, read(WIDER, { dragged: true })),
  "a size asked and taken": (w, at) => ({ next: answered(w, size(700, 500), { before: at, after: size(701, 500) }) }),
  "a size asked and not taken": (w, at) => ({ next: answered(w, size(700, 500), { before: at, after: at }) }),
  "a size asked and another given": (w, at) => ({ next: answered(w, size(700, 500), { before: at, after: size(720, 640) }) }),
  opened: (w, at) => {
    const { next, target } = entered(w, read(at), entry);
    return { next, does: `to ${said(target)}` };
  },
  "closed, with lyrics": (w, at) => close(w, at, null),
  "closed, without": (w, at) => close(w, at, MINI),
} satisfies Record<string, (window: ModeWindow, at: Size) => { next: ModeWindow; does?: string }>;
type Event = keyof typeof EVENTS;

function look(window: ModeWindow, now: WindowNow) {
  const { next, again, fit } = looked(window, now);
  return { next, does: [again && "again", fit && `fit ${said(fit)}`, leavesTheBar(next, now) && "no bar"].filter(Boolean).join(", ") };
}
function close(window: ModeWindow, at: Size, compact: Size | null) {
  const { next, target, remember } = left(window, read(at), compact);
  return { next, does: `to ${said(target)}, ${remember ? `remember ${remember.join("x")}` : "remember nothing"}` };
}

function told({ next: { owed, mode }, does = "" }: { next: ModeWindow; does?: string }): string {
  const state = mode === null ? "regular" : mode.drag ? `dragging ${said(mode.from)} to ${said(mode.drag)}` : `open at ${said(mode.from)}`;
  return `${state}${owed ? `, owed ${said(owed.asked)}` : ""}${does && `: ${does}`}`;
}

const TABLE: Record<State, Partial<Record<Event, string>>> = {
  regular: {
    "the same size again": "regular: no bar",
    "a click": "regular: no bar",
    "a size nobody dragged": "regular: no bar",
    "a size nobody dragged, clicking": "regular: no bar",
    "the border held": "regular: no bar",
    "the border already released": "regular: no bar",
    "a size asked and taken": "regular",
    "a size asked and not taken": "regular, owed 700x500",
    "a size asked and another given": "regular",
    opened: "open at 960x480: to 960x480",
  },
  "regular, owed": {
    "the same size again": "regular, owed 600x70",
    "a click": "regular, owed 600x70",
    "a size nobody dragged": "regular: no bar",
    "a size nobody dragged, clicking": "regular: no bar",
    "the border held": "regular: no bar",
    "the border already released": "regular: no bar",
    "a size asked and taken": "regular",
    "a size asked and not taken": "regular, owed 700x500",
    "a size asked and another given": "regular",
    opened: "open at 960x480, owed 600x70: to 960x480",
  },
  open: {
    "the same size again": "open at 960x480",
    "a click": "open at 960x480",
    "a size nobody dragged": "open at 960x600",
    "a size nobody dragged, clicking": "open at 960x600",
    "the border held": "dragging 960x480 to 1100x480: again",
    "the border already released": "dragging 960x480 to 1100x480: again",
    "a size asked and taken": "open at 960x480",
    "a size asked and not taken": "open at 960x480, owed 700x500",
    "a size asked and another given": "open at 960x480",
    "closed, with lyrics": "regular: to 600x600, remember 960x480",
    "closed, without": "regular: to 320x488, remember 960x480",
  },
  "open, owed": {
    "the same size again": "open at 600x600, owed 960x480",
    "a click": "open at 600x600, owed 960x480",
    "a size nobody dragged": "open at 960x600",
    "a size nobody dragged, clicking": "open at 960x600",
    "the border held": "dragging 960x480 to 1100x480: again",
    "the border already released": "dragging 960x480 to 1100x480: again",
    "a size asked and taken": "open at 960x480",
    "a size asked and not taken": "open at 960x480, owed 700x500",
    "a size asked and another given": "open at 960x480",
    "closed, with lyrics": "regular, owed 960x480: to 600x600, remember nothing",
    "closed, without": "regular, owed 960x480: to 320x488, remember nothing",
  },
  dragging: {
    "the same size again": `open at 1100x480: fit 1100x${besideHeight(1100)}`,
    "a click": "dragging 960x480 to 1100x480: again",
    "a size nobody dragged": "dragging 960x480 to 960x600: again",
    "a size nobody dragged, clicking": "dragging 960x480 to 960x600: again",
    "the border held": "dragging 960x480 to 1100x480: again",
    "the border already released": "dragging 960x480 to 1100x480: again",
    "a size asked and taken": "dragging 960x480 to 1100x480",
    "a size asked and not taken": "dragging 960x480 to 1100x480, owed 700x500",
    "a size asked and another given": "dragging 960x480 to 1100x480",
    "closed, with lyrics": "regular: to 600x600, remember 1100x480",
    "closed, without": "regular: to 320x488, remember 1100x480",
  },
};

describe("the mode's window, each state with each thing that can happen", () => {
  for (const state of Object.keys(STATES) as State[]) {
    test(state.replaceAll(/\W+/g, "_"), () => {
      const { window, at } = STATES[state];
      const mode = (window as ModeWindow).mode !== null;
      // The mode opens in the regular window and closes in its own (`settleMode`).
      const events = (Object.keys(EVENTS) as Event[]).filter((event) => (mode ? event !== "opened" : !event.startsWith("closed")));
      const seen = Object.fromEntries(events.map((event) => [event, told(EVENTS[event](window, at))]));
      expect(seen).toEqual(TABLE[state]);
    });
  }
});

/** The steps `App.svelte` takes, over a window the test moves. */
function stay(at: Size, window: ModeWindow = REGULAR) {
  const rig = {
    window,
    look(now: WindowNow) {
      const { next, again, fit } = looked(rig.window, now);
      rig.window = next;
      return again ? "again" : fit;
    },
    open(now = read(at), after?: Size) {
      const { next, target } = entered(rig.window, now, entry);
      rig.window = answered(next, target, { before: now.size, after: after ?? target });
      return target;
    },
    close(now: WindowNow, after?: Size) {
      const { next, target, remember } = left(rig.window, now, null);
      rig.window = answered(next, target, { before: now.size, after: after ?? target });
      return { target, remember };
    },
  };
  return rig;
}

describe("the mode's window, one step after another", () => {
  test("a_drag_is_fitted_once_after_the_release_from_the_size_before_it", () => {
    const window = stay(COLUMN);
    window.open();
    expect(window.look(read(OPEN))).toBeNull();
    // Only the height moves, in steps, and stops with the button down: nothing jumps.
    for (const height of [490, 520, 560]) expect(window.look(read(size(960, height), { dragged: true, down: true }))).toBe("again");
    expect(window.look(read(size(960, 560), { down: true }))).toBe("again");
    // Released, and one more size comes late: not over yet.
    expect(window.look(read(size(960, 564)))).toBe("again");
    const fitted = fitPlayer(OPEN, size(960, 564), size(3000, 2000));
    expect(fitted.height).toBe(564);
    expect(window.look(read(size(960, 564)))).toEqual(fitted);
    // The window's answer is not another drag, whether it took the size or not, and the next one starts there.
    expect(window.look(read(fitted))).toBeNull();
    expect(window.look(read(size(fitted.width, 600), { dragged: true }))).toBe("again");
    expect(window.look(read(size(fitted.width, 600)))).toEqual(fitPlayer(fitted, size(fitted.width, 600), size(3000, 2000)));
  });

  test("a_refused_fit_is_asked_once", () => {
    const window = stay(COLUMN);
    window.open();
    window.look(read(WIDER, { dragged: true }));
    const fit = window.look(read(WIDER)) as Size;
    window.window = answered(window.window, fit, { before: WIDER, after: WIDER });
    expect(window.look(read(WIDER))).toBeNull();
    expect(window.look(read(WIDER, { down: true }))).toBeNull();
  });

  test("a_drag_while_the_mode_opens_starts_at_the_size_it_asked_for", () => {
    // Dragged and released before the opening was over: the page reads it all at once.
    const window = stay(COLUMN);
    window.open(read(COLUMN), size(960, 560));
    expect(window.look(read(size(960, 560), { dragged: true }))).toBe("again");
    expect(window.look(read(size(960, 560)))).toEqual(fitPlayer(OPEN, size(960, 560), size(3000, 2000)));
  });

  test("a_click_while_the_mode_opens_never_fits_the_window_anywhere", () => {
    // The window manager gave another size, and the person is only clicking: the next drag starts there.
    const window = stay(COLUMN);
    window.open(read(COLUMN), size(960, 700));
    expect(window.look(read(size(960, 700), { down: true }))).toBeNull();
    expect(window.look(read(size(960, 700)))).toBeNull();
    window.look(read(size(960, 760), { dragged: true }));
    expect(window.look(read(size(960, 760)))).toEqual(fitPlayer(size(960, 700), size(960, 760), size(3000, 2000)) as Size);
  });

  test("a_window_that_already_hugs_or_a_screen_under_the_minimum_is_left_alone", () => {
    for (const now of [read(size(1100, besideHeight(1100))), read(size(960, 600), { room: size(1200, 400) })]) {
      const window = stay(COLUMN);
      window.open();
      expect(window.look({ ...now, dragged: true })).toBe("again");
      expect(window.look(now)).toBeNull();
    }
    // Past its screen: the biggest one there.
    const window = stay(COLUMN);
    window.open();
    window.look(read(WIDER, { dragged: true, room: size(1024, 720) }));
    expect(window.look(read(WIDER, { room: size(1024, 720) }))).toEqual(size(1024, besideHeight(1024)));
  });

  test("a_mode_hidden_as_it_opens_remembers_nothing_and_goes_back", () => {
    const window = stay(COLUMN);
    // Hidden, the window keeps the regular size, and a late event of it changes nothing.
    window.open(read(COLUMN), COLUMN);
    window.look(read(COLUMN));
    expect(window.close(read(COLUMN))).toEqual({ target: COLUMN, remember: null });
    expect(window.window).toEqual(REGULAR);
  });

  test("a_window_that_takes_the_size_late_remembers_it", () => {
    const window = stay(COLUMN);
    window.open(read(COLUMN), COLUMN);
    // No event reached the page yet: the reading at the leave is enough.
    expect(window.close(read(size(1040, 511)))).toEqual({ target: COLUMN, remember: [1040, 511] });
  });

  test("a_size_from_someone_else_as_it_opens_is_remembered", () => {
    // The window manager, or the control CLI, gave its own just then: the window has it, and owes nothing.
    const window = stay(COLUMN);
    window.open(read(COLUMN), size(1000, 495));
    expect(window.close(read(size(1000, 495))).remember).toEqual([1000, 495]);
  });

  test("opened_again_before_the_window_is_back_it_still_goes_back_there", () => {
    const window = stay(COLUMN);
    window.open();
    // Hidden, the window stays at the mode's size; opened again, that is not the size to go back to.
    window.close(read(OPEN), OPEN);
    expect(placeOf(window.window, read(OPEN))).toEqual(COLUMN);
    window.open(read(OPEN));
    expect(window.close(read(OPEN)).target).toEqual(COLUMN);
  });

  test("a_bar_goes_through_the_mode_and_back_still_locked", () => {
    const window = stay(BAR);
    window.open();
    expect(leavesTheBar(window.window, read(OPEN))).toBe(false);
    // The way back is refused, and the page hears of it more than once: nobody made the bar taller.
    expect(window.close(read(OPEN), OPEN).target).toEqual(BAR);
    for (let event = 0; event < 3; event += 1) {
      window.look(read(OPEN));
      expect(leavesTheBar(window.window, read(OPEN))).toBe(false);
    }
    // The person drags it to a size of theirs: that leaves the bar.
    const dragged = read(size(960, 500), { dragged: true });
    window.look(dragged);
    expect(leavesTheBar(window.window, dragged)).toBe(true);
    // Back at the bar, an echo of its own size keeps it.
    expect(leavesTheBar(REGULAR, read(BAR))).toBe(false);
    expect(leavesTheBar(REGULAR, read(size(601, 71)))).toBe(false);
  });

  test("from_the_mini_player_the_size_to_go_back_to_is_the_one_before_it", () => {
    const { next, target } = entered(REGULAR, read(MINI), { ...entry, compact: MINI, sizeBeforeCompact: COLUMN, lastPlayerSize: [1100, 640] });
    expect([next.mode?.back, target]).toEqual([COLUMN, size(1100, 531)]);
  });
});
