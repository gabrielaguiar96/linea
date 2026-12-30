// The cover already blurred: the picture `backdropFilter` would make the page draw anew at every frame that changes
// anything over it, made once for a cover and a window's size. Few pixels are enough of a picture this blurred: the page
// stretches them, and what is between two of them is a straight line either way.
import type { BackdropLook } from "./look";

/** A cover, read whole on a grid (`coverPicture`): RGBA, row by row, and the size of the image it is of. */
export type CoverPicture = { cols: number; rows: number; data: Uint8ClampedArray; width: number; height: number };
export type Blurred = { cols: number; rows: number; data: Uint8ClampedArray<ArrayBuffer> };

/** How many of its pixels are in the blur's own radius (its standard deviation): between two of them a straight line is
 *  under a quarter of a level away from the blur. */
const PER_SIGMA = 4;
const [LEAST, MOST] = [8, 384];
/** Past this many radiuses there is nothing left of the blur. */
const REACH = 4;

/** What of each cell of a picture gets to each place of what is drawn: for the place `to`, `weight[to * cells + one]` of the
 *  cells from `first[to]` up to `last[to]`. */
type Mix = { weight: Float32Array; first: Int32Array; last: Int32Array };

/** For each of the `out` places along a box `box` long, what of each of the `cells` of a picture `shown` long, centred in
 *  the box and cut by it, gets there: past the box there is nothing, as for the filter. */
function mix(cells: number, shown: number, box: number, out: number, blurPx: number): Mix {
  const cell = shown / cells;
  const from = (box - shown) / 2;
  // A cell is already the mean of its own square.
  const variance = Math.max(blurPx * blurPx - (cell * cell) / 12, (blurPx * blurPx) / 4);
  const scale = 1 / Math.sqrt(2 * Math.PI * variance);
  const [weight, first, last] = [new Float32Array(out * cells), new Int32Array(out), new Int32Array(out)];
  for (let to = 0; to < out; to++) {
    const at = ((to + 0.5) * box) / out;
    first[to] = Math.max(0, Math.floor((Math.max(0, at - REACH * blurPx) - from) / cell));
    last[to] = Math.min(cells, Math.ceil((Math.min(box, at + REACH * blurPx) - from) / cell));
    for (let one = first[to]; one < last[to]; one++) {
      const [start, end] = [Math.max(0, from + one * cell), Math.min(box, from + (one + 1) * cell)];
      const away = (start + end) / 2 - at;
      weight[to * cells + one] = Math.max(0, end - start) * scale * Math.exp(-(away * away) / (2 * variance));
    }
  }
  return { weight, first, last };
}

/**
 * `picture` as `backdropFilter(look)` draws it on an image `width` × `height` with `object-fit: cover`, before the look's
 * `scale`: blurred with nothing past the image's box, so that its edges let what is behind them through, then saturated
 * and darkened, in this order and each kept in range, as the filter's own steps.
 */
export function blurredCover(picture: CoverPicture, width: number, height: number, look: BackdropLook): Blurred {
  const fit = Math.max(width / picture.width, height / picture.height);
  const count = (length: number) => Math.min(MOST, Math.max(LEAST, Math.ceil((length * PER_SIGMA) / look.blurPx)));
  const [cols, rows] = [count(width), count(height)];
  const across = mix(picture.cols, picture.width * fit, width, cols, look.blurPx);
  const down = mix(picture.rows, picture.height * fit, height, rows, look.blurPx);
  // The colours times their alpha, for what is see-through to weigh nothing.
  const cells = new Float32Array(picture.data.length);
  for (let i = 0; i < cells.length; i += 4) {
    const alpha = picture.data[i + 3] / 255;
    for (let c = 0; c < 3; c++) cells[i + c] = picture.data[i + c] * alpha;
    cells[i + 3] = alpha;
  }
  // The rows first, only the ones that are seen; then the columns.
  const half = new Float32Array(cols * picture.rows * 4);
  for (let y = down.first[0]; y < down.last[rows - 1]; y++) {
    for (let x = 0; x < cols; x++) {
      let [r, g, b, a] = [0, 0, 0, 0];
      for (let from = across.first[x]; from < across.last[x]; from++) {
        const weight = across.weight[x * picture.cols + from];
        const cell = (y * picture.cols + from) * 4;
        r += cells[cell] * weight;
        g += cells[cell + 1] * weight;
        b += cells[cell + 2] * weight;
        a += cells[cell + 3] * weight;
      }
      half.set([r, g, b, a], (y * cols + x) * 4);
    }
  }
  const [line, s] = [cols * 4, look.saturate];
  const sum = new Float32Array(line);
  const data = new Uint8ClampedArray(rows * line);
  const inRange = (value: number) => Math.min(255, Math.max(0, value));
  for (let y = 0; y < rows; y++) {
    sum.fill(0);
    for (let from = down.first[y]; from < down.last[y]; from++) {
      const weight = down.weight[y * picture.rows + from];
      const at = from * line;
      for (let i = 0; i < line; i++) sum[i] += half[at + i] * weight;
    }
    for (let i = 0; i < line; i += 4) {
      const alpha = sum[i + 3];
      if (alpha <= 0) continue;
      const [r, g, b] = [sum[i] / alpha, sum[i + 1] / alpha, sum[i + 2] / alpha];
      const grey = (0.213 * r + 0.715 * g + 0.072 * b) * (1 - s);
      const to = y * line + i;
      data[to] = inRange(grey + r * s) * look.brightness;
      data[to + 1] = inRange(grey + g * s) * look.brightness;
      data[to + 2] = inRange(grey + b * s) * look.brightness;
      data[to + 3] = alpha * 255;
    }
  }
  return { cols, rows, data };
}

/** The ones made of each cover, by the size and the look, the least lately asked for first: a change of form and back makes none. */
const made = new WeakMap<CoverPicture, Map<string, Blurred>>();
const KEPT = 6;

/** `blurredCover`, made once for a cover and a size. `make` is that function (a test counts its calls). */
export function blurredOnce(picture: CoverPicture, width: number, height: number, look: BackdropLook, make: typeof blurredCover = blurredCover): Blurred {
  let own = made.get(picture);
  if (own === undefined) made.set(picture, (own = new Map()));
  const key = `${width}x${height} ${look.blurPx} ${look.saturate} ${look.brightness}`;
  const known = own.get(key) ?? make(picture, width, height, look);
  own.delete(key);
  own.set(key, known);
  if (own.size > KEPT) own.delete(own.keys().next().value!);
  return known;
}
