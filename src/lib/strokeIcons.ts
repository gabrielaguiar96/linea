// Stroke icons of the redesign's top bar, drawn by hand in a 16 px box: the stroke is `TOP_BAR.stroke`
// wide with `stroke-linecap: round` and `stroke-linejoin: round`, no fill (`fill: none`). The size on
// screen comes from CSS. The generated, filled glyphs stay in `icons.ts`.

/** All of them in the viewBox "0 0 16 16". */
export const STROKE_VIEWBOX = "0 0 16 16";

export const STROKE_ICONS: Record<"close" | "minimize" | "oneColumn" | "twoColumns" | "dock" | "search" | "lyrics" | "queue" | "expand" | "note", string> = {
  close: "M3.5 3.5L12.5 12.5M12.5 3.5L3.5 12.5",
  minimize: "M3.5 8H12.5",
  // The window's forms: one pane, two panes and a low strip (the approved preview, `modos-da-janela.html`).
  oneColumn: "M5.5 2h5a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1-1.5 1.5h-5A1.5 1.5 0 0 1 4 12.5v-9A1.5 1.5 0 0 1 5.5 2Z",
  dock: "M3.5 5.5h9a1.5 1.5 0 0 1 1.5 1.5v2a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 9V7a1.5 1.5 0 0 1 1.5-1.5Z",
  twoColumns: "M4 2.5h8a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 12V4A1.5 1.5 0 0 1 4 2.5ZM8 2.5V13.5",
  search: "M7 2.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9ZM10.3 10.3L13.5 13.5",
  // Lyrics: beamed eighth notes (♫), as drawn (lote 2, frames 5 and 6), centred in the box.
  lyrics: "M6.75 11.5V3.5L12.75 2.5V10.5M6.75 11.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0ZM12.75 10.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0Z",
  // The queue: three lines from the left edge, each shorter (≡; lote 1, frame 1; lote 2, frames 5 and 6:
  // about 100%, 87% and 55%).
  queue: "M2.5 4H13.5M2.5 8H12M2.5 12H8.5",
  expand: "M9.5 2.5h4v4M6.5 13.5h-4v-4M13.5 2.5L9.5 6.5M2.5 13.5L6.5 9.5",
  // Beamed eighth notes (♫), the empty cover's.
  note: "M6 11.5V3.5L12 2.5V10.5M6 11.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0ZM12 10.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0Z",
};
