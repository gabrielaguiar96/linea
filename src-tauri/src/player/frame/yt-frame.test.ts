// The frame's script (yt-frame.js) under a fake `YT` and a fake `window`: the playerVars, the
// origins it takes commands from, the commands, and what it tells the parent.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const SOURCE = readFileSync(join(import.meta.dir, "yt-frame.js"), "utf8");
const FRAME_ORIGIN = "http://localhost:41234";
/** A dev build's parents: the app's scheme and the dev server. */
const PARENTS = ["tauri://localhost", "http://localhost:5173"];

type Listener = (event: { source: unknown; origin: string; data: unknown }) => void;

/** The frame under `parents`, framed by a page whose origin the browser reports as `ancestor`. */
function boot(parents: string[] = PARENTS, ancestor: string | null = PARENTS[0]) {
  const listeners: Listener[] = [];
  const toParent: [unknown, string][] = [];
  const parent = { postMessage: (message: unknown, origin: string) => toParent.push([message, origin]) };
  const intervals: { run: () => void; ms: number }[] = [];
  const announced: string[] = [];
  const win: Record<string, any> = {
    parent,
    location: { origin: FRAME_ORIGIN, ancestorOrigins: ancestor === null ? undefined : [ancestor] },
    addEventListener: (type: string, listener: Listener) => type === "message" && listeners.push(listener),
    dispatchEvent: (event: { type: string }) => announced.push(event.type),
    setInterval: (run: () => void, ms: number) => intervals.push({ run, ms }),
  };
  const document = { documentElement: { dataset: { parentOrigins: parents.join(" ") } }, referrer: "" };
  const calls: unknown[][] = [];
  const video = { state: -1, timeS: 0, durationS: 0, data: { video_id: "", title: "", author: "" } };
  let created: { element: string; options: any } | null = null;
  class Player {
    constructor(element: string, options: any) {
      created = { element, options };
    }
    loadVideoById(args: unknown) { calls.push(["loadVideoById", args]); }
    cueVideoById(args: unknown) { calls.push(["cueVideoById", args]); }
    playVideo() { calls.push(["playVideo"]); }
    pauseVideo() { calls.push(["pauseVideo"]); }
    seekTo(seconds: number, allowSeekAhead: boolean) { calls.push(["seekTo", seconds, allowSeekAhead]); }
    stopVideo() { calls.push(["stopVideo"]); }
    getPlayerState() { return video.state; }
    getCurrentTime() { return video.timeS; }
    getDuration() { return video.durationS; }
    getVideoData() { return video.data; }
    getIframe() { return { src: "https://www.youtube.com/embed/?enablejsapi=1&origin=http%3A%2F%2Flocalhost%3A41234&widget_referrer=https%3A%2F%2Fapp.linea.desktop" }; }
  }
  class FakeEvent {
    constructor(public type: string, public init?: unknown) {}
  }
  const clock = { ms: 1_765_000_000_000 };
  const errors: string[] = [];
  const console = { error: (message: string) => errors.push(message) };
  new Function("window", "document", "YT", "CustomEvent", "Date", "console", SOURCE)(win, document, { Player }, FakeEvent, { now: () => clock.ms }, console);
  win.onYouTubeIframeAPIReady();
  const events = () => created!.options.events;
  const fromParent = (data: unknown, origin = PARENTS[0], source: unknown = parent) => {
    for (const listener of listeners) listener({ source, origin, data });
  };
  return { win, created: () => created!, events, calls, video, clock, toParent, intervals, announced, fromParent, errors };
}

