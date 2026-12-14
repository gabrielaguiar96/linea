// A local InnerTube and Data API v3 over the e2e catalog (fixtures/youtube-catalog.json), in their real
// wire formats (the ones crates/linea-core/src/youtube parses): a control build started with
// LINEA_INNERTUBE_URL and LINEA_DATA_API_URL pointing here searches nowhere else.
// - Both find the catalog videos whose title contains the query, ignoring case.
// - The Data API answers the key `quota` with 403 `quotaExceeded` and the key `bad` with 400
//   `keyInvalid`, as Google does.
// - Every request is counted per backend, so a test can tell which one the app asked.
// - Thumbnails are left empty: the app would fetch any thumbnail URL from i.ytimg.com, over the network.
import { readFileSync } from "node:fs";
import { join } from "node:path";

export interface CatalogVideo {
  videoId: string;
  title: string;
  channel: string;
  durationS: number;
  error?: number;
  adS?: number;
  /** What the player says during the ad: buffering (the default), or "playing" with the content's
   *  time frozen at 0 (the adversarial ad of player.e2e). */
  adState?: "playing";
}

export const CATALOG: CatalogVideo[] = JSON.parse(readFileSync(join(import.meta.dir, "fixtures/youtube-catalog.json"), "utf8"));

const matching = (query: string) => CATALOG.filter((video) => video.title.toLowerCase().includes(query.trim().toLowerCase()));

/** `"0:20"`, as the InnerTube's `lengthText`. */
const lengthText = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

function innertubeAnswer(query: string): unknown {
  const videos = matching(query);
  const contents =
    videos.length === 0
      ? [{ backgroundPromoRenderer: { title: { runs: [{ text: "No results found" }] } } }]
      : videos.map((video) => ({
          videoRenderer: {
            videoId: video.videoId,
            thumbnail: { thumbnails: [] },
            title: { runs: [{ text: video.title }] },
            ownerText: { runs: [{ text: video.channel }] },
            lengthText: { simpleText: lengthText(video.durationS) },
          },
        }));
  return { contents: { twoColumnSearchResultsRenderer: { primaryContents: { sectionListRenderer: { contents: [{ itemSectionRenderer: { contents } }] } } } } };
}

function dataApiError(status: number, reason: string, domain: string, message: string): Response {
  return Response.json({ error: { code: status, message, errors: [{ message, domain, reason }] } }, { status });
}

export interface YouTubeFake {
  url: string;
  innertubeHits: () => number;
  dataApiHits: () => number;
  stop: () => void;
}

export function startYouTubeFake(port: number): YouTubeFake {
  let innertube = 0;
  let dataApi = 0;
  const server = Bun.serve({
    port,
    hostname: "127.0.0.1",
    async fetch(req) {
      const url = new URL(req.url);
      if (req.method === "POST" && url.pathname === "/youtubei/v1/search") {
        innertube += 1;
        const body = (await req.json().catch(() => null)) as { query?: unknown } | null;
        return Response.json(innertubeAnswer(typeof body?.query === "string" ? body.query : ""));
      }
      if (req.method === "GET" && url.pathname.startsWith("/youtube/v3/")) {
        dataApi += 1;
        const key = url.searchParams.get("key");
        if (key === "quota") return dataApiError(403, "quotaExceeded", "youtube.quota", "The request cannot be completed because you have exceeded your quota.");
        if (key === "bad") return dataApiError(400, "keyInvalid", "usageLimits", "Bad Request");
        if (url.pathname === "/youtube/v3/search") {
          const items = matching(url.searchParams.get("q") ?? "").map((video) => ({
            kind: "youtube#searchResult",
            id: { kind: "youtube#video", videoId: video.videoId },
            snippet: { title: video.title, channelTitle: video.channel, thumbnails: {}, liveBroadcastContent: "none" },
          }));
          return Response.json({ kind: "youtube#searchListResponse", items });
        }
        if (url.pathname === "/youtube/v3/videos") {
          const ids = new Set((url.searchParams.get("id") ?? "").split(","));
          const items = CATALOG.filter((video) => ids.has(video.videoId)).map((video) => ({
            kind: "youtube#video",
            id: video.videoId,
            contentDetails: { duration: `PT${video.durationS}S` },
          }));
          return Response.json({ kind: "youtube#videoListResponse", items });
        }
      }
      return new Response("not found", { status: 404 });
    },
  });
  return { url: `http://127.0.0.1:${server.port}`, innertubeHits: () => innertube, dataApiHits: () => dataApi, stop: () => server.stop(true) };
}
