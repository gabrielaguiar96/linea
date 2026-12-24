// The redesign's numbers, all in one place: the top bar, the bottom block, the lyrics' type and look,
// the pill, the lists, the search card and the backdrop. The screens read them from here; none
// writes its own.

/** The top bar's icons' white. */
const TOP_BAR_ALPHA = 0.75;

/** The top bar: a 48 px strip of 30 px buttons with 16 px stroke icons. */
export const TOP_BAR = {
  height: 48,
  button: 30,
  icon: 16,
  stroke: 1.6,
  padX: 10,
  /**
   * Between two buttons of a group: none, so they sit 30 px apart centre to centre, as drawn in every top
   * bar (lote 1, frames 1 and 2: ✕ – 28.8, ≡ ▭ ⌕ 29.7 to 30.8; lote 2, frames 5 and 6: ♫ ≡ ⌕ 30).
   */
  gap: 0,
  /** "Leave the YouTube mode" stands apart from the tabs: 52 px centre to centre to the first, as drawn (50 to 53). */
  leaveGap: 22,
  alpha: TOP_BAR_ALPHA,
  color: `rgba(255,255,255,${TOP_BAR_ALPHA})`,
  /** A button under the pointer, and the open panel's (on `activeFill`): full white. */
  activeColor: "#fff",
  activeFill: "rgba(255,255,255,0.16)",
  activeRadius: 7,
} as const;

/**
 * The block at the bottom of the window: the track line, the progress and the transport. The track line
 * is the title and the artist at the margin, with no thumbnail: the column's background is the cover
 * itself (owner, 2026-12-17), and nothing behind the block but that background's gradient.
 */
export const BOTTOM_BLOCK = {
  marginX: 20,
  marginBottom: 18,
  titlePx: 14,
  titleWeight: 650,
  artistPx: 13,
  artistAlpha: 0.62,
  /** The track line's height (the thumbnail's 40 before 2026-12-17): the block keeps its 117. */
  row: 40,
  rowGap: 12,
  /**
   * The progress to its times: 9 px from the bar to the digits, as the drawings (8.6 in the column, 9.9
   * in the no-lyrics screen). The transport's row gives the 3 px back (32, its buttons' least height), so
   * the block keeps its 117 and the pause sits as low as drawn (its middle 34 px above the window's bottom).
   */
  timeGap: 7,
  timeRow: 13,
  transportGap: 9,
  transportRow: 32,
} as const;

/**
 * The YouTube strip's alert (the player failed, or the current item cannot play) in the channel's place:
 * white, in the title's weight, at 14.6 px, as drawn (lote 2, frame 9, right: the headline 173 drawing px
 * wide at 1.62 px each, 280 px, where 13 px set it at 250).
 */
export const STRIP_ALERT = { px: 14.6, weight: 650 } as const;

/** The block's height: the track row, the gap, the progress and its times, the gap and the transport. */
export function bottomBlockHeight(): number {
  const b = BOTTOM_BLOCK;
  return b.row + b.rowGap + b.timeGap + PROGRESS.height + b.timeRow + b.transportGap + b.transportRow;
}

/**
 * The column's own block, as the approved column draws it (`coluna-capa-nitida.png`: `.meta`, `.bar`,
 * `.times`): the title 15 px bold and the artist 15 px at white 65%, on 1.35 lines with no gap between them
 * (the block's 40 px row), and the progress with its track at white 25%, its played part white and its
 * times 11 px at 65%. Its rows and gaps are `BOTTOM_BLOCK`'s, which put each where the sheet does. The
 * YouTube strip, side by side and the no-lyrics screen keep `BOTTOM_BLOCK`'s type and `PROGRESS`'s look,
 * as their frames draw them.
 */
export const COLUMN_BLOCK = {
  titlePx: 15,
  titleWeight: 700,
  artistPx: 15,
  artistAlpha: 0.65,
  lineHeight: 1.35,
  progress: { track: "rgba(255,255,255,0.25)", fill: "#fff", timePx: 11, timeAlpha: 0.65 },
} as const;

/** Side by side: the sharp cover, and the title and artist under it (the progress and the transport are the block's own). */
export const WIDE_COVER = {
  radius: 10,
  shadow: "0 12px 40px rgba(0,0,0,0.45)",
  titlePx: 17,
  artistPx: 15,
  /** The artist's white, as the bottom block's. */
  artistAlpha: BOTTOM_BLOCK.artistAlpha,
  artistGap: 2,
  /** The title's and the artist's line box. */
  lineHeight: 1.25,
  progressGap: BOTTOM_BLOCK.rowGap,
} as const;

/** A progress's colours and its times' type: `PROGRESS`'s, or the column's (`COLUMN_BLOCK.progress`). */
export type ProgressLook = { readonly track: string; readonly fill: string; readonly timePx: number; readonly timeAlpha: number };

export const PROGRESS = {
  height: 4,
  track: "rgba(255,255,255,0.22)",
  fill: "rgba(255,255,255,0.85)",
  timePx: 10.5,
  timeAlpha: 0.62,
  hit: 16,
} as const;

/**
 * The glyphs' sizes and the gap between buttons, in px, by where the transport is. Measured on the drawings
 * by summed coverage: the column's skips are 25.7 × 15 and its pause 23.9 tall (lote 1, frame 1), the
 * YouTube row's pause about 22 (lote 2, frame 5), the bar's about 17.7 (lote 1, frame 3). The bar keeps
 * its small skips: the drawing has none there, and every pixel they take cuts the line shorter.
 */
export const TRANSPORT = {
  regular: { play: 30, skip: 30, gap: 32 },
  compact: { play: 28, skip: 26, gap: 26 },
  bar: { play: 22, skip: 16, gap: 14 },
} as const;

