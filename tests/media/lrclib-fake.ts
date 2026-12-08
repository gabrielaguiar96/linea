// A local LRCLIB that knows one track: `/api/get` answers it in LRCLIB's wire format (camelCase),
// anything else is a 404, and `/api/search` finds nothing. A control build started with
// LINEA_LRCLIB_URL pointing here takes its lyrics from it (tests/e2e/sync.e2e.test.ts).

export interface FakeLyrics {
  title: string;
  artist: string;
  durationMs: number;
  // The synced lyrics, as LRC text.
  lrc: string;
}

export function startLrclibFake(port: number, track: FakeLyrics): { hits: () => number; stop: () => void } {
  let hits = 0;
  const same = (a: string | null, b: string) => a?.trim().toLowerCase() === b.toLowerCase();
  const server = Bun.serve({
    port,
    hostname: "127.0.0.1",
    fetch(req) {
      const url = new URL(req.url);
      if (url.pathname === "/api/search") return Response.json([]);
      if (url.pathname === "/api/get" && same(url.searchParams.get("track_name"), track.title) && same(url.searchParams.get("artist_name"), track.artist)) {
        hits += 1;
        return Response.json({
          id: 1,
          trackName: track.title,
          artistName: track.artist,
          albumName: null,
          duration: track.durationMs / 1000,
          instrumental: false,
          plainLyrics: track.lrc.replace(/\[\d+:\d+(?:\.\d+)?\]/g, ""),
          syncedLyrics: track.lrc,
        });
      }
      return Response.json({ code: 404, name: "TrackNotFound", message: "Failed to find specified track" }, { status: 404 });
    },
  });
  return { hits: () => hits, stop: () => server.stop(true) };
}
