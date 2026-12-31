// The veil: the black the cover's backdrop needs on top of its own darkening so that white text keeps
// its floors (the look's `floors`, and the queue's orange reason at the meta floor) on the lightest part of
// the cover, for either look (`BACKDROP`, blurred, and the column's `SHARP_BACKDROP`, which never needs any:
// `readsCover`), the cover's own colour the blurred look is tinted with (`coverTone`), and the single reader
// of a cover's cells.

import { artworkDataUrl } from "./artwork";
import type { CoverPicture } from "./blurred";
import { type RGB, contrastRatio, over, relativeLuminance } from "./contrast";
import { waitUntilReadable } from "./coverTint";
import {
  BACKDROP,
  BACKDROP_LOOKS,
  type BackdropLook,
  type BackdropLookName,
  NO_LYRICS,
  REASON_INK,
  TOP_BAR,
  TOP_SCRIM,
  lightestVeil,
} from "./look";
import { type Stamp, stamped } from "./stamp";

const WHITE: RGB = { r: 1, g: 1, b: 1 };
const BLACK: RGB = { r: 0, g: 0, b: 0 };
const STEPS = Math.round(BACKDROP.maxExtra * 100);

/**
 * The 16:9 picture inside an image (YouTube's 4:3 thumbnails carry it between black bars): the biggest
 * centred 16:9 rectangle, in the image's own pixels.
 */
export function crop16x9(width: number, height: number): { x: number; y: number; width: number; height: number } {
  const cropH = Math.min(height, (width * 9) / 16);
  const cropW = Math.min(width, (cropH * 16) / 9);
  return { x: (width - cropW) / 2, y: (height - cropH) / 2, width: cropW, height: cropH };
}

type Rect = { x: number; y: number; width: number; height: number };

/**
 * `source` (a rectangle of the image, in its own pixels) on a `cols` × `rows` grid, RGBA, row by row.
 * `null` when any canvas step fails. The image must be readable (`waitUntilReadable`).
 */
function readPixels(image: HTMLImageElement, source: Rect, cols: number, rows: number): Uint8ClampedArray | null {
  try {
    const grid = document.createElement("canvas");
    grid.width = cols;
    grid.height = rows;
    const context = grid.getContext("2d", { willReadFrequently: true });
    if (context === null) return null;
    context.imageSmoothingQuality = "high";
    context.drawImage(image, source.x, source.y, source.width, source.height, 0, 0, cols, rows);
    return context.getImageData(0, 0, cols, rows).data;
  } catch {
    return null;
  }
}

/** The same cells (`readPixels`) as colours, 0..1. */
function readGrid(image: HTMLImageElement, source: Rect, cols: number, rows: number): RGB[] | null {
  const data = readPixels(image, source, cols, rows);
  if (data === null) return null;
  const cells: RGB[] = [];
  for (let i = 0; i < data.length; i += 4) cells.push({ r: data[i] / 255, g: data[i + 1] / 255, b: data[i + 2] / 255 });
  return cells;
}

/**
 * A cover's cells, 0..1: a `cols` × `cols` grid ("square") or a `cols` × 9/16 of it grid of the 16:9 crop
 * ("16:9"). `null` when any canvas step fails. The image must be readable (`waitUntilReadable`).
 */
export function readCells(image: HTMLImageElement, aspect: "square" | "16:9", cols: number = BACKDROP.cols): RGB[] | null {
  const width = image.naturalWidth;
  const height = image.naturalHeight;
  if (width < 1 || height < 1) return null;
  const source = aspect === "square" ? { x: 0, y: 0, width, height } : crop16x9(width, height);
  return readGrid(image, source, cols, aspect === "square" ? cols : Math.round((cols * 9) / 16));
}

/**
 * The band behind the no-lyrics screen's top scrim, in the image's own pixels: the top `TOP_SCRIM.height`
 * of the `NO_LYRICS.cover` square the screen shows (`object-fit: cover`: the centred square).
 */
