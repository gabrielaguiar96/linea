import { describe, expect, test } from "bun:test";
import { SEARCH } from "../lib/look";
import { type AddTimers, addButton } from "./addButton";

/** Timers a test runs by hand. */
function handTimers() {
  const pending = new Map<number, { run: () => void; ms: number }>();
  let next = 1;
  const timers: AddTimers = {
    set: (run, ms) => {
      pending.set(next, { run, ms });
      return next++;
    },
    clear: (handle) => void pending.delete(handle as number),
  };
  const fire = () => {
    for (const [handle, { run }] of [...pending]) {
      pending.delete(handle);
      run();
    }
  };
  return { timers, pending, fire };
}

/** An add the test settles by hand. */
function handAdd() {
  let settle: { resolve: () => void; reject: () => void } = { resolve: () => {}, reject: () => {} };
  let calls = 0;
  const add = () => {
    calls++;
    return new Promise<void>((resolve, reject) => (settle = { resolve, reject: () => reject(new Error("refused")) }));
  };
  return { add, settle: () => settle, calls: () => calls };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("the search result's ＋", () => {
  test("the_plus_comes_back_from_the_check_after_its_time", async () => {
    const { timers, pending, fire } = handTimers();
    const seen: boolean[] = [];
    const button = addButton((added) => seen.push(added), SEARCH.addedMs, timers);
    const queue = handAdd();
    expect(button.press(queue.add)).toBe(true);
    expect(seen).toEqual([]);
    queue.settle().resolve();
    await flush();
    expect(seen).toEqual([true]);
    expect([...pending.values()].map((t) => t.ms)).toEqual([SEARCH.addedMs]);
    fire();
    expect(seen).toEqual([true, false]);
    // The ＋ is back: it takes the next press.
    expect(button.press(queue.add)).toBe(true);
    expect(queue.calls()).toBe(2);
  });

  test("a_press_while_the_add_is_in_flight_or_the_check_shows_is_ignored", async () => {
    const { timers, fire } = handTimers();
    const button = addButton(() => {}, SEARCH.addedMs, timers);
    const queue = handAdd();
    button.press(queue.add);
    expect(button.press(queue.add)).toBe(false);
    queue.settle().resolve();
    await flush();
    expect(button.press(queue.add)).toBe(false);
    expect(queue.calls()).toBe(1);
    fire();
    expect(button.press(queue.add)).toBe(true);
  });

  test("a_refused_add_shows_nothing_and_takes_the_next_press", async () => {
    const { timers, pending } = handTimers();
    const seen: boolean[] = [];
    const button = addButton((added) => seen.push(added), SEARCH.addedMs, timers);
    const queue = handAdd();
    button.press(queue.add);
    queue.settle().reject();
    await flush();
    expect(seen).toEqual([]);
    expect(pending.size).toBe(0);
    expect(button.press(queue.add)).toBe(true);
  });

  test("an_add_that_resolves_after_the_row_is_gone_changes_nothing", async () => {
    const { timers, pending } = handTimers();
    const seen: boolean[] = [];
    const button = addButton((added) => seen.push(added), SEARCH.addedMs, timers);
    const queue = handAdd();
    button.press(queue.add);
    button.dispose();
    queue.settle().resolve();
    await flush();
    expect(seen).toEqual([]);
    expect(pending.size).toBe(0);
    expect(button.press(queue.add)).toBe(false);
  });

  test("the_row_going_while_the_check_shows_clears_its_timer", async () => {
    const { timers, pending } = handTimers();
    const seen: boolean[] = [];
    const button = addButton((added) => seen.push(added), SEARCH.addedMs, timers);
    const queue = handAdd();
    button.press(queue.add);
    queue.settle().resolve();
    await flush();
    expect(pending.size).toBe(1);
    button.dispose();
    expect(pending.size).toBe(0);
    expect(seen).toEqual([true]);
  });
});
