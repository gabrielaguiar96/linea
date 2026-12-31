import { describe, expect, test } from "bun:test";
import { interpolatedPositionMs } from "./playhead";
import { applyState, clockInput, initialView, type QueueItem, type WirePlayer, type WireState } from "./state";
import { StateFeed, type StateNews } from "./stateFeed";

const song = { source: "linea:youtube", title: "the cure", artist: "Olivia Rodrigo", durationMs: 214_000, positionMs: 15_000, positionAtMs: 1_000, playing: true };
const queue: QueueItem[] = Array.from({ length: 300 }, (_, i) => ({ videoId: `video${i}`, title: `song ${i}`, from: "innertube" }));
const player: WirePlayer = { queue: [], current: 0, status: { status: "playing" }, shown: true, visible: true, frameReady: true, session: 1, loadingPlays: false, autoplay: true, automatic: 0, radio: "idle", ad: false };
const all = (seq: number): StateNews => structuredClone({
  seq,
  nowPlaying: song,
  volume: 60,
  lyrics: { status: "found", origin: "lrclib", sync: null },
  text: { document: { synced: true, lines: [{ id: "l0", text: "all the pretty girls", timestampMs: 10_000 }] }, romanization: null, language: "en" },
  artwork: { status: "found", url: "https://is1-ssl.mzstatic.com/a.jpg" },
  player,
  queue,
});

function feed(answers: (StateNews | null)[] = []) {
  const heard: WireState[] = [];
  let asked = 0;
  const feed = new StateFeed(async () => (asked++, answers.shift() ?? null), (state) => heard.push(state));
  return { feed, heard, asked: () => asked, now: () => heard.at(-1)! };
}
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe("the state, from what changed of it", () => {
  test("a_message_changes_its_part_alone", () => {
    const { feed: it, now } = feed();
    it.news(all(1));
    const first = now();
    expect(first.player!.queue.length).toBe(300);
    it.news({ seq: 2, player: { ...player, status: { status: "paused" } } });
    expect(now().player!.status.status).toBe("paused");
    expect(now().player!.queue).toBe(first.player!.queue);
    expect(now().nowPlaying).toBe(first.nowPlaying);
    expect(now().lyrics.document).toBe(first.lyrics.document);
    it.news({ seq: 3, lyrics: { status: "found", origin: "lrclib", sync: { status: "transcribing" } } });
    expect(now().lyrics).toEqual({ ...first.lyrics, sync: { status: "transcribing" } });
    it.news({ seq: 4, queue: queue.slice(0, 2) });
    expect(now().player).toEqual({ ...player, status: { status: "paused" }, queue: queue.slice(0, 2) });
    it.news({ seq: 5, volume: null, nowPlaying: null, player: null, queue: [] });
    expect([now().volume, now().nowPlaying, now().player]).toEqual([null, null, null]);
    expect(now().artwork).toBe(first.artwork);
  });

  test("the_whole_again_draws_nothing_again", () => {
    const { feed: it, now } = feed();
    const first = it.all(all(1));
    const view = applyState(initialView, first);
    it.all(all(7));
    expect(now()).not.toBe(first);
    const again = applyState(view, now());
    for (const part of ["lines", "player", "artwork"] as const) expect(again[part]).toBe(view[part]);
    expect(now().nowPlaying).toBe(first.nowPlaying);
  });

  // The first screen is decided from an answer, and what comes until it is drawn may be the last word for minutes: a song left paused.
  test("a_state_that_comes_while_the_window_opens_is_the_one_it_has", () => {
    const { feed: it, heard, now } = feed();
    it.hold();
    const first = it.all({ ...all(1), lyrics: { status: "loading", origin: null, sync: null }, text: { document: null, romanization: null, language: null } });
    it.news({ ...all(2), volume: 10 });
    expect(heard).toEqual([]);
    it.take();
    expect([first.lyrics.status, now().lyrics.status, now().volume]).toEqual(["loading", "found", 10]);
    it.take();
    expect(heard.length).toBe(1);
    it.news({ seq: 3, volume: 20 });
    expect(heard.length).toBe(1);
    it.flow();
    it.news({ seq: 4, volume: 30 });
    expect(heard.map(({ volume }) => volume)).toEqual([10, 20, 30]);
  });

  test("who_misses_one_asks_for_the_whole", async () => {
    const { feed: it, heard, asked, now } = feed([{ ...all(3), volume: 10 }]);
    it.news(all(1));
    it.news({ seq: 3, volume: 10 });
    expect(heard.length).toBe(1);
    await settled();
    expect([asked(), now().volume]).toEqual([1, 10]);
    it.news({ seq: 4, volume: 20 });
    expect([asked(), now().volume]).toEqual([1, 20]);
  });

  test("one_that_comes_after_the_answer_was_made_is_not_lost", async () => {
    const { feed: it, asked, now } = feed([{ ...all(3), volume: 10 }, { ...all(5), volume: 30 }]);
    it.news(all(1));
    it.news({ seq: 3, volume: 10 });
    it.news({ seq: 4, volume: 20 });
    it.news({ seq: 5, volume: 30 });
    await settled();
    expect([asked(), now().volume]).toEqual([2, 30]);
  });

  test("what_is_older_is_nothing", () => {
    const { feed: it, heard } = feed();
    it.all({ ...all(5), volume: 50 });
    it.news({ seq: 5, volume: 1 });
    it.news({ seq: 4, volume: 1 });
    expect(it.all({ ...all(3), volume: 1 }).volume).toBe(50);
    expect(heard.length).toBe(1);
  });

  test("nothing_told_yet_is_waited_for", async () => {
    const { feed: it, heard } = feed([null]);
    await it.ask();
    expect(heard).toEqual([]);
    it.news(all(1));
    expect(heard.length).toBe(1);
  });

  // The messages Rust sends for each (`the_windows_clock_is_the_players`, `playback/tests/told.rs`), read by the window's clock.
  test("between_messages_the_clock_goes_on_by_itself", () => {
    const { feed: it, now } = feed();
    const at = (ms: number) => interpolatedPositionMs(clockInput(applyState(initialView, now()).clock!), ms);
    it.news(all(1));
    expect(at(61_000)).toBe(75_000);
    it.news({ seq: 2, nowPlaying: { ...song, positionMs: 75_000, positionAtMs: 61_000, playing: false } });
    expect(at(3_600_000)).toBe(75_000);
    it.news({ seq: 3, nowPlaying: { ...song, positionMs: 20_000, positionAtMs: 100_000, ratePermille: 1_500 } });
    expect(at(110_000)).toBe(35_000);
    it.news({ seq: 4, volume: 5 });
    expect(at(110_000)).toBe(35_000);
  });
});
