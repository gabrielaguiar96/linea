// The YouTube mode's backdrop: the playing video's thumbnail, blurred and tinted, filling the area the
// video lives in (the pill bar, the video, the strip and the bands the 16:9 video leaves), BEHIND
// them all: the owner's decision of 2026-12-15, after the Task 9 captures ("fill the empty bands, as
// the cover did"). The old cover column was the cover itself under a wash; here it is the thumbnail,
// blurred, under the surface's tint.
//
// White text sits on it (the strip's title and channel, the pill bar's glyphs), so a black layer
// darkens it as much as that text needs for 4.5:1 on the thumbnail's brightest part, and never less
// than the old cover's wash.
import { type HSB, SURFACE_SATURATE_BOOST, brightnessScaled, hsbToRgb, saturate } from "../lib/coverTint";
import { COVER_SCRIMS } from "../lib/design";
import { type RGB, contrastRatio, relativeLuminance } from "../lib/lyricLens";

export const BACKDROP = {
  /** The blur over the thumbnail (CSS px). */
  blurPx: 36,
  /** The surface's tint over the blurred thumbnail: it carries the colour and still shows the picture. */
  tintOpacity: 0.4,
  /** The 16:9 picture is read on this grid: at the area's size, about one blur radius per cell. */
  cols: 16,
  rows: 9,
  /** The picture the page blurs: small, since the blur keeps nothing finer. */
  imageWidth: 64,
  imageHeight: 36,
  /** The strip's channel line (`PlayerStrip`): white at 0.72, the faintest white text on the backdrop. */
  detailOpacity: 0.72,
  contract: 4.5,
  maxDarken: 0.85,
  /** The cell the darkening is measured on: the bright end, not one stray pixel (as `lensTintAlpha`). */
  brightPercentile: 0.97,
} as const;

/** One cell of the thumbnail as it shows: under the tint at the lightest end of its gradient (the
 *  safe side). Channels are 0..1. */
export function backdropColor(cell: RGB, tint: HSB | null): RGB {
  if (tint === null) return cell;
  const top = hsbToRgb(brightnessScaled(saturate(tint, SURFACE_SATURATE_BOOST), 1.2));
  const k = BACKDROP.tintOpacity;
  const mix = (t: number, c: number) => k * (t / 255) + (1 - k) * c;
  return { r: mix(top.r, cell.r), g: mix(top.g, cell.g), b: mix(top.b, cell.b) };
}

const darkened = (c: RGB, alpha: number): RGB => ({ r: c.r * (1 - alpha), g: c.g * (1 - alpha), b: c.b * (1 - alpha) });
const whiteOver = (c: RGB, opacity: number): RGB => ({
  r: c.r + (1 - c.r) * opacity,
  g: c.g + (1 - c.g) * opacity,
  b: c.b + (1 - c.b) * opacity,
});

/** White text (the title) and white at 0.72 (the channel) both keep 4.5:1 on `bg`. */
export function whiteTextReadable(bg: RGB): boolean {
  const l = relativeLuminance(bg);
  return (
    contrastRatio(1, l) >= BACKDROP.contract &&
    contrastRatio(relativeLuminance(whiteOver(bg, BACKDROP.detailOpacity)), l) >= BACKDROP.contract
  );
}

/**
 * The black layer over the backdrop: the old cover's wash at least, and the least more (in steps of
 * 0.01, rounded up) that keeps white text readable on the thumbnail's bright end.
 */
export function backdropDarken(cells: RGB[], tint: HSB | null): number {
  const floor = COVER_SCRIMS.wash;
  if (cells.length === 0) return floor;
  const shown = cells.map((c) => backdropColor(c, tint)).sort((a, b) => relativeLuminance(a) - relativeLuminance(b));
  const bright = shown[Math.min(shown.length - 1, Math.floor(BACKDROP.brightPercentile * shown.length))];
  if (whiteTextReadable(darkened(bright, floor))) return floor;
  if (!whiteTextReadable(darkened(bright, BACKDROP.maxDarken))) return BACKDROP.maxDarken;
  let lo: number = floor;
  let hi: number = BACKDROP.maxDarken;
  while (hi - lo > 0.005) {
    const mid = (lo + hi) / 2;
    if (whiteTextReadable(darkened(bright, mid))) hi = mid;
    else lo = mid;
  }
  return Math.min(BACKDROP.maxDarken, Math.ceil(hi * 100) / 100);
}

/**
 * The thumbnail's 16:9 picture (YouTube's 4:3 thumbnails carry it between black bars, which a cover
 * fit of the tall area would show), as a small image for the page to blur, and its cells, 0..1.
 * `null` when any canvas step fails (the flat tint stays). The image must be readable (`waitUntilReadable`).
 */
export function readThumbnail(image: HTMLImageElement): { src: string; cells: RGB[] } | null {
  // Any canvas step can throw on an odd image (drawing, reading, encoding): the flat tint stays.
  try {
    const width = image.naturalWidth;
    const height = image.naturalHeight;
    if (width < 1 || height < 1) return null;
    const cropH = Math.min(height, (width * 9) / 16);
    const cropW = Math.min(width, (cropH * 16) / 9);
    const picture = document.createElement("canvas");
    picture.width = BACKDROP.imageWidth;
    picture.height = BACKDROP.imageHeight;
    const context = picture.getContext("2d");
    if (context === null) return null;
    context.imageSmoothingQuality = "high";
    context.drawImage(image, (width - cropW) / 2, (height - cropH) / 2, cropW, cropH, 0, 0, picture.width, picture.height);

    const grid = document.createElement("canvas");
    grid.width = BACKDROP.cols;
    grid.height = BACKDROP.rows;
    const gridContext = grid.getContext("2d", { willReadFrequently: true });
    if (gridContext === null) return null;
    gridContext.imageSmoothingQuality = "high";
    gridContext.drawImage(picture, 0, 0, grid.width, grid.height);
    const { data } = gridContext.getImageData(0, 0, grid.width, grid.height);
    const cells: RGB[] = [];
    for (let i = 0; i < data.length; i += 4) cells.push({ r: data[i] / 255, g: data[i + 1] / 255, b: data[i + 2] / 255 });
    return { src: picture.toDataURL("image/png"), cells };
  } catch {
    return null;
  }
}
