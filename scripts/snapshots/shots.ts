// The gallery: every screen the redesign draws, at the size its window has in that mode.
// `check` turns the measurement (contrast, optics, margins, English) into the gate of that shot;
// each visual task turns on its own and deletes the fixtures and shots it replaces.

export type Shot = {
  fixture: string;
  width: number;
  height: number;
  group: string;
  tones: ("dark" | "light")[];
  /** The measurement is the gate of this shot. */
  check: boolean;
  /** The PNG's name when one fixture is shot at a second size. */
  name?: string;
};

const BOTH: Shot["tones"] = ["dark", "light"];

export const SHOTS: Shot[] = [
  // The column (screen 1) and the lyrics' states in it (screen 7): measured, the gate of Task 3.
  { fixture: "playing-column", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-resolving", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-unsynced", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-instrumental", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-words", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-syncing", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-sync-done", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-aux", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-nocover", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-long", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-rtl", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  // Side by side (screen 2) and the switch between it and the column (screen 3): measured, the gate of Task 4.
  { fixture: "playing-wide", width: 820, height: 560, group: "wide", tones: BOTH, check: true },
  { fixture: "playing-wide-syncing", width: 820, height: 560, group: "wide", tones: BOTH, check: true },
  { fixture: "playing-wide-long", width: 820, height: 560, group: "wide", tones: BOTH, check: true },
  { fixture: "playing-wide-short", width: 820, height: 300, group: "wide", tones: BOTH, check: true },
  { fixture: "playing-auto", width: 650, height: 560, group: "switch", tones: BOTH, check: true, name: "playing-auto-650" },
  { fixture: "playing-auto", width: 700, height: 560, group: "switch", tones: BOTH, check: true, name: "playing-auto-700" },
  { fixture: "playing-auto", width: 760, height: 560, group: "switch", tones: BOTH, check: true, name: "playing-auto-760" },
  // The bar (screen 4) and the locked bar with nothing playing: measured, the gate of Task 5.
  { fixture: "dock", width: 420, height: 70, group: "dock", tones: BOTH, check: true },
  { fixture: "dock-long", width: 420, height: 70, group: "dock", tones: BOTH, check: true },
  { fixture: "dock-wide", width: 820, height: 70, group: "dock", tones: BOTH, check: true },
  { fixture: "dock-idle", width: 420, height: 70, group: "dock", tones: BOTH, check: true },
  // The YouTube mode (screens 8, 9 and 11): one background, the video under the bar, the info strip and
  // the player's states in it. Measured, the gate of Task 7.
  { fixture: "youtube-beside-lyrics", width: 1100, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-below-lyrics", width: 520, height: 700, group: "youtube", tones: BOTH, check: true },
  // Below the video in a window wider than 520: the lyrics in the strip's column (x 159), the type from the window (R16).
  { fixture: "youtube-below-lyrics", width: 799, height: 536, group: "youtube", tones: BOTH, check: true, name: "youtube-below-lyrics-799" },
  { fixture: "youtube-lyrics-unsynced", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-lyrics-syncing", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-sync-done", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-loading", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-failed", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-blocked", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-min", width: 480, height: 536, group: "youtube", tones: BOTH, check: true },
  // The shortest beside window `capture-modes.sh` takes: the anchor at 0.21, the top fade at 19 px.
  { fixture: "youtube-beside-lyrics", width: 810, height: 536, group: "youtube", tones: BOTH, check: true, name: "youtube-beside-lyrics-810" },
  { fixture: "youtube-lyrics-resolving", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-nolyrics", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-lyrics-stalled", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-lyrics-retrying", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  { fixture: "youtube-long", width: 960, height: 600, group: "youtube", tones: BOTH, check: true },
  // The queue and the search (screens 9 and 10), in the YouTube mode at the mode's sizes and over the
  // column and side by side: loose rows, measured, the gate of Task 8. The lists scroll and fade at their
  // ends: what the scroll hides, or the fade leaves clear, is not measured (`measuredPart`).
  { fixture: "youtube-beside-search", width: 810, height: 536, group: "lists", tones: BOTH, check: true },
  { fixture: "youtube-beside-queue", width: 810, height: 536, group: "lists", tones: BOTH, check: true },
  { fixture: "youtube-below-search", width: 520, height: 700, group: "lists", tones: BOTH, check: true },
  { fixture: "youtube-below-queue", width: 520, height: 700, group: "lists", tones: BOTH, check: true },
  { fixture: "youtube-below-search", width: 480, height: 536, group: "lists", tones: BOTH, check: true, name: "youtube-below-search-min" },
  { fixture: "youtube-queue-empty", width: 810, height: 536, group: "lists", tones: BOTH, check: true },
  { fixture: "youtube-search-searching", width: 810, height: 536, group: "lists", tones: BOTH, check: true },
  { fixture: "youtube-search-nothing", width: 810, height: 536, group: "lists", tones: BOTH, check: true },
  { fixture: "youtube-search-offline", width: 810, height: 536, group: "lists", tones: BOTH, check: true },
  { fixture: "youtube-search-changed", width: 810, height: 536, group: "lists", tones: BOTH, check: true },
  { fixture: "playing-search", width: 380, height: 600, group: "column", tones: BOTH, check: true },
  { fixture: "playing-wide-search", width: 820, height: 560, group: "wide", tones: BOTH, check: true },
  // Nothing playing (screen 5) and no lyrics (screen 6), both the 320 × 590 mini-player: measured, the gate
  // of Task 6. The search over both is measured too (Task 8).
  { fixture: "idle", width: 320, height: 590, group: "idle", tones: BOTH, check: true },
  { fixture: "idle-search", width: 320, height: 590, group: "idle", tones: BOTH, check: true },
  { fixture: "nolyrics", width: 320, height: 590, group: "nolyrics", tones: BOTH, check: true },
  { fixture: "nolyrics-stalled", width: 320, height: 590, group: "nolyrics", tones: BOTH, check: true },
  { fixture: "nolyrics-retrying", width: 320, height: 590, group: "nolyrics", tones: BOTH, check: true },
  { fixture: "nolyrics-nocover", width: 320, height: 590, group: "nolyrics", tones: BOTH, check: true },
  { fixture: "nolyrics-search", width: 320, height: 590, group: "nolyrics", tones: BOTH, check: true },
];
