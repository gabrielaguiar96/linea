// Origem: lyric-overlay-plus 88cc64d6:src/lib/queue.test.ts (adaptado à conta do "a seguir")
import { describe, expect, test } from "bun:test";
import type { PlayerStatus, QueueItem } from "../lib/state";
import { BELOW_PANEL_MIN, playerLayout } from "./layout";
import { QUEUE_HEADING, QUEUE_LEAD_BELOW, QUEUE_ROW, openingPanel, queueLead, queueSections, upNextCount, videoAsked } from "./queue";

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

describe("the mode with nothing to play", () => {
  const idle: PlayerStatus = { status: "idle" };

  test("an_empty_queue_opens_on_the_search", () => {
    expect(openingPanel({ queue: [], current: null, status: idle })).toBe("search");
    expect(openingPanel(null)).toBe("search");
    // Something to play, or already playing: the lyrics.
    expect(openingPanel({ queue, current: null, status: idle })).toBe("lyrics");
    expect(openingPanel({ queue, current: 0, status: idle })).toBe("lyrics");
    expect(openingPanel({ queue: [], current: null, status: { status: "playing" } })).toBe("lyrics");
  });

  test("the_empty_cover_is_only_while_no_video_was_asked_for", () => {
    expect(videoAsked(null)).toBe(false);
    expect(videoAsked({ current: null, status: idle })).toBe(false);
    // A restored video waits in the player, idle; a load is on its way.
    expect(videoAsked({ current: 0, status: idle })).toBe(true);
    expect(videoAsked({ current: null, status: { status: "loading" } })).toBe(true);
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

describe("the room above the queue", () => {
  test("below_the_video_it_is_the_drawn_33_where_the_panel_has_room", () => {
    const { mode, panel } = playerLayout(520, 700);
    expect(mode).toBe("below");
    expect(queueLead(mode, panel.height)).toBe(QUEUE_LEAD_BELOW);
    expect(QUEUE_LEAD_BELOW).toBe(33);
  });

  test("a_short_panel_keeps_the_first_heading_and_one_whole_row", () => {
    expect([QUEUE_HEADING, QUEUE_ROW]).toEqual([31, 68]);
    // The mode's minimum has room for the whole lead; one short of it gives the lead up, never the row.
    expect(playerLayout(480, 536).panel.height).toBe(BELOW_PANEL_MIN);
    expect(queueLead("below", BELOW_PANEL_MIN)).toBe(QUEUE_LEAD_BELOW);
    expect(queueLead("below", QUEUE_HEADING + QUEUE_ROW + 10)).toBe(10);
  });

  test("it_never_goes_negative_nor_past_the_drawn_value", () => {
    expect(queueLead("below", 60)).toBe(0);
    expect(queueLead("below", 2000)).toBe(QUEUE_LEAD_BELOW);
  });

  test("beside_the_video_the_panel_starts_under_the_bar_with_none", () => {
    const { mode, panel } = playerLayout(1100, 600);
    expect(mode).toBe("beside");
    expect(queueLead(mode, panel.height)).toBe(0);
  });
});
