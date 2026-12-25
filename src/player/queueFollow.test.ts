import { describe, expect, test } from "bun:test";
import { type Followed, NOW_UNDER, follower, nowScrollTop } from "./queueFollow";

/** Rows of 68 px under headings of 31, in a list 400 px tall: `played` rows above the one that plays, `next` after it. */
function list(played: number, next: number, clientHeight = 400) {
  const at = { played, next, clientHeight, top: 0 };
  const heading = 31;
  const row = 68;
  const node: Followed = {
    get scrollTop() {
      return at.top;
    },
    set scrollTop(top) {
      at.top = Math.max(0, Math.min(top, node.scrollHeight - at.clientHeight));
    },
    get clientHeight() {
      return at.clientHeight;
    },
    get scrollHeight() {
      return Math.max(at.clientHeight, node.nowTop! + heading + row + heading + at.next * row);
    },
    get nowTop() {
      return at.played === 0 ? 0 : heading + at.played * row;
    },
  };
  return { at, node };
}

describe("the queue follows what plays", () => {
  test("it_opens_at_the_song_that_plays_under_the_fade", () => {
    const { at, node } = list(18, 55);
    follower(node).place();
    expect(at.top).toBe(31 + 18 * 68 - NOW_UNDER);
  });

  test("with_nothing_played_it_stands_at_the_top_and_near_the_end_at_its_end", () => {
    expect(nowScrollTop(0, 400, 2000)).toBe(0);
    expect(nowScrollTop(1255, 400, 1385)).toBe(985);
    expect(nowScrollTop(99, 400, 300)).toBe(0);
  });

  test("the_next_song_takes_the_same_place", () => {
    const { at, node } = list(3, 20);
    const follow = follower(node);
    follow.place();
    follow.scrolled(); // its own scroll
    at.played = 4;
    at.next = 19;
    follow.place();
    expect(at.top).toBe(node.nowTop! - NOW_UNDER);
  });

  test("a_list_the_person_scrolled_stays_theirs_until_they_come_back", () => {
    const { at, node } = list(3, 20);
    const follow = follower(node);
    follow.place();
    node.scrollTop = 600;
    follow.scrolled();
    at.played = 4;
    at.next = 19;
    follow.place();
    expect(at.top).toBe(600);
    node.scrollTop = node.nowTop! - NOW_UNDER;
    follow.scrolled();
    at.played = 5;
    at.next = 18;
    follow.place();
    expect(at.top).toBe(node.nowTop! - NOW_UNDER);
  });

  test("a_picture_that_comes_before_the_scrolls_event_does_not_take_the_list_back", () => {
    const { at, node } = list(8, 15);
    const follow = follower(node);
    follow.place();
    follow.scrolled();
    node.scrollTop = 0;
    follow.place(); // a row got its picture
    expect(at.top).toBe(0);
    follow.scrolled();
    at.played = 9;
    at.next = 14;
    follow.place();
    expect(at.top).toBe(0);
  });

  test("a_list_that_takes_the_others_place_goes_on_where_the_person_left_it", () => {
    const kept = { queueAt: null as number | null };
    const first = list(8, 15);
    const follow = follower(first.node, kept);
    follow.place();
    follow.scrolled();
    expect(kept.queueAt).toBeNull();
    first.node.scrollTop = 100;
    follow.scrolled();
    const second = list(9, 14);
    const next = follower(second.node, kept);
    next.place();
    expect(second.at.top).toBe(100);
    // Back at the song, it goes with the music again, there and in the one after.
    second.node.scrollTop = second.node.nowTop! - NOW_UNDER;
    next.scrolled();
    expect(kept.queueAt).toBeNull();
  });

  test("at_the_end_of_the_queue_songs_that_arrive_or_a_smaller_window_let_it_go_up_to_the_top", () => {
    const { at, node } = list(10, 0);
    const follow = follower(node);
    follow.place();
    follow.scrolled();
    expect(at.top).toBe(node.scrollHeight - 400);
    at.next = 30;
    follow.place();
    expect(at.top).toBe(node.nowTop! - NOW_UNDER);
    at.clientHeight = 200;
    follow.place();
    expect(at.top).toBe(node.nowTop! - NOW_UNDER);
  });
});
