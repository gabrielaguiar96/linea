// Origem: lyric-overlay-plus 346c2e17:src/lib/AttachedStrip.svelte
// The strip of lyrics on the browser's video: its numbers, what it shows and how big its text is.
import type { LyricsPhase } from "./lyricsPhase";

/** As drawn, at the 72 px of `STRIP` in Rust (`attached/geometry.rs`): a strip as tall as another screen's scale makes it is all this, bigger. */
export const STRIP = { height: 72, padX: 16, padY: 8, weight: 700, line: 1.2, sizes: [22, 20, 18, 16, 14], dot: 10, dotGap: 8 } as const;

/** The most rows the smallest type has room for: past them the text ends in an ellipsis. */
export const STRIP_ROWS = Math.floor((STRIP.height - 2 * STRIP.padY) / (STRIP.sizes[STRIP.sizes.length - 1] * STRIP.line));

/** The biggest of `sizes` (from big to small) that `fits`, or the smallest when none does. */
export function biggestThatFits(sizes: readonly number[], fits: (size: number) => boolean): number {
  return sizes.find(fits) ?? sizes[sizes.length - 1];
}

/** `loading`: dots, while the lyrics are looked for; `dots`: an instrumental; `line`: the lyrics' own; `title`: the track's, before the first line and with lyrics that have no time. */
export type StripShows = "loading" | "dots" | "line" | "title";

export function stripShows(phase: LyricsPhase, line: { text: string; isInstrumental?: boolean } | null): StripShows {
  if (phase === "resolving") return "loading";
  if (line?.isInstrumental) return "dots";
  return line !== null && line.text !== "" ? "line" : "title";
}
