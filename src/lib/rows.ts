// A line of lyrics cut where it wraps, one box per row, while the window goes from a form to another: `text-align` does
// not move, so each row is taken from the start of the text to its middle by itself (`LyricLines`' `.row`).

/** `text` cut at `breaks` (where each row after the first begins). */
export function cutAt(text: string, breaks: readonly number[]): string[] {
  return [0, ...breaks].map((from, row) => text.slice(from, breaks[row]));
}

/** The same for a line in pieces (a word sung or not each): every row's pieces, each with its place in the line. */
export function piecesAt<T extends { text: string }>(pieces: readonly T[], breaks: readonly number[]): { index: number; piece: T; text: string }[][] {
  const starts = pieces.map((_, index) => pieces.slice(0, index).reduce((sum, piece) => sum + piece.text.length, 0));
  return [0, ...breaks].map((from, row) =>
    pieces.flatMap((piece, index) => {
      const text = piece.text.slice(Math.max(0, from - starts[index]), Math.max(0, (breaks[row] ?? Infinity) - starts[index]));
      return text === "" ? [] : [{ index, piece, text }];
    }),
  );
}

/** Where `nodes`, one text, wraps as it is laid out now: the places in it where a row begins, but the first. */
export function breaksOf(nodes: readonly Text[]): number[] {
  const breaks: number[] = [];
  const range = document.createRange();
  let before = 0;
  let row: DOMRect | null = null;
  for (const node of nodes) {
    const text = node.data;
    const boxOf = (at: number): DOMRect | null => {
      range.setStart(node, at);
      range.setEnd(node, at + 1);
      const box = range.getBoundingClientRect();
      return box.height > 0 ? box : null;
    };
    // The spaces a row ends with are its own.
    const letterFrom = (at: number) => {
      while (at < text.length && /\s/.test(text[at])) at++;
      return at;
    };
    const under = (at: number) => {
      const letter = letterFrom(at);
      const box = letter < text.length ? boxOf(letter) : null;
      return box !== null && row !== null && box.top >= row.top + row.height / 2;
    };
    const first = letterFrom(0);
    if (first < text.length) row ??= boxOf(first);
    const last = text.trimEnd().length - 1;
    for (let from = first; row !== null && from <= last && under(last); ) {
      let [on, off] = [from, last];
      if (under(from)) off = from;
      while (off - on > 1) {
        const middle = (on + off) >> 1;
        if (under(middle)) off = middle;
        else on = middle;
      }
      const begins = letterFrom(off);
      breaks.push(before + begins);
      row = boxOf(begins);
      from = begins;
    }
    before += text.length;
  }
  return breaks;
}