export function topBandRect(width: number, height: number): { x: number; y: number; width: number; height: number } {
  const side = Math.min(width, height);
  return { x: (width - side) / 2, y: (height - side) / 2, width: side, height: (side * TOP_SCRIM.height) / NO_LYRICS.cover };
}

/**
 * The top band's cells (`topBandRect`) on a fine grid, `cols` across: at one cell per device pixel, the
 * pixels the scrim and the top bar's icons are drawn over, grain and highlights included. `null` when it
 * cannot be read.
 */
export function readTopBand(image: HTMLImageElement, cols: number): RGB[] | null {
  if (image.naturalWidth < 1 || image.naturalHeight < 1) return null;
  const rows = Math.max(2, Math.round((cols * TOP_SCRIM.height) / NO_LYRICS.cover));
  return readGrid(image, topBandRect(image.naturalWidth, image.naturalHeight), cols, rows);
}

/**
 * What the veil holds over a look, as inks: white at each role's floor (`look.floors`), and the queue's
 * orange reason (`REASON_INK`), whole, at the meta floor's ratio.
 */
export function veilFloors(look: BackdropLook): { ink: RGB; alpha: number; min: number }[] {
  const reason: RGB = { r: REASON_INK.r / 255, g: REASON_INK.g / 255, b: REASON_INK.b / 255 };
  return [...Object.values(look.floors).map(({ alpha, min }) => ({ ink: WHITE, alpha, min })), { ink: reason, alpha: 1, min: look.floors.meta.min }];
}

const chroma = ({ r, g, b }: RGB): number => Math.max(r, g, b) - Math.min(r, g, b);

/** Under this mean chroma a cover has no colour of its own: the noise of a black-and-white picture, a speck of a logo. */
const TONE_MIN_CHROMA = 0.025;
/** Under this saturation (chroma over the brightest channel) the mean is a grey or a near-white. */
const TONE_MIN_SATURATION = 0.1;

/**
 * The cover's own colour: the mean of its cells, each weighed by its chroma (how far it is from grey), so
 * the white and grey parts do not wash it out and a nearly black one, whose hue is noise, hardly counts.
 * `null` for a cover with no colour (black and white, or nearly white): its backdrop stays neutral, never
 * a made-up colour.
 */
export function coverTone(cells: RGB[]): RGB | null {
  let total = 0;
  const sum: RGB = { r: 0, g: 0, b: 0 };
  for (const cell of cells) {
    const weight = chroma(cell);
    total += weight;
    sum.r += cell.r * weight;
    sum.g += cell.g * weight;
    sum.b += cell.b * weight;
  }
  if (cells.length === 0 || total / cells.length < TONE_MIN_CHROMA) return null;
  const tone: RGB = { r: sum.r / total, g: sum.g / total, b: sum.b / total };
  return chroma(tone) / Math.max(tone.r, tone.g, tone.b) < TONE_MIN_SATURATION ? null : tone;
}

/** The luma of the CSS blend modes (Compositing and Blending Level 1), which is not the WCAG luminance. */
const luma = ({ r, g, b }: RGB): number => 0.3 * r + 0.59 * g + 0.11 * b;

/**
 * `cell` under a layer of `tone` at `amount` in the `color` blend mode (`mix-blend-mode: color`), as the
 * browser draws it: the tone's hue and saturation at the cell's luma, brought back into range (`ClipColor`),
 * mixed over the cell. No tone: the cell.
 */
export function tinted(cell: RGB, tone: RGB | null, amount: number): RGB {
  if (tone === null || amount <= 0) return cell;
  const light = luma(cell);
  const shift = light - luma(tone);
  const moved: RGB = { r: tone.r + shift, g: tone.g + shift, b: tone.b + shift };
  const least = Math.min(moved.r, moved.g, moved.b);
  const most = Math.max(moved.r, moved.g, moved.b);
  // Toward the luma, by as much as brings the channel furthest out back to 0 or 1.
  let keep = 1;
  if (least < 0) keep = Math.min(keep, light / (light - least));
  if (most > 1) keep = Math.min(keep, (1 - light) / (most - light));
  const clip = (channel: number) => light + (channel - light) * keep;
  return over({ r: clip(moved.r), g: clip(moved.g), b: clip(moved.b) }, amount, cell);
}

