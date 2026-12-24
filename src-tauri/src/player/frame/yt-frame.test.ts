// The frame's script (yt-frame.js) under a fake `YT` and a fake `window`: the playerVars, the
// origins it takes commands from, the commands, and what it tells the parent.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const SOURCE = readFileSync(join(import.meta.dir, "yt-frame.js"), "utf8");
const FRAME_ORIGIN = "http://localhost:21234";
/** A dev build's parents: the app's scheme and the dev server. */
const PARENTS = ["tauri://localhost", "http://localhost:5173"];

type Listener = (event: { source: unknown; origin: string; data: unknown }) => void;

/** The frame under `parents`, framed by a page whose origin the browser reports as `ancestor`. */
function boot(parents: string[] = PARENTS, ancestor: string | null = PARENTS[0]) {
  const clock = { ms: 1_765_000_000_000 };
  const listeners: Listener[] = [];
  const toParent: [unknown, string][] = [];
  const parent = { postMessage: (message: unknown, origin: string) => toParent.push([message, origin]) };
  const intervals: { run: () => void; ms: number }[] = [];
  /** The frame's timeouts, run by `advance` on the fake clock. */
  const timeouts: { at: number; run: () => void }[] = [];
  const announced: string[] = [];
  const win: Record<string, any> = {
    parent,
    location: { origin: FRAME_ORIGIN, ancestorOrigins: ancestor === null ? undefined : [ancestor] },
    addEventListener: (type: string, listener: Listener) => type === "message" && listeners.push(listener),
    dispatchEvent: (event: { type: string }) => announced.push(event.type),
    setInterval: (run: () => void, ms: number) => intervals.push({ run, ms }),
    setTimeout: (run: () => void, ms: number) => timeouts.push({ at: clock.ms + ms, run }),
  };
  const document = { documentElement: { dataset: { parentOrigins: parents.join(" ") } } };
  const calls: unknown[][] = [];
  const video: { state: number; timeS: number; durationS: number; rate: number; data: Record<string, string> } = { state: -1, timeS: 0, durationS: 0, rate: 1, data: { video_id: "", title: "", author: "" } };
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
    getPlaybackRate() { return video.rate; }
  }
  class FakeEvent {
    constructor(public type: string, public init?: unknown) {}
  }
  const errors: string[] = [];
  const console = { error: (message: string) => errors.push(message) };
  new Function("window", "document", "YT", "CustomEvent", "Date", "console", SOURCE)(win, document, { Player }, FakeEvent, { now: () => clock.ms }, console);
  win.onYouTubeIframeAPIReady();
  const events = () => created!.options.events;
  const fromParent = (data: unknown, origin = PARENTS[0], source: unknown = parent) => {
    for (const listener of listeners) listener({ source, origin, data });
  };
  /** Moves the clock `ms` on, running the timeouts due on the way. */
  const advance = (ms: number) => {
    const end = clock.ms + ms;
    for (;;) {
      timeouts.sort((a, b) => a.at - b.at);
      const next = timeouts[0];
      if (!next || next.at > end) break;
      timeouts.shift();
      clock.ms = next.at;
      next.run();
    }
    clock.ms = end;
  };
  return { win, created: () => created!, events, calls, video, clock, toParent, intervals, announced, fromParent, errors, advance, timeouts };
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
    const snapshot = { videoId: "OA2YUsJyQI0", state: 1, currentTimeS: 12.5, durationS: 214, nowMs: frame.clock.ms, error: null, errorCode: null, rate: 1, loadId: 0, ends: 0, title: "the cure", author: "Olivia Rodrigo" };
    expect(frame.toParent).toEqual([[{ linea: 1, snapshot }, PARENTS[0]]]);
    frame.toParent.length = 0;

    frame.video.state = 2;
    frame.events().onStateChange({ data: 2 });
    expect(frame.toParent[0]).toEqual([{ linea: 1, snapshot: { ...snapshot, state: 2 } }, PARENTS[0]]);
    frame.toParent.length = 0;

    // An error before the player has the video's data: the id is the one the parent asked for, and
    // the error is that load's.
    frame.fromParent({ linea: 1, command: { command: "load", videoId: "lineablock1", play: true, startMs: 0, loadId: 4 } });
    Object.assign(frame.video, { state: -1, timeS: 0, durationS: 0, data: { video_id: "", title: "", author: "" } });
    const erredAt = frame.clock.ms;
    frame.events().onError({ data: 150 });
    // A 150 with no error code waits for it (a_150_waits_for_its_error_code); none comes here.
    frame.advance(1_000);
    expect(frame.toParent[0]).toEqual([
      { linea: 1, snapshot: { videoId: "lineablock1", state: -1, currentTimeS: 0, durationS: 0, nowMs: erredAt, error: 150, errorCode: null, rate: 1, loadId: 4, ends: 0, title: null, author: null } },
      PARENTS[0],
    ]);

    // The page's own scripts (the embed gate) still hear the player.
    expect(frame.announced).toEqual(["linea-frame:ready", "linea-frame:state", "linea-frame:error"]);
  });

  test("an_error_is_tagged_with_the_load_whose_video_the_data_names", () => {
    const frame = boot();
    frame.events().onReady({});
    const load = (videoId: string, loadId: number) => frame.fromParent({ linea: 1, command: { command: "load", videoId, play: true, startMs: 0, loadId } });
    const lastError = () => (frame.toParent.at(-1) as [{ snapshot: Record<string, unknown> }, string])[0].snapshot;
    load("OA2YUsJyQI0", 1);
    Object.assign(frame.video, { state: 1, timeS: 30, durationS: 200, data: { video_id: "OA2YUsJyQI0", title: "the cure", author: "Olivia Rodrigo" } });
    // The next load is out, and an error arrives while the player's data still names the previous
    // video: a late error of that load, never the new one's.
    load("lineablock1", 2);
    frame.events().onError({ data: 150 });
    frame.advance(1_000);
    expect(lastError()).toMatchObject({ videoId: "OA2YUsJyQI0", error: 150, loadId: 1, title: "the cure", author: "Olivia Rodrigo" });
    // The player took the new load: its data names it, and the error is that load's.
    Object.assign(frame.video, { state: -1, timeS: 0, durationS: 0, data: { video_id: "lineablock1", title: "", author: "", errorCode: "auth" } });
    frame.events().onError({ data: 150 });
    expect(lastError()).toMatchObject({ videoId: "lineablock1", error: 150, errorCode: "auth", loadId: 2 });
    // The same video loaded again: its data names it either way. An error before the player says
    // anything about the new load is the previous load's; after a state change, the new load's.
    load("lineablock1", 3);
    frame.events().onError({ data: 150 });
    frame.advance(1_000);
    expect(lastError()).toMatchObject({ videoId: "lineablock1", loadId: 2 });
    frame.events().onStateChange({ data: 3 });
    frame.events().onError({ data: 150 });
    frame.advance(1_000);
    expect(lastError()).toMatchObject({ videoId: "lineablock1", loadId: 3 });
    // Another video in between: the data tells them apart, whatever was heard.
    load("OA2YUsJyQI0", 4);
    load("lineablock1", 5);
    frame.events().onError({ data: 150 });
    frame.advance(1_000);
    expect(lastError()).toMatchObject({ videoId: "lineablock1", loadId: 5 });
  });

  test("a_150_waits_for_its_error_code", () => {
    // Measured on YouTube's anti-bot screen (embed gate, run 49715929081, Linux and Windows, 31 of 31
    // each): `getVideoData().errorCode` is still empty when `onError` fires with 150, and is "auth"
    // 250 ms later. So a 150 with no code yet goes to the parent once the code is there, or with none
    // after ERROR_CODE_WAIT_MS: then it is a 150 with no code (the video's own embed block).
    const frame = boot();
    frame.events().onReady({});
    const load = (videoId: string, loadId: number) => frame.fromParent({ linea: 1, command: { command: "load", videoId, play: true, startMs: 0, loadId } });
    const errorsSent = () => frame.toParent.map(([message]) => (message as { snapshot?: Record<string, unknown> }).snapshot).filter((snapshot) => snapshot && snapshot.error !== null) as Record<string, unknown>[];
    load("OA2YUsJyQI0", 1);
    Object.assign(frame.video, { state: 3, data: { video_id: "OA2YUsJyQI0", title: "", author: "" } });
    frame.events().onError({ data: 150 });
    expect(errorsSent()).toEqual([]);
    frame.advance(100);
    expect(errorsSent()).toEqual([]);
    Object.assign(frame.video, { state: -1, data: { video_id: "OA2YUsJyQI0", title: "", author: "", errorCode: "auth" } });
    frame.advance(100);
    expect(errorsSent()).toHaveLength(1);
    expect(errorsSent()[0]).toMatchObject({ videoId: "OA2YUsJyQI0", error: 150, errorCode: "auth", loadId: 1 });
    frame.advance(5_000);
    expect(errorsSent()).toHaveLength(1);

    // No code ever: the error goes once, after the wait, with none.
    frame.toParent.length = 0;
    load("lineablock1", 2);
    Object.assign(frame.video, { state: -1, data: { video_id: "lineablock1", title: "", author: "" } });
    frame.events().onError({ data: 150 });
    frame.advance(999);
    expect(errorsSent()).toEqual([]);
    frame.advance(100);
    expect(errorsSent()).toEqual([expect.objectContaining({ videoId: "lineablock1", error: 150, errorCode: null, loadId: 2 })]);

    // The next load goes out while the code is awaited: the error goes at once, with its own load's
    // tag and no code (the data is the next video's now), and the parent drops it as stale.
    frame.toParent.length = 0;
    load("OA2YUsJyQI0", 3);
    Object.assign(frame.video, { state: 3, data: { video_id: "OA2YUsJyQI0", title: "", author: "" } });
    frame.events().onError({ data: 150 });
    load("lineaplay01", 4);
    Object.assign(frame.video, { state: 3, data: { video_id: "lineaplay01", title: "", author: "" } });
    frame.advance(50);
    expect(errorsSent()).toEqual([expect.objectContaining({ videoId: "OA2YUsJyQI0", error: 150, errorCode: null, loadId: 3 })]);

    // Any other code, or a 150 whose code is already there, goes at once.
    frame.toParent.length = 0;
    frame.events().onError({ data: 101 });
    expect(errorsSent()).toEqual([expect.objectContaining({ error: 101, loadId: 4 })]);
    frame.timeouts.length = 0;
  });

  test("a_load_with_no_data_still_reaches_the_parent", () => {
    // The anti-bot screen's second form stays at −1 and may never give the player any data: the
    // reading names the last load's video, so the parent sees it never start.
    const frame = boot();
    frame.events().onReady({});
    frame.fromParent({ linea: 1, command: { command: "load", videoId: "lineastuck1", play: true, startMs: 0, loadId: 1 } });
    Object.assign(frame.video, { state: -1, timeS: 0, durationS: 0, data: { video_id: "", title: "", author: "" } });
    frame.toParent.length = 0;
    frame.intervals[0].run();
    expect((frame.toParent[0] as [{ snapshot: Record<string, unknown> }, string])[0].snapshot).toMatchObject({ videoId: "lineastuck1", state: -1, error: null, loadId: 1, ends: 0, title: null });
  });

  /** A ready frame: what it says of `state` when the player changes to it, and when the timer reads it. */
  const running = () => {
    const frame = boot();
    frame.events().onReady({});
    const said = () => {
      const { state, loadId, ends } = (frame.toParent.at(-1) as [{ snapshot: Record<string, unknown> }, string])[0].snapshot;
      return { state, loadId, ends };
    };
    const load = (videoId: string, loadId: number) => frame.fromParent({ linea: 1, command: { command: "load", videoId, play: true, startMs: 0, loadId } });
    const reads = (state: number, videoId?: string) => {
      frame.video.state = state;
      if (videoId !== undefined) frame.video.data = { video_id: videoId, title: "", author: "" };
      frame.intervals[0].run();
      return said();
    };
    const changes = (state: number, videoId?: string) => {
      frame.video.state = state;
      if (videoId !== undefined) frame.video.data = { video_id: videoId, title: "", author: "" };
      frame.events().onStateChange({ data: state });
      return said();
    };
    return { load, reads, changes };
  };

  test("every_reading_is_tagged_with_its_load", () => {
    const { load, reads, changes } = running();
    load("OA2YUsJyQI0", 1);
    expect(changes(3, "OA2YUsJyQI0")).toEqual({ state: 3, loadId: 1, ends: 0 });
    expect(changes(1)).toEqual({ state: 1, loadId: 1, ends: 0 });
    expect(reads(1)).toEqual({ state: 1, loadId: 1, ends: 0 });
    // The next video is asked for, and the player still tells of the one before.
    load("gqfCRqKDXrA", 2);
    expect(reads(1)).toEqual({ state: 1, loadId: 1, ends: 0 });
    expect(changes(3, "gqfCRqKDXrA")).toEqual({ state: 3, loadId: 2, ends: 0 });
    // The same video again: what is read before the player takes the load is of the run before, and so is
    // a pause or an end told then.
    load("gqfCRqKDXrA", 3);
    expect(reads(1)).toEqual({ state: 1, loadId: 2, ends: 0 });
    expect(changes(2)).toEqual({ state: 2, loadId: 2, ends: 0 });
    expect(changes(0)).toEqual({ state: 0, loadId: 2, ends: 1 });
    expect(changes(3)).toEqual({ state: 3, loadId: 3, ends: 0 });
    expect(reads(1)).toEqual({ state: 1, loadId: 3, ends: 0 });
  });

  test("a_load_that_stays_unstarted_is_told_as_the_new_one", () => {
    // The anti-bot screen's second form, and the same video asked for again: the player stays at −1, so no
    // change of state ever says that it took the load.
    const { load, reads } = running();
    load("lineastuck1", 1);
    expect(reads(-1, "")).toEqual({ state: -1, loadId: 1, ends: 0 });
    load("lineastuck1", 2);
    expect(reads(-1)).toEqual({ state: -1, loadId: 2, ends: 0 });
  });

  test("the_ends_go_up_only_when_the_video_comes_to_its_end", () => {
    const { load, reads, changes } = running();
    load("OA2YUsJyQI0", 1);
    changes(1, "OA2YUsJyQI0");
    expect(changes(0)).toEqual({ state: 0, loadId: 1, ends: 1 });
    // Said again, by the player or by the timer: the same end.
    expect(changes(0).ends).toBe(1);
    expect([reads(0), reads(0)].map(({ ends }) => ends)).toEqual([1, 1]);
    // Played again (or seeked back), it ends once more.
    expect(changes(3).ends).toBe(1);
    expect(changes(1).ends).toBe(1);
    expect(changes(0)).toEqual({ state: 0, loadId: 1, ends: 2 });
    // The timer may read the end before the player tells of it: one end.
    changes(1);
    expect(reads(0).ends).toBe(3);
    expect(changes(0).ends).toBe(3);
    // The next load starts from none, and the end still read is not its own, even once the data names it.
    load("gqfCRqKDXrA", 2);
    expect(reads(0)).toEqual({ state: 0, loadId: 1, ends: 3 });
    expect(reads(0, "gqfCRqKDXrA")).toEqual({ state: 0, loadId: 2, ends: 0 });
    changes(-1);
    changes(1);
    expect(changes(0)).toEqual({ state: 0, loadId: 2, ends: 1 });
    // The same video loaded again at its end.
    load("gqfCRqKDXrA", 3);
    expect(reads(0)).toEqual({ state: 0, loadId: 2, ends: 1 });
    changes(-1);
    changes(1);
    expect(changes(0)).toEqual({ state: 0, loadId: 3, ends: 1 });
  });

  test("the_playback_rate_reaches_the_parent", () => {
    const frame = boot();
    frame.events().onReady({});
    Object.assign(frame.video, { state: 1, timeS: 10, durationS: 200, rate: 2, data: { video_id: "OA2YUsJyQI0", title: "", author: "" } });
    frame.toParent.length = 0;
    frame.intervals[0].run();
    expect((frame.toParent[0] as [{ snapshot: Record<string, unknown> }, string])[0].snapshot.rate).toBe(2);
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
