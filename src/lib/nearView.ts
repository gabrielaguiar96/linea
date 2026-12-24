// A picture is asked for as its place comes near the view, so the ones on the screen come first and the far end of a
// long list costs nothing until someone goes there.

/** How far past the view's edges counts as near, in CSS px: a few rows, so scrolling finds them painted. */
const NEAR = "300px";

/** The list `node` scrolls in, up and down; `null` when it is the page. The observer's margin is counted from its root
 *  alone: from the page's, a list inside it hides what is just past its own edge. */
function scrollerOf(node: HTMLElement): HTMLElement | null {
  for (let at = node.parentElement; at; at = at.parentElement) {
    if (/auto|scroll/.test(getComputedStyle(at).overflowY)) return at;
  }
  return null;
}

/** A Svelte action: calls `onNear` once, when `node` is in the view or near it. */
export function nearView(node: HTMLElement, onNear: () => void): { destroy(): void } {
  const watch = new IntersectionObserver(
    (seen) => {
      if (!seen.some((one) => one.isIntersecting)) return;
      watch.disconnect();
      onNear();
    },
    // `scrollMargin` is the same for a shelf that scrolls sideways in that list, where the webview knows it.
    { root: scrollerOf(node), rootMargin: NEAR, scrollMargin: NEAR },
  );
  watch.observe(node);
  return { destroy: () => watch.disconnect() };
}
