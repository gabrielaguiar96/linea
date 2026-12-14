// The lyrics of the base and ui e2e, from a local LRCLIB fake (tests/media/lrclib-fake.ts): the
// app runs with LINEA_LRCLIB_URL and LINEA_NETEASE_URL pointing at it for its whole life, so "found
// in under 3 s" and "not-found" measure the app, never the network. Each e2e file starts it for
// its own tests (bun runs the files one after the other); a missing URL fails them.
import { type FakeLyrics, startLrclibFake } from "../media/lrclib-fake";

/** One line every 4 s from 5 s to 209 s: 0 is before the first verse, 15 s and 60 s are on a line. */
export const THE_CURE: FakeLyrics = {
  title: "the cure",
  artist: "Olivia Rodrigo",
  durationMs: 214_000,
  lrc: Array.from({ length: 52 }, (_, i) => {
    const s = 5 + 4 * i;
    return `[${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}.00] the cure line ${i + 1}`;
  }).join("\n"),
};

/** Starts the fake where the app reads its lyrics; throws when the app was not pointed at one. */
export function startLyricsFake(): { hits: () => number; stop: () => void } {
  const lrclib = process.env.LINEA_LRCLIB_URL;
  const netease = process.env.LINEA_NETEASE_URL;
  if (!lrclib || netease !== lrclib) {
    throw new Error("run the app with LINEA_LRCLIB_URL and LINEA_NETEASE_URL at the same local fake (AGENTS.md)");
  }
  return startLrclibFake(Number(new URL(lrclib).port), THE_CURE);
}
