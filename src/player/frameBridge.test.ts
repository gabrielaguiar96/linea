import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { PLAYER_COMMAND_EVENT, connectFrame, frameAttributes } from "./frameBridge";
import type { FrameSnapshot } from "./report";

const FRAME_ORIGIN = "http://localhost:41234";

const snapshot: FrameSnapshot = {
  videoId: "OA2YUsJyQI0",
  state: 2,
  currentTimeS: 12.5,
  durationS: 214,
  nowMs: 1_000,
  error: null,
  title: "the cure",
  author: "Olivia Rodrigo",
};

/** A page with one framed window, its message listeners, and what reached Tauri. */
function rig() {
  const listeners = new Set<(event: { source: unknown; origin: string; data: unknown }) => void>();
  const posted: [unknown, string][] = [];
  const frameWindow = { postMessage: (message: unknown, origin: string) => posted.push([message, origin]) };
  const invoked: [string, Record<string, unknown> | undefined][] = [];
  const handlers = new Map<string, (event: { payload: unknown }) => void>();
  let unlistened = 0;
  const deps = {
    frameOrigin: FRAME_ORIGIN,
    session: 3,
    target: () => frameWindow,
    window: {
      addEventListener: (_: "message", fn: (event: MessageEvent) => void) => listeners.add(fn as never),
      removeEventListener: (_: "message", fn: (event: MessageEvent) => void) => listeners.delete(fn as never),
    },
    invoke: async (command: string, args?: Record<string, unknown>) => {
      invoked.push([command, args]);
      return undefined;
    },
    listen: async <T,>(event: string, handler: (event: { payload: T }) => void) => {
      handlers.set(event, handler as never);
      return () => {
        unlistened += 1;
        handlers.delete(event);
      };
    },
  };
  const message = (source: unknown, origin: string, data: unknown) => {
    for (const listener of [...listeners]) listener({ source, origin, data });
  };
  return { deps, frameWindow, posted, invoked, handlers, listeners, message, unlistened: () => unlistened };
}