describe("yt-frame.js", () => {
  test("the_player_vars_are_exactly_the_allowed_ones", () => {
    const frame = boot();
    const { element, options } = frame.created();
    expect(element).toBe("player");
    // Nothing hides, skips or blocks ads; no `controls: 0`: the YouTube controls stay on.
    expect(options.playerVars).toEqual({
      playsinline: 1,
      enablejsapi: 1,
      origin: FRAME_ORIGIN,
      widget_referrer: "https://app.linea.desktop",
    });
    expect(frame.win.lineaFrame.parentOrigins).toEqual(PARENTS);
  });

  test("commands_from_other_origins_are_ignored", () => {
    const frame = boot();
    frame.events().onReady({});
    const play = { linea: 1, command: { command: "play" } };
    frame.fromParent(play, "https://evil.example");
    frame.fromParent(play, FRAME_ORIGIN);
    frame.fromParent(play, PARENTS[0], { postMessage() {} }); // the right origin, another window
    frame.fromParent({ command: { command: "play" } }); // not the protocol
    expect(frame.calls).toEqual([]);
    frame.fromParent(play);
    frame.fromParent(play, PARENTS[1]);
    expect(frame.calls).toEqual([["playVideo"], ["playVideo"]]);
  });

  test("load_cues_or_plays_from_the_saved_position", () => {
    const frame = boot();
    frame.events().onReady({});
    const send = (command: unknown) => frame.fromParent({ linea: 1, command });
    send({ command: "load", videoId: "OA2YUsJyQI0", play: false, startMs: 42_000 });
    send({ command: "load", videoId: "gqfCRqKDXrA", play: true, startMs: 0 });
    send({ command: "play" });
    send({ command: "pause" });
    send({ command: "seek", positionMs: 90_500 });
    send({ command: "stop" });
    expect(frame.calls).toEqual([
      ["cueVideoById", { videoId: "OA2YUsJyQI0", startSeconds: 42 }],
      ["loadVideoById", { videoId: "gqfCRqKDXrA", startSeconds: 0 }],
      ["playVideo"],
      ["pauseVideo"],
      ["seekTo", 90.5, true],
      ["stopVideo"],
    ]);
  });

  test("ready_and_snapshots_reach_the_parent", () => {
    const frame = boot();
    expect(frame.toParent).toEqual([]);
    frame.events().onReady({});
    // Only to the parent's origin.
    expect(frame.toParent).toEqual([[{ linea: 1, ready: true }, PARENTS[0]]]);
    expect(frame.intervals.map((interval) => interval.ms)).toEqual([250]);
    frame.toParent.length = 0;

    // No video yet: nothing to tell.
    frame.intervals[0].run();
    expect(frame.toParent).toEqual([]);

    Object.assign(frame.video, { state: 1, timeS: 12.5, durationS: 214, data: { video_id: "OA2YUsJyQI0", title: "the cure", author: "Olivia Rodrigo" } });
    frame.intervals[0].run();
    const snapshot = { videoId: "OA2YUsJyQI0", state: 1, currentTimeS: 12.5, durationS: 214, nowMs: frame.clock.ms, error: null, title: "the cure", author: "Olivia Rodrigo" };
    expect(frame.toParent).toEqual([[{ linea: 1, snapshot }, PARENTS[0]]]);
    frame.toParent.length = 0;

    frame.video.state = 2;
    frame.events().onStateChange({ data: 2 });
    expect(frame.toParent[0]).toEqual([{ linea: 1, snapshot: { ...snapshot, state: 2 } }, PARENTS[0]]);
    frame.toParent.length = 0;

    // An error before the player has the video's data: the id is the one the parent asked for.
    frame.fromParent({ linea: 1, command: { command: "load", videoId: "lineablock1", play: true, startMs: 0 } });
    Object.assign(frame.video, { state: -1, timeS: 0, durationS: 0, data: { video_id: "", title: "", author: "" } });
    frame.events().onError({ data: 150 });
    expect(frame.toParent[0]).toEqual([
      { linea: 1, snapshot: { videoId: "lineablock1", state: -1, currentTimeS: 0, durationS: 0, nowMs: frame.clock.ms, error: 150, title: null, author: null } },
      PARENTS[0],
    ]);

    // The page's own scripts (the embed gate) still hear the player.
    expect(frame.announced).toEqual(["linea-frame:ready", "linea-frame:state", "linea-frame:error"]);
  });

  test("the_frame_posts_only_to_its_parents_origin", () => {
    const ready = { linea: 1, ready: true };
    // A dev build framed by the dev server: never a post to the app's scheme.
    const dev = boot(PARENTS, PARENTS[1]);
    dev.events().onReady({});
    Object.assign(dev.video, { state: 1, timeS: 1, durationS: 214, data: { video_id: "OA2YUsJyQI0", title: "", author: "" } });
    dev.intervals[0].run();
    dev.intervals[0].run();
    expect(dev.toParent.map(([, origin]) => origin)).toEqual([PARENTS[1], PARENTS[1], PARENTS[1]]);
    expect(dev.win.lineaFrame.parentOrigin).toBe(PARENTS[1]);
    // A release build has one parent origin: it is the parent's, whatever the browser reports.
    const release = boot(["tauri://localhost"], null);
    release.events().onReady({});
    expect(release.toParent).toEqual([[ready, "tauri://localhost"]]);
    // Framed by a page that is not a parent (`frame-ancestors` would refuse it): nothing goes out.
    const stranger = boot(PARENTS, "https://evil.example");
    stranger.events().onReady({});
    expect(stranger.toParent).toEqual([]);
    expect(stranger.win.lineaFrame.parentOrigin).toBeNull();
    expect(dev.errors).toEqual([]);
    expect(release.errors).toEqual([]);
  });

  test("the_identity_the_youtube_frame_gets_is_told_only_to_the_parent", () => {
    // What the real-YouTube e2e records (plan 5, Task 8, owner decision 7): the frame's origin, its own
    // referrer, and the URL of YouTube's frame, which carries `origin` and `widget_referrer`.
    const frame = boot();
    const ask = { linea: 1, identity: true };
    frame.events().onReady({});
    frame.toParent.length = 0;
    frame.fromParent(ask, "https://evil.example");
    frame.fromParent(ask, PARENTS[0], { postMessage() {} });
    expect(frame.toParent).toEqual([]);
    frame.fromParent(ask);
    expect(frame.toParent).toEqual([
      [
        {
          linea: 1,
          identity: {
            origin: FRAME_ORIGIN,
            referrer: "",
            playerSrc: "https://www.youtube.com/embed/?enablejsapi=1&origin=http%3A%2F%2Flocalhost%3A41234&widget_referrer=https%3A%2F%2Fapp.linea.desktop",
          },
        },
        PARENTS[0],
      ],
    ]);
    expect(frame.calls).toEqual([]);
  });

  test("a_frame_with_no_parent_origin_says_so_once", () => {
    // The browser names a page that is not a parent: one error, naming the origins expected.
    const stranger = boot(PARENTS, "https://evil.example");
    stranger.events().onReady({});
    stranger.intervals[0].run();
    expect(stranger.errors).toHaveLength(1);
    expect(stranger.errors[0]).toContain("tauri://localhost, http://localhost:5173");
    expect(stranger.errors[0]).toContain("https://evil.example");
    // A webview without `ancestorOrigins` in a dev build: loud as well.
    const unnamed = boot(PARENTS, null);
    expect(unnamed.win.lineaFrame.parentOrigin).toBeNull();
    expect(unnamed.errors).toHaveLength(1);
    expect(unnamed.errors[0]).toContain("tauri://localhost, http://localhost:5173");
  });
});
