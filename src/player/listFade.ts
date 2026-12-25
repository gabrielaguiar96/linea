// The soft edge of a list (the queue's and the search's), the lyrics' own: `fadeMask` with `FADE.shape`, as
// long as `LIST.fadePx`, at each end that has rows past it. The scroller says it in `data-fade-*` (and
// `data-list` marks it a list), so the gallery measures a row through the mask (`maskAlpha`) and
// judges a row the edge cuts (`hardCuts`).
import { FADE, LIST, fadeMask } from "../lib/look";

/** More content past each end of the visible part, with a pixel of slack for fractional scroll positions. */
export function moreAround(scrollTop: number, clientHeight: number, scrollHeight: number): { above: boolean; below: boolean } {
  return { above: scrollTop > 1, below: scrollTop + clientHeight < scrollHeight - 1 };
}

/** What `applyListFade` reads and writes of a scroller (an element, or a stand-in in a test). */
export type FadeScroller = {
  scrollTop: number;
  clientHeight: number;
  scrollHeight: number;
  dataset: Record<string, string | undefined>;
  style: { setProperty(name: string, value: string): void };
};

/** Publishes the fade of the scroller's current state: the lengths, the shape and the mask. */
export function applyListFade(node: FadeScroller): void {
  const { above, below } = moreAround(node.scrollTop, node.clientHeight, node.scrollHeight);
  const top = above ? LIST.fadePx : 0;
  const bottom = below ? LIST.fadePx : 0;
  const mask = fadeMask(top, bottom, FADE.shape);
  node.dataset.list = "";
  node.dataset.fadeTop = String(top);
  node.dataset.fadeBottom = String(bottom);
  node.dataset.fadeClear = String(FADE.shape.clear);
  node.dataset.fadePower = String(FADE.shape.power);
  node.style.setProperty("mask-image", mask);
  node.style.setProperty("-webkit-mask-image", mask);
}

/** A Svelte action: keeps the scroller's fade right as it scrolls, resizes and gains or loses rows. */
export function listFade(node: HTMLElement): { destroy(): void } {
  const update = () => applyListFade(node);
  const resize = new ResizeObserver(update);
  const watch = () => {
    resize.disconnect();
    resize.observe(node);
    for (const child of Array.from(node.children)) resize.observe(child);
    update();
  };
  const mutation = new MutationObserver(watch);
  mutation.observe(node, { childList: true });
  node.addEventListener("scroll", update, { passive: true });
  watch();
  return {
    destroy() {
      resize.disconnect();
      mutation.disconnect();
      node.removeEventListener("scroll", update);
    },
  };
}
