import { afterEach, describe, expect, test } from "bun:test";
import { breaksOf, cutAt, piecesAt, rowShare, rowShift } from "./rows";

describe("a line cut where it wraps", () => {
  test("every_row_keeps_its_text_and_together_they_are_the_line", () => {
    expect(cutAt("one two three", [])).toEqual(["one two three"]);
    expect(cutAt("one two three", [8])).toEqual(["one two ", "three"]);
    expect(cutAt("one two three", [4, 8]).join("")).toBe("one two three");
  });

  test("a_word_stays_the_same_piece_even_cut_in_two", () => {
    const pieces = [{ text: "one " }, { text: "twothree " }, { text: "four" }];
    const rows = piecesAt(pieces, [7]);
    expect(rows.map((row) => row.map(({ index, text }) => [index, text]))).toEqual([
      [[0, "one "], [1, "two"]],
      [[1, "three "], [2, "four"]],
    ]);
    expect(piecesAt(pieces, [])).toHaveLength(1);
  });
});

describe("where a line wraps", () => {
  const page = globalThis.document;
  afterEach(() => void (globalThis.document = page));
  /** `rows` laid out one under the other in one text: half a letter (one unit of an emoji's two) has no box, as in WebKit, nor has a mark that only says how to read. */
  function laidOut(...rows: string[]): Text[] {
    const data = rows.join("");
    const starts = rows.map((_, row) => rows.slice(0, row).join("").length);
    const low = (at: number) => /[\udc00-\udfff]/.test(data[at] ?? "");
    const mark = (from: number, to: number) => /^\p{Cf}+$/u.test(data.slice(from, to));
    globalThis.document = {
      createRange() {
        let [from, to] = [0, 0];
        return {
          setStart: (_: Text, at: number) => (from = at),
          setEnd: (_: Text, at: number) => (to = at),
          getBoundingClientRect: () => ({ top: starts.filter((start) => start <= from).length * 20, height: low(from) || low(to) || mark(from, to) ? 0 : 20 }),
        };
      },
    } as unknown as Document;
    return [{ data } as Text];
  }
  const cut = (...rows: string[]) => cutAt(rows.join(""), breaksOf(laidOut(...rows)));

  test("every_row_begins_at_its_own_first_letter", () => {
    expect(cut("one two ", "three four ", "five")).toEqual(["one two ", "three four ", "five"]);
    expect(cut("one row")).toEqual(["one row"]);
  });
  test("a_letter_of_several_units_is_never_cut_in_two", () => {
    for (const rows of [["\u{1F3B5}\u{1F3B5}\u{1F3B5} ", "\u{1F3B5}\u{1F3B5} ", "\u{1F3B5}"], ["\u{20BB7}\u{20BB7}\u{20BB7}", "\u{20BB7}\u{20BB7}"], ["a \u{1F469}\u200D\u{1F3A4} ", "\u{1F469}\u200D\u{1F3A4} b"]]) expect(cut(...rows)).toEqual(rows);
  });
  test("a_mark_with_nothing_to_see_hides_no_row", () => {
    for (const rows of [["\u200Fone two ", "three\u200F"], ["\u200Bone ", "two"], ["one\u200E \u200Etwo ", "three\u200E\u200E\u200E four"]]) expect(cut(...rows)).toEqual(rows);
  });
});

describe("where a row is between two forms", () => {
  test("a_row_from_the_left_only_goes_to_the_middle_and_back", () => {
    expect([rowShare(0, 0, false), rowShare(1, 0, false), rowShare(0, 1, false)]).toEqual([0, 0.5, 0]);
  });
  test("one_from_the_right_ends_on_the_left_in_the_bar", () => {
    // Two columns, one column, and the bar from each of them.
    expect([rowShare(0, 0, true), rowShare(1, 0, true), rowShare(0, 1, true), rowShare(1, 1, true)]).toEqual([1, 0.5, 0, 0]);
    for (let bar = 0.1; bar < 1; bar += 0.1) expect(rowShare(0, bar, true)).toBeLessThan(rowShare(0, bar - 0.1, true));
  });
  test("a_row_is_moved_from_the_start_it_is_laid_out_at", () => {
    // In one column, in the middle of 400 px: half the room is on its left, whichever its start is.
    const middle = { left: 0.5, right: 0.5, measure: 400, rest: 1, stretch: 1.02 };
    expect([rowShift(middle, false), rowShift(middle, true)]).toEqual(["translateX(calc(0.5 * (400px - 100%)))", "translateX(calc(-0.5 * (400px - 100%)))"]);
    // In two columns it is where it was laid out.
    const start = { left: 0, right: 1, measure: 400, rest: 1, stretch: 1.02 };
    expect([rowShift(start, false), rowShift(start, true)]).toEqual(["translateX(calc(0 * (400px - 100%)))", "translateX(calc(0 * (400px - 100%)))"]);
    // The one that turns into the bar's line has that one's width there.
    expect(rowShift(start, false, true)).toBe("translateX(calc(0 * (400px - 100%))) scaleX(1.02)");
  });
});
