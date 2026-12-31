import { describe, expect, test } from "bun:test";
import {
  compactFor,
  fixWindowAt,
  isWindowSize,
  lyricsPhaseFor,
  playerSizeToKeep,
  type SurfaceInput,
  surfaceFor as surfaceOf,
} from "./surface";
import { PLAYER_MIN_SIZE, playerLayout, playerMinSize } from "../player/layout";
import { type Picture, formOf } from "./forms";
import { toControl } from "./surfaceAction";

const found = { phase: "found" as const, hasTrack: true, dockLocked: false, clip: false, mini: false, home: false, lyricsOnVideo: false, twoColumns: false };
/** The surface of a window of this size, by its form. */
const surfaceFor = ({ width, height, ...now }: Omit<SurfaceInput, "form"> & { width: number; height: number; twoColumns: boolean }) =>
  surfaceOf({ ...now, form: formOf({ width, height }, now, now.clip ? "clip" : ("cover" satisfies Picture)) });

describe("surface", () => {
  test("surface_for covers every surface", () => {
    expect(surfaceFor({ ...found, hasTrack: false, width: 600, height: 600 })).toBe("idle");
    // Home is where the person went, whatever plays and in whatever size.
    for (const now of [{}, { hasTrack: false }, { clip: true }]) expect(surfaceFor({ ...found, ...now, home: true, width: 712, height: 200 })).toBe("home");
    expect(surfaceFor({ ...found, width: 420, height: 640 })).toBe("column");
    expect(surfaceFor({ ...found, width: 820, height: 480 })).toBe("wide");
    expect(surfaceFor({ ...found, width: 600, height: 90 })).toBe("bar");
    expect(surfaceFor({ ...found, phase: "none", width: 320, height: 528 })).toBe("nolyrics");
  });

  test("the bar wins when locked, even tall; no lyrics in the bar stays a bar", () => {
    expect(surfaceFor({ ...found, dockLocked: true, width: 600, height: 600 })).toBe("bar");
    expect(surfaceFor({ ...found, phase: "none", width: 600, height: 90 })).toBe("bar");
  });

  test("the_stub_of_a_window_minimized_on_windows_is_no_size_of_it", () => {
    for (const [width, height] of [[160, 28], [144, 0], [0, 0], [600, 28]]) expect(isWindowSize({ width, height })).toBe(false);
    // The smallest bar, exact and rounded down by a screen's scale, and the usual ones.
    for (const [width, height] of [[320, 54], [319, 53], [600, 90], [600, 600]]) expect(isWindowSize({ width, height })).toBe(true);
  });

  test("a_locked_bar_stays_a_bar_with_nothing_playing", () => {
    const nothing = { ...found, hasTrack: false, phase: "idle" as const, width: 420, height: 70 };
    expect(surfaceFor({ ...nothing, dockLocked: true })).toBe("bar");
    expect(surfaceFor({ ...nothing, dockLocked: false })).toBe("idle");
    expect(surfaceFor({ ...nothing, dockLocked: true, clip: true })).toBe("bar");
  });

  test("side_by_side_starts_at_640", () => {
    expect(surfaceFor({ ...found, width: 639, height: 600 })).toBe("column");
    expect(surfaceFor({ ...found, width: 640, height: 600 })).toBe("wide");
  });

  test("the_clip_shows_in_both_tall_forms_and_never_in_the_mini_player", () => {
    const clip = { ...found, clip: true };
    expect(surfaceFor({ ...clip, width: 960, height: 480 })).toBe("youtube");
    expect(surfaceFor({ ...clip, phase: "none", width: 960, height: 480 })).toBe("youtube");
    expect(surfaceFor({ ...clip, width: 640, height: 741 })).toBe("youtube");
    // At any width under it: a drag goes through the narrowest ones.
    for (const width of [639, 600, 480, 320]) for (const phase of ["found", "none", "resolving"] as const) expect(surfaceFor({ ...clip, phase, width, height: 741 })).toBe("clipColumn");
    expect(surfaceFor({ ...clip, width: 960, height: 70 })).toBe("bar");
    expect(surfaceFor({ ...clip, dockLocked: true, width: 960, height: 480 })).toBe("bar");
    // Until the window has the clip's size, the mini-player's stays, with its own screen.
    expect(surfaceFor({ ...clip, phase: "none", mini: true, width: 320, height: 528 })).toBe("nolyrics");
    expect(surfaceFor({ ...clip, mini: true, width: 320, height: 528 })).toBe("column");
    expect(surfaceFor({ ...clip, hasTrack: false, width: 960, height: 480 })).toBe("idle");
  });

  test("with_the_lyrics_on_it_the_clip_is_one_column_at_any_width_until_two_are_asked_for", () => {
    const clip = { ...found, clip: true, lyricsOnVideo: true };
    for (const width of [320, 639, 640, 800, 1920]) for (const phase of ["found", "none", "resolving"] as const) expect(surfaceFor({ ...clip, phase, width, height: 450 })).toBe("immersive");
    expect(surfaceFor({ ...clip, twoColumns: true, width: 960, height: 530 })).toBe("youtube");
    // Two columns dragged that narrow are one, as ever.
    expect(surfaceFor({ ...clip, twoColumns: true, width: 639, height: 530 })).toBe("immersive");
    expect(surfaceFor({ ...clip, width: 800, height: 70 })).toBe("bar");
    expect(surfaceFor({ ...clip, clip: false, width: 800, height: 450 })).toBe("wide");
    expect(surfaceFor({ ...clip, phase: "none", mini: true, width: 320, height: 528 })).toBe("nolyrics");
  });

  test("the_mini_player_rule_leaves_the_clip_alone", () => {
    expect(compactFor("youtube", "none", true)).toBeNull();
    expect(compactFor("youtube", "found", true)).toBeNull();
    for (const phase of ["none", "found"]) for (const surface of ["clipColumn", "immersive"] as const) expect(compactFor(surface, phase, true)).toBeNull();
    expect(compactFor("attached", "none", true)).toBeNull();
    expect(compactFor("column", "none", true)).toBe(true);
    expect(compactFor("column", "found", true)).toBe(false);
    expect(compactFor("bar", "none", true)).toBe(false);
  });

  test("nothing_playing_is_the_mini_player", () => {
    // Nothing playing compacts the window as no lyrics does (spec 5.2, item 5); the locked bar stays a bar.
    expect(compactFor("idle", "idle", true)).toBe(true);
    expect(compactFor("bar", "idle", true)).toBe(false);
  });

  test("while_the_lyrics_resolve_the_window_keeps_its_size", () => {
    // From nothing playing to a song: no decision until the lyrics' outcome is known, so the window
    // changes once (found: the size before the mini-player; none: the mini-player), never back and forth.
    expect(compactFor("column", "resolving", true)).toBeNull();
    expect(compactFor("wide", "resolving", true)).toBeNull();
    expect(compactFor("column", "found", true)).toBe(false);
    expect(compactFor("nolyrics", "none", true)).toBe(true);
  });

  test("no_compact_decision_before_the_saved_settings", () => {
    // Before the saved settings arrive, a locked bar still reads as unlocked: deciding then could pin a
    // bar inside the mini-player's 320 × 528.
    expect(compactFor("idle", "idle", false)).toBeNull();
    expect(compactFor("nolyrics", "none", false)).toBeNull();
    expect(compactFor("column", "found", false)).toBeNull();
    expect(compactFor("idle", "idle", true)).toBe(true);
  });

  test("where_the_window_cannot_follow_a_drag_its_minimum_keeps_the_panel_usable", () => {
    // Wayland: nothing brings a window dragged to 480 × 423 back, and its panel would be 33 px tall.
    const min = playerMinSize(false);
    expect(min).toEqual({ width: 480, height: 536 });
    for (let width = min.width; width <= 1920; width += 1) expect(playerLayout(width, min.height).panel.height, String(width)).toBeGreaterThanOrEqual(146);
    expect(playerMinSize(true)).toEqual(PLAYER_MIN_SIZE);
    expect(playerSizeToKeep({ width: 960, height: 480 }, min)).toEqual([960, 536]);
  });

  test("the_player_size_kept_is_never_below_its_minimum", () => {
    expect(playerSizeToKeep({ width: 1100.4, height: 639.6 }, PLAYER_MIN_SIZE)).toEqual([1100, 640]);
    expect(playerSizeToKeep({ width: 320, height: 54 }, PLAYER_MIN_SIZE)).toEqual([480, 423]);
    expect(playerSizeToKeep({ width: 900, height: 300 }, PLAYER_MIN_SIZE)).toEqual([900, 423]);
    // Beside the video the height that hugs the content is kept, never raised.
    expect(playerSizeToKeep({ width: 960, height: 480 }, PLAYER_MIN_SIZE)).toEqual([960, 480]);
    expect(PLAYER_MIN_SIZE).toEqual({ width: 480, height: 423 });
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

describe("the mini-player's fixed window", () => {
  const recorder = () => {
    const calls: string[] = [];
    const call = (name: string) => async (size: { width: number; height: number }) => void calls.push(`${name} ${size.width}x${size.height}`);
    return { calls, ops: { setMinSize: call("min"), setMaxSize: call("max"), setSize: call("size") } };
  };

  test("a_free_window_takes_the_size_then_the_limits", async () => {
    const { calls, ops } = recorder();
    await fixWindowAt(ops, null, { width: 320, height: 300 });
    expect(calls).toEqual(["size 320x300", "min 320x300", "max 320x300"]);
  });

  test("from_one_fixed_size_to_another_the_limits_open_first", async () => {
    // Fixed at 300 high the window could not grow to 528, nor shrink back: the limits hold both on the way.
    const { calls, ops } = recorder();
    await fixWindowAt(ops, { width: 320, height: 300 }, { width: 320, height: 528 });
    await fixWindowAt(ops, { width: 320, height: 528 }, { width: 320, height: 300 });
    expect(calls).toEqual([
      "min 320x300", "max 320x528", "size 320x528", "min 320x528", "max 320x528",
      "min 320x300", "max 320x528", "size 320x300", "min 320x300", "max 320x300",
    ]);
  });
});
