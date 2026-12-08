// A local LRCLIB that knows one track: `/api/get` answers it in LRCLIB's wire format (camelCase),
// anything else is a 404, and `/api/search` finds nothing. It also stands in for NetEase, whose
// search (`/api/search/get`) finds no song. A control build started with LINEA_LRCLIB_URL and
// LINEA_NETEASE_URL pointing here asks no one else for lyrics (tests/e2e/sync.e2e.test.ts).

export interface FakeLyrics {
  title: string;
  artist: string;
  durationMs: number;
  // The synced lyrics, as LRC text.
  lrc: string;
}

export function startLrclibFake(port: number, track: FakeLyrics): { hits: () => number; neteaseHits: () => number; stop: () => void } {
  let hits = 0;
  let neteaseHits = 0;
  const same = (a: string | null, b: string) => a?.trim().toLowerCase() === b.toLowerCase();
  const server = Bun.serve({
    port,
    hostname: "127.0.0.1",
    fetch(req) {
      const url = new URL(req.url);
      if (url.pathname === "/api/search/get") {
        neteaseHits += 1;
        return Response.json({ code: 200, result: { songs: [], songCount: 0 } });
      }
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
  return { hits: () => hits, neteaseHits: () => neteaseHits, stop: () => server.stop(true) };
}
