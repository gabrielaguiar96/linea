import { describe, expect, test } from "bun:test";
import { unframedStay } from "./unframed";

describe("unframedStay", () => {
  test("only_a_state_that_holds_the_frame_down_is_answered_with_its_stay", () => {
    expect(unframedStay({ framed: false, session: 7 })).toBe(7);
    expect(unframedStay({ framed: true, session: 7 })).toBeNull();
    expect(unframedStay(null)).toBeNull();
  });
});
