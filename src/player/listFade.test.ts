import { describe, expect, test } from "bun:test";
import { FADE, LIST, fadeMask } from "../lib/look";
import { type FadeScroller, applyListFade, moreAround } from "./listFade";

const scroller = (scrollTop: number, clientHeight: number, scrollHeight: number): FadeScroller & { props: Record<string, string> } => {
  const props: Record<string, string> = {};
  return { scrollTop, clientHeight, scrollHeight, dataset: {}, style: { setProperty: (name, value) => void (props[name] = value) }, props };
};

describe("the list's soft edges", () => {
  test("an_end_fades_only_where_rows_go_on_past_it", () => {
    expect(moreAround(0, 200, 500)).toEqual({ above: false, below: true });
    expect(moreAround(150, 200, 500)).toEqual({ above: true, below: true });
    // At the end, or with everything fitting (a pixel of slack for a fractional scroll position): clear.
    expect(moreAround(300, 200, 500)).toEqual({ above: true, below: false });
    expect(moreAround(299.5, 200, 500).below).toBe(false);
    expect(moreAround(0, 200, 200)).toEqual({ above: false, below: false });
    expect(moreAround(0, 92, 90)).toEqual({ above: false, below: false });
  });

  test("the_scroller_publishes_the_lyrics_fade_for_the_gallery", () => {
    const node = scroller(0, 200, 500);
    applyListFade(node);
    expect(node.dataset).toEqual({ list: "", fadeTop: "0", fadeBottom: String(LIST.fadePx), fadeClear: String(FADE.shape.clear), fadePower: String(FADE.shape.power) });
    const mask = fadeMask(0, LIST.fadePx, FADE.shape);
    expect(node.props).toEqual({ "mask-image": mask, "-webkit-mask-image": mask });
  });

  test("a_list_that_fits_has_no_mask_and_one_scrolled_down_fades_its_top", () => {
    const fits = scroller(0, 200, 200);
    applyListFade(fits);
    expect(fits.dataset.fadeBottom).toBe("0");
    expect(fits.props["mask-image"]).toBe("linear-gradient(to bottom, #000, #000)");
    const down = scroller(100, 200, 500);
    applyListFade(down);
    expect([down.dataset.fadeTop, down.dataset.fadeBottom]).toEqual([String(LIST.fadePx), String(LIST.fadePx)]);
  });
});