/** A cell as the look draws it, before any black: darkened (`brightness`), then with the cover's colour over it (`tone`). */
function drawnCell(cell: RGB, tone: RGB | null, look: BackdropLook): RGB {
  return tinted({ r: cell.r * look.brightness, g: cell.g * look.brightness, b: cell.b * look.brightness }, tone, look.tone);
}

/**
 * Whether every floor holds over `drawn` (`drawnCell`) once the lightest black of the look's gradient
 * (`lightestVeil`: text may sit anywhere) and `extra` black are on it.
 */
function floorsHold(drawn: RGB, extra: number, look: BackdropLook): boolean {
  const bg = over(BLACK, extra, over(BLACK, lightestVeil(look), drawn));
  const bgLuminance = relativeLuminance(bg);
  return veilFloors(look).every(({ ink, alpha, min }) => contrastRatio(relativeLuminance(over(ink, alpha, bg)), bgLuminance) >= min);
}

/** The spread a cell already has, as a variance in cells²: each is the mean of its square of the cover (`drawImage`), a box one cell wide. */
const CELL_BOX_VARIANCE = 1 / 12;

/** The natural size of the image a grid was read from (`readCells`): what the backdrop draws, bars and all. */
export type Picture = { width: number; height: number };

/**
 * The Gaussian, in cells of the cover's grid, that takes the read cells to the picture the look draws, in
 * a `width` × `height` window. The backdrop draws the whole image (`picture`, a YouTube thumbnail's bars
 * included) to cover the window (`object-fit: cover`), scaled by the look's `scale`, which scales its
 * `blur()` too: on screen the blur is `blurPx × scale`. The grid covers the whole image ("square") or its
 * 16:9 crop (`crop16x9`), `cols` across, so a cell on screen is that part of the drawn picture over the
 * grid. A cell that is not square (an image read on a grid of another shape) counts by its longer side,
 * the least blur in cells: a bright spot the model blurs less never asks for less black than the screen
 * shows. Each cell is already the mean of its square (a box one cell wide, `CELL_BOX_VARIANCE`), so only
 * the rest of the blur is left to add. No size or no picture yet: 0, the raw grid. The blurred look's
 * 60 px (75 on screen) is 1.6 of its 16 cells of a square cover in a 380 × 600 window, 1.57 once the
 * cells' own box is taken off; 0.9 of a 16:9 thumbnail's at 960 × 600 (shown 1333 px wide), 0.85.
 */
export function blurInCells(width: number, height: number, picture: Picture | null, aspect: "square" | "16:9", look: BackdropLook = BACKDROP): number {
  if (width <= 0 || height <= 0 || picture === null || picture.width <= 0 || picture.height <= 0) return 0;
  const ratio = picture.width / picture.height;
  const shownWidth = Math.max(width, height * ratio) * look.scale;
  const shownHeight = shownWidth / ratio;
  const grid = aspect === "square" ? { x: 0, y: 0, width: picture.width, height: picture.height } : crop16x9(picture.width, picture.height);
  const rows = aspect === "square" ? look.cols : Math.round((look.cols * 9) / 16);
  const cell = Math.max((shownWidth * grid.width) / picture.width / look.cols, (shownHeight * grid.height) / picture.height / rows);
  const sigma = (look.blurPx * look.scale) / cell;
  return Math.sqrt(Math.max(0, sigma * sigma - CELL_BOX_VARIANCE));
}

/**
 * The cells as the backdrop draws them: blurred by a Gaussian of `sigma` cells, the edges held (the
 * picture runs past the window, the look's `scale`). A bright spot smaller than the blur never reaches the
 * screen at its own brightness, so the veil is measured on these, not on the raw grid. `cols` across.
 */
