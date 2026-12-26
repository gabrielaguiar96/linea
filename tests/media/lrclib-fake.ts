// A local LRCLIB that knows a few tracks: `/api/get` answers each in LRCLIB's wire format
// (camelCase), after a 503 for each of its first `failures` lookups, or for all of them while it is `down`
// (and after `delayMs`; an `absent` track's is a 404), anything else is a 404, and `/api/search` finds nothing. It also stands in for NetEase, whose
// search (`/api/search/get`) finds no song. A control build started with LINEA_LRCLIB_URL and
// LINEA_NETEASE_URL pointing here asks no one else for lyrics (tests/e2e/*.e2e.test.ts).
// It is the iTunes of the covers too (LINEA_ITUNES_URL, the same URL: the e2e runners set it):
// `/search?term=` finds each known track whose artist and title are both in the term, in iTunes'
// wire format, with a cover served from `/cover/<n>/<size>bb.png` (`cover-png.ts`).
import { existsSync } from "node:fs";
import { join } from "node:path";
import { colourPair, coverPng, type Rgb } from "./cover-png";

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
  // A file (a path from the repo's root) that is this track's cover, served as `image/jpeg` in place of the
  // generated PNG (the CC BY covers of the captures, tests/fixtures/covers). The app tells the type by the bytes.
  coverFile?: string;
  // LRCLIB is down for this track's first `failures` lookups (`/api/get` answers 503), then finds it:
  // a source failure, which the app retries, never a miss.
  failures?: number;
  // LRCLIB is down for this track (every `/api/get` answers 503) until the test lets it up (`release`): a
  // failure that lasts as long as the test needs, whatever the app's own retries do meanwhile.
  down?: boolean;
  // LRCLIB takes this long to answer this track's `/api/get` (a slow lookup; under the app's 2.8 s budget).
  delayMs?: number;
  // LRCLIB has no lyrics for this track: its `/api/get` answers 404, like an unknown track's.
  absent?: boolean;
}

/** A `coverFile`, from the repo's root. */
const coverPath = (file: string) => join(import.meta.dir, "../..", file);

/** The track's cover colours, or a pair from its title. */
function coverOf(track: FakeLyrics): [Rgb, Rgb] {
  return track.cover ?? colourPair(track.title);
}

export function startLrclibFake(
  port: number,
  known: FakeLyrics | FakeLyrics[],
): { hits: () => number; neteaseHits: () => number; release: (title: string) => void; stop: () => void } {
  const tracks = Array.isArray(known) ? known : [known];
  // A cover file that is not there fails now, with its name, not later as a broken image in a capture.
  for (const t of tracks) if (t.coverFile && !existsSync(coverPath(t.coverFile))) throw new Error(`lrclib fake: coverFile not found: ${t.coverFile}`);
  let hits = 0;
  let neteaseHits = 0;
  /** Each track's lookups so far, for `failures`. */
  const lookups = new Map<FakeLyrics, number>();
  /** The `down` tracks the test has let up. */
  const released = new Set<FakeLyrics>();
  const same = (a: string | null, b: string) => a?.trim().toLowerCase() === b.toLowerCase();
  const server = Bun.serve({
    port,
    hostname: "127.0.0.1",
    async fetch(req) {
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
      if (cover && tracks[Number(cover[1])]?.coverFile) {
        return new Response(Bun.file(coverPath(tracks[Number(cover[1])].coverFile as string)), { headers: { "Content-Type": "image/jpeg" } });
      }
      if (cover && tracks[Number(cover[1])]) {
        const [top, bottom] = coverOf(tracks[Number(cover[1])]);
        return new Response(coverPng(top, bottom), { headers: { "Content-Type": "image/png" } });
      }
      const track = tracks.find((t) => same(url.searchParams.get("track_name"), t.title) && same(url.searchParams.get("artist_name"), t.artist));
      if (url.pathname === "/api/get" && track?.delayMs) await Bun.sleep(track.delayMs);
      if (url.pathname === "/api/get" && track && !track.absent) {
        const lookup = (lookups.get(track) ?? 0) + 1;
        lookups.set(track, lookup);
        if (lookup <= (track.failures ?? 0) || (track.down && !released.has(track))) return new Response("Service Unavailable", { status: 503 });
        hits += 1;
        return Response.json({
          id: tracks.indexOf(track) + 1,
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
  const release = (title: string) => {
    const track = tracks.find((t) => t.title === title);
    if (!track) throw new Error(`lrclib fake: no track "${title}" to release`);
    released.add(track);
  };
  return { hits: () => hits, neteaseHits: () => neteaseHits, release, stop: () => server.stop(true) };
}
