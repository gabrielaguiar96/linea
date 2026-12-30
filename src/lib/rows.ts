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

/**
 * How much of the room beside a row is on its left, on the way between two forms: none for a row that starts at the left and
 * all for one that starts at the right, half once in the middle (`centre`), and none in the bar, whose line is on the left in
 * any script. The rows and the bar's line over the current one go by it, or they would part.
 */
export function rowShare(centre: number, bar: number, fromRight: boolean): number {
  return fromRight ? (1 - bar) * (1 - centre / 2) : centre / 2;
}

/**
 * Where the rows are on the way between two forms: the share of the room beside a row that is on its left, for one that starts
 * at the left and for one that starts at the right (`rowShare`), how wide the text is (px), how much is seen of the rows
 * that the bar has no place for, and how much wider than laid out the one that turns into the bar's line is drawn. Each row
 * wears it by itself: a custom property over the lyrics would be worked out again, and kept by WebKit, for everything in them
 * at every frame.
 */
export type RowsWay = { readonly left: number; readonly right: number; readonly measure: number; readonly rest: number; readonly stretch: number };

/** A row's `transform` there: it is laid out at its start, so what its start already leaves on its left is taken off.
 *  `turns`: into the bar's line. */
export function rowShift(way: RowsWay, fromRight: boolean, turns = false): string {
  return `translateX(calc(${fromRight ? way.right - 1 : way.left} * (${way.measure}px - 100%)))${turns ? ` scaleX(${way.stretch})` : ""}`;
}

/** Nothing to see of it: spaces, and the marks that only say how to read (right to left, as Arabic and Hebrew lyrics have), which have no box. */
const UNSEEN = /^[\s\p{Cf}]*$/u;
const LETTERS = new Intl.Segmenter(undefined, { granularity: "grapheme" });

/** Where `nodes`, one text, wraps as it is laid out now: the places in it where a row begins, but the first. By whole letters,
 *  as read (an emoji is several units of the string); the spaces a row ends with are its own. */
export function breaksOf(nodes: readonly Text[]): number[] {
  const breaks: number[] = [];
  const range = document.createRange();
  let before = 0;
  let row: DOMRect | null = null;
  for (const node of nodes) {
    const letters = Array.from(LETTERS.segment(node.data)).filter(({ segment }) => !UNSEEN.test(segment));
    const boxOf = ({ index, segment }: { index: number; segment: string }): DOMRect | null => {
      range.setStart(node, index);
      range.setEnd(node, index + segment.length);
      const box = range.getBoundingClientRect();
      return box.height > 0 ? box : null;
    };
    const under = (at: number) => {
      const box = boxOf(letters[at]);
      return box !== null && row !== null && box.top >= row.top + row.height / 2;
    };
    const last = letters.length - 1;
    if (last >= 0) row ??= boxOf(letters[0]);
    for (let from = 0; row !== null && from <= last && under(last); ) {
      let [on, off] = [from, last];
      if (under(from)) off = from;
      while (off - on > 1) {
        const middle = (on + off) >> 1;
        if (under(middle)) off = middle;
        else on = middle;
      }
      breaks.push(before + letters[off].index);
      row = boxOf(letters[off]);
      from = off;
    }
    before += node.data.length;
  }
  return breaks;
}
