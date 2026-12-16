import { describe, expect, test } from "bun:test";
import { hasMoreBelow } from "./moreBelow";

describe("the list's bottom edge", () => {
  test("it_melts_only_where_rows_go_on_below", () => {
    expect(hasMoreBelow(0, 200, 500)).toBe(true);
    expect(hasMoreBelow(150, 200, 500)).toBe(true);
    // At the end, or with everything fitting (a pixel of slack for a fractional scroll position): clear.
    expect(hasMoreBelow(300, 200, 500)).toBe(false);
    expect(hasMoreBelow(299.5, 200, 500)).toBe(false);
    expect(hasMoreBelow(0, 200, 200)).toBe(false);
    expect(hasMoreBelow(0, 92, 90)).toBe(false);
  });
});
