import { describe, expect, test } from "bun:test";
import { applyState, clockInput, initialView, trackKey, transportPlaying, type PlayerStatus, type WirePlayer, type WireState } from "./state";
import { interpolatedPositionMs } from "./playhead";
import { toControl } from "./surfaceAction";

const wire = (over: Partial<WireState> = {}): WireState => ({
  nowPlaying: { source: "mpris:spotify", title: "the cure", artist: "Olivia Rodrigo" },
  positionMs: 15_000,
  lyrics: {
    status: "found",
    origin: "lrclib",
    document: {
      synced: true,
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

  test("how the lines read comes with them, keeps its object, and goes with them", () => {
    const lyrics = { ...wire().lyrics, romanization: { l0: "yoru no umi" } };
    const first = applyState(initialView, wire({ lyrics }));
    expect(first.aux).toEqual({ l0: ["yoru no umi"] });
    expect(applyState(first, wire({ lyrics: { ...lyrics, romanization: { l0: "yoru no umi" } } })).aux).toBe(first.aux);
    expect(applyState(first, wire()).aux).toBeNull();
    expect(applyState(first, wire({ lyrics: { ...lyrics, status: "loading", document: null } })).aux).toBeNull();
  });

  test("the translation goes under the reading, says where it is, and goes with the lyrics", () => {
    const translation = { status: { status: "translating", done: 1, total: 2 }, target: "pt", lines: { l0: "o mar da noite" } } as const;
    const lyrics = { ...wire().lyrics, romanization: { l0: "yoru no umi" }, translation };
    const view = applyState(initialView, wire({ lyrics }));
    expect(view.aux).toEqual({ l0: ["yoru no umi", "o mar da noite"] });
    expect(view.translation).toEqual(translation.status);
    const next = applyState(view, wire({ lyrics: { ...lyrics, status: "loading", document: null } }));
    expect([next.aux, next.translation]).toEqual([null, null]);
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

  test("unsynced_lyrics_show_all_lines_without_active", () => {
    const view = applyState(initialView, wire({
      lyrics: { status: "found", origin: "lrclib", document: { synced: false, lines: [{ id: "l0", text: "one" }, { id: "l1", text: "two" }] } },
      activeLine: null,
    }));
    expect(view.synced).toBe(false);
    expect(view.lines.map((l) => l.text)).toEqual(["one", "two"]);
    expect(view.activeIndex).toBeNull();
  });

  test("the clock and the track come from the source", () => {
    const view = applyState(initialView, wire({
      nowPlaying: { source: "mpris:spotify", title: "the cure", artist: "Olivia Rodrigo", album: "GUTS", durationMs: 214_000, positionMs: 60_000, positionAtMs: 1_000, playing: true },
    }));
    expect(view.clock).toEqual({ positionMs: 60_000, atMs: 1_000, playing: true, durationMs: 214_000, rate: 1 });
    expect(view.album).toBe("GUTS");
    expect(applyState(initialView, wire({ nowPlaying: null })).clock).toBeNull();
  });

  test("the_clock_runs_at_the_players_rate", () => {
    // Linea's own player at 2× (YouTube's speed menu): between two states the lyrics move at 2×.
    const view = applyState(initialView, wire({
      nowPlaying: { source: "linea:youtube", title: "the cure", artist: "Olivia Rodrigo", durationMs: 214_000, positionMs: 60_000, positionAtMs: 1_000, playing: true, videoId: "OA2YUsJyQI0", ratePermille: 2_000 },
    }));
    expect(view.clock?.rate).toBe(2);
    expect(interpolatedPositionMs(clockInput(view.clock!), 1_250)).toBe(60_500);
    // A system source sends no rate: 1×.
    const system = applyState(initialView, wire({ nowPlaying: { source: "mpris:spotify", title: "x", artist: "y", positionMs: 0, positionAtMs: 0, playing: true } }));
    expect(interpolatedPositionMs(clockInput(system.clock!), 1_000)).toBe(1_000);
  });

  test("lines keep their timing and words; the calibration offset comes along", () => {
    const words = [{ text: "all", startMs: 10_000, endMs: 10_300 }];
    const view = applyState(initialView, wire({
      lyrics: { status: "found", origin: "lrclib", document: { synced: true, calibrationOffsetMs: -250, lines: [{ id: "l0", text: "all", timestampMs: 10_000, words }] } },
      activeLine: 0,
    }));
    expect(view.lines[0]).toEqual({ id: "l0", text: "all", timestampMs: 10_000, words });
    expect(view.calibrationOffsetMs).toBe(-250);
  });

  test("the sync status passes through; absent or null is no session", () => {
    const document = { synced: true, lines: [{ id: "l0", text: "all", timestampMs: 57_000 }] };
    const preparing = applyState(initialView, wire({ lyrics: { status: "found", origin: "lrclib", document, sync: { status: "preparing", percent: 40 } } }));
    expect(preparing.sync).toEqual({ status: "preparing", percent: 40 });
    const unavailable = applyState(preparing, wire({ lyrics: { status: "found", origin: "lrclib", document, sync: { status: "unavailable", reason: "no-equivalent" } } }));
    expect(unavailable.sync).toEqual({ status: "unavailable", reason: "no-equivalent" });
    expect(applyState(unavailable, wire({ lyrics: { status: "found", origin: "lrclib", document, sync: null } })).sync).toBeNull();
    expect(applyState(unavailable, wire()).sync).toBeNull();
    expect(initialView.sync).toBeNull();
  });

  test("the cover passes through", () => {
    const view = applyState(initialView, wire({ artwork: { status: "found", url: "https://is1-ssl.mzstatic.com/a.jpg" } }));
    expect(view.artwork).toEqual({ status: "found", url: "https://is1-ssl.mzstatic.com/a.jpg" });
    expect(initialView.artwork).toEqual({ status: "idle", url: null });
  });

  test("state_maps_the_player_and_the_video_id", () => {
    const player: WirePlayer = {
      queue: [
        { videoId: "OA2YUsJyQI0", title: "the cure", channel: "Olivia Rodrigo", durationMs: 214_000, thumbnailUrl: null, unplayable: null, from: "innertube" },
        { videoId: "dQw4w9WgXcQ", title: null, channel: null, durationMs: null, thumbnailUrl: null, unplayable: "embed-blocked", from: "player" },
      ],
      current: 0,
      status: { status: "playing" },
      shown: true,
      visible: true,
      frameReady: true,
      session: 1,
      loadingPlays: false,
      autoplay: true,
      automatic: 1,
      radio: "loading",
      ad: false,
    };
    const view = applyState(initialView, wire({ nowPlaying: { source: "linea:youtube", title: "the cure", artist: "Olivia Rodrigo", videoId: "OA2YUsJyQI0" }, player }));
    expect(view.videoId).toBe("OA2YUsJyQI0");
    expect(view.player).toEqual(player);
    // The same player between ticks keeps its identity (the queue does not re-render at 4 Hz).
    expect(applyState(view, wire({ nowPlaying: { source: "linea:youtube", title: "the cure", artist: "Olivia Rodrigo", videoId: "OA2YUsJyQI0" }, player: structuredClone(player) })).player).toBe(view.player);
    const system = applyState(view, wire());
    expect(system.videoId).toBeNull();
    expect(system.player).toBeNull();
    expect(initialView.player).toBeNull();
    expect(initialView.videoId).toBeNull();
  });

  // The extension says which video a browser's tab plays: it is no video of Linea's player, whose status says nothing of it.
  test("a_browser_video_id_is_not_the_players", () => {
    const np = { source: "mpris:chromium", title: "the cure", artist: "Olivia Rodrigo", positionMs: 0, positionAtMs: 0, playing: false };
    const player: WirePlayer = { queue: [], current: null, status: { status: "playing" }, shown: false, visible: true, frameReady: true, session: 1, loadingPlays: false, autoplay: true, automatic: 0, radio: "idle", ad: false };
    const before = applyState(initialView, wire({ nowPlaying: np, player }));
    const after = applyState(before, wire({ nowPlaying: { ...np, videoId: "OA2YUsJyQI0" }, player }));
    expect(after.videoId).toBeNull();
    expect(trackKey(after)).toBe(trackKey(before));
    expect(transportPlaying(after)).toBe(false);
  });

  test("track_key_includes_the_video_id", () => {
    const np = { source: "linea:youtube", title: "the cure", artist: "Olivia Rodrigo" };
    const one = applyState(initialView, wire({ nowPlaying: { ...np, videoId: "OA2YUsJyQI0" } }));
    const two = applyState(initialView, wire({ nowPlaying: { ...np, videoId: "gqfCRqKDXrA" } }));
    const none = applyState(initialView, wire({ nowPlaying: np }));
    expect(trackKey(one)).not.toBe(trackKey(two));
    expect(trackKey(one)).not.toBe(trackKey(none));
    expect(trackKey(none)).toBe(trackKey(applyState(initialView, wire({ nowPlaying: np }))));
  });
});

describe("transportPlaying", () => {
  const own = (status: PlayerStatus, clockPlaying: boolean, loadingPlays = false) =>
    applyState(
      initialView,
      wire({
        nowPlaying: { source: "linea:youtube", title: "Linea stalled ad", artist: "Linea", videoId: "lineaadply1", positionMs: 0, positionAtMs: 1_000, playing: clockPlaying, durationMs: 30_000 },
        player: { queue: [], current: 0, status, shown: true, visible: true, frameReady: true, session: 1, loadingPlays, autoplay: true, automatic: 0, radio: "idle", ad: false },
      }),
    );

  test("a stalled ad (the player playing, its clock held) shows pause, and the press pauses", () => {
    const view = own({ status: "playing" }, false);
    expect(view.clock?.playing).toBe(false);
    expect(transportPlaying(view)).toBe(true);
    expect(toControl({ kind: "playPause" }, transportPlaying(view)).action).toBe("pause");
  });

  test("Linea's own player: the button follows the player's status, not the clock", () => {
    expect(transportPlaying(own({ status: "paused" }, true))).toBe(false);
    expect(transportPlaying(own({ status: "buffering" }, false))).toBe(true);
    // Loading: the play's intent. A play that loads shows pause (and a press pauses it); a cue shows play.
    expect(transportPlaying(own({ status: "loading" }, false, true))).toBe(true);
    expect(toControl({ kind: "playPause" }, transportPlaying(own({ status: "loading" }, false, true))).action).toBe("pause");
    expect(transportPlaying(own({ status: "loading" }, false, false))).toBe(false);
    expect(toControl({ kind: "playPause" }, transportPlaying(own({ status: "loading" }, false, false))).action).toBe("play");
    for (const status of [{ status: "idle" }, { status: "ended" }, { status: "failed", reason: "x" }] as PlayerStatus[]) {
      expect(transportPlaying(own(status, false))).toBe(false);
    }
    expect(toControl({ kind: "playPause" }, transportPlaying(own({ status: "paused" }, true))).action).toBe("play");
  });

  test("a system source follows its clock, even with Linea's player around", () => {
    const system = (playing: boolean) =>
      applyState(
        initialView,
        wire({
          nowPlaying: { source: "mpris:spotify", title: "the cure", artist: "Olivia Rodrigo", positionMs: 15_000, positionAtMs: 1_000, playing, durationMs: 200_000 },
          player: { queue: [], current: 0, status: { status: "paused" }, shown: false, visible: false, frameReady: false, session: 1, loadingPlays: false, autoplay: true, automatic: 0, radio: "idle", ad: false },
        }),
      );
    expect(transportPlaying(system(true))).toBe(true);
    expect(transportPlaying(system(false))).toBe(false);
    expect(transportPlaying(initialView)).toBe(false);
  });
});
