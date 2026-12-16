// The veil: the black the cover's backdrop needs on top of its own darkening so that white text keeps
// its floors (`VEIL_FLOORS`) on the lightest part of the cover, and the single reader of a cover's cells.

import { artworkDataUrl } from "./artwork";
import { type RGB, contrastRatio, over, relativeLuminance } from "./contrast";
import { waitUntilReadable } from "./coverTint";
import { BACKDROP, TOP_BAR, TOP_SCRIM, VEIL_FLOORS } from "./look";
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

/**
 * A cover's cells, 0..1: a 16×16 grid ("square") or a 16×9 grid of the 16:9 crop ("16:9"). `null` when
 * any canvas step fails. The image must be readable (`waitUntilReadable`).
 */
export function readCells(image: HTMLImageElement, aspect: "square" | "16:9"): RGB[] | null {
  try {
    const width = image.naturalWidth;
    const height = image.naturalHeight;
    if (width < 1 || height < 1) return null;
    const rows = aspect === "square" ? 16 : 9;
    const source = aspect === "square" ? { x: 0, y: 0, width, height } : crop16x9(width, height);
    const grid = document.createElement("canvas");
    grid.width = 16;
    grid.height = rows;
    const context = grid.getContext("2d", { willReadFrequently: true });
    if (context === null) return null;
    context.imageSmoothingQuality = "high";
    context.drawImage(image, source.x, source.y, source.width, source.height, 0, 0, grid.width, grid.height);
    const { data } = context.getImageData(0, 0, grid.width, grid.height);
    const cells: RGB[] = [];
    for (let i = 0; i < data.length; i += 4) cells.push({ r: data[i] / 255, g: data[i + 1] / 255, b: data[i + 2] / 255 });
    return cells;
  } catch {
    return null;
  }
}

/** Whether every floor holds over `cell` once the backdrop's brightness, its top veil and `extra` black are on it. */
function floorsHold(cell: RGB, extra: number): boolean {
  const lit: RGB = { r: cell.r * BACKDROP.brightness, g: cell.g * BACKDROP.brightness, b: cell.b * BACKDROP.brightness };
  const bg = over(BLACK, extra, over(BLACK, BACKDROP.veilTop, lit));
  const bgLuminance = relativeLuminance(bg);
  return VEIL_FLOORS.every(({ alpha, min }) => contrastRatio(relativeLuminance(over(WHITE, alpha, bg)), bgLuminance) >= min);
}

/**
 * The extra black, from 0 to `BACKDROP.maxExtra` in steps of 0.01: the least that makes every floor
 * hold over the brightest cell (the lightest is the one that decides). The model ignores `saturate`;
 * if a capture fails a light cover that the model passes, one margin is added to every floor, never a
 * fix per cover.
 */
export function veilFor(cells: RGB[]): number {
  const brightest = brightestOf(cells);
  if (brightest === null) return BACKDROP.maxExtra;
  if (!floorsHold(brightest, STEPS / 100)) return BACKDROP.maxExtra;
  // The ratio only grows with the black, so the least passing step is found by bisection.
  let lo = -1;
  let hi = STEPS;
  while (hi - lo > 1) {
    const mid = Math.floor((lo + hi) / 2);
    if (floorsHold(brightest, mid / 100)) hi = mid;
    else lo = mid;
  }
  return hi / 100;
}

/** Each cover's read, by aspect and `src`: the backdrop and the no-lyrics screen share one. Only the
 *  last few are kept (a cover's `src` is its whole `data:` URL), and a read that failed is forgotten, so
 *  the next ask tries again, as `artworkDataUrl` does. */
const reads = new Map<string, Promise<Stamp<RGB[]> | null>>();
const KEPT_READS = 8;

/**
 * The only reader of a cover's cells: loads it as the covers are loaded, reads it once readable and
 * stamps the cells with `src`. `null` when it cannot be read. A cover is read once, whoever asks (the
 * `Backdrop`, the no-lyrics screen's top scrim): no component opens a second canvas.
 */
export function coverCells(src: string, aspect: "square" | "16:9"): Promise<Stamp<RGB[]> | null> {
  const key = `${aspect}|${src}`;
  let read = reads.get(key);
  if (read === undefined) {
    read = readCover(src, aspect).then((cells) => {
      if (cells === null) reads.delete(key);
      return cells;
    });
    reads.set(key, read);
    for (const oldest of reads.keys()) {
      if (reads.size <= KEPT_READS) break;
      reads.delete(oldest);
    }
  }
  return read;
}

async function readCover(src: string, aspect: "square" | "16:9"): Promise<Stamp<RGB[]> | null> {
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
  const cells = readCells(image, aspect);
  return cells === null ? null : { key: src, value: cells };
}

/**
 * The veil the backdrop draws: the one read, only while it was read for this cover. With no cover,
 * a cover still loading or a veil read for another cover, the darkest (`BACKDROP.maxExtra`), which passes on any cover.
 */
export function veilShown(stamp: Stamp<number> | null, src: string | null): number {
  return stamped(stamp, src) ?? BACKDROP.maxExtra;
}

/** The brightest of `cells`, by relative luminance; `null` when there is none. */
function brightestOf(cells: RGB[]): RGB | null {
  let brightest: RGB | null = null;
  for (const cell of cells) if (brightest === null || relativeLuminance(cell) > relativeLuminance(brightest)) brightest = cell;
  return brightest;
}

/**
 * The black at the top of the no-lyrics screen's sharp cover (`TOP_SCRIM`), from the floor in steps of
 * 0.01: the least that keeps the top bar's icons (white `TOP_BAR.alpha`) at `TOP_SCRIM.min`:1 over the
 * brightest cell of the top `TOP_SCRIM.rows` rows of the cover's 16 × 16 grid, lifted `TOP_SCRIM.lift` of
 * the way to white (a sharp cover's pixel can be lighter than its cell). No blur and no dimming there. A
 * white cover needs 0.51; no cells at all (a cover not read yet) are taken as white.
 */
export function topScrimFor(cells: RGB[]): number {
  const brightest = over(WHITE, TOP_SCRIM.lift, brightestOf(cells.slice(0, TOP_SCRIM.rows * 16)) ?? WHITE);
  for (let step = Math.round(TOP_SCRIM.floor * 100); step < 100; step++) {
    const bg = over(BLACK, step / 100, brightest);
    const icon = over(WHITE, TOP_BAR.alpha, bg);
    if (contrastRatio(relativeLuminance(icon), relativeLuminance(bg)) >= TOP_SCRIM.min) return step / 100;
  }
  return 1;
}
