// The fake player (yt-fake.js) under a fake clock, fake timers and a fake page: what it reports
// through the IFrame API's calls and events, as the frame script (yt-frame.js) reads them.
import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const SOURCE = readFileSync(join(import.meta.dir, "yt-fake.js"), "utf8");
const CATALOG = JSON.parse(readFileSync(join(import.meta.dir, "../../../../tests/media/fixtures/youtube-catalog.json"), "utf8"));
const PARENT = "tauri://localhost";

type Listener = (event: { source: unknown; origin: string; data: unknown }) => void;

function boot() {
  const clock = { ms: 1_765_000_000_000 };
  const timers: { at: number; run: () => void; every: number | null }[] = [];
  const advance = (ms: number) => {
    const end = clock.ms + ms;
    for (;;) {
      timers.sort((a, b) => a.at - b.at);
      const next = timers[0];
      if (!next || next.at > end) break;
      clock.ms = next.at;
      if (next.every === null) timers.shift();
      else next.at += next.every;
      next.run();
    }
    clock.ms = end;
  };
  const listeners: Listener[] = [];
  const toParent: [unknown, string][] = [];
  const opened: string[] = [];
  const parent = { postMessage: (message: unknown, origin: string) => toParent.push([message, origin]) };
  const replaced: unknown[] = [];
  const old = { id: "player", parentNode: { replaceChild: (next: unknown) => replaced.push(next) } };
  const document = {
    referrer: "",
    getElementById: (id: string) => (id === "player" ? old : null),
    createElement: () => ({ id: "", style: { cssText: "" }, attrs: {} as Record<string, string>, setAttribute(name: string, value: string) { this.attrs[name] = value; } }),
  };
  const win: Record<string, any> = {
    parent,
    lineaFakeCatalog: CATALOG,
    lineaFrame: { parentOrigins: [PARENT], parentOrigin: PARENT },
    location: { origin: "http://localhost:21234", ancestorOrigins: [PARENT] },
    addEventListener: (type: string, listener: Listener) => type === "message" && listeners.push(listener),
    open: (url: string) => opened.push(url),
  };
  let apiReady = 0;
  win.onYouTubeIframeAPIReady = () => (apiReady += 1);
  const setTimeout = (run: () => void, ms: number) => timers.push({ at: clock.ms + ms, run, every: null });
  const setInterval = (run: () => void, ms: number) => timers.push({ at: clock.ms + ms, run, every: ms });
  new Function("window", "document", "Date", "setTimeout", "setInterval", SOURCE)(win, document, { now: () => clock.ms }, setTimeout, setInterval);
  const events: [string, unknown][] = [];
  const player = new win.YT.Player("player", {
    width: "100%",
    height: "100%",
    events: {
      onReady: () => events.push(["ready", null]),
      onStateChange: (e: { data: number }) => events.push(["state", e.data]),
      onError: (e: { data: number }) => events.push(["error", e.data]),
    },
  });
  const fromParent = (data: unknown, origin = PARENT, source: unknown = parent) => {
    for (const listener of listeners) listener({ source, origin, data });
  };
  return { player, events, advance, clock, replaced, apiReady: () => apiReady, toParent, opened, fromParent };
}

const states = (events: [string, unknown][]) => events.filter(([kind]) => kind === "state").map(([, state]) => state);