export function blurCells(cells: RGB[], cols: number, sigma: number): RGB[] {
  if (sigma <= 0 || cols < 1) return cells;
  const rows = Math.floor(cells.length / cols);
  const reach = Math.ceil(3 * sigma);
  const weights: number[] = [];
  for (let i = -reach; i <= reach; i++) weights.push(Math.exp(-(i * i) / (2 * sigma * sigma)));
  const total = weights.reduce((a, b) => a + b, 0);
  const pass = (source: RGB[], at: (line: number, step: number) => number, lines: number, steps: number): RGB[] => {
    const out: RGB[] = new Array(source.length);
    for (let line = 0; line < lines; line++) {
      for (let step = 0; step < steps; step++) {
        let r = 0;
        let g = 0;
        let b = 0;
        for (let i = -reach; i <= reach; i++) {
          const cell = source[at(line, Math.min(steps - 1, Math.max(0, step + i)))];
          const w = weights[i + reach];
          r += cell.r * w;
          g += cell.g * w;
          b += cell.b * w;
        }
        out[at(line, step)] = { r: r / total, g: g / total, b: b / total };
      }
    }
    return out;
  };
  const across = pass(cells.slice(0, rows * cols), (row, col) => row * cols + col, rows, cols);
  return pass(across, (col, row) => row * cols + col, cols, rows);
}

/**
 * The extra black, from 0 to `BACKDROP.maxExtra` in steps of 0.01: the least that makes every floor
 * hold over every cell, once the cells are blurred as the look draws them (`blurCells`, `sigma` cells over
 * the look's grid, `cols` across; 0, the raw grid), darkened and tinted with the cover's own colour
 * (`tone`: the whole cover's, `lookTone`; unless given, `coverTone` of these cells; the tint keeps the luma, not the luminance, so the brightest cell of the
 * cover is not always the brightest drawn), under the lightest black of the look's gradient. The model
 * ignores `saturate`; if a capture fails a
 * light cover that the model passes, one margin is added to every floor, never a fix per cover.
 */
export function veilFor(cells: RGB[], sigma = 0, look: BackdropLook = BACKDROP, tone: RGB | null = look.tone > 0 ? coverTone(cells) : null): number {
  if (cells.length === 0) return BACKDROP.maxExtra;
  // The ratio only grows with the black: each cell takes up where the ones before it left it.
  let step = 0;
  for (const cell of blurCells(cells, look.cols, sigma)) {
    const drawn = drawnCell(cell, tone, look);
    while (step < STEPS && !floorsHold(drawn, step / 100, look)) step++;
    if (step === STEPS) break;
  }
  return step / 100;
}

/** The cover reads, by what is read and `src`: the backdrop's cells (`coverCells`) and the no-lyrics
 *  screen's top scrim (`coverTopScrim`, only the number: never its fine grid). Only the last few are kept
 *  (a cover's `src` is its whole `data:` URL), and a read that failed is forgotten, so the next ask tries
 *  again, as `artworkDataUrl` does. */
const reads = new Map<string, Promise<unknown>>();
const KEPT_READS = 12;

function remembered<T>(key: string, read: () => Promise<T | null>): Promise<T | null> {
  let pending = reads.get(key) as Promise<T | null> | undefined;
  if (pending === undefined) {
    pending = read().then((value) => {
      if (value === null) reads.delete(key);
      return value;
    });
    reads.set(key, pending);
    for (const oldest of reads.keys()) {
      if (reads.size <= KEPT_READS) break;
      reads.delete(oldest);
    }
  }
  return pending;
}

/** The covers being loaded: the reads of one cover asked for together are of one image. */
const loading = new Map<string, Promise<HTMLImageElement | null>>();
function loadReadable(src: string): Promise<HTMLImageElement | null> {
  let pending = loading.get(src);
  if (pending === undefined) loading.set(src, (pending = loadAnew(src).finally(() => loading.delete(src))));
  return pending;
}

/** The cover at `src`, loaded as the covers are loaded and readable by a canvas; `null` when it cannot be. */
async function loadAnew(src: string): Promise<HTMLImageElement | null> {
  const dataUrl = await artworkDataUrl(src);
  if (dataUrl === null) return null;
  const image = new Image();
  const loaded = new Promise<boolean>((resolve) => {
    image.onload = () => resolve(true);
    image.onerror = () => resolve(false);
  });
  image.src = dataUrl;
  if (!(await loaded)) return null;
  await waitUntilReadable(image);
  return image;
}

