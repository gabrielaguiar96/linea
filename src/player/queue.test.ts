// Origem: lyric-overlay-plus 88cc64d6:src/lib/queue.test.ts (adaptado à conta do "a seguir")
import { describe, expect, test } from "bun:test";
import type { QueueItem } from "../lib/state";
import { queueSections, upNextCount } from "./queue";

const item = (videoId: string): QueueItem => ({ videoId, title: videoId, from: "innertube" });
const queue = [item("aaaaaaaaaaa"), item("bbbbbbbbbbb"), item("ccccccccccc")];

describe("up next", () => {
  test("counts_only_what_comes_after_the_current_item", () => {
    expect(upNextCount(queue, 0)).toBe(2);
    expect(upNextCount(queue, 1)).toBe(1);
    expect(upNextCount(queue, 2)).toBe(0);
  });

  test("with_nothing_playing_everything_is_up_next", () => {
    expect(upNextCount(queue, null)).toBe(3);
    expect(upNextCount([], null)).toBe(0);
  });

  test("a_current_index_outside_the_queue_counts_the_whole_queue", () => {
    // The old `upcomingItems` showed everything when the current id matched nothing: the same here.
    expect(upNextCount(queue, 7)).toBe(3);
    expect(upNextCount(queue, -1)).toBe(3);
  });
});

describe("queueSections", () => {
  const five = ["a", "b", "c", "d", "e"].map((id) => item(id.repeat(11)));

  test("sections_split_played_now_and_next", () => {
    expect(queueSections(five, 2)).toEqual({ played: [0, 1], now: 2, next: [3, 4] });
  });

  test("with_nothing_playing_or_outside_the_queue_everything_is_next", () => {
    const all = { played: [], now: null, next: [0, 1, 2, 3, 4] };
    expect(queueSections(five, null)).toEqual(all);
    expect(queueSections(five, 7)).toEqual(all);
    expect(queueSections(five, -1)).toEqual(all);
  });
});