export const LYRICS = {
  weight: 750,
  tracking: "-0.01em",
  lineHeight: 1.18,
  gapEm: 0.55,
  minPx: 24,
  maxPx: 40,
  /**
   * The column's lines and pill start this much inside the bottom block's edge (lote 1, frame 1: the
   * lyrics' ink at ~30 px, the block's at 20). At each line's own start, so a right-to-left line is
   * indented from the right.
   */
  columnIndent: 10,
  /**
   * The column's lyrics, over the nearly sharp cover (`SHARP_BACKDROP`), carry a soft shadow on every
   * line (coluna-capa-nitida.png), whole: a line recedes by its text's colour, never by an opacity that
   * would fade the shadow with it (`LyricLines`).
   */
  columnShadow: "0 1px 10px rgba(0,0,0,0.45)",
  /** Lyrics without timing, at this share of the size (lote 2, frame 8: "Everything falls into place" on one row). */
  unsyncedScale: 0.85,
  /**
   * Lyrics without timing start this much under the pill's band (`SYNC_PILL_BAND`), pill or none: lote 2,
   * frame 8 puts the first line's caps 40 px under the pill's baseline, 18 more than the band leaves. The
   * band itself stays where timed lyrics have it, so the lines never move when the pill comes or goes.
   */
  unsyncedLead: 18,
  /**
   * The lyrics' inset from the sides of the YouTube mode's panel (the pill lines up with it): with the
   * video's 16 px band, the lyrics' box starts 32 px from the video and their ink 33, as drawn (lote 2,
   * frame 5: 33.5).
   */
  youtubePadX: 16,
  /**
   * The size at a width: `px` when the measure is `width`. `youtubeBeside` is the drawing's 28 px at 960 × 480
   * (lote 3, A), whose panel is 346 wide; `youtubeStack`, in a window with the controls stacked, its 28 px in
   * the 320 px panel of 960 × 600 and 37 in the 432 of 1440 × 900 (lote 3, B).
   */
  refs: {
    column: { width: 380, px: 30 },
    wide: { width: 820, px: 32 },
    youtubeBeside: { width: 346, px: 28 },
    youtubeStack: { width: 324, px: 28 },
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
 * The least alpha of a role that recedes (`inactive`), on every backdrop: the distant line's 0.28 (side by
 * side and the YouTube mode, `LINE_LADDERS.blurred`), and what a played queue row's disabled control
 * keeps once the row is dimmed (`QueueRow`). The auxiliary line is no longer held at it: it has its own
 * floor, derived from its line's (`auxLook`).
 */
export const INACTIVE_FLOOR = 0.28;

/** The roles text and icons are measured in (`data-contrast`): each has a floor per backdrop (`BackdropLook.floors`). */
export type ContrastRole = "current" | "meta" | "control" | "inactive";

/** White at `alpha` keeps `min`:1 over the backdrop. The ratio grows with the alpha, so the least alpha of a role guarantees its greater ones. */
export type Floor = { readonly alpha: number; readonly min: number };
export type RoleFloors = { readonly [role in ContrastRole]: Floor };

/**
 * The floors on the blurred backdrop (`BACKDROP`: side by side, the YouTube mode, the bar, the no-lyrics
 * screen): WCAG's 4.5:1 for the current line, 3:1 for what informs and what is pressed, and 1.6:1 for what
 * recedes, held at its least alpha (`INACTIVE_FLOOR`): the drawings' lightest backdrop (#696969) keeps it at 1.79:1.
 */
export const BLURRED_FLOORS = {
  current: { alpha: 1, min: 4.5 },
  meta: { alpha: 0.6, min: 3 },
  control: { alpha: 0.6, min: 3 },
  inactive: { alpha: INACTIVE_FLOOR, min: 1.6 },
} as const satisfies RoleFloors;

/**
 * The floors on the column's nearly sharp cover (`SHARP_BACKDROP`), taken from the approved column
 * (`coluna-capa-nitida.png`) and not from the blurred look's: what each floor's alpha keeps over the sheet's
 * brightest backdrop, rounded down. That backdrop is the moon of its dark half, a white cell at the look's
 * brightness (0.58) under the gradient's lightest black (0.2): grey 0.464 (117 of 255 on the sheet, by the
 * top lines). There white keeps 4.52:1, white 0.6 keeps 2.71:1 and white 0.28 1.66:1; the sheet's own
 * inactive lines (white 0.45) keep 2.18:1. No cover is brighter than white, so no cover needs more black
 * in the column than the sheet's two covers: none (`veilFor`).
 */
export const SHEET_FLOORS = {
  current: { alpha: 1, min: 4.5 },
  meta: { alpha: 0.6, min: 2.7 },
  control: { alpha: 0.6, min: 2.7 },
  inactive: { alpha: INACTIVE_FLOOR, min: 1.65 },
} as const satisfies RoleFloors;

/**
 * Meta text in a colour of its own: the queue's reason an item does not play (`QueueRow`). The orange of
 * before (#f0a35b, hue 29°, saturation 83%) at 78% lightness, the darkest of that family that keeps every
 * floor white at the floor's alpha keeps: the meta floor bare (#f0a35b fell to 2.17:1 over the column's
 * brightest backdrop; this one keeps 2.87:1), and a lit row's (`LitRole`) over the row's highlight. The
 * veil holds it as it holds the white floors (`veil.ts`).
 */
export const REASON_INK = { r: 246, g: 197, b: 152 } as const;
export const REASON_COLOR = `rgb(${REASON_INK.r}, ${REASON_INK.g}, ${REASON_INK.b})`;

/**
 * The role of text in a lit row (the current queue item, a row under the pointer), measured over the row's
 * highlight (`LIST.highlight`): its floor is derived from the role's own, as the drawings set it: the
 * floor's ink over the highlight laid on the brightest grey where the role's floor holds (the gallery's
 * `roleMin`). So a lit row keeps the drawn inks (its detail 0.62, its controls 0.6) and asks the veil for
 * nothing: the highlight is part of the drawing.
 */
export type LitRole = `lit-${"meta" | "control" | "inactive"}`;

export const LIST = {
  highlight: "rgba(255,255,255,0.10)",
  /** The highlight's white (`highlight`), which a lit row's floors are derived over (`LitRole`). */
  highlightAlpha: 0.1,
  radius: 10,
  sectionPx: 11,
  /** A queue section's heading: its 15 px line, 12 px above it and 4 below (`QueuePanel`, `QUEUE_HEADING`). */
  sectionLine: 15,
  sectionPadTop: 12,
  sectionPadBottom: 4,
  sectionWeight: 700,
  sectionTracking: "0.06em",
  sectionAlpha: 0.6,
  controlAlpha: 0.6,
  disabledAlpha: 0.3,
  playedAlpha: 0.6,
  titlePx: 14,
  /**
   * A row's title, on one line cut with "…" (`fitText`), in a 17 px line box; the detail's line box puts its
   * baseline 16 px under the title's, as drawn in both lists (lote 2, frames 6 and 7: 12 drawing px).
   */
  titleLine: 17,
  /** The queue's detail ("Artist · 3:47"): 13 px, as drawn (frame 6), on a 16 px line box. */
  detailPx: 13,
  detailLine: 16,
  detailAlpha: 0.62,
  /** The soft edge of a list at an end with rows past it (`listFade`): a row never ends in a hard cut. */
  fadePx: 24,
  /**
   * A row's padding above and below its 72 px thumbnail, in both lists, the rows abutting: 88 px a row and
   * 16 between thumbnails, as drawn (lote 2, frames 6 and 7: 12 drawing px); the lit row's highlight is
   * 8 px around its thumbnail, as the drawn "Now playing" row's.
   */
  rowPadY: 8,
  /** A thumbnail's corners, in both lists (lote 2, frames 6 and 7: 3 drawing px). */
  thumbRadius: 4,
  /** The side of a queue row's ↑ ↓ ✕ button. */
  controlBox: 24,
} as const;

/**
 * A disabled control's white in a row dimmed whole to `rowAlpha` (a played queue row): `LIST.disabledAlpha`,
 * raised so that once the row has multiplied it, it is never under the inactive floor (`INACTIVE_FLOOR`).
 */
export function disabledInk(rowAlpha: number): number {
  return Math.max(LIST.disabledAlpha, INACTIVE_FLOOR / rowAlpha);
}

export const SEARCH = {
  field: 36,
  /** The field's inset from the panel's sides, as drawn (lote 2, frame 7: 16.2 px each side of the column). */
  fieldInsetX: 16,
  fieldRadius: 10,
  fieldFill: "rgba(255,255,255,0.12)",
  /**
   * A result's detail ("Música · Josh Woodward · 3:47"): 12 px, smaller than the queue's, as drawn (frame 7:
   * "Josh Woodward" 90.6 px wide against the queue's 97.3), on a 17 px line box (its baseline 16 under the title's).
   */
  detailPx: 12,
  detailLine: 17,
  add: 28,
  addFill: "rgba(255,255,255,0.14)",
  /**
   * The ＋ sits as drawn, centred on the row at its right, in a row at least this wide: there the text beside
   * it (the row less its 10 px sides, the 128 px thumbnail, the 12 px gap, the ＋ and its 8 px) is 178 px or
   * more, the drawn detail's width ("Música · Josh Woodward · 3:47", frame 7), so the detail shows whole
   * beside it. In a narrower row (the column's 356 px; the panel beside the video, under 398 px; the 320 px
   * windows) the ＋ moves onto the title's row and the detail takes the text's whole width under it: with
   * the 128 px thumbnail (YouTube's rule) there is no room for both, and the detail keeps the channel's name.
   */
  addBesideMin: 374,
  /**
   * In a narrower row the ＋ sits on the title's line, which keeps its 17 px (the baselines 16 apart, as
   * drawn): the 28 px ＋ would hang 5.5 px below it, behind the top of the detail's text box (its 12 px
   * type's content area starts 1.25 px into its 17 px line), where a long detail runs under the ＋. Lifted
   * this much, the circle ends 0.25 px above that box: nothing of it is ever behind the detail's text.
   */
  addLift: 4.5,
  /** How long the ＋ shows ✓ once the result is in the queue: the one feedback of adding, in both windows. */
  addedMs: 1500,
} as const;

/**
 * How a backdrop draws the cover: its `filter` (blur, saturation, brightness), enlarged by `scale` past
 * the window's edges, under a black gradient (`veil`: [where, 0..1 down the window; alpha] stops, top to
 * bottom). The veil that `veilFor` completes is measured on a `cols`-across grid of the cover: fine
 * enough that a cell is no coarser than the blur draws the cover.
 */
export type BackdropLook = {
  readonly blurPx: number;
  readonly saturate: number;
  readonly brightness: number;
  readonly scale: number;
  readonly cols: number;
  readonly veil: readonly (readonly [number, number])[];
  /**
   * How much of the cover's own colour (`coverTone`) is mixed over the darkened cover, as a layer in the
   * `color` blend mode (which keeps the luma): the cover's grey and white parts take it instead of staying
   * grey. 0: none.
   */
  readonly tone: number;
  /** What the veil guarantees over this backdrop, and what the gallery measures it by (`data-floors`). */
  readonly floors: RoleFloors;
  /**
   * Whether the veil reads the cover for this look. `false` where every floor holds over the brightest a
   * cover can be (white) with no black past the gradient: `veilFor` then gives 0 on any cover, so the
   * cover is never read for it (`veil.test.ts` proves it over the colour cube).
   */
  readonly readsCover: boolean;
};

/**
 * The cover's backdrop on every surface but the column (side by side, the YouTube mode, the bar, the
 * no-lyrics screen): blurred, saturated and darkened, with half of the cover's own colour over it (owner's
 * drawings, 2026-12-23: a white or grey part of the cover showed as a grey fog), under a veil from 10% at
 * the top to 30% at the bottom. Under 60 px of blur a 16 × 16 grid is enough.
 */
export const BACKDROP = {
  blurPx: 60,
  saturate: 1.6,
  brightness: 0.4,
  tone: 0.5,
  scale: 1.25,
  cols: 16,
  veil: [
    [0, 0.1],
    [1, 0.3],
  ],
  floors: BLURRED_FLOORS,
  readsCover: true,
  /** The most extra black any cover gets (`veilFor`), and the one a cover not read yet shows. */
  maxExtra: 0.6,
  fallback: "#14141a",
} as const satisfies BackdropLook & { maxExtra: number; fallback: string };

/**
 * The column's backdrop (owner, 2026-12-17; `docs/specs/assets/2026-12-16-redesenho/coluna-capa-nitida.png`):
 * the cover itself, nearly sharp and darkened, with no saturation (on a sharp cover it would look garish),
 * enlarged to 640 px for the 600 px reference window so the blur never shows a soft edge, under a black
 * gradient that strengthens toward the bottom block. Its floors (`SHEET_FLOORS`) hold over a white cover
 * with no extra black, so no cover needs any and the cover is never read for it (`readsCover`). `cols` is
 * the grid a read would need (under 2.5 px of blur a cell is 5 px of the reference's 640, so a bright spot
 * the blur still shows is not averaged away), should the floors ever ask for more.
 */
export const SHARP_BACKDROP = {
  blurPx: 2.5,
  saturate: 1,
  brightness: 0.58,
  tone: 0,
  scale: 640 / 600,
  cols: 128,
  veil: [
    [0, 0.25],
    [0.2, 0.2],
    [0.55, 0.35],
    [0.76, 0.75],
    [1, 0.88],
  ],
  floors: SHEET_FLOORS,
  readsCover: false,
} as const satisfies BackdropLook;

/** The backdrops by name: `Backdrop`'s `look`. */
export const BACKDROP_LOOKS = { blurred: BACKDROP, sharp: SHARP_BACKDROP } as const satisfies Record<string, BackdropLook>;
export type BackdropLookName = keyof typeof BACKDROP_LOOKS;

/** The lightest black of a look's gradient: the floors are held over it, wherever the text sits. */
export function lightestVeil(look: BackdropLook): number {
  return Math.min(...look.veil.map(([, alpha]) => alpha));
}

/** A look's gradient, as CSS. */
export function veilGradient(look: BackdropLook): string {
  const stops = look.veil.map(([at, alpha]) => `rgba(0,0,0,${alpha}) ${Math.round(at * 1000) / 10}%`);
  return `linear-gradient(to bottom, ${stops.join(", ")})`;
}

/** A look's `filter` on the cover. */
export function backdropFilter(look: BackdropLook): string {
  return `blur(${look.blurPx}px) saturate(${look.saturate}) brightness(${look.brightness})`;
}

/**
 * The backdrop a playing window wears: the column the sharp cover, side by side the blurred one (it shows
 * its own sharp cover, and a sharp background behind it would repeat the art). `shown` is the layout drawn
 * (`null` while the window is not measured yet): until then the window wears the layout it asked for, so
 * a wide window never shows the sharp cover for a frame. A wide window too short for the cover draws the
 * column, and wears the column's.
 */
export function playingBackdrop(layout: "column" | "wide", shown: "column" | "wide" | null): BackdropLookName {
  return (shown ?? layout) === "column" ? "sharp" : "blurred";
}

/**
 * A backdrop's looks while it switches: the look asked for (`shown`, drawn whole once no fade runs), the
 * fade running (`fade`: `top` drawn over `bottom`, which is whole under it, its opacity going from `from`
 * to `to` over `ms`; `null` with none) and whether the next change may fade (`armed`).
 */
export type LookFade = { bottom: BackdropLookName; top: BackdropLookName; from: number; to: number; ms: number };
export type LookSwitch = { shown: BackdropLookName; fade: LookFade | null; armed: boolean };

/**
 * The backdrop asked for `next` with a fade of `ms` (0 while the window is not measured). A change fades
 * only once a look was shown with the fade on, so the look the window first settles on (its first
 * measure) never fades in, and never with `prefers-reduced-motion` (`reduced`). The new look fades in over
 * the old one, which stays whole under it until the fade ends. A change back while a fade runs (a resize
 * across the switch and back) reverses that fade from the mix on screen (`opacity`, the top layer's now):
 * the top layer goes back toward 1 or 0 over what is left of `ms`, so the window never snaps to either
 * look and fades again.
 */
export function switchLook(at: LookSwitch, next: BackdropLookName, ms: number, reduced: boolean, opacity = 0): LookSwitch {
  const armed = ms > 0;
  if (next === at.shown) return at.armed === armed ? at : { ...at, armed };
  if (!(at.armed && armed && !reduced)) return { shown: next, fade: null, armed };
  const running = at.fade;
  if (running === null || (next !== running.top && next !== running.bottom)) {
    return { shown: next, fade: { bottom: at.shown, top: next, from: 0, to: 1, ms }, armed };
  }
  const from = Math.min(1, Math.max(0, opacity));
  const to = next === running.top ? 1 : 0;
  const left = Math.round(ms * Math.abs(to - from));
  return { shown: next, fade: left > 0 ? { ...running, from, to, ms: left } : null, armed };
}

/**
 * The black at the top of the no-lyrics screen's sharp cover, under the top bar: solid for the bar's
 * 48 px, then fading to nothing at 96 px. Its alpha is `topScrimFor`'s: the least that keeps the bar's
 * icons (white `TOP_BAR.alpha`) at `min`:1 over the brightest pixel under the bar, read on a fine grid
 * (`coverTopScrim`, one cell per device pixel: a sharp cover's grain is lighter than any coarse cell), and
 * never below `floor` (the design's gradient).
 */
export const TOP_SCRIM = { solid: TOP_BAR.height, height: 96, floor: 0.3, min: 3 } as const;

/**
 * An action's ink while it runs (a retry under way): dimmed and locked, never hidden (it then measures as
 * `inactive`). Every state message's button and the no-lyrics screen's pill share it.
 */
export const BUSY_ACTION_ALPHA = 0.5;

/**
 * A state in place of the lyrics or of a panel's list (`StateMessage`): its ring, the room under the ring
 * (with the column's 8 px between items), its title and where the group's middle sits, as a share of the
 * height it is shown in.
 * - `lyric`, in the lyrics' place, as drawn (lote 2, "procurando", measured at the frame's 2.12 scale): a 31 px
 *   ring, "Procurando a letra…" at 23 px (223 px wide, as drawn) with its caps 25 px under the ring, and the
 *   group above the rectangle's middle, at 41% of it.
 * - `panel`, in a list's place (the YouTube mode's lyrics, the search, the queue): 22 px ring, 15 px title,
 *   centred.
 */
export const STATE_MESSAGE = {
  lyric: { spinner: 31, spinnerBelow: 11, titlePx: 23, titleWeight: 650, middle: 0.41 },
  panel: { spinner: 22, spinnerBelow: 6, titlePx: 15, titleWeight: 600, middle: 0.5 },
} as const;

/** The no-lyrics screen (spec 5.2, item 6): the sharp cover on top, then the track and its state. */
export const NO_LYRICS = {
  cover: 320,
  coverGap: 14,
  titlePx: 16,
  titleRow: 20,
  artistGap: 2,
  artistPx: 14,
  artistRow: 18,
  statusGap: 6,
  statusPx: 12,
  statusRow: 16,
  statusAlpha: 0.6,
  retryGap: 10,
  retry: 32,
  /**
   * The room between the state line and the progress, as drawn (lote 1, frame 4: "Sem letra" to the
   * progress ~21 px of ink); the window's spare height goes under the transport, as drawn (51.5 px from
   * the bottom at 320 × 528).
   */
  progressGap: 17.5,
  /** The same with the artist and "No lyrics" on one line (`lote3-outras-telas.png`, 320 × 488). */
  lineProgressGap: 12,
  /** The least that room gives way to: the retry pill's case fills 320 × 528 with it. */
  progressGapMin: 7,
  /** The pill's ink while its retry runs (`BUSY_ACTION_ALPHA`). */
  retryBusyAlpha: BUSY_ACTION_ALPHA,
  emptyNote: 96,
} as const;

/** A cover that is not there (no cover, nothing playing): white 8% with the note in white 50%. */
export const EMPTY_COVER = { fill: "rgba(255,255,255,0.08)", note: "rgba(255,255,255,0.5)", strokePx: 3 } as const;

/** The idle window's body: the drawing's (lote 1, frame 4), sampled at (28, 28, 34) everywhere the glow does not reach. */
const IDLE_BASE = "#1b1c26";

/**
 * Nothing playing (spec 10.2, `lote3-outras-telas.png`): the note, the two lines and the YouTube pill, in
 * 320 × 300. The background is the drawing's glow (measured on it): the brand's blue, deepened, brightest
 * 64 px from the left on the top edge, falling off evenly to the body by 275 px across and 232 px down. In
 * pixels, so an open panel's taller window keeps it where it is.
 */
export const IDLE = {
  background: `radial-gradient(275px 232px at 64px 0, #334598, ${IDLE_BASE}) ${IDLE_BASE}`,
  /** Below the top bar, before the note. */
  top: 14,
  /** The Portuguese sentence breaks before "e a letra", as drawn: "… player e" is 267 px. */
  sideX: 28,
  /** The note, an outline with no box round it, and the white of its strokes. */
  note: 44,
  noteStroke: 3,
  noteAlpha: 0.5,
  noteGap: 13,
  titlePx: 20,
  titleWeight: 700,
  detailGap: 10,
  detailPx: 14,
  detailAlpha: 0.6,
  /** The pill under the text; 48 px stay under it at 320 × 300, as drawn. */
  buttonGap: 20,
  button: 40,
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

export type LineLook = { opacity: number; role: "current" | "inactive" | "meta"; blurPx: number };

/**
 * The lines' alphas by their distance from the current one, per backdrop: `above` and `below`, nearest
 * first, the last one repeating; `blurBelowPx`, the blur of every line from the second below on.
 * - `blurred` (side by side and the YouTube mode), as drawn (lote 1, frame 2; lote 2, frames 5 and 8): the
 *   previous at 0.3, the next at 0.4, the distant at 0.28; the lines two or more below blurred by 1.2 px,
 *   the lines above sharp.
 * - `sharp` (the column), as the approved column (`coluna-capa-nitida.png`): the two lines before the
 *   current and the one after at 0.45, all sharp; the farther ones fade from there by the blurred ladder's
 *   ratios (0.45 × 0.28 / 0.3 = 0.42 above, 0.45 × 0.28 / 0.4 = 0.315 below).
 */
export const LINE_LADDERS = {
  blurred: { above: [0.3, 0.28], below: [0.4, 0.28], blurBelowPx: 1.2 },
  sharp: { above: [0.45, 0.45, 0.42], below: [0.45, 0.315], blurBelowPx: 0 },
} as const satisfies Record<BackdropLookName, { above: readonly number[]; below: readonly number[]; blurBelowPx: number }>;

/**
 * A line's look by its distance from the current one, on the backdrop it is drawn over (`LINE_LADDERS`).
 * Without timing there is no current line: 0.85, `meta`, sharp. Before the first line the current is −1,
 * so the first line is the "next".
 */
export function lineLook(index: number, currentIndex: number | null, synced: boolean, backdrop: BackdropLookName = "blurred"): LineLook {
  if (!synced) return { opacity: 0.85, role: "meta", blurPx: 0 };
  const distance = index - (currentIndex ?? -1);
  if (distance === 0) return { opacity: 1, role: "current", blurPx: 0 };
  const ladder = LINE_LADDERS[backdrop];
  const steps = distance < 0 ? ladder.above : ladder.below;
  const opacity = steps[Math.min(Math.abs(distance), steps.length) - 1];
  return { opacity, role: "inactive", blurPx: distance >= 2 ? ladder.blurBelowPx : 0 };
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

/** The role an auxiliary line is measured in: its line's, at three quarters (`auxLook`). */
export type AuxRole = `aux-${LineLook["role"]}`;

/**
 * The auxiliary line of a line: smaller, lighter and at three quarters of its line's opacity, whatever
 * that is. It is measured in its own role (`aux-<its line's role>`), whose floor is its line's at three
 * quarters of the alpha (the gallery's `roleMin`): it holds wherever its line's floor holds, so it never
 * asks the veil for more black.
 */
export function auxLook(line: LineLook): { opacity: number; sizeRatio: number; weight: number; role: AuxRole } {
  return { opacity: line.opacity * AUX.opacityRatio, sizeRatio: AUX.sizeRatio, weight: AUX.weight, role: `aux-${line.role}` };
}

/**
 * The soft edge of the lyrics' scroller, where a line is cut. A fade is as long as the room allows, never
 * more: 2 line boxes at most (the column's look), 20% of the scroller's height at most, and short of
 * the lines that must stay whole around the current one (the previous and the next, at their own
 * `lineLook`), with the current line's worst case of two rows. Never below the lesser of 10% of the
 * height and half a line box. A row across an edge melts in when the fade's clear zone covers what shows
 * of it; where the room is too short for that, `cutLines` hides its line, so no row is ever cut hard.
 *
 * Its shape is the alpha along the fade: fully clear for the first `clear` of it, then rising as
 * `t^power` (0.6 and cubic: a row cut by the edge shows no sliver, however short the fade). One shape for
 * every layout; the scroller exposes it (`data-fade-clear`, `data-fade-power`) for the gallery.
 */
export const FADE = {
  lines: 2,
  capShare: 0.2,
  floorShare: 0.1,
  floorLines: 0.5,
  margin: 4,
  shape: { clear: 0.6, power: 3 },
} as const;

export type FadeShape = { clear: number; power: number };

/**
 * The top and bottom fade lengths, in px, for a scroller `height` tall with the current line at `anchor`
 * of it, and the shape.
 */
export function lyricFade(fontPx: number, height: number, anchor: number): { top: number; bottom: number } & FadeShape {
  const lineBox = fontPx * LYRICS.lineHeight;
  const gap = fontPx * LYRICS.gapEm;
  const whole = 2 * lineBox + gap;
  const wanted = (room: number) => Math.min(FADE.lines * lineBox, FADE.capShare * height, room - FADE.margin);
  const floor = Math.min(FADE.floorShare * height, FADE.floorLines * lineBox);
  const edge = (room: number) => Math.round(Math.max(floor, wanted(room)));
  return { top: edge(anchor * height - whole), bottom: edge((1 - anchor) * height - whole), ...FADE.shape };
}

/** A fade's two lengths and its shape; `end` is the bottom's own shape where it has one (`openBottom`). */
export type EdgeFade = { top: number; bottom: number; end?: FadeShape } & FadeShape;

/** `openBottom`'s ramp, in line boxes. */
const OPEN_RAMP_LINES = 1.75;

/**
 * The bottom fade where the lyrics run on to the end of their area (side by side and the YouTube mode, spec
 * 10.1: "a letra usa a altura toda"; the column has its own bottom, `columnBottom`). `FADE.shape` alone keeps
 * a whole line box undrawn in case a row crosses the edge, so a row that fits right above the edge vanished
 * and left its room empty (60 px at 960 × 480, `lote3-youtube.png` draws it melting there). Here only what
 * crosses is undrawn: `crossing` px of a row inside the scroller (0: none), then an even ramp of
 * `OPEN_RAMP_LINES`, never longer than the default `fade`, which stops short of the next line. A row that
 * shows more than that fade keeps the default (`cutLines` then hides its line).
 *
 * `under` is what the current line leaves between its foot and the scroller's end while the lyrics follow it
 * (`Infinity`: no line to keep whole). The fade never reaches over it: a current line so long that it fills the
 * area shows whole to the end, and nothing melts.
 */
export function openBottom(crossing: number, open: number, lineBox: number, under = Infinity): { bottom: number; end: FadeShape } {
  const fade = Math.min(open, Math.max(0, Math.floor(under)));
  const clear = crossing > 0 ? crossing + CUT_MARGIN + 0.5 : 0;
  if (clear >= fade) return { bottom: fade, end: FADE.shape };
  const bottom = Math.round(Math.min(fade, clear + OPEN_RAMP_LINES * lineBox));
  return { bottom, end: { clear: Math.min(1, clear / bottom), power: 1 } };
}

/**
 * How much of a line across an edge must stay inside the fade's fully clear zone, in px: the gallery
 * (`hardCuts`) reads text rects, which overhang the layout by up to a pixel, with half a pixel to spare.
 */
export const CUT_MARGIN = 1.5;

/**
 * Below this share of its ink (the mask's alpha at its most visible point) a lyric line cannot be read: a
 * tenth of the previous line's 0.3 is 0.03 of white. Its aux rows, nearer the middle and so more visible,
 * would read alone under nothing (`cutLines` hides the unit).
 */
export const FADED_OUT = 0.1;

/**
 * The lines a fade cannot soften, by index. Each line is its rows of text (`lines[i]`, in the scroller's
 * own coordinates, as `view`): a row across an edge of the scroller that shows past the fade's fully clear
 * zone would be cut hard where the scroller ends, and its line is hidden whole. Only the row across the
 * edge counts: a wrapped line whose other row sits in the ramp stays when the crossing row shows only
 * inside the clear zone (the gallery's `hardCuts` judges the same row). A short scroller has room for no
 * fade long enough to melt a row (`youtube-min`: 10 px against a line box of 28), so its neighbours go and
 * the current line stays alone; a roomy one hides nothing. The current line is never hidden. `fade` is the
 * one drawn: 0 at an end with nothing past it.
 *
 * A line and its auxiliary rows (`aux: true`: the romanization and the translation under it) are one
 * unit: an aux row never shows under a line that does not. When the line's own text is faded out (the
 * mask shows less than `FADED_OUT` of its ink anywhere on it, or it is off the scroller), the line goes
 * whole, aux and all, even if its aux rows reach past the clear zone.
 */
export function cutLines(
  lines: { top: number; height: number; aux?: boolean }[][],
  view: { top: number; height: number },
  fade: EdgeFade,
  current: number | null,
): number[] {
  const top = view.top;
  const bottom = view.top + view.height;
  const foot = fade.end ?? fade;
  const out: number[] = [];
  lines.forEach((rows, index) => {
    if (index === current) return;
    const cut = rows.some((row) => {
      const end = row.top + row.height;
      const acrossTop = row.top < top - 0.5 && end > top + 0.5 && end - top > fade.top * fade.clear - CUT_MARGIN;
      const acrossBottom = row.top < bottom - 0.5 && end > bottom + 0.5 && bottom - row.top > fade.bottom * foot.clear - CUT_MARGIN;
      return acrossTop || acrossBottom;
    });
    const own = rows.filter((row) => !row.aux);
    // The most of its ink the mask shows: at its end nearest the middle, since the fade only rises inward.
    const shown = (row: { top: number; height: number }) => {
      const end = row.top + row.height;
      if (end <= top || row.top >= bottom) return 0;
      return Math.min(fadeAlpha(Math.min(end, bottom) - top, fade.top, fade), fadeAlpha(bottom - Math.max(row.top, top), fade.bottom, foot));
    };
    const ownFaded = own.length > 0 && rows.some((row) => row.aux) && own.every((row) => shown(row) < FADED_OUT);
    if (cut || ownFaded) out.push(index);
  });
  return out;
}

/**
 * How far into the bottom fade's ramp the column's next line may end: the foot of its last row's line box,
 * under its ink (the reference's two-row next line ends 1.8 px into the ramp, its ink 7 px above that).
 */
export const NEXT_SLACK = 2;

/**
 * The column's bottom (spec 5.1 and 5.2(1)): the lines before, the current one and the next one, then air
 * down to the bottom block, as `coluna-capa-nitida.png` draws it. Everything below the current line shows
 * whole or not at all. `lines[i]` are a line's rows (its own, and its aux rows, `aux: true`, in order), in
 * the scroller's coordinates, as `view`; `fade` is the default bottom fade (`lyricFade`); `next` is the
 * next line's index.
 * - The next line is never in the fade: the fade is shortened so its ramp starts where the next line's text
 *   ends (within `NEXT_SLACK`) and, in order, each of its aux rows that ends above the scroller's end; the
 *   aux rows past it are hidden (`aux`: how many it keeps), never melted. So a tall current line (one that
 *   wraps, or carries aux rows) takes the air above the block first.
 * - A line after the next one that reaches into the fade is hidden whole (`hidden`): the reference's line
 *   after the next starts in the fade, so the column shows four lines.
 * - A next line whose text cannot end above the scroller's end (a current line so tall that the next one
 *   crosses it) is hidden whole, with every line after it, under the default fade.
 * `null` when there is no next line or its top is above the view (a hand scroll): the default rules hold.
 */
export function columnBottom(
  lines: { top: number; height: number; aux?: boolean }[][],
  view: { top: number; height: number },
  fade: number,
  next: number,
): { bottom: number; aux: number; hidden: number[] } | null {
  const rows = lines[next];
  const own = rows?.filter((row) => !row.aux) ?? [];
  if (own.length === 0 || Math.min(...own.map((row) => row.top)) < view.top - 0.5) return null;
  const end = view.top + view.height;
  const bottomOf = (row: { top: number; height: number }) => row.top + row.height;
  const after = (from: number, start: number) =>
    lines.flatMap((line, index) => (index >= from && line.some((row) => row.top < end && bottomOf(row) > start + 0.5) ? [index] : []));
  const textEnd = Math.max(...own.map(bottomOf));
  if (textEnd - NEXT_SLACK > end) return { bottom: fade, aux: 0, hidden: after(next, -Infinity) };
  let kept = textEnd;
  let aux = 0;
  for (const row of rows.filter((one) => one.aux)) {
    if (bottomOf(row) - NEXT_SLACK > end) break;
    kept = Math.max(kept, bottomOf(row));
    aux += 1;
  }
  const bottom = Math.max(0, Math.min(fade, Math.round(end - kept + NEXT_SLACK)));
  return { bottom, aux, hidden: after(next + 1, end - bottom) };
}

/**
 * The line above the current one, at the top (spec 5.1): the mirror of `columnBottom`, on every surface with
 * timed lyrics while the follow leads (the owner's, 2026-12-17: beside the video a wrapped line above
 * vanished whole, its first row across the scroller's top, and the lyrics looked dropped). `rows` are its own
 * rows and its aux rows (`aux: true`, under them), in the scroller's coordinates, as `view`; `fade` is the
 * default top fade (`lyricFade`).
 * - Its rows that start above the scroller's top are hidden whole, never cut by the edge nor melted by the
 *   fade; the rows from the first one that starts inside show. So a line above that wraps shows its last
 *   rows, as many as fit between the top of the lyrics' area and the current line. Its aux rows are its last
 *   rows: with its own text all above the top, the aux rows that fit show alone (the owner's rule has no
 *   exception, so the unit of `cutLines`, which hides aux rows under a text the fade melts, gives way to it
 *   here: the text is not melted but clipped). `cut` is where the rows kept start (a row of wrapped text
 *   cannot be hidden alone: the caller clips the line there); `null` when nothing of it is above the
 *   scroller.
 * - The top fade is shortened, when needed, to end where the first row kept starts (within `NEXT_SLACK`):
 *   it softens only what is above, never the line above, which keeps its ladder's alpha (`lineLook`).
 * - `"gone"` when no row of it starts inside the scroller (no room above the current line): the line goes
 *   whole, under the default fade.
 */
export function lineAbove(
  rows: { top: number; height: number; aux?: boolean }[],
  view: { top: number; height: number },
  fade: number,
): { top: number; cut: number | null } | "gone" {
  const first = rows.findIndex((row) => row.top >= view.top - 0.5);
  if (first < 0) return "gone";
  const kept = rows[first].top;
  return { top: Math.max(0, Math.min(fade, Math.floor(kept - view.top + NEXT_SLACK))), cut: first > 0 ? kept : null };
}

/**
 * `lineAbove` for more than one line above the current one (side by side and the YouTube mode; spec 10.1:
 * at least two lines before the current one where they fit). `lines[0]` is the line right above, `lines[1]`
 * the one before it…
 * The nearest line's rule is `lineAbove`'s; each farther one that fits whole (every row of it starts inside
 * the scroller, and none of a nearer one is clipped) pushes the fade up to where it starts, so it shows
 * at its ladder's alpha instead of melting. `whole` is how many show: the caller hides the ones before them,
 * so no wrapped line leaves half a word melting under the pill.
 */
export function linesAbove(
  lines: { top: number; height: number; aux?: boolean }[][],
  view: { top: number; height: number },
  fade: number,
): { top: number; cut: number | null; whole: number } | "gone" {
  const nearest = lineAbove(lines[0], view, fade);
  if (nearest === "gone") return nearest;
  if (nearest.cut !== null) return { ...nearest, whole: 1 };
  let top = nearest.top;
  let whole = 1;
  for (const rows of lines.slice(1)) {
    const kept = lineAbove(rows, view, top);
    if (kept === "gone" || kept.cut !== null) break;
    top = kept.top;
    whole += 1;
  }
  return { top, cut: null, whole };
}

/** The mask's stops along a fade: the share of its length and the alpha there (the gradient is linear between them). */
export function fadeStops({ clear, power }: FadeShape): [number, number][] {
  const out: [number, number][] = [
    [0, 0],
    [clear, 0],
  ];
  for (let k = 1; k <= 4; k++) out.push([clear + ((1 - clear) * k) / 4, (k / 4) ** power]);
  return out;
}

/** The mask's alpha at `distance` px from an edge whose fade is `fade` px long. */
export function fadeAlpha(distance: number, fade: number, shape: FadeShape): number {
  if (fade <= 0 || distance >= fade) return 1;
  const at = Math.max(0, distance) / fade;
  const stops = fadeStops(shape);
  for (let i = 1; i < stops.length; i++) {
    const [x0, a0] = stops[i - 1];
    const [x1, a1] = stops[i];
    if (at <= x1) return x1 === x0 ? a1 : a0 + ((a1 - a0) * (at - x0)) / (x1 - x0);
  }
  return 1;
}

/** The scroller's `mask-image`: the two fades along the edges, opaque between them; `end` is the bottom's shape, the top's unless given. */
export function fadeMask(top: number, bottom: number, shape: FadeShape, end: FadeShape = shape): string {
  const stop = ([share, alpha]: readonly [number, number], length: number, from: "top" | "bottom") => {
    const at = `${Math.round(share * length * 100) / 100}px`;
    return `rgba(0, 0, 0, ${Math.round(alpha * 1000) / 1000}) ${from === "top" ? at : `calc(100% - ${at})`}`;
  };
  if (top <= 0 && bottom <= 0) return "linear-gradient(to bottom, #000, #000)";
  const up = top > 0 ? fadeStops(shape).map((s) => stop(s, top, "top")) : [];
  const down = bottom > 0 ? fadeStops(end).reverse().map((s) => stop(s, bottom, "bottom")) : [];
  return `linear-gradient(to bottom, ${[...up, ...down].join(", ")})`;
}
