/**
 * A row of the text drawn in an element, in the window's pixels: `top` and `bottom` are its line box, `inkTop` and
 * `inkBottom` the font's own area, which goes a pixel or so over a tight line box above and below (with no ink there).
 */
export type TextRow = { left: number; right: number; top: number; bottom: number; inkTop: number; inkBottom: number; aux: boolean };

/**
 * The rows of text in `within`, from the top. A rect whose middle is inside the row before it is of that row (its other
 * words); an aux line's rows (`[data-aux]`) are never merged with the line's own. `scale` is how much bigger than laid out
 * it is drawn; `drawnOnly` leaves out what is hidden (`visibility`).
 *
 * The one reading of rows: the lyrics' own, the gallery's and the e2e's, which send it to the page as text. So it uses
 * nothing from outside itself.
 */
export function textRows(within: Element, scale = 1, drawnOnly = false): TextRow[] {
  const rects: TextRow[] = [];
  const walker = document.createTreeWalker(within, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const parent = node.parentElement;
    if (parent === null || !node.textContent?.trim()) continue;
    const style = getComputedStyle(parent);
    if (drawnOnly && style.visibility !== "visible") continue;
    const lineHeight = parseFloat(style.lineHeight) * scale;
    const aux = parent.closest("[data-aux]") !== null;
    const range = document.createRange();
    range.selectNodeContents(node);
    for (const rect of range.getClientRects()) {
      if (rect.width === 0 || rect.height === 0) continue;
      const trim = lineHeight < rect.height ? (rect.height - lineHeight) / 2 : 0;
      rects.push({ left: rect.left, right: rect.right, top: rect.top + trim, bottom: rect.bottom - trim, inkTop: rect.top, inkBottom: rect.bottom, aux });
    }
  }
  rects.sort((a, b) => a.top - b.top);
  const rows: TextRow[] = [];
  for (const rect of rects) {
    const last = rows.filter((row) => row.aux === rect.aux).pop();
    if (last === undefined || (rect.top + rect.bottom) / 2 >= last.bottom) {
      rows.push(rect);
      continue;
    }
    last.left = Math.min(last.left, rect.left);
    last.right = Math.max(last.right, rect.right);
    last.bottom = Math.max(last.bottom, rect.bottom);
    last.inkTop = Math.min(last.inkTop, rect.inkTop);
    last.inkBottom = Math.max(last.inkBottom, rect.inkBottom);
  }
  return rows;
}
