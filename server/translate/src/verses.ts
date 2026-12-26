// The lyrics of a catalog cut into lines, as the app cuts them (`crates/linea-core/src/lyrics/parse.rs`), and the key by which
// both know a line: what it says, never its place. `contract/lyrics.json` holds the two to each other.

/** What a catalog has of some lyrics. */
export interface Lyrics {
  synced: string | null;
  plain: string | null;
}

/** No song is longer than this: a time past it is no time. */
const MAX_TIME_MS = 24 * 60 * 60 * 1_000;
const NUMBER = /^\+?\d+$/;

function isTime(tag: string): boolean {
  const colon = tag.indexOf(":");
  if (colon < 0) return false;
  const [minutes, rest] = [tag.slice(0, colon), tag.slice(colon + 1)];
  const dot = rest.indexOf(".");
  const [seconds, fraction] = dot < 0 ? [rest, "0"] : [rest.slice(0, dot), rest.slice(dot + 1)];
  if (!NUMBER.test(minutes) || !NUMBER.test(seconds)) return false;
  if (fraction !== "" && !NUMBER.test(fraction.slice(0, 3))) return false;
  const ms = fraction === "" ? 0 : Number(fraction.slice(0, 3)) * (fraction.length === 1 ? 100 : fraction.length === 2 ? 10 : 1);
  return Number(minutes) * 60_000 + Number(seconds) * 1_000 + ms <= MAX_TIME_MS;
}

/** The text of a line of an LRC file, after its times; `null` for one with no time or no text (`[ar:…]`, an empty one). */
function timedText(line: string): string | null {
  const trimmed = line.trim();
  let cursor = 0;
  let times = 0;
  for (;;) {
    const start = trimmed.indexOf("[", cursor);
    const end = start < 0 ? -1 : trimmed.indexOf("]", start);
    if (end < 0 || !isTime(trimmed.slice(start + 1, end))) break;
    times += 1;
    cursor = end + 1;
  }
  const text = trimmed.slice(cursor).trim();
  return times === 0 || text === "" ? null : text;
}

/** The lines of some lyrics: those of the file with times, or, when it has none, those of the plain text. A line may be there
 *  more than once, and a credit, which the app hides, is there too: it is found by nobody. */
export function linesOf({ synced, plain }: Lyrics): string[] {
  const timed = (synced ?? "").split("\n").map(timedText).filter((text) => text !== null);
  if (timed.length > 0) return timed;
  return (plain ?? "").split("\n").map((line) => line.trim()).filter((line) => line !== "");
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
