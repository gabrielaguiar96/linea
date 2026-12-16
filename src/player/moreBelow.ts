// Whether a list scroller still has rows under its visible part. The lists melt their bottom edge only
// then (`data-more-below`): a row is never cut hard by the edge, and the last row is clear once the
// list is scrolled to its end, or when everything fits.

/** More content under the visible part, with a pixel of slack for fractional scroll positions. */
export function hasMoreBelow(scrollTop: number, clientHeight: number, scrollHeight: number): boolean {
  return scrollTop + clientHeight < scrollHeight - 1;
}

/** A Svelte action: keeps `data-more-below` of the scroller `"true"` or `"false"` as it scrolls and resizes. */
export function moreBelow(node: HTMLElement): { destroy(): void } {
  const update = () => {
    node.dataset.moreBelow = String(hasMoreBelow(node.scrollTop, node.clientHeight, node.scrollHeight));
  };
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
