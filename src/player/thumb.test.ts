import { describe, expect, test } from "bun:test";
import { THUMB, THUMB_COLUMN, pictureAt, pictureKind } from "./thumb";

describe("a row's picture", () => {
  test("a_songs_square_art_is_told_from_a_videos_still_before_it_loads", () => {
    expect(pictureKind("https://yt3.googleusercontent.com/abc=w544-h544-l90-rj")).toBe("song");
    expect(pictureKind("https://lh3.googleusercontent.com/abc=w60-h60")).toBe("song");
    expect(pictureKind("https://i.ytimg.com/vi/lineaplay01/hq720.jpg?sqp=-oaymwEX&rs=AOn4CL")).toBe("video");
    expect(pictureKind("https://yt3.googleusercontent.com/abc=w400-h225-l90-rj")).toBe("video");
    expect(pictureKind("https://yt3.googleusercontent.com/abc=w54-h544")).toBe("video");
    expect(pictureKind(null)).toBe("video");
    expect(pictureKind(undefined)).toBe("video");
  });

  test("the_square_is_a_square_the_still_is_16_9_and_both_fill_one_column", () => {
    expect(THUMB.song.width).toBe(THUMB.song.height);
    expect(Math.abs(THUMB.video.height - (THUMB.video.width * 9) / 16)).toBeLessThanOrEqual(0.5);
    expect([THUMB.song.width, THUMB.video.width]).toEqual([THUMB_COLUMN, THUMB_COLUMN]);
  });

  test("a_square_art_is_asked_at_the_size_it_is_drawn_whatever_size_it_came_with", () => {
    const art = (size: number) => `https://yt3.googleusercontent.com/abc=w${size}-h${size}-l90-rj`;
    for (const came of [60, 120, 226, 544]) {
      expect(pictureAt(art(came), THUMB_COLUMN)).toBe(art(120));
      expect([120, 126, 154, 169, 180, 181, 296, 376].map((side) => pictureAt(art(came), side))).toEqual([240, 360, 360, 360, 360, 544, 544, 544].map(art));
      expect(pictureAt(art(came))).toBe(art(544));
    }
    expect(pictureAt("https://lh3.googleusercontent.com/abc=w60-h60", 169)).toBe("https://lh3.googleusercontent.com/abc=w360-h360");
  });

  test("a_still_and_an_art_with_no_size_of_its_own_are_as_they_came", () => {
    for (const url of ["https://i.ytimg.com/vi/lineaplay01/hq720.jpg?sqp=-oaymwEX&rs=AOn4CL", "https://yt3.googleusercontent.com/abc=w400-h225-l90-rj", "https://yt3.googleusercontent.com/abc=s576", "https://yt3.googleusercontent.com/abc"])
      for (const side of [THUMB_COLUMN, 169, undefined]) expect(pictureAt(url, side)).toBe(url);
    expect(pictureAt(null, 169)).toBe(null);
    expect(pictureAt(undefined)).toBe(null);
  });
});
