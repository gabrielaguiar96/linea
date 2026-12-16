// Stroke icons of the redesign's top bar, drawn by hand in a 16 px box: the stroke is `TOP_BAR.stroke`
// wide with `stroke-linecap: round` and `stroke-linejoin: round`, no fill (`fill: none`). The size on
// screen comes from CSS. The generated, filled glyphs stay in `icons.ts`.

/** All of them in the viewBox "0 0 16 16". */
export const STROKE_VIEWBOX = "0 0 16 16";

export const STROKE_ICONS: Record<"close" | "minimize" | "dock" | "search" | "lyrics" | "queue" | "leave" | "expand" | "note", string> = {
  close: "M3.5 3.5L12.5 12.5M12.5 3.5L3.5 12.5",
  minimize: "M3.5 8H12.5",
  // A window shrunk to a bar: the frame and the bar along its bottom edge.
  dock: "M2.5 4.5a1 1 0 0 1 1-1h9a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1ZM2.5 9.5H13.5",
  search: "M7 2.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9ZM10.3 10.3L13.5 13.5",
  // Lyrics: a speech-like page of three lines, the last one short.
  lyrics: "M3 4H13M3 8H13M3 12H9",
  queue: "M3 4H13M3 8H13M3 12H8.5M11 10.5v3M9.5 12h3",
  // Leave the YouTube mode: arrows pointing in.
  leave: "M9.5 2.5v4h4M6.5 13.5v-4h-4M9.5 6.5L13.5 2.5M6.5 9.5L2.5 13.5",
  expand: "M9.5 2.5h4v4M6.5 13.5h-4v-4M13.5 2.5L9.5 6.5M2.5 13.5L6.5 9.5",
  // A single eighth note.
  note: "M6 11.5V3.5L12 2.5V10.5M6 11.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0ZM12 10.5a1.75 1.75 0 1 1-3.5 0 1.75 1.75 0 0 1 3.5 0Z",
};
