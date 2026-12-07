import { describe, expect, test } from "bun:test";
import { lyricsPhaseFor, surfaceFor } from "./surface";
import { toControl } from "./surfaceAction";

const found = { phase: "found" as const, hasTrack: true, dockLocked: false };

describe("surface", () => {
  test("surface_for covers every surface", () => {
    expect(surfaceFor({ ...found, hasTrack: false, width: 600, height: 600 })).toBe("idle");
    expect(surfaceFor({ ...found, width: 420, height: 640 })).toBe("column");
    expect(surfaceFor({ ...found, width: 820, height: 480 })).toBe("wide");
    expect(surfaceFor({ ...found, width: 600, height: 90 })).toBe("bar");
    expect(surfaceFor({ ...found, phase: "none", width: 320, height: 590 })).toBe("nolyrics");
  });

  test("the bar wins when locked, even tall; no lyrics in the bar stays a bar", () => {
    expect(surfaceFor({ ...found, dockLocked: true, width: 600, height: 600 })).toBe("bar");
    expect(surfaceFor({ ...found, phase: "none", width: 600, height: 90 })).toBe("bar");
  });

  test("the morph flips to wide past its midpoint", () => {
    expect(surfaceFor({ ...found, width: 700, height: 600 })).toBe("column");
    expect(surfaceFor({ ...found, width: 760, height: 600 })).toBe("wide");
  });

  test("lyrics status maps to the ported phases", () => {
    expect(lyricsPhaseFor("idle")).toEqual({ phase: "idle", cause: "track" });
    expect(lyricsPhaseFor("loading")).toEqual({ phase: "resolving", cause: "track" });
    expect(lyricsPhaseFor("found")).toEqual({ phase: "found", cause: "track" });
    expect(lyricsPhaseFor("not-found")).toEqual({ phase: "none", cause: "track" });
    expect(lyricsPhaseFor("retrying")).toEqual({ phase: "none", cause: "stalled" });
  });
});

describe("surface action", () => {
  test("transport_click_sends_one_action", () => {
    expect(toControl({ kind: "playPause" }, true)).toEqual({ action: "pause" });
    expect(toControl({ kind: "playPause" }, false)).toEqual({ action: "play" });
    expect(toControl({ kind: "next" }, true)).toEqual({ action: "next" });
    expect(toControl({ kind: "previous" }, true)).toEqual({ action: "previous" });
    expect(toControl({ kind: "seek", positionMs: 61_234.6 }, true)).toEqual({ action: "seek", positionMs: 61_235 });
  });
});
