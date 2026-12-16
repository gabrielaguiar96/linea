// A channel's name cut to the room it has, with the "…" right at the end of what shows. The CSS ellipsis
// clips at a glyph and leaves up to a glyph of slack between the "…" and the " · 3:47" after it, uneven from
// row to row; a name cut to its measured room has none, so the gap is the same in every row.

const segmenter = new Intl.Segmenter(undefined, { granularity: "grapheme" });

/** The text's user-perceived characters: an emoji with its joiners or a letter with its accents is one, never split. */
function graphemes(text: string): string[] {
  return Array.from(segmenter.segment(text), (part) => part.segment);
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
 * shrinks to its room; a text that fits is `scrollWidth <= clientWidth`), and again when the row resizes
 * and when the fonts finish loading (a webfont swap changes the widths while the box keeps its size). A
 * name that is cut keeps its full text in `title` (hover) and `aria-label` (assistive tech).
 */
export function fitText(node: HTMLElement, text: string): { update(next: string): void; destroy(): void } {
  let full = text;
  const run = () => {
    const shown = fitToWidth(full, (candidate) => {
      node.textContent = candidate;
      return node.scrollWidth <= node.clientWidth + 0.5;
    });
    node.textContent = shown;
    if (shown === full) {
      node.removeAttribute("title");
      node.removeAttribute("aria-label");
    } else {
      node.title = full;
      node.setAttribute("aria-label", full);
    }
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
      resize.disconnect();
      document.fonts.removeEventListener("loadingdone", run);
    },
  };
}
