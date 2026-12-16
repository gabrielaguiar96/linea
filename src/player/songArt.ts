// A song's square art on a search card sits whole over a blurred, darkened copy of itself that fills
// the 16:9 plate (`SearchResultRow`). The copy is blurred here, on a canvas, and never by a CSS
// `filter`: the card is glass (`backdrop-filter`), and WebKitGTK's software path (Linux, Xvfb)
// paints a `filter` nested in a `backdrop-filter` as a transparent block at the window's top-left,
// measured over the ✕ in the real-YouTube captures and gone with the filter.

export const SONG_BACKDROP = {
  /** The copy is drawn this small: one cell is about the old CSS blur's 10 px over the 144 px plate. */
  cells: 12,
  /** Then drawn up to this size with smoothing, so the page's own upscale is soft, not blocky. */
  size: 48,
  /** The old `brightness(0.7)`: black over it at 0.3 gives the same 0.7 × each channel. */
  darken: 0.3,
} as const;

/** The blurred, darkened copy of `image` as a PNG `data:` URL, or `null` when a canvas step fails
 *  (the plate then shows its own fill behind the art). */
export function songBackdrop(image: HTMLImageElement): string | null {
  try {
    if (image.naturalWidth < 1 || image.naturalHeight < 1) return null;
    const small = document.createElement("canvas");
    small.width = SONG_BACKDROP.cells;
    small.height = SONG_BACKDROP.cells;
    const smallContext = small.getContext("2d");
    if (smallContext === null) return null;
    smallContext.imageSmoothingQuality = "high";
    smallContext.drawImage(image, 0, 0, small.width, small.height);

    const soft = document.createElement("canvas");
    soft.width = SONG_BACKDROP.size;
    soft.height = SONG_BACKDROP.size;
    const softContext = soft.getContext("2d");
    if (softContext === null) return null;
    softContext.imageSmoothingEnabled = true;
    softContext.imageSmoothingQuality = "high";
    softContext.drawImage(small, 0, 0, soft.width, soft.height);
    softContext.fillStyle = `rgba(0, 0, 0, ${SONG_BACKDROP.darken})`;
    softContext.fillRect(0, 0, soft.width, soft.height);
    return soft.toDataURL("image/png");
  } catch {
    return null;
  }
}

/** `songBackdrop` of a `data:` URL, once the image has decoded. */
export function songBackdropOf(dataUrl: string): Promise<string | null> {
  const image = new Image();
  image.src = dataUrl;
  return image.decode().then(
    () => songBackdrop(image),
    () => null,
  );
}
