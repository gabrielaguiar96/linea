import { describe, expect, test } from "bun:test";
import { unframedRequest } from "./unframed";

describe("unframedRequest", () => {
  test("only_a_state_that_holds_the_frame_down_is_answered_with_its_request", () => {
    expect(unframedRequest({ framed: false, unframes: 7 })).toBe(7);
    expect(unframedRequest({ framed: true, unframes: 7 })).toBeNull();
    expect(unframedRequest(null)).toBeNull();
  });

  test("two_sign_outs_with_the_mode_closed_are_two_answers_though_the_stay_is_the_same", () => {
    // Rust's `unframe`, `reframe`, `unframe` with no state published in between: the page sees two
    // states that differ only in the request. The answer (what App's effect keys on) differs too.
    const first = { shown: false, session: 3, framed: false, unframes: 1 };
    const second = { ...first, unframes: 2 };
    expect(unframedRequest(first)).toBe(1);
    expect(unframedRequest(second)).toBe(2);
    expect(Object.is(unframedRequest(first), unframedRequest(second))).toBe(false);
  });
});
