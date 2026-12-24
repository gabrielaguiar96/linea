import { describe, expect, test } from "bun:test";
import {
  type WindowSettings,
  compactFor,
  dockLockOnResize,
  dockedSettings,
  enterPlayerWindow,
  fixWindowAt,
  leaveGuardAfterRequest,
  leaveLanded,
  lyricsPhaseFor,
  playerEntry,
  playerExit,
  playerSizeToKeep,
  resizeEvent,
  resizeUnderLeaveGuard,
  surfaceFor,
  WINDOW_MIN_SIZE,
} from "./surface";
import { PLAYER_MIN_SIZE, playerLayout, playerMinSize } from "../player/layout";
import { toControl } from "./surfaceAction";

const found = { phase: "found" as const, hasTrack: true, dockLocked: false, playerShown: false };

/** A screen that holds any window, where the window follows a drag. */
const SCREEN = { min: PLAYER_MIN_SIZE, room: { width: Infinity, height: Infinity } };

describe("surface", () => {
  test("surface_for covers every surface", () => {
    expect(surfaceFor({ ...found, hasTrack: false, width: 600, height: 600 })).toBe("idle");
    expect(surfaceFor({ ...found, width: 420, height: 640 })).toBe("column");
    expect(surfaceFor({ ...found, width: 820, height: 480 })).toBe("wide");
    expect(surfaceFor({ ...found, width: 600, height: 90 })).toBe("bar");
    expect(surfaceFor({ ...found, phase: "none", width: 320, height: 528 })).toBe("nolyrics");
  });

  test("the bar wins when locked, even tall; no lyrics in the bar stays a bar", () => {
    expect(surfaceFor({ ...found, dockLocked: true, width: 600, height: 600 })).toBe("bar");
    expect(surfaceFor({ ...found, phase: "none", width: 600, height: 90 })).toBe("bar");
  });

  test("a_locked_bar_stays_a_bar_with_nothing_playing", () => {
    const nothing = { ...found, hasTrack: false, phase: "idle" as const, width: 420, height: 70 };
    expect(surfaceFor({ ...nothing, dockLocked: true })).toBe("bar");
    expect(surfaceFor({ ...nothing, dockLocked: false })).toBe("idle");
    expect(surfaceFor({ ...nothing, dockLocked: true, playerShown: true })).toBe("youtube");
  });

  test("side_by_side_starts_at_640", () => {
    expect(surfaceFor({ ...found, width: 639, height: 600 })).toBe("column");
    expect(surfaceFor({ ...found, width: 640, height: 600 })).toBe("wide");
  });

  test("the_youtube_surface_comes_first", () => {
    const shown = { ...found, playerShown: true };
    expect(surfaceFor({ ...shown, width: 960, height: 600 })).toBe("youtube");
    expect(surfaceFor({ ...shown, hasTrack: false, width: 600, height: 600 })).toBe("youtube");
    expect(surfaceFor({ ...shown, width: 600, height: 70 })).toBe("youtube");
    expect(surfaceFor({ ...shown, dockLocked: true, width: 600, height: 70 })).toBe("youtube");
    expect(surfaceFor({ ...shown, phase: "none", width: 320, height: 528 })).toBe("youtube");
  });

  test("entering_youtube_keeps_the_dock_lock_and_the_player_minimum", () => {
    // Growing from the bar to the player's size never unlocks the bar.
    expect(dockLockOnResize("youtube", true, 600)).toBe(true);
    expect(dockLockOnResize("bar", true, 600)).toBe(false);
    expect(dockLockOnResize("bar", true, 70)).toBe(true);
    expect(dockLockOnResize("wide", false, 70)).toBe(false);
    // The mini-player rule does nothing in the player: no compact, and no release (whose `unfix`
    // would put back the 320 × 54 minimum).
    expect(compactFor("youtube", "none", true)).toBeNull();
    expect(compactFor("youtube", "found", true)).toBeNull();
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

  test("entering the player remembers where to come back to", () => {
    const size = { width: 600, height: 70 };
    expect(playerEntry({ ...SCREEN, size, compact: null, sizeBeforeCompact: null, lastPlayerSize: null })).toEqual({
      back: size,
      target: { width: 960, height: 480 },
    });
    // From the mini-player: the size before it, as `dock()` does.
    expect(
      playerEntry({ ...SCREEN, size: { width: 320, height: 528 }, compact: { width: 320, height: 528 }, sizeBeforeCompact: { width: 820, height: 560 }, lastPlayerSize: [1100, 640] }),
    ).toEqual({ back: { width: 820, height: 560 }, target: { width: 1100, height: 531 } });
  });

  test("a_saved_size_opens_hugging_the_content", () => {
    const opensAt = (lastPlayerSize: [number, number]) => playerEntry({ ...SCREEN, size: { width: 600, height: 600 }, compact: null, sizeBeforeCompact: null, lastPlayerSize }).target;
    // The owner's window before spec 10.1.
    expect(opensAt([960, 600])).toEqual({ width: 960, height: 480 });
    expect(opensAt([960, 480])).toEqual({ width: 960, height: 480 });
    // Below the video a taller window keeps its height; a shorter one (480 × 520, an older minimum) grows.
    expect(opensAt([520, 700])).toEqual({ width: 520, height: 700 });
    expect(opensAt([480, 520])).toEqual({ width: 480, height: 536 });
  });

  test("where_the_window_cannot_follow_a_drag_its_minimum_keeps_the_panel_usable", () => {
    // Wayland: nothing brings a window dragged to 480 × 423 back, and its panel would be 33 px tall.
    const min = playerMinSize(false);
    expect(min).toEqual({ width: 480, height: 536 });
    for (let width = min.width; width <= 1920; width += 1) expect(playerLayout(width, min.height).panel.height, String(width)).toBeGreaterThanOrEqual(146);
    expect(playerMinSize(true)).toEqual(PLAYER_MIN_SIZE);
    // It opens at its minimum at once, never at 480 tall to jump to 536 after.
    const opensAt = (lastPlayerSize: [number, number] | null) => playerEntry({ ...SCREEN, min, size: { width: 600, height: 600 }, compact: null, sizeBeforeCompact: null, lastPlayerSize }).target;
    expect(opensAt(null)).toEqual({ width: 960, height: 536 });
    expect(opensAt([1100, 531])).toEqual({ width: 1100, height: 536 });
    expect(opensAt([520, 700])).toEqual({ width: 520, height: 700 });
    expect(playerSizeToKeep({ width: 960, height: 480 }, min)).toEqual([960, 536]);
  });

  test("a_saved_size_opens_whole_on_a_smaller_screen", () => {
    const opensAt = (lastPlayerSize: [number, number]) =>
      playerEntry({ ...SCREEN, room: { width: 1280, height: 672 }, size: { width: 600, height: 600 }, compact: null, sizeBeforeCompact: null, lastPlayerSize }).target;
    expect(opensAt([759, 683])).toEqual({ width: 760, height: 423 });
    expect(opensAt([960, 480])).toEqual({ width: 960, height: 480 });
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

  test("a_refused_resize_back_still_ends_the_leave_guard", () => {
    const back = { width: 600, height: 70 };
    // Leaving: stray events at the player's size, before the resize back is asked, never unlock.
    let guard = resizeUnderLeaveGuard("leaving");
    expect(guard).toEqual({ guarded: true, next: "leaving" });
    expect(dockLockOnResize("bar", true, 600, guard.guarded)).toBe(true);
    // The resize back is asked.
    let state = leaveGuardAfterRequest({ width: 960, height: 600 }, back);
    expect(state).toBe("requested");
    // The window manager refuses it: its answer is an event still at the player's size. It does
    // not unlock, and it ends the guard.
    guard = resizeUnderLeaveGuard(state);
    expect(guard).toEqual({ guarded: true, next: "off" });
    expect(dockLockOnResize("bar", true, 600, guard.guarded)).toBe(true);
    state = guard.next;
    // The owner drags the bar taller: that unlocks it, as always.
    guard = resizeUnderLeaveGuard(state);
    expect(guard).toEqual({ guarded: false, next: "off" });
    expect(dockLockOnResize("bar", true, 640, guard.guarded)).toBe(false);
    // Refused without any event: the owner's first drag event is the one after the request, and
    // the next one unlocks.
    state = leaveGuardAfterRequest({ width: 960, height: 600 }, back);
    expect(resizeUnderLeaveGuard(state)).toEqual({ guarded: true, next: "off" });
    expect(resizeUnderLeaveGuard("off").guarded).toBe(false);
    // Nothing to go back to, or already there: no resize, no guard.
    expect(leaveGuardAfterRequest({ width: 960, height: 600 }, null)).toBe("off");
    expect(leaveGuardAfterRequest({ width: 601, height: 70 }, back)).toBe("off");
  });

  test("the_player_size_kept_is_never_below_its_minimum", () => {
    expect(playerSizeToKeep({ width: 1100.4, height: 639.6 }, PLAYER_MIN_SIZE)).toEqual([1100, 640]);
    expect(playerSizeToKeep({ width: 320, height: 54 }, PLAYER_MIN_SIZE)).toEqual([480, 423]);
    expect(playerSizeToKeep({ width: 900, height: 300 }, PLAYER_MIN_SIZE)).toEqual([900, 423]);
    // Beside the video the height that hugs the content is kept, never raised.
    expect(playerSizeToKeep({ width: 960, height: 480 }, PLAYER_MIN_SIZE)).toEqual([960, 480]);
    expect(playerEntry({ ...SCREEN, size: { width: 600, height: 70 }, compact: null, sizeBeforeCompact: null, lastPlayerSize: [320, 54] }).target).toEqual({
      width: 480,
      height: 536,
    });
    expect(PLAYER_MIN_SIZE).toEqual({ width: 480, height: 423 });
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

describe("entering the player's window", () => {
  /** A window that records its calls, and fails `setSize` when asked to. */
  function windowRig(failSize = false) {
    const calls: string[] = [];
    return {
      calls,
      ops: {
        setMaxSize: async (size: { width: number; height: number } | null) => {
          calls.push(`max ${size === null ? "none" : `${size.width}x${size.height}`}`);
        },
        setSize: async (size: { width: number; height: number }) => {
          calls.push(`size ${size.width}x${size.height}`);
          if (failSize) throw new Error("refused");
          return size;
        },
        setMinSize: async (size: { width: number; height: number }) => {
          calls.push(`min ${size.width}x${size.height}`);
        },
      },
    };
  }

  test("the_size_comes_before_the_minimum", async () => {
    // A minimum raised first grows the window on its own on macOS (600 × 70 → 600 × 520 → 600 × 600).
    const rig = windowRig();
    await enterPlayerWindow(rig.ops, { width: 960, height: 600 }, PLAYER_MIN_SIZE);
    expect(rig.calls).toEqual(["max none", "min 320x54", "size 960x600", `min ${PLAYER_MIN_SIZE.width}x${PLAYER_MIN_SIZE.height}`]);
  });

  test("the_mini_players_least_height_is_gone_before_the_size", async () => {
    // From 320 × 488 (no lyrics) the 480 px tall window asked for would be held at 488.
    const rig = windowRig();
    await enterPlayerWindow(rig.ops, { width: 960, height: 480 }, PLAYER_MIN_SIZE);
    const size = rig.calls.indexOf("size 960x480");
    expect(rig.calls.slice(0, size)).toContain(`min ${WINDOW_MIN_SIZE.width}x${WINDOW_MIN_SIZE.height}`);
    expect(WINDOW_MIN_SIZE.height).toBeLessThan(PLAYER_MIN_SIZE.height);
  });

  test("the_real_size_comes_back", async () => {
    // What the fit's session is told (`createFitSession`'s `seed`): the window's own, beside the one asked for.
    const rig = windowRig();
    const real = await enterPlayerWindow({ ...rig.ops, setSize: async () => ({ width: 900, height: 480 }) }, { width: 960, height: 480 }, PLAYER_MIN_SIZE);
    expect(real).toEqual({ width: 900, height: 480 });
  });

  test("a_refused_resize_still_gets_the_minimum", async () => {
    const rig = windowRig(true);
    await expect(enterPlayerWindow(rig.ops, { width: 960, height: 600 }, PLAYER_MIN_SIZE)).rejects.toThrow("refused");
    expect(rig.calls).toEqual(["max none", "min 320x54", "size 960x600", `min ${PLAYER_MIN_SIZE.width}x${PLAYER_MIN_SIZE.height}`]);
  });
});

describe("one resize event and the bar lock", () => {
  test("an_echo_at_the_bars_own_size_never_unlocks", () => {
    // Windows once sent an event at the size the window already had (an echo): at the bar's height it
    // keeps the lock, whatever the surface and wherever the leave guard stands.
    for (const surface of ["bar", "youtube", "column"] as const) {
      for (const guard of ["off", "leaving", "requested"] as const) {
        expect(resizeEvent({ surface, locked: true, height: 70, guard }).locked).toBe(true);
      }
    }
  });

  test("bar_to_player_and_back_with_echoes_keeps_the_lock", () => {
    let at = { locked: true, guard: "off" as "off" | "leaving" | "requested" };
    const event = (surface: "bar" | "youtube", height: number) => {
      at = resizeEvent({ surface, height, ...at });
      return at.locked;
    };
    // Entering: an echo at the bar before the page switches, the landing, an echo at the player's size.
    expect(event("bar", 70)).toBe(true);
    expect(event("youtube", 600)).toBe(true);
    expect(event("youtube", 600)).toBe(true);
    // Leaving: the surface is the bar again before the window is; an echo at the player's size, then the
    // request, the landing at the bar and an echo there.
    at = { ...at, guard: "leaving" };
    expect(event("bar", 600)).toBe(true);
    at = { ...at, guard: leaveGuardAfterRequest({ width: 600, height: 600 }, { width: 600, height: 70 }) };
    expect(event("bar", 70)).toBe(true);
    expect(at.guard).toBe("off");
    expect(event("bar", 70)).toBe(true);
    // And the owner dragging the bar taller still leaves it.
    expect(event("bar", 600)).toBe(false);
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

describe("leaving the player's window", () => {
  test("still_without_lyrics_it_goes_straight_to_the_mini_player", () => {
    // Entered from the mini-player, whose size to come back to is the one before it (600 × 600): while
    // the track still has no lyrics, leaving lands on the mini-player in one step and keeps that size.
    expect(playerExit({ width: 600, height: 600 }, { width: 960, height: 600 }, { width: 320, height: 488 })).toEqual({
      target: { width: 320, height: 488 },
      compactFrom: { width: 600, height: 600 },
    });
    // Nothing to go back to: the mini-player all the same, from the size the window has.
    expect(playerExit(null, { width: 960, height: 600 }, { width: 320, height: 300 })).toEqual({
      target: { width: 320, height: 300 },
      compactFrom: { width: 960, height: 600 },
    });
  });

  test("with_lyrics_it_goes_back_to_the_size_it_came_from", () => {
    expect(playerExit({ width: 600, height: 600 }, { width: 960, height: 600 }, null)).toEqual({ target: { width: 600, height: 600 }, compactFrom: null });
    expect(playerExit(null, { width: 960, height: 600 }, null)).toEqual({ target: null, compactFrom: null });
  });
});
