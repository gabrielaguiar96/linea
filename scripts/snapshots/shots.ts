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
  { fixture: "playing1col-tall", width: 380, height: 600, group: "column", tones: BOTH, check: false },
  { fixture: "playing2col-dark", width: 820, height: 560, group: "wide", tones: BOTH, check: false },
  { fixture: "playing-dock", width: 420, height: 70, group: "dock", tones: BOTH, check: false },
  { fixture: "playing1col-tall-resolving", width: 380, height: 600, group: "column", tones: BOTH, check: false },
  { fixture: "playing1col-tall-none-stalled", width: 320, height: 590, group: "column", tones: BOTH, check: false },
  { fixture: "playing1col-tall-instrumental", width: 380, height: 600, group: "column", tones: BOTH, check: false },
  { fixture: "playing1col-tall-words", width: 380, height: 600, group: "column", tones: BOTH, check: false },
  { fixture: "youtube-beside-lyrics", width: 1100, height: 600, group: "youtube", tones: BOTH, check: false },
  { fixture: "youtube-beside-search", width: 810, height: 520, group: "youtube", tones: BOTH, check: false },
  { fixture: "youtube-beside-queue", width: 810, height: 520, group: "youtube", tones: BOTH, check: false },
  { fixture: "youtube-below-lyrics", width: 520, height: 700, group: "youtube", tones: BOTH, check: false },
  { fixture: "youtube-below-search", width: 520, height: 700, group: "youtube", tones: BOTH, check: false },
  { fixture: "youtube-below-queue", width: 520, height: 700, group: "youtube", tones: BOTH, check: false },
  { fixture: "youtube-below-search", width: 480, height: 520, group: "youtube", tones: BOTH, check: false, name: "youtube-below-search-min" },
  { fixture: "youtube-lyrics-unsynced", width: 960, height: 600, group: "youtube", tones: BOTH, check: false },
  { fixture: "youtube-lyrics-syncing", width: 960, height: 600, group: "youtube", tones: BOTH, check: false },
  { fixture: "playing1col-tall-syncing", width: 380, height: 600, group: "column", tones: BOTH, check: false },
  { fixture: "playing2col-syncing", width: 820, height: 560, group: "wide", tones: BOTH, check: false },
  { fixture: "playing1col-tall-search", width: 380, height: 600, group: "column", tones: BOTH, check: false },
  { fixture: "playing2col-search", width: 820, height: 560, group: "wide", tones: BOTH, check: false },
  { fixture: "idle-search", width: 380, height: 600, group: "idle", tones: BOTH, check: false },
];