describe("yt-fake.js", () => {
  test("it_stands_in_for_the_api_and_is_ready_300_ms_late", () => {
    const fake = boot();
    expect(fake.apiReady()).toBe(1);
    expect(fake.replaced).toHaveLength(1);
    expect((fake.replaced[0] as { style: { cssText: string } }).style.cssText).toContain("width:100%;height:100%");
    fake.advance(299);
    expect(fake.events).toEqual([]);
    fake.advance(1);
    expect(fake.events).toEqual([["ready", null]]);
    expect(fake.player.isMuted()).toBe(false);
  });

  test("a_load_buffers_then_plays_on_the_wall_clock", () => {
    const fake = boot();
    fake.advance(300);
    fake.player.loadVideoById({ videoId: "lineaplay01", startSeconds: 0 });
    expect(fake.player.getPlayerState()).toBe(-1);
    expect(fake.player.getVideoData()).toEqual({ video_id: "lineaplay01", title: "Linea player one", author: "Linea E2E" });
    expect(fake.player.getDuration()).toBe(20);
    fake.advance(200);
    expect(fake.player.getPlayerState()).toBe(3);
    expect(fake.player.getCurrentTime()).toBe(0);
    fake.advance(200);
    expect(fake.player.getPlayerState()).toBe(1);
    fake.advance(2_000);
    expect(fake.player.getCurrentTime()).toBeCloseTo(2, 5);
    fake.player.pauseVideo();
    fake.advance(5_000);
    expect(fake.player.getCurrentTime()).toBeCloseTo(2, 5);
    expect(states(fake.events)).toEqual([-1, 3, 1, 2]);
  });

  test("the_clock_runs_at_the_playback_rate", () => {
    const fake = boot();
    fake.advance(300);
    expect(fake.player.getPlaybackRate()).toBe(1);
    fake.player.loadVideoById({ videoId: "lineaplay01", startSeconds: 0 });
    fake.advance(400);
    fake.advance(2_000);
    expect(fake.player.getCurrentTime()).toBeCloseTo(2, 5);
    fake.player.setPlaybackRate(2);
    expect(fake.player.getPlaybackRate()).toBe(2);
    fake.advance(1_000);
    expect(fake.player.getCurrentTime()).toBeCloseTo(4, 5);
  });

  test("a_cue_reads_0_until_it_plays_from_where_it_was_cued", () => {
    const fake = boot();
    fake.player.cueVideoById({ videoId: "lineaplay01", startSeconds: 7 });
    expect(fake.player.getPlayerState()).toBe(5);
    expect(fake.player.getCurrentTime()).toBe(0);
    fake.player.playVideo();
    expect(fake.player.getCurrentTime()).toBe(0);
    fake.advance(200);
    expect(fake.player.getPlayerState()).toBe(1);
    expect(fake.player.getCurrentTime()).toBeCloseTo(7, 5);
  });

  test("seek_keeps_a_pause_and_the_end_is_ended", () => {
    const fake = boot();
    fake.player.loadVideoById({ videoId: "lineaplay01", startSeconds: 0 });
    fake.advance(400);
    fake.player.pauseVideo();
    fake.player.seekTo(10, true);
    expect(fake.player.getCurrentTime()).toBe(10);
    expect(fake.player.getPlayerState()).toBe(2);
    fake.player.playVideo();
    expect(fake.player.getPlayerState()).toBe(1);
    fake.player.seekTo(19, true);
    fake.advance(1_100);
    expect(fake.player.getPlayerState()).toBe(0);
    expect(fake.player.getCurrentTime()).toBe(20);
  });

  test("a_blocked_video_and_an_unknown_one_fire_their_errors", () => {
    const fake = boot();
    fake.player.loadVideoById({ videoId: "lineablock1", startSeconds: 0 });
    fake.advance(100);
    expect(fake.events.filter(([kind]) => kind === "error")).toEqual([["error", 150]]);
    expect(fake.player.getVideoData().video_id).toBe("lineablock1");
    fake.player.loadVideoById({ videoId: "nottheretoo", startSeconds: 0 });
    fake.advance(100);
    expect(fake.events.filter(([kind]) => kind === "error")).toEqual([["error", 150], ["error", 100]]);
    expect(fake.player.getVideoData().video_id).toBe("");
  });

  test("the_anti_bot_error_code_comes_after_its_150", () => {
    // As measured (embed gate, run 49715929081): `errorCode` is empty when `onError` fires with 150,
    // and "auth" within 250 ms.
    const fake = boot();
    let codeAtError: unknown = "unread";
    const fire = fake.player.fire.bind(fake.player);
    fake.player.fire = (name: string, data: unknown) => {
      if (name === "onError") codeAtError = fake.player.getVideoData().errorCode;
      fire(name, data);
    };
    fake.player.loadVideoById({ videoId: "lineaantibt", startSeconds: 0 });
    fake.advance(50);
    expect(fake.events.filter(([kind]) => kind === "error")).toEqual([["error", 150]]);
    expect(codeAtError).toBeUndefined();
    expect(fake.player.getVideoData()).toEqual({ video_id: "lineaantibt", title: "Linea anti-bot", author: "Linea E2E" });
    fake.advance(100);
    expect(fake.player.getVideoData().errorCode).toBe("auth");
    // The next load has its own data.
    fake.player.loadVideoById({ videoId: "lineaplay01", startSeconds: 0 });
    expect(fake.player.getVideoData().errorCode).toBeUndefined();
  });

  test("an_error_on_its_way_arrives_after_the_next_load_with_the_previous_data", () => {
    const fake = boot();
    fake.player.loadVideoById({ videoId: "lineaslower", startSeconds: 0 });
    fake.advance(2_000);
    expect(fake.events.filter(([kind]) => kind === "error")).toEqual([]);
    // The next load goes out before the error fired: the error arrives first, still about lineaslower.
    let dataAtError: unknown = null;
    const fire = fake.player.fire.bind(fake.player);
    fake.player.fire = (name: string, data: unknown) => {
      if (name === "onError") dataAtError = fake.player.getVideoData().video_id;
      fire(name, data);
    };
    fake.player.loadVideoById({ videoId: "lineaplay01", startSeconds: 0 });
    expect(fake.events.filter(([kind]) => kind === "error")).toEqual([["error", 150]]);
    expect(dataAtError).toBe("lineaslower");
    // Only once, and lineaplay01 plays.
    fake.advance(5_000);
    expect(fake.events.filter(([kind]) => kind === "error")).toHaveLength(1);
    expect(fake.player.getPlayerState()).toBe(1);
  });

  test("a_stuck_video_stays_unstarted_with_no_data_and_no_error", () => {
    const fake = boot();
    fake.player.loadVideoById({ videoId: "lineastuck1", startSeconds: 0 });
    fake.player.playVideo();
    fake.player.pauseVideo(); // a minimize's pause: still −1, never paused
    fake.advance(60_000);
    expect(fake.player.getPlayerState()).toBe(-1);
    expect(fake.player.getVideoData()).toEqual({ video_id: "", title: "", author: "" });
    expect(fake.events.filter(([kind]) => kind !== "ready")).toEqual([["state", -1]]);
  });

  test("a_late_start_stays_unstarted_for_its_time_then_plays_whatever_was_asked", () => {
    const fake = boot();
    fake.player.loadVideoById({ videoId: "lineastuckp", startSeconds: 0 });
    fake.player.pauseVideo(); // a minimize's pause, and a seek: neither does anything while it is stuck
    fake.player.seekTo(5, true);
    fake.player.playVideo();
    fake.advance(14_999);
    expect(fake.player.getPlayerState()).toBe(-1);
    expect(fake.player.getVideoData()).toEqual({ video_id: "", title: "", author: "" });
    fake.advance(1);
    expect(fake.player.getPlayerState()).toBe(3);
    fake.advance(200);
    expect(fake.player.getPlayerState()).toBe(1);
    expect(fake.player.getVideoData().video_id).toBe("lineastuckp");
    fake.advance(2_000);
    expect(fake.player.getCurrentTime()).toBeCloseTo(2, 5);
    expect(fake.events.filter(([kind]) => kind !== "ready")).toEqual([["state", -1], ["state", 3], ["state", 1]]);
    // Cued, it comes up cued; a stop before its time cancels the start.
    const cued = boot();
    cued.player.cueVideoById({ videoId: "lineastuckp", startSeconds: 0 });
    cued.advance(15_000);
    expect(cued.player.getPlayerState()).toBe(5);
    const stopped = boot();
    stopped.player.loadVideoById({ videoId: "lineastuckp", startSeconds: 0 });
    stopped.player.stopVideo();
    stopped.advance(30_000);
    expect(stopped.player.getPlayerState()).toBe(-1);
  });

  test("the_ad_keeps_the_content_at_0_with_its_id_and_duration", () => {
    const fake = boot();
    fake.player.loadVideoById({ videoId: "lineaadvid1", startSeconds: 0 });
    fake.advance(200);
    for (let i = 0; i < 9; i += 1) {
      fake.advance(500);
      expect(fake.player.getPlayerState()).toBe(3);
      expect(fake.player.getCurrentTime()).toBe(0);
      expect(fake.player.getDuration()).toBe(30);
      expect(fake.player.getVideoData().video_id).toBe("lineaadvid1");
    }
    // A pause holds the ad; a seek never skips it.
    fake.player.pauseVideo();
    fake.advance(10_000);
    fake.player.seekTo(20, true);
    expect(fake.player.getCurrentTime()).toBe(0);
    fake.player.playVideo();
    fake.advance(400);
    expect(fake.player.getPlayerState()).toBe(3);
    fake.advance(200);
    expect(fake.player.getPlayerState()).toBe(1);
    fake.advance(1_000);
    expect(fake.player.getCurrentTime()).toBeGreaterThan(0.5);
    expect(fake.player.getDuration()).toBe(30);
  });

  test("an_ad_that_says_playing_keeps_the_content_frozen_at_0", () => {
    // The adversarial ad (`adState: "playing"`): the player says PLAYING through the ad, and the
    // content's time stands at 0 until the ad is over; then the content plays from 0, never going back.
    const fake = boot();
    fake.player.loadVideoById({ videoId: "lineaadply1", startSeconds: 0 });
    fake.advance(200);
    for (let i = 0; i < 9; i += 1) {
      fake.advance(500);
      expect(fake.player.getPlayerState()).toBe(1);
      expect(fake.player.getCurrentTime()).toBe(0);
      expect(fake.player.getDuration()).toBe(30);
      expect(fake.player.getVideoData().video_id).toBe("lineaadply1");
    }
    fake.advance(1_000);
    expect(fake.player.getPlayerState()).toBe(1);
    expect(fake.player.getCurrentTime()).toBeGreaterThan(0.4);
    expect(fake.player.getCurrentTime()).toBeLessThan(1);
  });

  test("only_a_parent_origin_opens_a_window_and_the_probe_answers_any", () => {
    const fake = boot();
    fake.fromParent({ linea: 1, test: "open" }, "https://evil.example");
    fake.fromParent({ linea: 1, test: "open" }, PARENT, {});
    expect(fake.opened).toEqual([]);
    fake.fromParent({ linea: 1, test: "open" });
    expect(fake.opened).toEqual(["https://www.youtube.com/watch?v=lineaplay01"]);
    fake.fromParent({ linea: 1, test: "probe" }, "null");
    expect(fake.toParent).toEqual([
      [{ linea: 1, test: "probe", seen: "null", origin: "http://localhost:21234", ancestor: PARENT, referrer: "", parentOrigin: PARENT }, "*"],
    ]);
  });
});
