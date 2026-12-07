import { describe, expect, test } from "bun:test";
import { applyState, initialView, type WireState } from "./state";

const wire = (over: Partial<WireState> = {}): WireState => ({
  nowPlaying: { title: "the cure", artist: "Olivia Rodrigo" },
  positionMs: 15_000,
  lyrics: {
    status: "found",
    origin: "lrclib",
    document: {
      lines: [
        { id: "l0", text: "all the pretty girls" },
        { id: "l1", text: "my head is full of poison" },
      ],
    },
  },
  activeLine: 1,
  ...over,
});

describe("applyState", () => {
  test("found state exposes the lines and the active index", () => {
    const view = applyState(initialView, wire());
    expect(view.status).toBe("found");
    expect(view.lines.map((l) => l.text)).toEqual(["all the pretty girls", "my head is full of poison"]);
    expect(view.activeIndex).toBe(1);
    expect(view.title).toBe("the cure");
  });

  test("not-found clears the lines", () => {
    const found = applyState(initialView, wire());
    const view = applyState(found, wire({ lyrics: { status: "not-found", origin: "not-found", document: null }, activeLine: null }));
    expect(view.status).toBe("not-found");
    expect(view.lines).toEqual([]);
    expect(view.activeIndex).toBeNull();
  });

  test("retrying clears the lines", () => {
    const found = applyState(initialView, wire());
    const view = applyState(found, wire({ lyrics: { status: "retrying", origin: "not-found", document: null }, activeLine: null }));
    expect(view.status).toBe("retrying");
    expect(view.lines).toEqual([]);
    expect(view.activeIndex).toBeNull();
  });

  test("an active line out of range marks no line", () => {
    const view = applyState(initialView, wire({ activeLine: 7 }));
    expect(view.activeIndex).toBeNull();
  });

  test("the same document keeps the same lines array between ticks", () => {
    const first = applyState(initialView, wire());
    const second = applyState(first, wire({ activeLine: 0 }));
    expect(second.lines).toBe(first.lines);
    expect(second.activeIndex).toBe(0);
  });

  test("nothing playing is idle", () => {
    const view = applyState(initialView, wire({ nowPlaying: null, positionMs: null, lyrics: { status: "idle", origin: null, document: null }, activeLine: null }));
    expect(view.status).toBe("idle");
    expect(view.title).toBeNull();
  });
});