describe("frame bridge", () => {
  test("frame_messages_from_other_origins_are_ignored", async () => {
    const r = rig();
    await connectFrame(r.deps);
    // Another origin, even from the frame's window.
    r.message(r.frameWindow, "http://localhost:9999", { linea: 1, ready: true });
    r.message(r.frameWindow, "https://www.youtube.com", { linea: 1, snapshot });
    // The right origin, from another window.
    r.message({ postMessage() {} }, FRAME_ORIGIN, { linea: 1, snapshot });
    // Not the protocol.
    r.message(r.frameWindow, FRAME_ORIGIN, { snapshot });
    r.message(r.frameWindow, FRAME_ORIGIN, "ready");
    expect(r.invoked).toEqual([]);

    r.message(r.frameWindow, FRAME_ORIGIN, { linea: 1, ready: true });
    r.message(r.frameWindow, FRAME_ORIGIN, { linea: 1, snapshot });
    expect(r.invoked).toEqual([
      // The stay the frame was framed for: a frame of an earlier stay never takes the `Load`.
      ["player_frame_ready", { session: 3 }],
      [
        "player_report",
        {
          report: {
            videoId: "OA2YUsJyQI0",
            state: "paused",
            positionMs: 12_500,
            positionAtMs: 1_000,
            durationMs: 214_000,
            error: null,
            title: "the cure",
            author: "Olivia Rodrigo",
            // A snapshot with no `errorCode`, no `rate` and no `loadId` (an older frame): none, 1× and untagged.
            errorCode: null,
            ratePermille: null,
            loadId: null,
          },
        },
      ],
    ]);
  });

  test("a snapshot without a video id never reaches the player", async () => {
    const r = rig();
    await connectFrame(r.deps);
    r.message(r.frameWindow, FRAME_ORIGIN, { linea: 1, snapshot: { ...snapshot, videoId: 7 } });
    r.message(r.frameWindow, FRAME_ORIGIN, { linea: 1, snapshot: null });
    expect(r.invoked).toEqual([]);
  });

  test("the player's commands go to the frame, at its origin only", async () => {
    const r = rig();
    const disconnect = await connectFrame(r.deps);
    const load = { command: "load", videoId: "OA2YUsJyQI0", play: false, startMs: 42_000 };
    r.handlers.get(PLAYER_COMMAND_EVENT)?.({ payload: { session: 3, ...load } });
    expect(r.posted).toEqual([[{ linea: 1, command: load }, FRAME_ORIGIN]]);
    disconnect();
    expect(r.unlistened()).toBe(1);
    expect(r.listeners.size).toBe(0);
    r.message(r.frameWindow, FRAME_ORIGIN, { linea: 1, ready: true });
    expect(r.invoked).toEqual([]);
  });

  test("a_command_of_another_stay_never_reaches_this_frame", async () => {
    // Signing in or out of YouTube frames a new player: the old frame's `Pause` may arrive once the
    // page already framed the next stay. Only the stay the command was decided in takes it.
    const r = rig();
    await connectFrame(r.deps);
    const send = (payload: unknown) => r.handlers.get(PLAYER_COMMAND_EVENT)?.({ payload });
    send({ session: 2, command: "pause" });
    send({ session: 4, command: "pause" });
    send({ command: "pause" });
    send({ session: "3", command: "pause" });
    send(null);
    expect(r.posted).toEqual([]);
    send({ session: 3, command: "pause" });
    expect(r.posted).toEqual([[{ linea: 1, command: { command: "pause" } }, FRAME_ORIGIN]]);
  });

  test("the_frame_is_sandboxed_without_top_navigation", () => {
    const attributes = frameAttributes();
    expect(attributes).toEqual({
      sandbox: "allow-scripts allow-same-origin allow-popups allow-presentation",
      allow: "autoplay; encrypted-media; fullscreen; picture-in-picture",
      referrerpolicy: "no-referrer",
    });
    expect(attributes.sandbox).not.toContain("allow-top-navigation");
  });

  test("the_page_sends_the_frame_no_referer", () => {
    // Owner's decision 7 (2026-12-14): WebView2's page (http://tauri.localhost) sent its Referer to
    // the frame, and YouTube's IFrame API put it in place of the `widget_referrer` the frame asks for.
    expect(frameAttributes().referrerpolicy).toBe("no-referrer");
  });

  test("a_ready_from_an_earlier_stay_never_drives_the_new_frame", async () => {
    // Two stays in the mode, as `{#key stay}` makes them: the first frame's bridge, then the second's
    // with a new frame window and the next session, sharing the page's message listeners.
    const r = rig();
    const firstFrame = r.frameWindow;
    const secondFrame = { postMessage: (message: unknown, origin: string) => r.posted.push([message, origin]) };
    const offFirst = await connectFrame({ ...r.deps, session: 1, target: () => firstFrame });
    // The page never saw the first stay end (hidden and reopened within one state tick): its bridge is
    // still up when the second comes, and its `ready` says the first stay, which Rust ignores.
    await connectFrame({ ...r.deps, session: 2, target: () => secondFrame });
    r.message(firstFrame, FRAME_ORIGIN, { linea: 1, ready: true });
    expect(r.invoked).toEqual([["player_frame_ready", { session: 1 }]]);
    // The key replaced the first frame: its bridge is gone, and a late `ready` from it reaches nothing.
    offFirst();
    r.invoked.length = 0;
    r.message(firstFrame, FRAME_ORIGIN, { linea: 1, ready: true });
    expect(r.invoked).toEqual([]);
    // Only the new frame's `ready`, with the new stay, drives the player.
    r.message(secondFrame, FRAME_ORIGIN, { linea: 1, ready: true });
    expect(r.invoked).toEqual([["player_frame_ready", { session: 2 }]]);
  });

  test("the_surface_keys_the_frame_on_the_stay_it_passes_down", () => {
    // One value keys the block and is the frame's session: a new stay is a new frame and a new bridge.
    const surface = readFileSync(join(import.meta.dir, "YouTubeSurface.svelte"), "utf8");
    expect(surface).toMatch(/const stay = \$derived\(player\?\.session \?\? 0\);/);
    expect(surface).toMatch(/\{#key stay\}\s*<PlayerFrame [^>]*session=\{stay\}[^>]*\/>\s*\{\/key\}/);
  });
});
