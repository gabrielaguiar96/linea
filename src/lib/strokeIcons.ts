// Stroke icons of the redesign's top bar, drawn by hand in a 16 px box: the stroke is `TOP_BAR.stroke`
// wide with `stroke-linecap: round` and `stroke-linejoin: round`, no fill (`fill: none`). The size on
// screen comes from CSS. The generated, filled glyphs stay in `icons.ts`.

/** All of them in the viewBox "0 0 16 16". */
export const STROKE_VIEWBOX = "0 0 16 16";

export const STROKE_ICONS: Record<"close" | "minimize" | "dock" | "search" | "lyrics" | "queue" | "leave" | "expand" | "note" | "home" | "previousPage" | "nextPage", string> = {
  close: "M3.5 3.5L12.5 12.5M12.5 3.5L3.5 12.5",
  minimize: "M3.5 8H12.5",
  // Shrink to the bar: a window of two panes, as drawn where the regular window can shrink (lote 1,
  // frames 1 and 2: a rounded square split down the middle).
  dock: "M4 2.5h8a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 12V4A1.5 1.5 0 0 1 4 2.5ZM8 2.5V13.5",
  search: "M7 2.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9ZM10.3 10.3L13.5 13.5",
  // Lyrics: beamed eighth notes (♫), as drawn (lote 2, frames 5 and 6), centred in the box.
  lyrics: "M6.75 11.5V3.5L12.75 2.5V10.5M6.75 11.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0ZM12.75 10.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0Z",
  // The queue: three lines from the left edge, each shorter (≡; lote 1, frame 1; lote 2, frames 5 and 6:
  // about 100%, 87% and 55%).
  queue: "M2.5 4H13.5M2.5 8H12M2.5 12H8.5",
  // Leave the YouTube mode: one diagonal with an arrowhead at each end, pointing out (↗↙), as drawn
  // (lote 2, frames 5 and 6).
  leave: "M3.5 12.5L12.5 3.5M8 3.5H12.5V8M3.5 8V12.5H8",
  home: "M2.8 7.2L8 2.8l5.2 4.4M4.4 6.4v6.8h7.2V6.4",
  previousPage: "M10 3.5L5.5 8L10 12.5",
  nextPage: "M6 3.5L10.5 8L6 12.5",
  expand: "M9.5 2.5h4v4M6.5 13.5h-4v-4M13.5 2.5L9.5 6.5M2.5 13.5L6.5 9.5",
  // Beamed eighth notes (♫), the empty cover's.
  note: "M6 11.5V3.5L12 2.5V10.5M6 11.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0ZM12 10.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0Z",
};
