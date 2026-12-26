// The lyrics of a catalog cut into lines, as the app cuts them (`crates/linea-core/src/lyrics/parse.rs`), and the key by which
// both know a line: what it says, never its place. `contract/lyrics.json` holds the two to each other.
import credits from "../../../crates/linea-core/src/lyrics/credits.json";
import { mainScript } from "./script";

/** What a catalog has of some lyrics. */
export interface Lyrics {
  synced: string | null;
  plain: string | null;
}

/** No song is longer than this: a time past it is no time. */
const MAX_TIME_MS = 24 * 60 * 60 * 1_000;
const NUMBER = /^\+?\d+$/;

/** The time a tag says, in ms, or `null` for one that is no time (`[ar:…]`, `[Chorus]`). */
function timeOf(tag: string): number | null {
  const colon = tag.indexOf(":");
  if (colon < 0) return null;
  const [minutes, rest] = [tag.slice(0, colon), tag.slice(colon + 1)];
  const dot = rest.indexOf(".");
  const [seconds, fraction] = dot < 0 ? [rest, "0"] : [rest.slice(0, dot), rest.slice(dot + 1)];
  if (!NUMBER.test(minutes) || !NUMBER.test(seconds)) return null;
  if (fraction !== "" && !NUMBER.test(fraction.slice(0, 3))) return null;
  const ms = fraction === "" ? 0 : Number(fraction.slice(0, 3)) * (fraction.length === 1 ? 100 : fraction.length === 2 ? 10 : 1);
  const time = Number(minutes) * 60_000 + Number(seconds) * 1_000 + ms;
  return time <= MAX_TIME_MS ? time : null;
}

interface Timed {
  at: number;
  text: string;
}

/** A line of an LRC file, once for each of its times; none for one with no time or no text. */
function timed(line: string): Timed[] {
  const trimmed = line.trim();
  const times: number[] = [];
  let cursor = 0;
  for (;;) {
    const start = trimmed.indexOf("[", cursor);
    const end = start < 0 ? -1 : trimmed.indexOf("]", start);
    const time = end < 0 ? null : timeOf(trimmed.slice(start + 1, end));
    if (time === null) break;
    times.push(time);
    cursor = end + 1;
  }
  const text = trimmed.slice(cursor).trim();
  return text === "" ? [] : times.map((at) => ({ at, text }));
}

/** Some files have each line followed by its translation, or by how it is read, at the same time. When most of the times have
 *  a second line, and those are in another script, only the first lines are what is sung. */
function sung(lines: Timed[]): string[] {
  const times: string[][] = [];
  for (const [index, { at, text }] of lines.entries()) {
    if (index > 0 && lines[index - 1]!.at === at) times.at(-1)!.push(text);
    else times.push([text]);
  }
  const first = times.map(([text]) => text!);
  const doubled = times.filter((at) => at.length > 1).length;
  if (doubled * 2 <= times.length || mainScript(first.join("\n")) === mainScript(times.flatMap((at) => at.slice(1)).join("\n"))) return times.flat();
  return first;
}

/** Who wrote it, played in it or owns it: no line of the song, and the app shows none. The list is the app's own. */
function isCredit(line: string): boolean {
  return [line, line.replace(/^[•·\-–—*★☆ ]+/, "")].some((text) => credits.some((prefix) => text.startsWith(prefix)));
}

/** The lines of some lyrics as they are sung: those of the file with times, or, when it has none, those of the plain text. A
 *  line may be there more than once. */
export function linesOf({ synced, plain }: Lyrics): string[] {
  const lines = sung((synced ?? "").split("\n").flatMap(timed).sort((a, b) => a.at - b.at)).filter((line) => !isCredit(line));
  if (lines.length > 0) return lines;
  return (plain ?? "").split("\n").map((line) => line.trim()).filter((line) => line !== "" && !isCredit(line));
}

/** The first 16 digits of the sha256 of the line's letters and numbers, as they are; `null` for a line with none. */
export async function keyOf(line: string): Promise<string | null> {
  const said = line.replace(/[^\p{Alphabetic}\p{N}]/gu, "");
  if (said === "") return null;
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(said));
  return [...new Uint8Array(digest, 0, 8)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

/** The lines to translate, each once, by their key, in the order they are sung for the first time. */
export async function versesOf(lyrics: Lyrics): Promise<Map<string, string>> {
  const verses = new Map<string, string>();
  for (const line of linesOf(lyrics)) {
    const key = await keyOf(line);
    if (key !== null && !verses.has(key)) verses.set(key, line);
  }
  return verses;
}
