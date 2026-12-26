// The lyrics themselves, asked of their catalog by number. Nothing of who asked us goes with it: each request is made here, whole.
import type { Source } from "./contract";
import type { Lyrics } from "./verses";

const TIMEOUT_MS = 10_000;
/** Far above any lyrics. */
const MAX_BYTES = 512 * 1024;
/** Of a catalog that does not say when to ask again. */
const ASK_AGAIN_S = 60;

/** What came of asking: the lyrics, that there are none by that number, or in how many seconds to ask again. `busy`: the
 *  catalog itself asked for that wait, of everyone. */
export type Found = { lyrics: Lyrics } | { none: true } | { later: number; busy: boolean };

const REQUESTS: Record<Source, (id: number) => [string, Record<string, string>]> = {
  lrclib: (id) => [`https://lrclib.net/api/get/${id}`, { "User-Agent": "Linea/0.1.0" }],
  netease: (id) => [`https://music.163.com/api/song/lyric?id=${id}&lv=-1&kv=-1&tv=-1`, { "User-Agent": "Linea/0.1.0", Referer: "https://music.163.com" }],
};

const text = (value: unknown): string | null => (typeof value === "string" ? value : null);

function lyricsOf(source: Source, id: number, answer: unknown): Found {
  const of = (value: unknown) => (typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {});
  const body = of(answer);
  if (source === "lrclib") return body.id === id && body.instrumental !== true ? { lyrics: { synced: text(body.syncedLyrics), plain: text(body.plainLyrics) } } : { none: true };
  if (body.code === 400 || body.code === 404) return { none: true };
  // HTTP 200 with another code in the body is how NetEase refuses: too many requests, or its check of who asks.
  if (body.code !== 200) return { later: ASK_AGAIN_S, busy: true };
  return { lyrics: { synced: text(of(body.lrc).lyric), plain: null } };
}

/** The wait a `Retry-After` in seconds asks for, up to a day. */
export function retryAfter(headers: Headers | undefined, or: number): number {
  const seconds = Number(headers?.get("retry-after") ?? NaN);
  return Number.isFinite(seconds) && seconds > 0 ? Math.min(Math.ceil(seconds), 86_400) : or;
}

export async function find(source: Source, id: number): Promise<Found> {
  const [url, headers] = REQUESTS[source](id);
  // Not `AbortSignal.timeout`: its timer would hold the song's object in memory after the answer.
  const slow = new AbortController();
  const timer = setTimeout(() => slow.abort(), TIMEOUT_MS);
  try {
    const answer = await fetch(url, { headers, signal: slow.signal });
    if (!answer.ok) {
      await answer.body?.cancel();
      if (answer.status === 404) return { none: true };
      return { later: retryAfter(answer.headers, ASK_AGAIN_S), busy: answer.status === 429 || answer.status === 503 };
    }
    const body = await readCapped(answer.body, MAX_BYTES);
    return body === null ? { none: true } : lyricsOf(source, id, JSON.parse(body));
  } catch {
    return { later: ASK_AGAIN_S, busy: false };
  } finally {
    clearTimeout(timer);
  }
}

/** The text of `body`, or `null` past `max` bytes: what is longer is never held whole. */
export async function readCapped(body: ReadableStream<Uint8Array> | null, max: number): Promise<string | null> {
  if (body === null) return "";
  const decoder = new TextDecoder();
  let [read, size] = ["", 0];
  const reader = body.getReader();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) return read + decoder.decode();
    size += value.byteLength;
    if (size > max) {
      await reader.cancel();
      return null;
    }
    read += decoder.decode(value, { stream: true });
  }
}
