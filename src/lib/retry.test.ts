import { describe, expect, test } from "bun:test";
import { retryLyrics, retryShown } from "./retry";

describe("retry", () => {
  test("the_button_asks_the_core_with_retry_lyrics", async () => {
    const calls: unknown[][] = [];
    const call = async (...args: unknown[]) => {
      calls.push(args);
      return true;
    };
    expect(await retryLyrics(call)).toBe(true);
    expect(calls).toEqual([["retry_lyrics"]]);

    const notFound = async () => false;
    expect(await retryLyrics(notFound)).toBe(false);

    // A command that rejects (the core gone, a build without it) is "not found", never a throw.
    const rejects = async () => {
      throw new Error("no such command");
    };
    expect(await retryLyrics(rejects)).toBe(false);
  });

  test("the_pill_stays_busy_until_the_state_shows_the_lyrics", () => {
    // Pressed on track "a", whose lyrics did not load: busy while they are still none, even after the
    // core said "found" (the state shows it only on the next tick, up to 250 ms later).
    expect(retryShown("a", "a", "none")).toBe(true);
    // The state brings them: the pill goes with the screen, never enabled again in between.
    expect(retryShown("a", "a", "found")).toBe(false);
    expect(retryShown("a", "a", "resolving")).toBe(false);
    // Another track: never busy there.
    expect(retryShown("a", "b", "none")).toBe(false);
    expect(retryShown(null, "a", "none")).toBe(false);
  });
});
