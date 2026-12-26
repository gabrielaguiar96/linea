// What the app may ask, and nothing more: which lyrics, by their catalog and their number in it, and into what language. No text
// is taken from anyone, so nobody has the model write anything but the translation of lyrics a catalog has.
import languages from "../languages.json";

/** Each target and the languages of the lyrics translated into it: those that were measured. The app reads the same file. */
export const LANGUAGES: Readonly<Record<string, readonly string[]>> = languages;

export const SOURCES = ["lrclib", "netease"] as const;
export type Source = (typeof SOURCES)[number];

export interface Asked {
  source: Source;
  id: number;
  target: string;
}

/** What it answers: each line's translation by the line's key (`keyOf`). Empty: there is none of these lyrics. */
export interface Answered {
  lines: Record<string, string>;
}

/** No request is near this long. */
export const MAX_REQUEST_BYTES = 256;

export const isSource = (value: unknown): value is Source => SOURCES.includes(value as Source);
export const isId = (value: unknown): value is number => typeof value === "number" && Number.isSafeInteger(value) && value > 0;

/** The request in `body`, or `null` for anything else, a field too many included. */
export function readRequest(body: string): Asked | null {
  if (body.length > MAX_REQUEST_BYTES) return null;
  let value: unknown;
  try {
    value = JSON.parse(body);
  } catch {
    return null;
  }
  if (typeof value !== "object" || value === null || Object.keys(value).sort().join() !== "id,source,target") return null;
  const { source, id, target } = value as Record<string, unknown>;
  return isSource(source) && isId(id) && typeof target === "string" && Object.hasOwn(LANGUAGES, target) ? { source, id, target } : null;
}
