// The fixes from the PR #4 final review, as tests: each one failed before its fix.
import { describe, expect, mock, test } from "bun:test";
import { restoreStillValid } from "./autoCompact";
import { dockLockAfterResize } from "./dock";
import { stamped } from "./stamp";
import { applyState, initialView, type WireState } from "./state";
import { createTicker } from "./ticker";
import { progressAccessibilityValue } from "./transport";
import { trackKey } from "./state";

const wire = (over: Partial<WireState> = {}): WireState => ({
  nowPlaying: { source: "mpris", title: "the cure", artist: "Olivia Rodrigo" },
  positionMs: 0,
  lyrics: { status: "found", origin: "lrclib", document: { synced: true, lines: [{ id: "l0", text: "a", timestampMs: 1000 }] } },
  activeLine: 0,
  ...over,
});

describe("review fixes", () => {
  test("F3: a value loaded for another key (cover, tint) is not shown", () => {
    expect(stamped({ key: "https://a/1.jpg", value: "data:a" }, "https://a/1.jpg")).toBe("data:a");
    expect(stamped({ key: "https://a/1.jpg", value: "data:a" }, "https://a/2.jpg")).toBeNull();
    expect(stamped(null, "https://a/1.jpg")).toBeNull();
  });

  test("F4: a failed cover download is tried again", async () => {
    let calls = 0;
    mock.module("@tauri-apps/api/core", () => ({ invoke: async () => (++calls === 1 ? null : "data:image/png;base64,AA") }));
    const { artworkDataUrl } = await import("./artwork");
    expect(await artworkDataUrl("https://is1-ssl.mzstatic.com/retry.jpg")).toBeNull();
    expect(await artworkDataUrl("https://is1-ssl.mzstatic.com/retry.jpg")).toBe("data:image/png;base64,AA");
    expect(calls).toBe(2);
  });

  test("F11: the rig's covers are their own image URL", async () => {
    const calls: string[] = [];
    mock.module("@tauri-apps/api/core", () => ({
      invoke: async (_cmd: string, args: { url: string }) => {
        calls.push(args.url);
        return "data:image/png;base64,BB";
      },
    }));
    const { artworkDataUrl } = await import("./artwork");
    expect(await artworkDataUrl("/fixture-covers/ashes.jpg")).toBe("/fixture-covers/ashes.jpg");
    expect(calls).toEqual([]);
    // Only the rig's exact prefix: a cover on the disk still goes through the command.
    expect(await artworkDataUrl("/Users/x/cover.jpg")).toBe("data:image/png;base64,BB");
    expect(calls).toEqual(["/Users/x/cover.jpg"]);
  });

  test("F5: dragging the bar taller than a bar unlocks it; a bar stays locked", () => {
    expect(dockLockAfterResize(true, 70)).toBe(true);
    expect(dockLockAfterResize(true, 400)).toBe(false);
    expect(dockLockAfterResize(false, 70)).toBe(false);
  });

  test("F5: the compact size survives fractional-DPI rounding", () => {
    expect(restoreStillValid({ width: 321, height: 527 }, { width: 320, height: 528 })).toBe(true);
    expect(restoreStillValid({ width: 330, height: 528 }, { width: 320, height: 528 })).toBe(false);
  });

  test("F7: the frame loop runs only while active, and catches up at once when it resumes", () => {
    const frames: (() => void)[] = [];
    let cancelled = 0;
    let ticks = 0;
    const ticker = createTicker({
      request: (fn) => frames.push(fn),
      cancel: () => cancelled++,
      onFrame: () => ticks++,
    });
    ticker.setActive(false);
    expect(frames.length).toBe(0);
    ticker.setActive(true); // visible and playing again: one immediate frame, then the loop
    expect(ticks).toBe(1);
    expect(frames.length).toBe(1);
    frames.shift()?.();
    expect(ticks).toBe(2);
    ticker.setActive(false); // hidden or paused: the pending frame is cancelled
    expect(cancelled).toBe(1);
    ticker.setActive(false);
    expect(cancelled).toBe(1);
  });

  test("F8: the track key changes with the track, not with the clock", () => {
    const a = applyState(initialView, wire());
    const later = applyState(a, wire({ positionMs: 5000 }));
    const b = applyState(a, wire({ nowPlaying: { source: "mpris", title: "vampire", artist: "Olivia Rodrigo" } }));
    expect(trackKey(later)).toBe(trackKey(a));
    expect(trackKey(b)).not.toBe(trackKey(a));
  });

  test("F9: the progress value speaks the UI language", () => {
    expect(progressAccessibilityValue(84000, 190000, "of")).toBe("1:24 of 3:10");
    expect(progressAccessibilityValue(84000, 190000, "de")).toBe("1:24 de 3:10");
  });

  test("F10: unsynced lyrics never mark an active line; new words replace the lines", () => {
    const unsynced = applyState(initialView, wire({ lyrics: { status: "found", origin: "lrclib", document: { synced: false, lines: [{ id: "l0", text: "a" }] } }, activeLine: 0 }));
    expect(unsynced.activeIndex).toBeNull();
    const plain = applyState(initialView, wire());
    const withWords = applyState(plain, wire({
      lyrics: { status: "found", origin: "lrclib", document: { synced: true, lines: [{ id: "l0", text: "a", timestampMs: 1000, words: [{ text: "a", startMs: 1000, endMs: 1200 }] }] } },
    }));
    expect(withWords.lines[0].words?.length).toBe(1);
  });
});
