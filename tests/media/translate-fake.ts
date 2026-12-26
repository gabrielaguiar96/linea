// A local translation server for the app's tests, at LINEA_TRANSLATE_URL: it reads a request and knows a line by the real
// one's own code (`server/translate/src`), so what the app sends is held to what the server takes, and it finds the lyrics by
// their number as the lyrics fake gives them (`lrclib-fake.ts`: a track's place in the list, from 1).
import { type Answered, readRequest } from "../../server/translate/src/contract";
import { versesOf } from "../../server/translate/src/verses";
import type { FakeLyrics } from "./lrclib-fake";

/** The languages of its answers are the real server's to know: a song it has no words for says "[pt] line". */
export function startTranslateFake(port: number, tracks: FakeLyrics[], words: Record<string, string> = {}) {
  /** Every body it was sent, as it came. */
  const bodies: string[] = [];
  let spent = false;
  let held: { promise: Promise<void>; resolve: () => void } | null = null;
  const server = Bun.serve({
    port,
    hostname: "127.0.0.1",
    async fetch(request) {
      const body = await request.text();
      bodies.push(body);
      const asked = readRequest(body);
      const track = asked?.source === "lrclib" ? tracks[asked.id - 1] : undefined;
      if (new URL(request.url).pathname !== "/v1/translate" || request.method !== "POST" || !asked || !track) return new Response(null, { status: 400 });
      if (spent) return new Response(null, { status: 503, headers: { "Retry-After": "86400" } });
      await held?.promise;
      const verses = await versesOf({ synced: track.plain ? null : track.lrc, plain: track.lrc.replace(/\[\d+:\d+(?:\.\d+)?\]\s*/g, "") });
      const lines = Object.fromEntries([...verses].map(([key, line]) => [key, words[line] ?? `[${asked.target}] ${line}`]));
      return Response.json({ lines } satisfies Answered);
    },
  });
  return {
    bodies: () => [...bodies],
    /** Answers wait until `release`. */
    hold: () => void (held ??= Promise.withResolvers()),
    release: () => {
      held?.resolve();
      held = null;
    },
    /** The month's money is gone, or there again. */
    spend: (gone: boolean) => void (spent = gone),
    stop: () => server.stop(true),
  };
}
