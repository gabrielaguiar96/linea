import { describe, expect, test } from "bun:test";
import { fitToWidth, graphemes } from "./ellipsize";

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

  // Room measured in UTF-16 units, the way a code-unit cut would see it: every width below makes a code-unit
  // binary search land inside the sequence, so only a cut by whole graphemes gives the expected string.
  const units = (limit: number) => (candidate: string) => candidate.length <= limit;
  const loneSurrogate = /[\ud800-\udbff](?![\udc00-\udfff])|(?<![\ud800-\udbff])[\udc00-\udfff]/;

  test("a_surrogate_pair_is_never_split", () => {
    // "😀" is two units; a room of 4 units holds "ab" + "…" (the emoji would need 5), and a unit cut gives "ab\ud83d…".
    const out = fitToWidth("ab😀cd", units(4));
    expect(out).toBe("ab…");
    expect(loneSurrogate.test(out)).toBe(false);
  });

  test("a_zwj_sequence_is_never_split", () => {
    // The family is 8 units: a room of 6 would cut a unit search inside it.
    const out = fitToWidth("x👨‍👩‍👧y", units(6));
    expect(out).toBe("x…");
  });

  test("a_letter_never_loses_its_combining_accent", () => {
    // "é" as e + U+0301 is two units: a room of 5 would give "Jose…", the accent lost.
    expect(fitToWidth("Jose\u0301!", units(5))).toBe("Jos…");
  });

  test("without_a_segmenter_it_falls_back_to_code_points", () => {
    expect(graphemes("ab😀c", null)).toEqual(["a", "b", "😀", "c"]);
    expect(graphemes("ab😀c")).toEqual(["a", "b", "😀", "c"]);
  });
});
