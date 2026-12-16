// The redesign's numbers, all in one place: the top bar, the bottom block, the lyrics' type and look,
// the pill, the lists, the search card and the backdrop. The screens read them from here; none
// writes its own.

/** The top bar: a 48 px strip of 30 px buttons with 16 px stroke icons. */
export const TOP_BAR = {
  height: 48,
  button: 30,
  icon: 16,
  stroke: 1.6,
  padX: 10,
  gap: 4,
  color: "rgba(255,255,255,0.75)",
  /** A button under the pointer, and the open panel's (on `activeFill`): full white. */
  activeColor: "#fff",
  activeFill: "rgba(255,255,255,0.16)",
  activeRadius: 7,
} as const;

/** The block at the bottom of the window: the track line, the progress and the transport. */
export const BOTTOM_BLOCK = {
  marginX: 20,
  marginBottom: 18,
  thumb: 40,
  thumbRadius: 6,
  titlePx: 14,
  titleWeight: 650,
  artistPx: 13,
  artistAlpha: 0.62,
  scrim: 190,
  /** The scrim's darkness at the window's bottom edge: black at this alpha, from clear at its top. */
  scrimAlpha: 0.42,
  row: 40,
  rowGap: 12,
  timeGap: 4,
  timeRow: 13,
  transportGap: 8,
  transportRow: 36,
} as const;

/** The block's height: the track row, the gap, the progress and its times, the gap and the transport. */
export function bottomBlockHeight(): number {
  const b = BOTTOM_BLOCK;
  return b.row + b.rowGap + b.timeGap + PROGRESS.height + b.timeRow + b.transportGap + b.transportRow;
}

/** Side by side: the sharp cover, and the title and artist under it (the progress and the transport are the block's own). */
export const WIDE_COVER = {
  radius: 10,
  shadow: "0 12px 40px rgba(0,0,0,0.45)",
  titlePx: 17,
  artistPx: 15,
  /** The artist's white, as the bottom block's. */
  artistAlpha: BOTTOM_BLOCK.artistAlpha,
  artistGap: 2,
  progressGap: BOTTOM_BLOCK.rowGap,
} as const;

export const PROGRESS = {
  height: 4,
  track: "rgba(255,255,255,0.22)",
  fill: "rgba(255,255,255,0.85)",
  timePx: 10.5,
  timeAlpha: 0.62,
  hit: 16,
} as const;

/** The glyphs' sizes and the gap between buttons, in px, by where the transport is. */
export const TRANSPORT = {
  regular: { play: 30, skip: 22, gap: 32 },
  compact: { play: 24, skip: 18, gap: 24 },
  bar: { play: 20, skip: 16, gap: 14 },
} as const;

export const LYRICS = {
  weight: 750,
  tracking: "-0.01em",
  lineHeight: 1.18,
  gapEm: 0.55,
  minPx: 24,
  maxPx: 40,
  distantBlurPx: 1.2,
  /** The size at a width: `px` when the measure is `width`. */
  refs: {
    column: { width: 380, px: 30 },
    wide: { width: 820, px: 32 },
    youtubeBeside: { width: 396, px: 28 },
    youtubeBelow: { width: 520, px: 24 },
  },
} as const;

/** The auxiliary line (the translation or the romanization) under a lyric line. */
export const AUX = { sizeRatio: 0.72, weight: 500, opacityRatio: 0.75 } as const;

/**
 * The sync pill. Its text is `meta` (0.9 white): the 55% white of before does not pass 3:1 on a light cover.
 */
export const PILL = {
  height: 26,
  top: 8,
  fill: "rgba(255,255,255,0.14)",
  text: "rgba(255,255,255,0.9)",
  textPx: 12,
  weight: 550,
} as const;

/**
 * What the veil guarantees, one floor per role: white at `alpha` over the backdrop keeps `min`:1.
 * The ratio grows with the alpha, so guaranteeing the least alpha of a role guarantees all its greater
 * ones. 0.21 is the least alpha of the auxiliary line (0.28 × 0.75), which measures as `inactive`.
 */
