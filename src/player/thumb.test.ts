import { describe, expect, test } from "bun:test";
import { THUMB, THUMB_COLUMN, pictureKind, rowPicture } from "./thumb";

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

  test("a_row_asks_for_a_songs_art_at_its_own_size_and_a_still_as_it_is", () => {
    expect(rowPicture("https://yt3.googleusercontent.com/abc=w544-h544-l90-rj")).toBe("https://yt3.googleusercontent.com/abc=w120-h120-l90-rj");
    const still = "https://i.ytimg.com/vi/lineaplay01/hq720.jpg?sqp=-oaymwEX&rs=AOn4CL";
    expect(rowPicture(still)).toBe(still);
    expect(rowPicture(null)).toBe(null);
  });
});
