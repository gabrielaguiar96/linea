// The lyrics on the clip in one column (approved on 2026-12-29): the line that is sung and the next one, at the foot of the
// video. The type is the strip's on the browser's video (`STRIP`): 700, in the middle, on balanced rows, as big as fits in
// two; without its card, which hid the clip.
export const CAPTION = {
  sizes: [28, 26, 24, 22],
  rows: 2,
  weight: 700,
  line: 1.2,
  nextPx: 17,
  nextWeight: 600,
  nextLine: 1.25,
  nextAlpha: 0.78,
  gap: 4,
  /** From the window's sides. */
  padX: 60,
  dot: 10,
  dotGap: 8,
  /** Behind the two lines alone: both in black, this much thicker, blurred by `soft` and at `dark`. */
  halo: 24,
  soft: 7,
  dark: 0.54,
  /** And tight around each stroke. */
  edge: "0 0 2px rgba(0,0,0,.8), 0 0 4px rgba(0,0,0,.7)",
  /** A word still to be sung: clearer than in the list, for what is behind it is the clip. */
  upcoming: 0.88,
} as const;
