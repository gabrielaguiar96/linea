// A local LRCLIB that knows a few tracks: `/api/get` answers each in LRCLIB's wire format
// (camelCase), anything else is a 404, and `/api/search` finds nothing. It also stands in for NetEase, whose
// search (`/api/search/get`) finds no song. A control build started with LINEA_LRCLIB_URL and
// LINEA_NETEASE_URL pointing here asks no one else for lyrics (tests/e2e/*.e2e.test.ts).
// It is the iTunes of the covers too (LINEA_ITUNES_URL, the same URL: the e2e runners set it):
// `/search?term=` finds each known track whose artist and title are both in the term, in iTunes'
// wire format, with a cover served from `/cover/<n>/<size>bb.png` (`cover-png.ts`).
import { coverPng, type Rgb } from "./cover-png";

export interface FakeLyrics {
  title: string;
  artist: string;
  durationMs: number;
  // The synced lyrics, as LRC text.
  lrc: string;
  // Lyrics without timing: LRCLIB answers only `plainLyrics` (the sync then times them).
  plain?: boolean;
  // The cover's colours (top, bottom); a track without them gets a colour from its title.
  cover?: [Rgb, Rgb];
}

/** A dark colour pair from a title, so every fake track has a cover of its own. */
function coverOf(track: FakeLyrics): [Rgb, Rgb] {
  if (track.cover) return track.cover;
  let h = 0;
  for (const c of track.title) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  const hue = h % 360;
  const rgb = (l: number): Rgb => {
    const k = (n: number) => (n + hue / 30) % 12;
    const a = 0.6 * Math.min(l, 1 - l);
    const f = (n: number) => Math.round(255 * (l - a * Math.max(-1, Math.min(k(n) - 3, 9 - k(n), 1))));
    return [f(0), f(8), f(4)];
  };
  return [rgb(0.42), rgb(0.18)];
}

export function startLrclibFake(port: number, known: FakeLyrics | FakeLyrics[]): { hits: () => number; neteaseHits: () => number; stop: () => void } {
  const tracks = Array.isArray(known) ? known : [known];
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
      if (url.pathname === "/search") {
        const term = (url.searchParams.get("term") ?? "").toLowerCase();
        const results = tracks
          .map((t, n) => ({ t, n }))
          .filter(({ t }) => term.includes(t.title.toLowerCase()) && term.includes(t.artist.toLowerCase()))
          .map(({ t, n }) => ({ trackName: t.title, artistName: t.artist, artworkUrl100: `${url.origin}/cover/${n}/100x100bb.png` }));
        return Response.json({ resultCount: results.length, results });
      }
      const cover = /^\/cover\/(\d+)\/\d+x\d+bb\.png$/.exec(url.pathname);
      if (cover && tracks[Number(cover[1])]) {
        const [top, bottom] = coverOf(tracks[Number(cover[1])]);
        return new Response(coverPng(top, bottom), { headers: { "Content-Type": "image/png" } });
      }
      const track = tracks.find((t) => same(url.searchParams.get("track_name"), t.title) && same(url.searchParams.get("artist_name"), t.artist));
      if (url.pathname === "/api/get" && track) {
        hits += 1;
        return Response.json({
          id: 1,
          trackName: track.title,
          artistName: track.artist,
          albumName: null,
          duration: track.durationMs / 1000,
          instrumental: false,
          plainLyrics: track.lrc.replace(/\[\d+:\d+(?:\.\d+)?\]\s*/g, ""),
          syncedLyrics: track.plain ? null : track.lrc,
        });
      }
      return Response.json({ code: 404, name: "TrackNotFound", message: "Failed to find specified track" }, { status: 404 });
    },
  });
  return { hits: () => hits, neteaseHits: () => neteaseHits, stop: () => server.stop(true) };
}
