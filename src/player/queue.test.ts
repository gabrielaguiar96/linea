// Origem: lyric-overlay-plus 88cc64d6:src/lib/queue.test.ts (adaptado à conta do "a seguir")
import { describe, expect, test } from "bun:test";
import type { QueueItem } from "../lib/state";
import { BELOW_PANEL_MIN, playerLayout } from "./layout";
import { againKey, PAGE_FAILURES, QUEUE_HEADING, QUEUE_LEAD_BELOW, QUEUE_ROW, queueLead, queueSections, radioNote, shownText, upNextCount } from "./queue";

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

describe("what of an item is shown", () => {
  test("a_title_or_a_channel_is_never_the_videos_id", () => {
    const video = { videoId: "dQw4w9WgXcQ" };
    expect(shownText(video, "Gravity")).toBe("Gravity");
    for (const nothing of [null, undefined, "", "  ", "dQw4w9WgXcQ", " dQw4w9WgXcQ "]) expect(shownText(video, nothing)).toBeNull();
  });
});

describe("queueSections", () => {
  const five = ["a", "b", "c", "d", "e"].map((id) => item(id.repeat(11)));

  test("sections_split_played_now_and_next", () => {
    expect(queueSections(five, 2)).toEqual({ played: [0, 1], now: 2, next: [3, 4], automatic: [] });
  });

  test("with_nothing_playing_or_outside_the_queue_everything_is_next", () => {
    const all = { played: [], now: null, next: [0, 1, 2, 3, 4], automatic: [] };
    expect(queueSections(five, null)).toEqual(all);
    expect(queueSections(five, 7)).toEqual(all);
    expect(queueSections(five, -1)).toEqual(all);
  });
});

describe("autoplay", () => {
  const five = ["a", "b", "c", "d", "e"].map((id) => item(id.repeat(11)));

  test("the_similar_songs_are_a_section_after_the_chosen_ones", () => {
    expect(queueSections(five, 1, 2)).toEqual({ played: [0], now: 1, next: [2], automatic: [3, 4] });
    expect(queueSections(five, 2, 2)).toEqual({ played: [0, 1], now: 2, next: [], automatic: [3, 4] });
    // Only what waits is automatic, and what comes next counts them all.
    expect(queueSections(five, 3, 4)).toEqual({ played: [0, 1, 2], now: 3, next: [], automatic: [4] });
    expect(queueSections(five, null, 2)).toEqual({ played: [], now: null, next: [0, 1, 2], automatic: [3, 4] });
    expect(upNextCount(five, 2)).toBe(2);
  });

  test("with_none_it_says_how_the_search_for_them_goes", () => {
    const said = (radio: "idle" | "loading" | "empty" | "failed", rest = {}) => radioNote({ autoplay: true, automatic: 0, radio, ...rest });
    expect([said("loading"), said("empty"), said("failed"), said("idle")]).toEqual(["radioLoading", "radioEmpty", "ytmusicOffline", null]);
    // There are some, or none is wanted.
    expect([said("loading", { automatic: 3 }), said("failed", { autoplay: false })]).toEqual([null, null]);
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

test("a song that YouTube's question holds says so, and its button answers it", () => {
  expect(PAGE_FAILURES["ytmusic-consent"]).toBe("consentAsked");
  expect(againKey({ status: "failed", reason: "ytmusic-consent" })).toBe("consentAnswer");
  expect([againKey({ status: "failed", reason: "ytmusic-offline" }), againKey({ status: "loading" }), againKey(undefined)]).toEqual(["retry", "retry", "retry"]);
});
