import { describe, expect, test } from "bun:test";
import {
  type WindowSettings,
  compactFor,
  dockLockOnResize,
  dockedSettings,
  leaveLanded,
  lyricsPhaseFor,
  playerEntry,
  playerSizeToKeep,
  surfaceFor,
} from "./surface";
import { toControl } from "./surfaceAction";

const found = { phase: "found" as const, hasTrack: true, dockLocked: false, playerShown: false };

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

  test("the_youtube_surface_comes_first", () => {
    const shown = { ...found, playerShown: true };
    expect(surfaceFor({ ...shown, width: 960, height: 600 })).toBe("youtube");
    expect(surfaceFor({ ...shown, hasTrack: false, width: 600, height: 600 })).toBe("youtube");
    expect(surfaceFor({ ...shown, width: 600, height: 70 })).toBe("youtube");
    expect(surfaceFor({ ...shown, dockLocked: true, width: 600, height: 70 })).toBe("youtube");
    expect(surfaceFor({ ...shown, phase: "none", width: 320, height: 590 })).toBe("youtube");
  });

  test("entering_youtube_keeps_the_dock_lock_and_the_player_minimum", () => {
    // Growing from the bar to the player's size never unlocks the bar.
    expect(dockLockOnResize("youtube", true, 600)).toBe(true);
    expect(dockLockOnResize("bar", true, 600)).toBe(false);
    expect(dockLockOnResize("bar", true, 70)).toBe(true);
    expect(dockLockOnResize("wide", false, 70)).toBe(false);
    // The mini-player rule does nothing in the player: no compact, and no release (whose `unfix`
    // would put back the 320 × 54 minimum).
    expect(compactFor("youtube", "none")).toBeNull();
    expect(compactFor("youtube", "found")).toBeNull();
    expect(compactFor("column", "none")).toBe(true);
    expect(compactFor("column", "found")).toBe(false);
    expect(compactFor("bar", "none")).toBe(false);
  });

  test("entering the player remembers where to come back to", () => {
    const size = { width: 600, height: 70 };
    expect(playerEntry({ size, compact: null, sizeBeforeCompact: null, lastPlayerSize: null })).toEqual({
      back: size,
      target: { width: 960, height: 600 },
    });
    // From the mini-player: the size before it, as `dock()` does.
    expect(
      playerEntry({ size: { width: 320, height: 590 }, compact: { width: 320, height: 590 }, sizeBeforeCompact: { width: 820, height: 560 }, lastPlayerSize: [1100, 640] }),
    ).toEqual({ back: { width: 820, height: 560 }, target: { width: 1100, height: 640 } });
  });

  test("leaving_the_player_keeps_the_bar_lock_until_the_window_is_back", () => {
    // Left from a locked bar at 600 × 70: the surface is the bar again at once, the window is not.
    const back = { width: 600, height: 70 };
    let leaving = !leaveLanded({ width: 960, height: 600 }, back);
    expect(leaving).toBe(true);
    // A resize event still at the player's size, before or after the resize back was asked.
    expect(dockLockOnResize("bar", true, 600, leaving)).toBe(true);
    expect(dockLockOnResize("bar", true, 540, leaving)).toBe(true);
    // The resize back lands (±2 px at a fractional scale): the guard ends.
    leaving = !leaveLanded({ width: 601, height: 71 }, back);
    expect(leaving).toBe(false);
    expect(dockLockOnResize("bar", true, 71, leaving)).toBe(true);
    // From then on, dragging the bar taller leaves it, as always.
    expect(dockLockOnResize("bar", true, 600, leaving)).toBe(false);
    // Nothing to go back to: nothing to wait for.
    expect(leaveLanded({ width: 960, height: 600 }, null)).toBe(true);
  });

  test("the_player_size_kept_is_never_below_its_minimum", () => {
    expect(playerSizeToKeep({ width: 1100.4, height: 639.6 })).toEqual([1100, 640]);
    expect(playerSizeToKeep({ width: 320, height: 54 })).toEqual([480, 520]);
    expect(playerSizeToKeep({ width: 900, height: 300 })).toEqual([900, 520]);
    expect(playerEntry({ size: { width: 600, height: 70 }, compact: null, sizeBeforeCompact: null, lastPlayerSize: [320, 54] }).target).toEqual({
      width: 480,
      height: 520,
    });
  });

  test("dock_keeps_the_other_settings", () => {
    const settings: WindowSettings = { dockLocked: false, lastTallSize: null, lastPlayerSize: [1100, 640] };
    expect(dockedSettings(settings, { width: 820.4, height: 559.6 })).toEqual({
      dockLocked: true,
      lastTallSize: [820, 560],
      lastPlayerSize: [1100, 640],
    });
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
