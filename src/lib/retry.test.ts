import { describe, expect, test } from "bun:test";
import { retryLyrics } from "./retry";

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
});
