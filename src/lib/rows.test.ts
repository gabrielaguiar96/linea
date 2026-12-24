import { describe, expect, test } from "bun:test";
import { cutAt, piecesAt } from "./rows";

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