/**
 * The only reader of a cover's cells: loads it as the covers are loaded, reads it once readable on a grid
 * `cols` across (`readCells`; the look's) and stamps the cells, with the image's natural size (`Picture`,
 * for the blur model), with `src`. `null` when it cannot be read.
 * A cover is read once per grid, whoever asks: no component opens a canvas of its own.
 */
export function coverCells(src: string, aspect: "square" | "16:9", cols: number = BACKDROP.cols): Promise<Stamp<{ cells: RGB[]; picture: Picture }> | null> {
  return remembered(`${aspect}${cols}|${src}`, async () => {
    const image = await loadReadable(src);
    const cells = image && readCells(image, aspect, cols);
    return image && cells ? { key: src, value: { cells, picture: { width: image.naturalWidth, height: image.naturalHeight } } } : null;
  });
}

/** The cells along the longer side of a cover read to be blurred (`blurredCover`): under the blur of a window 2000 px wide
 *  each is a third of its radius. */
const PICTURE_CELLS = 96;

/** The whole cover at `src` on a grid of its own shape, to be blurred (`blurredCover`); `null` when it cannot be read. */
export function coverPicture(src: string): Promise<CoverPicture | null> {
  return remembered(`picture|${src}`, async () => {
    const image = await loadReadable(src);
    if (image === null || image.naturalWidth < 1 || image.naturalHeight < 1) return null;
    const { naturalWidth: width, naturalHeight: height } = image;
    const cells = (side: number) => Math.max(1, Math.round((PICTURE_CELLS * side) / Math.max(width, height)));
    const [cols, rows] = [cells(width), cells(height)];
    const data = readPixels(image, { x: 0, y: 0, width, height }, cols, rows);
    return data && { cols, rows, data, width, height };
  });
}

/**
 * The no-lyrics screen's top scrim for the cover at `src` (`topScrimFor` over its top band, `readTopBand`
 * with `cols` across), stamped with `src`. Only the number is kept: the band at one cell per device pixel
 * is about 120 000 cells at a device pixel ratio of 2, read once and let go.
 */
export function coverTopScrim(src: string, cols: number): Promise<Stamp<number> | null> {
  return remembered(`top${cols}|${src}`, async () => {
    const image = await loadReadable(src);
    const cells = image && readTopBand(image, cols);
    return cells ? { key: src, value: topScrimFor(cells) } : null;
  });
}

/**
 * A cover's cells on the grid of each look that reads the cover (`readsCover`), 0..1 (`grids`; `null` for a
 * grid that could not be read, and for a look that never reads the cover), the picture they were read
 * from (`null` when none was), and the cover's own colour (`coverTone`; `null` with none). The colour is the
 * whole cover's, not that of the 16:9 middle the YouTube mode shows of a square one: a cover has the same
 * colour on every surface, the drawings' (the gears' paper is brown; their middle alone is red).
 */
export type LookCells = { grids: Record<BackdropLookName, RGB[] | null>; picture: Picture | null; tone: RGB | null };

/**
 * A cover's cells on the grid of every look that reads the cover, read when the cover loads (`coverCells`,
 * or `read` in a test) and stamped with `src`: a window that changes look (a resize across the column's
 * width) finds them already read, so its veil is the cover's own from the first frame, never the darkest
 * while a grid is read. The column's sharp look never reads the cover (its veil is 0 on any cover), so a
 * cover is read once, on the blurred look's 16 × 16 grid, whatever the window shows; for the YouTube mode
 * (16:9), once more, whole, for its colour (a thumbnail's black bars have none, so they weigh nothing).
 */
