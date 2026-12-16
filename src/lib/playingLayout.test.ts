import { describe, expect, test } from "bun:test";
import { columnLayout } from "./playingLayout";

describe("playingLayout", () => {
  test("column_layout_at_380x600", () => {
    expect(columnLayout(380, 600)).toEqual({ lyrics: { x: 0, y: 48, width: 380, height: 417 }, block: { x: 20, width: 340, bottom: 18 } });
  });

  test("a_short_window_gives_no_negative_box", () => {
    expect(columnLayout(320, 100).lyrics.height).toBe(0);
  });
});
