import { expect, test } from "bun:test";
import { type BeforeAd, windowForAd } from "./adWindow";
import type { Size } from "./fit";
import { immersiveSize } from "./immersive";

const ROOM: Size = { width: 1920, height: 1080 };
const CLIP: Size = { width: 800, height: 450 };
type Ad = { panel: boolean } | null;

/** The window through these ads one after the other, `null` for none, from `at` with `had` for one. */
function through(at: Size, had: Ad, ...ads: Ad[]): Size {
  let before: BeforeAd | null = null;
  for (const ad of ads) {
    const hugs = JSON.stringify(at) === JSON.stringify(immersiveSize(CLIP, ROOM, had));
    ({ to: at, before } = windowForAd({ at, hugs, asked: immersiveSize(CLIP, ROOM, ad), had, ad, before }));
    had = ad;
  }
  return at;
}

test("after_an_ad_the_window_has_the_size_of_before_it", () => {
  expect(through(CLIP, null, { panel: false })).toEqual({ width: 800, height: 647 });
  expect(through(CLIP, null, { panel: false }, null)).toEqual(CLIP);
  expect(through(CLIP, null, { panel: false }, { panel: true }, { panel: false }, null)).toEqual(CLIP);
  // One that is not the clip's own only grows, and goes back too.
  expect(through({ width: 1000, height: 500 }, null, { panel: false }, null)).toEqual({ width: 1000, height: 500 });
  expect(through({ width: 1920, height: 1080 }, null, { panel: false }, { panel: true }, null)).toEqual({ width: 1920, height: 1080 });
});

test("come_to_with_an_ad_on_its_size_is_never_taken_for_the_one_of_before", () => {
  const with_ad = { width: 800, height: 647 };
  expect(through(with_ad, { panel: false }, null)).toEqual(CLIP);
  expect(through(with_ad, { panel: false }, { panel: true }, { panel: false }, null)).toEqual(CLIP);
});

test("a_size_the_person_gave_it_in_the_ad_stays", () => {
  const { before } = windowForAd({ at: CLIP, hugs: true, asked: { width: 800, height: 647 }, had: null, ad: { panel: false }, before: null });
  const dragged = { width: 960, height: 737 };
  expect(windowForAd({ at: dragged, hugs: true, asked: { width: 960, height: 540 }, had: { panel: false }, ad: null, before }).to).toEqual({ width: 960, height: 540 });
});