export async function lookCells(
  src: string,
  aspect: "square" | "16:9",
  read: typeof coverCells = coverCells,
): Promise<NonNullable<Stamp<LookCells>>> {
  const names = Object.keys(BACKDROP_LOOKS) as BackdropLookName[];
  const [whole, ...reads] = await Promise.all([
    aspect === "square" ? null : read(src, "square", BACKDROP.cols),
    ...names.map((name) => (BACKDROP_LOOKS[name].readsCover ? read(src, aspect, BACKDROP_LOOKS[name].cols) : null)),
  ]);
  const grids = {} as LookCells["grids"];
  names.forEach((name, index) => {
    grids[name] = reads[index]?.value.cells ?? null;
  });
  const picture = reads.find((one) => one)?.value.picture ?? null;
  const coloured = aspect === "square" ? grids.blurred : (whole?.value.cells ?? null);
  return { key: src, value: { grids, picture, tone: coloured && coverTone(coloured) } };
}

/** `lookVeil`'s answers per read grid, by look and σ in hundredths: a live resize asks again on every frame. */
const veils = new WeakMap<RGB[], Map<string, number>>();

/**
 * The veil the backdrop draws for `look`: none for a look that never reads the cover (`readsCover`: its
 * floors hold on any cover); else the one its own grid gives (`veilFor`, blurred by `sigma` cells as the look
 * draws it, to the hundredth: a resize that moves σ less asks for nothing), only while the cells were read
 * for this cover. With no cover, a cover still loading, cells read for another cover or a grid that could
 * not be read, the darkest (`BACKDROP.maxExtra`), which passes on any cover. `solve` is `veilFor` (a test
 * counts its calls).
 */
export function lookVeil(read: Stamp<LookCells>, src: string | null, look: BackdropLookName, sigma: number, solve: typeof veilFor = veilFor): number {
  if (!BACKDROP_LOOKS[look].readsCover) return 0;
  const own = stamped(read, src);
  const cells = own?.grids[look] ?? null;
  if (own === null || cells === null) return BACKDROP.maxExtra;
  const hundredths = Math.round(sigma * 100);
  let known = veils.get(cells);
  if (known === undefined) veils.set(cells, (known = new Map()));
  const key = `${look}|${hundredths}`;
  let veil = known.get(key);
  if (veil === undefined) known.set(key, (veil = solve(cells, hundredths / 100, BACKDROP_LOOKS[look], own.tone)));
  return veil;
}

/**
 * The colour the backdrop mixes over the cover for `look` (the cover's own, `LookCells.tone`), only while
 * the cells were read for this cover: `null` for a look with no colour (the column), a cover with none, one
 * still loading or one that could not be read.
 */
export function lookTone(read: Stamp<LookCells>, src: string | null, look: BackdropLookName): RGB | null {
  if (BACKDROP_LOOKS[look].tone <= 0) return null;
  return stamped(read, src)?.tone ?? null;
}

/** The brightest of `cells`, by relative luminance; `null` when there is none. */
function brightestOf(cells: RGB[]): RGB | null {
  let brightest: RGB | null = null;
  let most = -1;
  for (const cell of cells) {
    const luminance = relativeLuminance(cell);
    if (luminance > most) {
      most = luminance;
      brightest = cell;
    }
  }
  return brightest;
}

/**
 * The black at the top of the no-lyrics screen's sharp cover (`TOP_SCRIM`), from the floor in steps of
 * 0.01: the least that keeps the top bar's icons (white `TOP_BAR.alpha`) at `TOP_SCRIM.min`:1 over the
 * brightest cell under the bar. `cells` is the top band (`readTopBand`), row by row, on any grid: its top
 * `TOP_SCRIM.solid / TOP_SCRIM.height` is under the bar. No blur and no dimming there. A white cover needs
 * 0.51; no cells at all (a cover not read yet) are taken as white.
 */
export function topScrimFor(cells: RGB[]): number {
  const underBar = cells.slice(0, Math.ceil((cells.length * TOP_SCRIM.solid) / TOP_SCRIM.height));
  const brightest = brightestOf(underBar) ?? WHITE;
  for (let step = Math.round(TOP_SCRIM.floor * 100); step < 100; step++) {
    const bg = over(BLACK, step / 100, brightest);
    const icon = over(WHITE, TOP_BAR.alpha, bg);
    if (contrastRatio(relativeLuminance(icon), relativeLuminance(bg)) >= TOP_SCRIM.min) return step / 100;
  }
  return 1;
}
