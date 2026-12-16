import { describe, expect, test } from "bun:test";
import { fitToWidth } from "./ellipsize";

/** A stand-in for the browser's measure: every glyph is one unit wide. */
const room = (units: number) => (candidate: string) => candidate.length <= units;

describe("a name cut to its room", () => {
  test("a_name_that_fits_is_left_whole", () => {
    expect(fitToWidth("Josh Woodward", room(13))).toBe("Josh Woodward");
  });

  test("the_ellipsis_ends_exactly_at_the_room_with_no_slack", () => {
    expect(fitToWidth("Josh Woodward", room(8))).toBe("Josh Wo…");
    expect(fitToWidth("Josh Woodward", room(6))).toBe("Josh…");
    expect(fitToWidth("Josh Woodward", room(5))).toBe("Josh…");
  });

  test("with_no_room_for_a_glyph_only_the_ellipsis_is_left", () => {
    expect(fitToWidth("Josh Woodward", room(0))).toBe("…");
  });
});
