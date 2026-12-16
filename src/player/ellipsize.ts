// A channel's name cut to the room it has, with the "…" right at the end of what shows. The CSS ellipsis
// clips at a glyph and leaves up to a glyph of slack between the "…" and the " · 3:47" after it, uneven from
// row to row; a name cut to its measured room has none, so the gap is the same in every row.

/** The longest prefix of `text` (trimmed, then "…") that `fits`; `text` itself when it fits whole; "…" if even one glyph does not. */
export function fitToWidth(text: string, fits: (candidate: string) => boolean): string {
  if (fits(text)) return text;
  const cut = (n: number) => `${text.slice(0, n).trimEnd()}…`;
  let low = 0;
  let high = text.length - 1;
  while (low < high) {
    const mid = Math.ceil((low + high) / 2);
    if (fits(cut(mid))) low = mid;
    else high = mid - 1;
  }
  return cut(low);
}

/**
 * A Svelte action: shows `text` in the node, cut by `fitToWidth` to the room its flex box has (the node
 * shrinks to its room; a text that fits is `scrollWidth <= clientWidth`), and again when the row resizes.
 */
export function fitText(node: HTMLElement, text: string): { update(next: string): void; destroy(): void } {
  let full = text;
  const run = () => {
    node.textContent = fitToWidth(full, (candidate) => {
      node.textContent = candidate;
      return node.scrollWidth <= node.clientWidth + 0.5;
    });
  };
  const watched = node.closest("[data-contrast]") ?? node.parentElement ?? node;
  const resize = new ResizeObserver(run);
  resize.observe(watched);
  run();
  return {
    update(next) {
      full = next;
      run();
    },
    destroy: () => resize.disconnect(),
  };
}
