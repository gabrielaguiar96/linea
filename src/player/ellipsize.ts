// A channel's name cut to the room it has, with the "…" right at the end of what shows. The CSS ellipsis
// clips at a glyph and leaves up to a glyph of slack between the "…" and the " · 3:47" after it, uneven from
// row to row; a name cut to its measured room has none, so the gap is the same in every row.

const SEGMENTER = typeof Intl.Segmenter === "function" ? new Intl.Segmenter(undefined, { granularity: "grapheme" }) : null;

/**
 * The text's user-perceived characters: an emoji with its joiners or a letter with its accents is one, never
 * split. Without `Intl.Segmenter` (`null`) it is the code points, which at least never split a surrogate pair.
 */
export function graphemes(text: string, segmenter: Intl.Segmenter | null = SEGMENTER): string[] {
  return segmenter ? Array.from(segmenter.segment(text), (part) => part.segment) : Array.from(text);
}

/** The longest prefix of `text`, by whole graphemes (trimmed, then "…"), that `fits`; `text` itself when it fits whole; "…" if even one does not. */
export function fitToWidth(text: string, fits: (candidate: string) => boolean): string {
  if (fits(text)) return text;
  const parts = graphemes(text);
  const cut = (n: number) => `${parts.slice(0, n).join("").trimEnd()}…`;
  let low = 0;
  let high = parts.length - 1;
  while (low < high) {
    const mid = Math.ceil((low + high) / 2);
    if (fits(cut(mid))) low = mid;
    else high = mid - 1;
  }
  return cut(low);
}

/**
 * A Svelte action: shows `text` in the node, cut by `fitToWidth` to the room its flex box has (the node
 * shrinks to its room; a text that fits is `scrollWidth <= clientWidth`, and in a node of more than one line, held by
 * its `max-height`, no taller than it), and again when the row resizes
 * and when the fonts finish loading (a webfont swap changes the widths while the box keeps its size). A
 * name that is cut keeps its full text in `title` (hover) and, for assistive tech, as the name of the node
 * itself (`role="img"` with `aria-label`, the cut text inside `aria-hidden`): `aria-label` alone on an
 * element with no role may be ignored. The node's `textContent` stays the shown text.
 */
export function fitText(node: HTMLElement, text: string): { update(next: string): void; destroy(): void } {
  let full = text;
  let destroyed = false;
  const run = () => {
    if (destroyed) return;
    const line = parseFloat(getComputedStyle(node).lineHeight);
    const shown = fitToWidth(full, (candidate) => {
      node.textContent = candidate;
      // One line too many stands a whole line past the node; a tall script's glyphs only go some way past their own.
      return node.scrollWidth <= node.clientWidth + 0.5 && node.scrollHeight - node.clientHeight < line * 0.75;
    });
    node.textContent = shown;
    if (shown === full) {
      node.removeAttribute("title");
      node.removeAttribute("role");
      node.removeAttribute("aria-label");
      return;
    }
    const cut = document.createElement("span");
    cut.setAttribute("aria-hidden", "true");
    cut.textContent = shown;
    node.replaceChildren(cut);
    node.title = full;
    node.setAttribute("role", "img");
    node.setAttribute("aria-label", full);
  };
  const watched = node.closest("[data-contrast]") ?? node.parentElement ?? node;
  const resize = new ResizeObserver(run);
  resize.observe(watched);
  document.fonts.addEventListener("loadingdone", run);
  void document.fonts.ready.then(run);
  run();
  return {
    update(next) {
      full = next;
      run();
    },
    destroy() {
      destroyed = true;
      resize.disconnect();
      document.fonts.removeEventListener("loadingdone", run);
    },
  };
}
