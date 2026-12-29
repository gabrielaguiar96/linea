import { expect, test } from "bun:test";
import { isJoined, whiteInk } from "./joined";

test("letters_that_touch_are_told_from_the_ones_that_do_not", () => {
  for (const text of ["أمشي وحيدا", "Habibi يا", "मेरे साथ", "আমার গান", "ਮੇਰਾ ਦਿਲ"]) expect(isJoined(text), text).toBe(true);
  for (const text of ["Everything falls into place", "coração", "הכול נופל", "夜に駆ける", "사랑해", "Всё пройдёт", "", "…"]) expect(isJoined(text), text).toBe(false);
});

test("joined_letters_are_opaque_and_fade_whole_and_any_other_by_its_colour", () => {
  expect(whiteInk("نحو البحر", 0.4)).toBe("color:#fff;opacity:0.4");
  expect(whiteInk("to the sea", 0.4)).toBe("color:rgba(255,255,255,0.4)");
});