export const VEIL_FLOORS = [
  { alpha: 1, min: 4.5 },
  { alpha: 0.45, min: 3 },
  { alpha: 0.21, min: 1.6 },
] as const;

export const LIST = {
  highlight: "rgba(255,255,255,0.10)",
  radius: 10,
  sectionPx: 11,
  sectionWeight: 700,
  sectionTracking: "0.06em",
  sectionAlpha: 0.5,
  controlAlpha: 0.55,
  disabledAlpha: 0.3,
  playedAlpha: 0.6,
  titlePx: 14,
  detailPx: 13,
  detailAlpha: 0.62,
} as const;

export const SEARCH = {
  field: 36,
  fieldRadius: 10,
  fieldFill: "rgba(255,255,255,0.12)",
  add: 28,
  addFill: "rgba(255,255,255,0.14)",
} as const;

/** The cover's backdrop: blurred, saturated and darkened, under the veil that `veilFor` completes. */
export const BACKDROP = {
  blurPx: 60,
  saturate: 1.6,
  brightness: 0.58,
  scale: 1.25,
  veilTop: 0.1,
  veilBottom: 0.3,
  maxExtra: 0.6,
  fallback: "#14141a",
} as const;

/** The cross-fade between two screens' looks, in ms. */
export const SWITCH_MS = 180;

export type LyricKind = keyof typeof LYRICS.refs;

/**
 * The lyric's font size. `width` is the reference's own measure: the **window's** width in the column,
 * side by side and the YouTube below; the **panel's** width in the YouTube beside. Never the lyrics
 * rectangle's width (side by side, 368 would give the floor of 24). The scale multiplies after the cap.
 */
export function lyricFontPx(kind: LyricKind, width: number, scale = 1): number {
  const ref = LYRICS.refs[kind];
  const px = (ref.px * width) / ref.width;
  return Math.min(Math.max(px, LYRICS.minPx), LYRICS.maxPx) * scale;
}

export type LineLook = { opacity: number; blurPx: number; role: "current" | "inactive" | "meta" };

/**
 * A line's look by its distance from the current one: the current at 1, the previous at 0.3, the next
 * at 0.4 and the distant at 0.28 and blurred. Without timing there is no current line: 0.85, `meta`.
 * Before the first line the current is −1, so the first line is the "next".
 */
export function lineLook(index: number, currentIndex: number | null, synced: boolean): LineLook {
  if (!synced) return { opacity: 0.85, blurPx: 0, role: "meta" };
  const distance = index - (currentIndex ?? -1);
  if (distance === 0) return { opacity: 1, blurPx: 0, role: "current" };
  if (distance === -1) return { opacity: 0.3, blurPx: 0, role: "inactive" };
  if (distance === 1) return { opacity: 0.4, blurPx: 0, role: "inactive" };
  return { opacity: 0.28, blurPx: LYRICS.distantBlurPx, role: "inactive" };
}

/**
 * The role a lyric line is measured in (`data-contrast` on the line), by what it holds. A plain line is
 * one box in its look's role. A karaoke line carries no mark: its words do (`wordMark`). An instrumental
 * row is dots, drawn shapes with no text, so it carries no mark either.
 */
export function lineMark(role: LineLook["role"], kind: "text" | "words" | "instrumental"): LineLook["role"] | null {
  return kind === "text" ? role : null;
}

/**
 * The role a karaoke word is measured in: on the current line the sung and active words are its white
 * (`current`) and the unsung, white at 0.62, informative text (`meta`, at least 3:1); off it every word
 * has the line's role. The tones are `WORD_TONE_COLORS`'s.
 */
export function wordMark(role: LineLook["role"], tone: "active" | "upcoming"): LineLook["role"] {
  return tone === "upcoming" ? "meta" : role;
}

/** The auxiliary line of a line: smaller, lighter and at three quarters of its line's opacity. */
export function auxLook(line: LineLook): { opacity: number; sizeRatio: number; weight: number } {
  return { opacity: line.opacity * AUX.opacityRatio, sizeRatio: AUX.sizeRatio, weight: AUX.weight };
}
