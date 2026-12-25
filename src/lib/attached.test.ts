import { describe, expect, test } from "bun:test";
import { STRIP_ROWS, biggestThatFits, stripShows } from "./attached";

describe("the strip on the browser's video", () => {
  test("the_text_takes_the_biggest_size_that_fits_and_the_smallest_when_none_does", () => {
    expect(biggestThatFits([22, 18, 14], () => true)).toBe(22);
    expect(biggestThatFits([22, 18, 14], (size) => size <= 18)).toBe(18);
    expect(biggestThatFits([22, 18, 14], () => false)).toBe(14);
  });

  test("three_rows_of_the_smallest_type_fit_in_72_px", () => expect(STRIP_ROWS).toBe(3));

  test("the_line_shows_its_dots_stand_for_an_instrumental_and_the_title_for_no_line", () => {
    expect(stripShows("found", { text: "Everyone to a season" })).toBe("line");
    expect(stripShows("found", { text: "", isInstrumental: true })).toBe("dots");
    expect(stripShows("found", { text: "" })).toBe("title");
    expect(stripShows("found", null)).toBe("title");
  });

  test("lyrics_on_their_way_are_dots_even_with_the_last_track_s_line_there", () => {
    expect(stripShows("resolving", null)).toBe("loading");
    expect(stripShows("resolving", { text: "Everyone to a season" })).toBe("loading");
  });
});
